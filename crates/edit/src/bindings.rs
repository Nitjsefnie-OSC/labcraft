//! What each name of a function reads where it stands (spec R-2, R-3), and the values that are one wire, since a line `x = y`
//! gives the wire of `y` a second name (spec 5.1, 11). From these, the `wire` entries of `layout` that end at an output, not at a
//! node of its name.

use std::cell::{OnceCell, RefCell};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use labcraft_graph::{Arg, Function, Operand, OrderRef, Rhs, Statement, StatementKind, Target, Terminal, TerminalRef};
use labcraft_types::Name;

use crate::constant::args_that_fill;
use crate::delete::{callee, sources};
use crate::fragment::read_names;
use crate::model::Edit;
use crate::places::{Slot, args, operand, slots};
use crate::scope::{self, BodyPath, Bound, Loc, Step, Value};
use crate::wire::{edit_node_text, names_in};
use crate::{Input, Judge, Kind};

/// The values of a function ([`scope::values`]), each known by its index among them, by the body where it is seen.
pub(crate) struct Bindings<'v> {
    values: &'v [Value],
    bodies: HashMap<&'v [Step], HashMap<Name, usize>>,
}

impl<'v> Bindings<'v> {
    pub fn of(values: &'v [Value]) -> Bindings<'v> {
        let mut bodies: HashMap<&[Step], HashMap<Name, usize>> = HashMap::new();
        for (id, value) in values.iter().enumerate() {
            // Inputs come first: when the same name is an output as well, a read in the body reads the input (R-2).
            bodies.entry(&value.seen_in).or_default().entry(value.name).or_insert(id);
        }
        Bindings { values, bodies }
    }

    /// The value that `name` reads in the body `frame`: that of the innermost body that binds the name (R-3).
    pub fn read(&self, name: Name, frame: &[Step]) -> Option<usize> {
        (0..=frame.len()).rev().find_map(|depth| self.bodies.get(frame.get(..depth)?)?.get(&name).copied())
    }

    /// The wire of each value, named by the first of its values: a line `x = y` puts `x` on the wire of `y`, and `k = step.low` gives a
    /// value of its own. Each link is followed once, so a long chain costs its length, and a cycle, in a file under repair, ends.
    pub fn wires(&self, function: &Function) -> HashMap<usize, usize> {
        let mut links: HashMap<usize, Vec<usize>> = HashMap::new();
        for (id, value) in self.values.iter().enumerate() {
            let Bound::Line(loc, _) = &value.bound else { continue };
            let Some(statement) = scope::statement(function, loc) else { continue };
            if let StatementKind::Binding { targets, value: Rhs::Operand(Operand::Path(path)) } = &statement.kind
                && matches!(targets.as_ref(), [Target::Name(..)])
                && path.rest.is_empty()
                && let Some(source) = self.read(path.first, &loc.body)
            {
                links.entry(id).or_default().push(source);
                links.entry(source).or_default().push(id);
            }
        }
        let mut wires = HashMap::with_capacity(self.values.len());
        for start in 0..self.values.len() {
            let mut pending = vec![start];
            while let Some(id) = pending.pop() {
                if let Entry::Vacant(free) = wires.entry(id) {
                    free.insert(start);
                    pending.extend(links.get(&id).into_iter().flatten());
                }
            }
        }
        wires
    }
}

/// A name that a statement reads.
pub(crate) struct Read {
    pub name: Name,
    /// The body it is read in.
    pub seen_in: BodyPath,
    /// The operand that reads it; none for an `after:` and for the source of an arm of an `events`.
    pub slot: Option<Slot>,
    /// Whether its wire ends at the structure whose body holds the statement: a `collect`, a `last`, an `until`, `next x = v`.
    pub at_holder: bool,
}

/// What a statement reads: its operands, its `after:` and the sources of its arms (spec 6.5). A unit, an error category and an element of
/// the panel are no values, whatever values have their name (R-1, R-5, R-23).
pub(crate) fn statement_reads(edit: &Edit, judge: &dyn Judge, statement: &Statement, loc: &Loc) -> Vec<Read> {
    let next = matches!(&statement.kind, StatementKind::Binding { targets, value: Rhs::Operand(_) }
        if matches!(targets.as_ref(), [Target::Next(..)]));
    let mut found = Vec::new();
    let mut names = Vec::new();
    // Not `value_slots`: it reads no name in a compound bracket such as `[V/s]`, where `names_in` reads the first.
    let non_values = args_that_fill(edit, judge, statement, Input::takes_no_value);
    for (slot, seen_in) in slots(statement, loc) {
        if matches!(slot, Slot::Arg(index) if non_values.contains(&index)) {
            continue;
        }
        if let Some(value) = operand(statement, slot) {
            names_in(value, &mut names);
        }
        let at_holder = matches!(slot, Slot::Collect | Slot::Until) || (next && slot == Slot::Value);
        found.extend(names.drain(..).map(|name| Read { name, seen_in: seen_in.clone(), slot: Some(slot), at_holder }));
    }
    let here = |name: Name| Read { name, seen_in: loc.body.clone(), slot: None, at_holder: false };
    for arg in args(statement).into_iter().flatten() {
        if let Arg::After { refs, .. } = arg {
            for reference in refs {
                if let OrderRef::Value(Operand::Path(path)) = reference {
                    found.push(here(path.first));
                }
            }
        }
    }
    let notifiers = sources(statement).into_iter().filter(|(_, name)| crate::panel::exists(edit, edit.text(*name)).is_err());
    found.extend(notifiers.map(|(_, name)| here(name)));
    found
}

/// A node, with the number of one of its inputs without a name (spec 11), or none for any of its inputs.
type Reader = (Loc, Option<u32>);

/// Which `wire` entries end at an output of the function that has the name of a node too. The wires of the outputs are found once, for
/// the first entry that needs them, and so is what the nodes read. The answer for a value and an end is kept, so that many entries stay
/// near linear.
pub(crate) struct OutputWires<'e> {
    edit: &'e Edit,
    judge: &'e dyn Judge,
    function: &'e Function,
    outputs: HashSet<Name>,
    found: OnceCell<Found>,
    /// The wires that end at each node that has the name of an output, but for the line that gives the output.
    readers: OnceCell<HashMap<Reader, HashSet<usize>>>,
    /// Whether a value, by its name, is on the wire of an output.
    on_the_wire: RefCell<HashMap<(Name, Name), bool>>,
    /// Whether a value, by its name, reaches a node.
    read: RefCell<HashMap<(Name, Reader), bool>>,
}

struct Found {
    values: Vec<Value>,
    /// [`Bindings::wires`] of these values.
    wires: HashMap<usize, usize>,
    /// The wires of the values that each name binds, in every body.
    named: HashMap<Name, HashSet<usize>>,
    /// What the first line of each output gives it; none for an output that no line gives.
    given: HashMap<Name, Given>,
}

/// What an output takes.
struct Given {
    /// The line that gives it.
    line: Loc,
    wires: HashSet<usize>,
    /// The names by which its line takes them, one that nothing binds there included, in a file under repair: those that the line
    /// reads, or that of the output when a node gives it.
    names: HashSet<Name>,
    /// Whether its line is an array, whose elements an entry can number.
    array: bool,
}

impl<'e> OutputWires<'e> {
    pub fn of(edit: &'e Edit, judge: &'e dyn Judge, function: &'e Function) -> OutputWires<'e> {
        OutputWires {
            edit,
            judge,
            function,
            outputs: function.signature.outputs.iter().map(|output| output.name).collect(),
            found: OnceCell::new(),
            readers: OnceCell::new(),
            on_the_wire: RefCell::default(),
            read: RefCell::default(),
        }
    }

    /// Whether the entry `from -> to` ends at the output of the function that has the name of `to`, not at `node`, a line of that name.
    /// `from` names, in some body, the wire that goes there, by the line `y = m`, a field of it (`y = m.low`) or an element of
    /// `y = [m, …]`, or the output `y` of a node (spec 11). When that line takes the wire by another name alone, the entry ends at
    /// `node` if the node reads the value too. Without a `node`, whether it ends at the output whatever the nodes read.
    pub fn takes(&self, from: &TerminalRef, to: &TerminalRef, node: Option<&Loc>) -> bool {
        let (value, output) = (from.node.name, to.node.name);
        let place = match to.terminal {
            None => None,
            Some(Terminal::Place(place)) => Some(place),
            Some(Terminal::Name(_) | Terminal::Value { .. }) => return false,
        };
        if from.node.is_label || !self.outputs.contains(&output) {
            return false;
        }
        let found = self.found.get_or_init(|| Found::of(self.function, &self.outputs));
        let Some(given) = found.given.get(&output) else { return place.is_none() && value == output };
        if place.is_some() && !given.array {
            return false;
        }
        if given.names.contains(&value) {
            return true;
        }
        let Some(named) = found.named.get(&value) else { return false };
        let on_the_wire = *self.on_the_wire.borrow_mut().entry((value, output)).or_insert_with(|| !named.is_disjoint(&given.wires));
        let Some(node) = node.filter(|_| on_the_wire) else { return false };
        let readers = self.readers.get_or_init(|| found.readers(self.edit, self.judge, self.function));
        let reads = |(_, reader): &(Name, Reader)| readers.get(reader).is_some_and(|wires| !wires.is_disjoint(named));
        !*self.read.borrow_mut().entry((value, (node.clone(), place))).or_insert_with_key(reads)
    }
}

impl Found {
    fn of(function: &Function, outputs: &HashSet<Name>) -> Found {
        let values = scope::values(function);
        let bindings = Bindings::of(&values);
        let wires = bindings.wires(function);
        let mut named: HashMap<Name, HashSet<usize>> = HashMap::new();
        let mut given: HashMap<Name, Given> = HashMap::new();
        for (id, value) in values.iter().enumerate() {
            named.entry(value.name).or_default().extend(wires.get(&id));
            let Bound::Line(loc, _) = &value.bound else { continue };
            if !loc.body.is_empty() || !outputs.contains(&value.name) || given.contains_key(&value.name) {
                continue;
            }
            let mut taken = Given { line: loc.clone(), wires: HashSet::new(), names: HashSet::new(), array: false };
            match scope::statement(function, loc).map(|line| &line.kind) {
                Some(StatementKind::Binding { value: Rhs::Operand(operand), .. }) => {
                    taken.array = matches!(operand, Operand::Array(..));
                    let mut read = Vec::new();
                    read_names(operand, false, &mut read);
                    let sources = read.iter().filter_map(|name| bindings.read(*name, &loc.body));
                    taken.wires.extend(sources.filter_map(|source| wires.get(&source)));
                    taken.names.extend(read);
                }
                // The output of a node: the value of this line, also when an input has its name (R-2).
                _ => {
                    taken.wires.extend(wires.get(&id));
                    taken.names.insert(value.name);
                }
            }
            given.insert(value.name, taken);
        }
        Found { values, wires, named, given }
    }

    /// The wires that end at each node that has the name of an output, in one walk of the function, whatever nodes hold one another.
    fn readers(&self, edit: &Edit, judge: &dyn Judge, function: &Function) -> HashMap<Reader, HashSet<usize>> {
        let bindings = Bindings::of(&self.values);
        let names: HashSet<Name> = self.values.iter().map(|value| value.name).collect();
        let mut readers: HashMap<Reader, HashSet<usize>> = HashMap::new();
        // The nodes that hold each body.
        let mut holders: HashMap<BodyPath, Vec<Loc>> = HashMap::new();
        // Whether each callee is a variant: one answer of the judge can take a check of the whole project.
        let mut variants: HashMap<String, bool> = HashMap::new();
        for loc in scope::all(function) {
            let Some(statement) = scope::statement(function, &loc) else { continue };
            let mut around = holders.get(&loc.body).cloned().unwrap_or_default();
            // A line that only gives a new name is no node.
            let output = scope::line_name(statement)
                .filter(|_| !scope::only_names(statement, &names))
                .and_then(|name| self.given.get(&name))
                .filter(|given| given.line != loc);
            if output.is_some() {
                around.push(loc.clone());
            }
            if around.is_empty() {
                continue;
            }
            for sub in 0..scope::subs(statement).len() {
                holders.insert(loc.sub(sub), around.clone());
            }
            // Only an entry into an array of an output has a number.
            let variant = match &statement.kind {
                StatementKind::Binding { value: Rhs::Call(call), .. } if output.is_some_and(|given| given.array) => *variants
                    .entry(edit_node_text(edit, call))
                    .or_insert_with(|| callee(edit, judge, statement).is_some_and(|callable| callable.kind == Kind::Variant)),
                _ => false,
            };
            for read in statement_reads(edit, judge, statement, &loc) {
                let Some(id) = bindings.read(read.name, &read.seen_in) else { continue };
                let (Some(wire), Some(value)) = (self.wires.get(&id), self.values.get(id)) else { continue };
                for node in &around {
                    let itself = *node == loc;
                    // A value bound inside a structure and read there by a node is no wire of the structure.
                    let from_outside = value.seen_in.len() <= node.body.len();
                    if !(itself || from_outside || (read.at_holder && node.body.len() + 1 == loc.body.len())) {
                        continue;
                    }
                    let number = read.slot.filter(|_| itself).and_then(|slot| place_of(slot, variant));
                    for place in [None, number] {
                        readers.entry((node.clone(), place)).or_default().insert(*wire);
                    }
                }
            }
        }
        readers
    }
}

/// The number of an input without a name (spec 11), of an array, of a selector, or of a value of a variant when the call is one
/// (`variant`).
fn place_of(slot: Slot, variant: bool) -> Option<u32> {
    let place = match slot {
        Slot::Element(index) => index,
        Slot::Arg(index) if variant => index,
        // `[x]` reads `x` as the one element of an array.
        Slot::Selector | Slot::Value => 0,
        _ => return None,
    };
    u32::try_from(place).ok()
}

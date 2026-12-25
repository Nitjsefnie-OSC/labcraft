//! What each name of a function reads where it stands (spec R-2, R-3), and the values that are one wire, since a line `x = y`
//! gives the wire of `y` a second name (spec 5.1, 11). From these, the `wire` entries of `layout` that end at an output, not at a
//! node of its name.

use std::cell::{OnceCell, RefCell};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use labcraft_graph::{Arg, Function, Id, LayoutItem, LayoutKind, Operand, OrderRef, Rhs, Statement, StatementKind, Target, Terminal, TerminalRef};
use labcraft_types::Name;

use crate::constant::args_that_fill;
use crate::delete::sources;
use crate::fragment::read_names;
use crate::model::Edit;
use crate::places::{Slot, args, operand, slots};
use crate::scope::{self, BodyPath, Bound, Loc, Step, Value};
use crate::wire::names_in;
use crate::{Input, Judge};

/// The values of a function ([`scope::values`]), each known by its index among them.
pub(crate) struct Bindings {
    pub values: Vec<Value>,
    /// The values of each name, one for each body that binds the name, in the order of the bodies ([`Value::seen_in`]).
    named: HashMap<Name, Vec<usize>>,
}

impl Bindings {
    pub fn of(values: Vec<Value>) -> Bindings {
        let mut named: HashMap<Name, Vec<usize>> = HashMap::new();
        for (id, value) in values.iter().enumerate() {
            named.entry(value.name).or_default().push(id);
        }
        let body = |id: &usize| values.get(*id).map(|value| &value.seen_in);
        for ids in named.values_mut() {
            // The first value of a body stays. Inputs come first: when the same name is an output as well, a read in the body reads the
            // input (R-2).
            ids.sort_by_key(body);
            ids.dedup_by_key(|id| body(id));
        }
        Bindings { values, named }
    }

    /// The value that `name` reads in the body `frame`: that of the innermost body that binds the name (R-3).
    pub fn read(&self, name: Name, frame: &[Step]) -> Option<usize> {
        let ids = self.named.get(&name)?;
        let body = |id: usize| self.values.get(id).map_or(&[][..], |value| value.seen_in.as_slice());
        let mut around = frame;
        loop {
            // Each body that holds `around` and binds the name is the last one up to `around`, or holds that one too.
            let id = *ids.get(ids.partition_point(|id| body(*id) <= around).checked_sub(1)?)?;
            let shared = scope::common_depth(body(id), around);
            if shared == body(id).len() {
                return Some(id);
            }
            around = around.get(..shared)?;
        }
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
    /// Whether its wire ends at the structure whose body holds the statement: a `collect`, a `last`, an `until`, `next x = v`, but not an
    /// element of `next x = [v, 1.0]`.
    pub at_holder: bool,
    /// The input that its wire reaches: of the node of the statement, or of the structure whose body holds it.
    input: NodeInput,
}

/// An input of a node, as `check` tells them apart for an entry without a terminal (spec 11).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum NodeInput {
    /// An argument, a field or a clause, whose range has two ends.
    Slot(Slot),
    After,
    /// The source of an arm, by its name.
    Source(Name),
    /// `next x = v`, by its carry: inside, so another input than the initial value.
    Next(Name),
    /// Where a value from outside a structure crosses its edge, whatever reads it inside.
    Edge,
    /// Without a name: the selector and the durations, or what the body of this index gives by its `yield`, `collect`, `last` or `until`.
    Unnamed(Option<usize>),
}

/// What a statement reads: its operands, its `after:` and the sources of its arms (spec 6.5). A unit, an error category and an element of
/// the panel are no values, whatever values have their name (R-1, R-5, R-23).
pub(crate) fn statement_reads(edit: &Edit, judge: &dyn Judge, statement: &Statement, loc: &Loc) -> Vec<Read> {
    let non_values = args_that_fill(edit, judge, statement, Input::takes_no_value);
    let mut found = names_read(edit, statement, loc);
    found.retain(|read| !matches!(read.input, NodeInput::Slot(Slot::Arg(index)) if non_values.contains(&index)));
    found
}

/// [`statement_reads`], with the units, the categories and the elements among the arguments of a call, which the judge tells apart.
fn names_read(edit: &Edit, statement: &Statement, loc: &Loc) -> Vec<Read> {
    let next = match &statement.kind {
        StatementKind::Binding { targets, value: Rhs::Operand(_) } => match targets.as_ref() {
            [Target::Next(_, carry)] => Some(*carry),
            _ => None,
        },
        _ => None,
    };
    let mut found = Vec::new();
    let mut names = Vec::new();
    // Not `value_slots`: it reads no name in a compound bracket such as `[V/s]`, where `names_in` reads the first.
    for (slot, seen_in) in slots(statement, loc) {
        if let Some(value) = operand(statement, slot) {
            names_in(value, &mut names);
        }
        let at_holder = matches!(slot, Slot::Collect | Slot::Until) || (next.is_some() && slot == Slot::Value);
        let input = match (next, slot) {
            (Some(carry), _) => NodeInput::Next(carry),
            (None, Slot::End(clause)) => NodeInput::Slot(Slot::Source(clause)),
            (None, Slot::Selector | Slot::Duration(_)) => NodeInput::Unnamed(None),
            (None, Slot::Yield { arm, .. }) => NodeInput::Unnamed(Some(arm)),
            (None, Slot::Collect | Slot::Until) => NodeInput::Unnamed(loc.body.last().map(|step| step.sub)),
            (None, _) => NodeInput::Slot(slot),
        };
        found.extend(names.drain(..).map(|name| Read { name, seen_in: seen_in.clone(), at_holder, input }));
    }
    let here = |name: Name, input: NodeInput| Read { name, seen_in: loc.body.clone(), at_holder: false, input };
    for arg in args(statement).into_iter().flatten() {
        if let Arg::After { refs, .. } = arg {
            for reference in refs {
                if let OrderRef::Value(Operand::Path(path)) = reference {
                    found.push(here(path.first, NodeInput::After));
                }
            }
        }
    }
    let notifiers = sources(statement).into_iter().filter(|(_, name)| crate::panel::exists(edit, edit.text(*name)).is_err());
    found.extend(notifiers.map(|(_, name)| here(name, NodeInput::Source(name))));
    found
}

/// Which `wire` entries end at an output of the function that has the name of a node too. The wires of the outputs are found once, for
/// the first entry that needs them, and what a node reads once, for the first entry that asks about that node. What is found for a pair of
/// names, or for a name and a node, is kept, so that many entries stay near linear.
pub(crate) struct OutputWires<'e> {
    edit: &'e Edit,
    judge: &'e dyn Judge,
    function: &'e Function,
    outputs: HashSet<Name>,
    /// The entries of a value that have a terminal and end at the name of an output.
    with_terminal: Vec<(TerminalRef, TerminalRef)>,
    found: OnceCell<Found>,
    /// [`OutputWires::wires_with_terminal`].
    wires_with_terminal: OnceCell<HashMap<Name, HashSet<usize>>>,
    /// Whether a value, by its name, is on the wire of an output.
    on_the_wire: RefCell<HashMap<(Name, Name), bool>>,
    nodes: RefCell<HashMap<Loc, NodeReads<'e>>>,
}

struct Found {
    bindings: Bindings,
    /// [`Bindings::wires`].
    wires: HashMap<usize, usize>,
    /// The wires of the values that each name binds, in every body.
    named: HashMap<Name, HashSet<usize>>,
    /// What the first line of each output gives it; none for an output that no line gives.
    given: HashMap<Name, Given>,
    /// The elements that an argument can name alone: those of the panel and the element parameters (spec 10.1).
    elements: HashSet<Name>,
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

/// What a node reads of the wires that end at it.
#[derive(Default)]
struct NodeReads<'e> {
    /// The names it reads, those that the judge can find to be no value included.
    names: HashSet<Name>,
    wires: HashMap<usize, WireReads<'e>>,
    /// Whether the entry of a name that it reads ends at it ([`OutputWires::ends_at`]).
    ends: HashMap<Name, bool>,
}

#[derive(Default)]
struct WireReads<'e> {
    reads: Vec<WireRead<'e>>,
    /// What the judge leaves of `reads`, asked for the first entry of this wire.
    taken: OnceCell<Taken>,
}

/// How a node reads a wire, by one of the names of the wire.
struct WireRead<'e> {
    name: Name,
    input: NodeInput,
    /// The call and the index of its argument, when the judge says whether that argument is a value.
    asked: Option<(&'e Statement, usize)>,
}

/// What a node takes of one wire: the names by which it reads it, and at how many inputs.
struct Taken {
    names: HashSet<Name>,
    named: usize,
    unnamed: usize,
}

impl<'e> OutputWires<'e> {
    /// `entries`: all those of `layout`.
    pub fn of<'i>(
        edit: &'e Edit,
        judge: &'e dyn Judge,
        function: &'e Function,
        entries: impl IntoIterator<Item = &'i LayoutItem>,
    ) -> OutputWires<'e> {
        let outputs: HashSet<Name> = function.signature.outputs.iter().map(|output| output.name).collect();
        let with_terminal = entries
            .into_iter()
            .filter_map(|item| match &item.kind {
                LayoutKind::Wire { from, to, .. }
                    if to.terminal.is_some() && !from.node.is_label && !to.node.is_label && outputs.contains(&to.node.name) =>
                {
                    Some((*from, *to))
                }
                _ => None,
            })
            .collect();
        OutputWires {
            edit,
            judge,
            function,
            outputs,
            with_terminal,
            found: OnceCell::new(),
            wires_with_terminal: OnceCell::new(),
            on_the_wire: RefCell::default(),
            nodes: RefCell::default(),
        }
    }

    /// Whether the entry `from -> to` ends at the output of the function that has the name of `to`, not at `node`, a line of that name.
    /// `from` names, in some body, the wire that goes there, by the line `y = m`, a field of it (`y = m.low`) or an element of
    /// `y = [m, …]`, or the output `y` of a node (spec 11). When that line takes the wire by another name alone, the entry ends at
    /// `node` if [`OutputWires::ends_at`] says so, unless the entry numbers an element of the output or `node` gives the output.
    /// Without a `node`, whether it ends at the output whatever the nodes read.
    pub fn takes(&self, from: &TerminalRef, to: &TerminalRef, node: Option<&Loc>) -> bool {
        self.takes_by_name(from, to).unwrap_or_else(|| {
            let (value, output, found) = (from.node.name, to.node.name, self.found());
            let gives = |node: &Loc| found.given.get(&output).is_some_and(|given| *node == given.line);
            node.is_some_and(|node| gives(node) || !self.ends_at(found, value, output, node))
        })
    }

    /// [`OutputWires::takes`] where it is the same for every line of the name of `to`; none where it depends on what the line reads.
    pub fn takes_by_name(&self, from: &TerminalRef, to: &TerminalRef) -> Option<bool> {
        let (value, output) = (from.node.name, to.node.name);
        let numbered = match to.terminal {
            None => false,
            Some(Terminal::Place(_)) => true,
            Some(Terminal::Name(_) | Terminal::Value { .. }) => return Some(false),
        };
        if from.node.is_label || !self.outputs.contains(&output) {
            return Some(false);
        }
        let found = self.found();
        let Some(given) = found.given.get(&output) else { return Some(!numbered && value == output) };
        if numbered && !given.array {
            return Some(false);
        }
        if given.names.contains(&value) {
            return Some(true);
        }
        let shared = || found.named.get(&value).is_some_and(|wires| !wires.is_disjoint(&given.wires));
        let on_the_wire = *self.on_the_wire.borrow_mut().entry((value, output)).or_insert_with(shared);
        (numbered || !on_the_wire).then_some(on_the_wire)
    }

    /// The nodes of `nodes`, all of one name, that read each name: where an entry of that name can end, when [`OutputWires::takes_by_name`]
    /// does not say. Each node is walked once, and the judge is not asked, so [`OutputWires::takes`] still decides for each node.
    pub fn readers<'n>(&self, nodes: &[&'n Loc]) -> HashMap<Name, Vec<&'n Loc>> {
        let found = self.found();
        let mut known = self.nodes.borrow_mut();
        let mut readers: HashMap<Name, Vec<&Loc>> = HashMap::new();
        for &node in nodes {
            let reads = known.entry(node.clone()).or_insert_with_key(|node| found.node_reads(self.edit, self.function, node));
            for name in &reads.names {
                readers.entry(*name).or_default().push(node);
            }
        }
        readers
    }

    fn found(&self) -> &Found {
        self.found.get_or_init(|| Found::of(self.edit, self.function, &self.outputs))
    }

    /// Whether the entry `value -> output`, without a terminal, follows the label of `node`, which then tells it from the output (spec 11):
    /// the node reads the value by that name, no entry with a terminal takes that wire to a node of the name, and the value reaches one
    /// input of the node in all, or exactly one without a name. Beside such an entry with a terminal, two entries could name one wire
    /// (`LC5007`). With more inputs, `check` could not say which one is meant (`LC5006`).
    fn ends_at(&self, found: &Found, value: Name, output: Name, node: &Loc) -> bool {
        let Some(wires) = found.named.get(&value) else { return false };
        let with_terminal = self.wires_with_terminal(found).get(&output);
        let mut nodes = self.nodes.borrow_mut();
        let node = nodes.entry(node.clone()).or_insert_with_key(|node| found.node_reads(self.edit, self.function, node));
        if !node.names.contains(&value) {
            return false;
        }
        if let Some(known) = node.ends.get(&value) {
            return *known;
        }
        // Through the shorter list: many bodies can bind the name, and a large node can read many wires.
        let read: Vec<usize> = if node.wires.len() < wires.len() {
            node.wires.keys().copied().filter(|wire| wires.contains(wire)).collect()
        } else {
            wires.iter().copied().filter(|wire| node.wires.contains_key(wire)).collect()
        };
        let named_already = with_terminal.is_some_and(|named| read.iter().any(|wire| named.contains(wire)));
        let ends = !named_already && {
            let taken: Vec<&Taken> = read.iter().filter_map(|wire| node.wires.get(wire)).map(|wire| wire.taken(self.edit, self.judge)).collect();
            let named: usize = taken.iter().map(|wire| wire.named).sum();
            let unnamed: usize = taken.iter().map(|wire| wire.unnamed).sum();
            taken.iter().any(|wire| wire.names.contains(&value)) && (unnamed == 1 || (unnamed == 0 && named == 1))
        };
        node.ends.insert(value, ends);
        ends
    }

    /// The wires of the entries with a terminal that end at a node, by the name of that node, which is that of an output.
    fn wires_with_terminal(&self, found: &Found) -> &HashMap<Name, HashSet<usize>> {
        self.wires_with_terminal.get_or_init(|| {
            let mut wires: HashMap<Name, HashSet<usize>> = HashMap::new();
            let mut seen = HashSet::new();
            for (from, to) in &self.with_terminal {
                let (value, output) = (from.node.name, to.node.name);
                if !self.takes(from, to, None) && seen.insert((value, output)) {
                    wires.entry(output).or_default().extend(found.named.get(&value).into_iter().flatten());
                }
            }
            wires
        })
    }
}

impl WireReads<'_> {
    fn taken(&self, edit: &Edit, judge: &dyn Judge) -> &Taken {
        self.taken.get_or_init(|| {
            let mut non_values: HashMap<Id, HashSet<usize>> = HashMap::new();
            let (mut names, mut inputs) = (HashSet::new(), HashSet::new());
            for read in &self.reads {
                if let Some((call, index)) = read.asked
                    && non_values.entry(call.id).or_insert_with(|| args_that_fill(edit, judge, call, Input::takes_no_value)).contains(&index)
                {
                    continue;
                }
                names.insert(read.name);
                inputs.insert(read.input);
            }
            let unnamed = inputs.iter().filter(|input| matches!(input, NodeInput::Unnamed(_))).count();
            Taken { names, named: inputs.len() - unnamed, unnamed }
        })
    }
}

impl Found {
    fn of(edit: &Edit, function: &Function, outputs: &HashSet<Name>) -> Found {
        let bindings = Bindings::of(scope::values(function));
        let wires = bindings.wires(function);
        let mut named: HashMap<Name, HashSet<usize>> = HashMap::new();
        let mut given: HashMap<Name, Given> = HashMap::new();
        for (id, value) in bindings.values.iter().enumerate() {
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
        let parameters = function.signature.params.iter().filter(|param| param.element).map(|param| param.name);
        let elements = edit.file.panel.iter().flat_map(|panel| &panel.items).map(|item| item.name).chain(parameters).collect();
        Found { bindings, wires, named, given, elements }
    }

    /// What `node` reads, in one walk of its line and of what it holds; nothing for a line that only holds an operand: canonical form
    /// keeps no entry that ends at the label of a line `y = [k, 1.0]` when an output is named `y`.
    fn node_reads<'f>(&self, edit: &Edit, function: &'f Function, node: &Loc) -> NodeReads<'f> {
        let mut found = NodeReads::default();
        let line = scope::statement(function, node);
        let mut pending: Vec<(Loc, &Statement)> = line
            .filter(|line| !matches!(&line.kind, StatementKind::Binding { value: Rhs::Operand(_), .. }))
            .map(|line| (node.clone(), line))
            .into_iter()
            .collect();
        let depth = node.body.len();
        while let Some((loc, statement)) = pending.pop() {
            for (sub, (body, _)) in scope::subs(statement).into_iter().enumerate() {
                let path = loc.sub(sub);
                pending.extend(body.statements.iter().enumerate().map(|(index, inner)| (Loc { body: path.clone(), index }, inner)));
            }
            for read in names_read(edit, statement, &loc) {
                let Some(id) = self.bindings.read(read.name, &read.seen_in) else { continue };
                let (Some(value), Some(wire)) = (self.bindings.values.get(id), self.wires.get(&id)) else { continue };
                // Inside, only the ends of a body reach the node itself; a value from outside crosses its edge to any reader.
                let gives = read.at_holder || matches!(read.input, NodeInput::Next(_));
                let at_node = loc.body.len() == depth || (gives && loc.body.len() == depth + 1);
                let crosses = read.seen_in.len() > depth && value.seen_in.len() <= depth;
                let inputs = [at_node.then_some(read.input), crosses.then_some(NodeInput::Edge)];
                let asked = match read.input {
                    NodeInput::Slot(slot @ Slot::Arg(index)) if operand(statement, slot).is_some_and(|held| self.can_be_no_value(held)) => {
                        Some((statement, index))
                    }
                    _ => None,
                };
                for input in inputs.into_iter().flatten() {
                    found.names.insert(read.name);
                    found.wires.entry(*wire).or_default().reads.push(WireRead { name: read.name, input, asked });
                }
            }
        }
        found
    }

    /// Whether an argument that reads the name of a value can be a unit (`[z]`), an error category (`z.w`) or an element (R-1, R-5).
    fn can_be_no_value(&self, argument: &Operand) -> bool {
        match argument {
            Operand::Bracket(..) => true,
            Operand::Path(path) => !path.rest.is_empty() || self.elements.contains(&path.first),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use labcraft_types::Interner;

    use super::*;

    /// Spec R-2 and R-3: a name reads the value of the innermost body around the reader that binds it, the first one when that body binds
    /// the name twice. A body beside the reader is not around it, whatever the order of the two.
    #[test]
    fn a_name_reads_the_innermost_body_around_the_reader() {
        let mut names = Interner::new();
        let (x, k, z) = (names.intern("x"), names.intern("k"), names.intern("z"));
        let value = |name, seen_in: &[Step]| Value { name, bound: Bound::Input, seen_in: seen_in.to_vec() };
        let step = |stmt, sub| Step { stmt, sub };
        let (first, second) = (step(1, 0), step(1, 1));
        let of_x = [value(x, &[]), value(x, &[]), value(x, &[second, step(0, 0)]), value(x, &[second])];
        let others = [value(k, &[]), value(k, &[first]), value(z, &[first])];
        let bindings = Bindings::of(of_x.into_iter().chain(others).collect());
        for (name, frame, read) in [
            (x, &[][..], Some(0)),
            (x, &[first], Some(0)),
            (x, &[second], Some(3)),
            (x, &[second, step(0, 0)], Some(2)),
            (x, &[second, step(2, 0)], Some(3)),
            (k, &[first, step(2, 0)], Some(5)),
            (k, &[second, step(2, 0)], Some(4)),
            (z, &[second, step(2, 0)], None),
            (z, &[], None),
        ] {
            assert_eq!(bindings.read(name, frame), read, "{frame:?}");
        }
    }
}

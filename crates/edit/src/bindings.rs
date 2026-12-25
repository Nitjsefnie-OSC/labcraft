//! What each name of a function reads where it stands (spec R-2, R-3), and the values that are one wire, since a line `x = y`
//! gives the wire of `y` a second name (spec 5.1, 11). From these, the `wire` entries of `layout` that end at an output.

use std::cell::OnceCell;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use labcraft_graph::{Function, Operand, Rhs, StatementKind, Target, Terminal, TerminalRef};
use labcraft_types::Name;

use crate::fragment::read_names;
use crate::scope::{self, Bound, Step, Value};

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

/// Which `wire` entries end at an output of the function that has the name of a node too. The wires of the outputs are found once, for
/// the first entry that needs them, so that many entries stay near linear.
pub(crate) struct OutputWires<'f> {
    function: &'f Function,
    outputs: HashSet<Name>,
    found: OnceCell<Found>,
}

struct Found {
    /// The wires of the values that each name binds, in every body.
    named: HashMap<Name, HashSet<usize>>,
    /// What the first line of each output gives it; none for an output that no line gives.
    given: HashMap<Name, Given>,
}

/// What an output takes.
#[derive(Default)]
struct Given {
    wires: HashSet<usize>,
    /// The names that its line reads and that nothing binds there, in a file under repair.
    unbound: HashSet<Name>,
    /// Whether its line is an array, whose elements an entry can number.
    array: bool,
}

impl<'f> OutputWires<'f> {
    pub fn of(function: &'f Function) -> OutputWires<'f> {
        let outputs = function.signature.outputs.iter().map(|output| output.name).collect();
        OutputWires { function, outputs, found: OnceCell::new() }
    }

    /// Whether the entry `from -> to` ends at the output of the function that has the name of `to`, not at a node of that name: `from`
    /// names, in some body, the wire that goes there, by the line `y = m`, a field of it (`y = m.low`) or an element of `y = [m, …]`, or
    /// the output `y` of a node (spec 11).
    pub fn takes(&self, from: &TerminalRef, to: &TerminalRef) -> bool {
        let (value, output) = (from.node.name, to.node.name);
        let numbered = match to.terminal {
            None => false,
            Some(Terminal::Place(_)) => true,
            Some(Terminal::Name(_) | Terminal::Value { .. }) => return false,
        };
        if from.node.is_label || !self.outputs.contains(&output) {
            return false;
        }
        let found = self.found.get_or_init(|| Found::of(self.function, &self.outputs));
        let Some(given) = found.given.get(&output) else { return !numbered && value == output };
        let on_the_wire = || found.named.get(&value).is_some_and(|wires| !wires.is_disjoint(&given.wires));
        (!numbered || given.array) && (given.unbound.contains(&value) || on_the_wire())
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
            let mut taken = Given::default();
            match scope::statement(function, loc).map(|line| &line.kind) {
                Some(StatementKind::Binding { value: Rhs::Operand(operand), .. }) => {
                    taken.array = matches!(operand, Operand::Array(..));
                    let mut read = Vec::new();
                    read_names(operand, false, &mut read);
                    for name in read {
                        match bindings.read(name, &loc.body) {
                            Some(source) => taken.wires.extend(wires.get(&source)),
                            None => {
                                taken.unbound.insert(name);
                            }
                        }
                    }
                }
                // The output of a node: the value of this line, also when an input has its name (R-2).
                _ => taken.wires.extend(wires.get(&id)),
            }
            given.insert(value.name, taken);
        }
        Found { named, given }
    }
}

//! The values that reach a replaced input's node, including second names (`b = a`, spec 5.1).

use std::collections::{HashMap, HashSet};

use labcraft_graph::{Arg, Function, Operand, OrderRef, Rhs, StatementKind, Target};
use labcraft_types::Name;

use crate::bindings::Bindings;
use crate::constant::args_that_fill;
use crate::delete::sources;
use crate::fragment::Index;
use crate::model::Edit;
use crate::places::{Slot, args, operand, slots};
use crate::scope::{self, Loc, Step};
use crate::{Input, Judge};

/// All names of the wires reaching a destination with the layout name of `node`. The index in `values` identifies
/// a binding: a second name in an arm can hide one of the same spelling in the outer body. Layout can name either
/// end of a chain of aliases.
pub(super) fn of(edit: &Edit, judge: &dyn Judge, function: &Function, index: &Index, node: &Loc) -> HashSet<Name> {
    let name_of = |at: &Loc| scope::statement(function, at).and_then(crate::wire::statement_node);
    let name = name_of(node);
    let nodes = name.and_then(|(name, label)| index.get(&(label, name))).map(Vec::as_slice).unwrap_or(std::slice::from_ref(node));
    let mut destinations: HashMap<&[Step], HashSet<usize>> = HashMap::new();
    for loc in nodes.iter().filter(|loc| name_of(loc) == name) {
        destinations.entry(&loc.body).or_default().insert(loc.index);
    }
    let values = scope::values(function);
    let bindings = Bindings::of(&values);
    let wires = bindings.wires(function);

    let mut found = HashSet::new();
    // The wires read: an entry can name a wire by each of its names.
    let mut reached: HashSet<usize> = HashSet::new();
    for (depth, loc) in scope::all(function).into_iter().filter_map(|loc| Some((enclosing(&destinations, &loc)?, loc))) {
        let Some(statement) = scope::statement(function, &loc) else { continue };
        // The inside ends of a loop reach the loop itself. Other nodes inside take a wire through its edge only
        // for values defined outside it; reading a local value elsewhere in the body does not reach the loop.
        let at_node = loc.body.len() == depth;
        let child = loc.body.len() == depth + 1;
        let next = matches!(&statement.kind, StatementKind::Binding { targets, value: Rhs::Operand(_) }
            if matches!(targets.as_ref(), [Target::Next(..)]));
        let mut read = |name: Name, frame: &[Step], direct: bool| {
            if let Some(id) = bindings.read(name, frame) {
                if direct || values.get(id).is_some_and(|v| v.seen_in.len() <= depth) {
                    reached.extend(wires.get(&id));
                }
            } else if direct {
                // A file being repaired may still name an unbound value.
                found.insert(name);
            }
        };
        // Not `value_slots`: it reads no name in a compound bracket such as `[V/s]`, where `names_in` reads the first.
        let non_values = args_that_fill(edit, judge, statement, Input::takes_no_value);
        for (slot, frame) in slots(statement, &loc) {
            let direct = at_node || (child && (matches!(slot, Slot::Collect | Slot::Until) || (next && slot == Slot::Value)));
            if !matches!(slot, Slot::Arg(index) if non_values.contains(&index))
                && let Some(value) = operand(statement, slot)
            {
                let mut names = Vec::new();
                crate::wire::names_in(value, &mut names);
                for name in names {
                    read(name, &frame, direct);
                }
            }
        }
        for arg in args(statement).into_iter().flatten() {
            if let Arg::After { refs, .. } = arg {
                for reference in refs {
                    if let OrderRef::Value(Operand::Path(path)) = reference {
                        read(path.first, &loc.body, at_node);
                    }
                }
            }
        }
        for (_, name) in sources(statement) {
            if crate::panel::exists(edit, edit.text(name)).is_err() {
                read(name, &loc.body, at_node);
            }
        }
    }
    let of_a_wire_read = |id: usize| wires.get(&id).is_some_and(|wire| reached.contains(wire));
    found.extend(values.iter().enumerate().filter(|(id, _)| of_a_wire_read(*id)).map(|(_, value)| value.name));
    found
}

/// The depth of the nearest destination containing this statement, including the statement itself.
fn enclosing(destinations: &HashMap<&[Step], HashSet<usize>>, loc: &Loc) -> Option<usize> {
    let (mut body, mut index) = (loc.body.as_slice(), loc.index);
    loop {
        if destinations.get(body).is_some_and(|nodes| nodes.contains(&index)) {
            return Some(body.len());
        }
        let (step, outer) = body.split_last()?;
        (body, index) = (outer, step.stmt);
    }
}

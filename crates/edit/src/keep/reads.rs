//! The values that reach a replaced input's node, including second names (`b = a`, spec 5.1).

use std::collections::{HashMap, HashSet};

use labcraft_graph::Function;
use labcraft_types::Name;

use crate::Judge;
use crate::bindings::{Bindings, statement_reads};
use crate::fragment::Index;
use crate::model::Edit;
use crate::scope::{self, Loc, Step};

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
        for read in statement_reads(edit, judge, statement, &loc) {
            let direct = at_node || (child && read.at_holder);
            if let Some(id) = bindings.read(read.name, &read.seen_in) {
                if direct || values.get(id).is_some_and(|v| v.seen_in.len() <= depth) {
                    reached.extend(wires.get(&id));
                }
            } else if direct {
                // A file being repaired may still name an unbound value.
                found.insert(read.name);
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

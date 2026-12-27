//! Nodes dragged over another frame (notation 2.4, "Moving nodes into another frame"; commands.md 6.7, `node.reframe`):
//! while the drag lasts, the canvas outlines the frame under the pointer and says why it refuses the nodes, from the
//! drawing alone, as `node.reframe` would; the command judges it again at the drop (architecture 12.6). What crosses an
//! edge is judged as a wire is (`crate::wiring`): each value that the nodes read or make, from where it is made to where
//! it is read once they moved.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use crate::ports::{Refusal, Values, chain, is_plain, out_of_scope, value_of};
use crate::shape::{Drawing, Holds, Port};

/// What a frame would do with nodes dropped into it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reframing {
    /// It takes them. `leaving`: each value that would leave a loop, which `through` of `node.reframe` takes out.
    Takes { leaving: Vec<Leaving> },
    /// It refuses them, as `node.reframe` would.
    Refused(Refusal),
}

/// A value that the move takes out of loops (commands.md 6.7, `through`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaving {
    /// Its name, as `through` names it.
    pub value: String,
    /// The port that gives it and one that reads it outside the loops, by their index in [`Drawing::ports`]: their types
    /// choose the passages (notation 2.5).
    pub source: usize,
    pub reader: usize,
    /// The bodies of the loops it leaves, from the inside out.
    pub exits: Vec<usize>,
}

/// Where a value is made or read once the nodes moved: a body, and the node of it, none for a terminal of its frame. In the search for a
/// cycle, the line of a second name counts as a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spot {
    pub body: usize,
    pub node: Option<usize>,
}

/// What a read takes: a value by the port that gives the value, the node that an order wire waits for, or, for a second name
/// (`n = a`), the body of the line that gives that name, which stays when a node moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Source {
    Port(usize),
    Node(usize),
    Line(usize),
}

/// A read: the port that reads (an input, the `after:` of a node, a part of a frame), and what it reads.
pub(crate) struct Read {
    pub reader: usize,
    pub source: Source,
    pub order: bool,
}

/// What the frame `body` would do with `nodes`, by their index in [`Drawing::placed`], all of one frame, moved into it.
pub fn reframing(drawing: &Drawing, nodes: &[usize], body: usize) -> Reframing {
    let refused = |code: &'static str, message: String| Reframing::Refused(Refusal { code, message });
    let moved: HashSet<usize> = nodes.iter().copied().collect();
    let Some(from) = nodes.first().and_then(|&node| drawing.placed.get(node)).map(|placed| placed.body) else {
        return refused("params.invalid", "no node to move".to_owned());
    };
    let Some(into) = drawing.bodies.get(body).filter(|_| body != from) else {
        return refused("params.invalid", "the nodes are in that frame already".to_owned());
    };
    // A command names a frame by its structure (commands.md 9.2).
    if into.owner.and_then(|owner| drawing.placed.get(owner)).is_some_and(|structure| structure.name.is_empty()) {
        return refused("params.invalid", "this structure has no name that a command gives it: give it a label first".to_owned());
    }
    // What `node.reframe` does not move (commands.md 6.7, R-6).
    for &node in nodes {
        let Some(placed) = drawing.placed.get(node) else { continue };
        let named = if placed.name.is_empty() { "a node" } else { placed.name.as_str() };
        if !placed.holds.is_empty() {
            return refused(
                "params.invalid",
                format!("`{named}` is a structure: moving a structure into another frame is not done yet; move the nodes it holds"),
            );
        }
        // A `next x = …`: its wire goes to the `next` of the loop, and bears no value of its own (a node that `next x = y`
        // reads gives `y`).
        let carried = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).any(|wire| {
            wire.from_node.as_deref() == Some(placed.key.as_str())
                && wire.to.iter().any(|to| to.starts_with("next."))
                && !drawing.ports.iter().any(|port| port.placed == Some(node) && !port.input && !port.frame && port.name == wire.value)
        });
        if carried {
            return refused("params.invalid", "a `next`, a `collect`, a `last` or an `until` stays in its loop body (R-6)".to_owned());
        }
    }
    let of_moved = |port: &Port| !port.frame && port.placed.is_some_and(|placed| moved.contains(&placed));
    let at = |placed: usize| if moved.contains(&placed) { body } else { drawing.placed.get(placed).map_or(0, |found| found.body) };
    let made: Vec<&Port> = drawing.ports.iter().filter(|port| of_moved(port) && !port.input && is_plain(&port.name)).collect();
    // In the body of the function, a value named as an output gives that output (R-2), also when a line gives it (`n = a`).
    let output = |name: &str| drawing.ports.iter().any(|port| port.frame && port.input && port.placed.is_none() && port.caption == name);
    if let Some(port) = made.iter().find(|port| body == 0 && output(&port.name)) {
        return refused(
            "name.taken",
            format!("`{}` is an output of the function: in its body the node would give it (R-2); rename the value first", port.name),
        );
    }
    // A value of the same name in the new frame.
    let bound = Bound::of(drawing);
    if let Some(port) = made.iter().find(|port| bound.binds(drawing, body, &port.name)) {
        return refused("name.taken", format!("`{}` is a value of that frame already: rename one of them, then move the node", port.name));
    }
    let reads = reads(drawing, &bound);
    // The lines of second names (`k = a`) are points of the search for a cycle, numbered after the nodes. None of them moves.
    let lines = line_reads(drawing, &bound);
    let count = drawing.placed.len();
    let numbers: HashMap<(usize, &str), usize> = (count..).zip(&lines).map(|(number, line)| ((line.body, line.name), number)).collect();
    let spot_of_line = |body: usize, name: &str| Spot { body, node: numbers.get(&(body, name)).copied() };
    let spot_of_port = |port: &Port| match port.placed {
        Some(placed) if !port.frame => Spot { body: at(placed), node: Some(placed) },
        _ => Spot { body: port.body, node: None },
    };
    // `name`: the name that the reader reads, by which a line is found.
    let spot_of_source = |source: Source, name: &str| match source {
        Source::Node(node) => Some(Spot { body: at(node), node: Some(node) }),
        Source::Line(body) => Some(spot_of_line(body, name)),
        Source::Port(port) => drawing.ports.get(port).map(spot_of_port),
    };
    let moves = |spot: Spot| spot.node.is_some_and(|node| moved.contains(&node));
    let others = Values::except(drawing, &of_moved);
    let made_names: HashSet<&str> = made.iter().map(|port| port.name.as_str()).collect();
    let mut leaving: BTreeMap<String, Leaving> = BTreeMap::new();
    // What depends on what once the nodes moved, in the body that both ends see, and whether the move changes that edge.
    let edge = |source: Spot, target: Spot| {
        let around = chain(drawing, target.body);
        let common = chain(drawing, source.body).into_iter().find(|found| around.contains(found))?;
        Some((lifted(drawing, &at, source, common)?, lifted(drawing, &at, target, common)?, moves(source) || moves(target)))
    };
    // The line has no port, so `Leaving` cannot name the line as a reader: the loops that the value leaves are left to the command.
    let mut edges: Vec<(usize, usize, bool)> =
        lines.iter().filter_map(|line| edge(spot_of_source(line.source, line.value)?, spot_of_line(line.body, line.name))).collect();
    // As in `node.reframe`, an order wire that would cross an edge is refused last, after the cycles.
    let mut order_refused = None;
    for read in &reads {
        let Some(reader) = drawing.ports.get(read.reader) else { continue };
        let Some(source) = spot_of_source(read.source, &reader.value) else { continue };
        let target = spot_of_port(reader);
        let crossing = moves(source) != moves(target);
        let name = match read.source {
            Source::Port(given) => drawing.ports.get(given).map(|found| found.name.as_str()),
            Source::Line(_) => Some(reader.value.as_str()),
            Source::Node(_) => None,
        };
        if crossing && read.order {
            if let Some(node) = source.node
                && lifted(drawing, &at, target, source.body) == Some(node)
            {
                // In the structure that it waits for, a node makes that structure wait for itself (spec 5.2).
                edges.push((node, node, true));
            } else if !chain(drawing, target.body).contains(&source.body) && order_refused.is_none() {
                // An order wire does not leave a structure (R-17): the node waited for is in a body around the waiter.
                order_refused = Some(refused(
                    "wire.out_of_scope",
                    "an order wire (`after:`) would cross the edge of a structure, which it does not (R-17)".to_owned(),
                ));
            }
        } else if crossing && let Source::Port(given) = read.source {
            let Some(found) = drawing.ports.get(given) else { continue };
            let (mut from_port, mut to_port) = (found.clone(), reader.clone());
            (from_port.body, to_port.body) = (source.body, target.body);
            match out_of_scope(drawing, &others, &from_port, &to_port) {
                Err(refusal) => return Reframing::Refused(refusal),
                Ok(exits) if !exits.is_empty() => {
                    let longer = leaving.get(&found.name).is_none_or(|known| known.exits.len() < exits.len());
                    if longer {
                        leaving.insert(found.name.clone(), Leaving { value: found.name.clone(), source: given, reader: read.reader, exits });
                    }
                }
                Ok(_) => {}
            }
        } else if crossing && let Source::Line(line) = read.source {
            // The line of a second name (`k = x`) stays, and has no port: the reader looks for that name from the new place. The loops
            // that the value then leaves are left to the command.
            let from_port = Port { body: line, name: reader.value.clone(), ..reader.clone() };
            let to_port = Port { body: target.body, ..reader.clone() };
            if let Err(refusal) = out_of_scope(drawing, &others, &from_port, &to_port) {
                return Reframing::Refused(refusal);
            }
        } else if !crossing
            && !moves(source)
            && let Some(name) = name
            && made_names.contains(name)
        {
            // A value that the nodes moved would hide from what reads it (R-3).
            let bodies = chain(drawing, target.body);
            let (new, old) = (bodies.iter().position(|&found| found == body), bodies.iter().position(|&found| found == source.body));
            if let (Some(new), Some(old)) = (new, old)
                && new < old
            {
                return refused(
                    "wire.out_of_scope",
                    format!("in that frame, the node moved would hide `{name}` from what reads it: rename one of them first"),
                );
            }
        }
        // The cycles go by the values, as `node.reframe` judges them (an order wire that crosses an edge is refused after them).
        if !read.order {
            edges.extend(edge(source, target));
        }
    }
    // A move that makes a structure read what it gives, or closes a cycle otherwise: a changed edge goes from a node to itself, or to a node
    // that leads back to it. The changed edges that leave one node share one search, since many lines can name the value of a node moved.
    let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut changed: HashMap<usize, Vec<usize>> = HashMap::new();
    for &(from_node, to_node, by_the_move) in &edges {
        next.entry(from_node).or_default().push(to_node);
        if by_the_move {
            changed.entry(from_node).or_default().push(to_node);
        }
    }
    if changed.into_iter().any(|(from_node, ends)| reaches(&next, ends, from_node)) {
        return refused("wire.cycle", "the move would close a cycle: a structure would read what it gives (spec 6.2)".to_owned());
    }
    if let Some(refusal) = order_refused {
        return refusal;
    }
    Reframing::Takes { leaving: leaving.into_values().collect() }
}

/// The node of `body` that holds `spot` once the nodes moved: its node, or the structure around it there; none for a
/// terminal of the frame of `body` itself.
pub(crate) fn lifted(drawing: &Drawing, at: &dyn Fn(usize) -> usize, spot: Spot, body: usize) -> Option<usize> {
    if spot.body == body {
        return spot.node;
    }
    let mut inner = spot.body;
    for _ in 0..=drawing.bodies.len() {
        let owner = drawing.bodies.get(inner)?.owner?;
        let outer = at(owner);
        if outer == body {
            return Some(owner);
        }
        inner = outer;
    }
    None
}

/// Whether `to` is one of `starts`, or is reached from one of them by `next`.
fn reaches(next: &HashMap<usize, Vec<usize>>, starts: Vec<usize>, to: usize) -> bool {
    let mut seen = HashSet::new();
    let mut pending = VecDeque::from(starts);
    while let Some(node) = pending.pop_front() {
        if node == to {
            return true;
        }
        if seen.insert(node) {
            pending.extend(next.get(&node).into_iter().flatten().copied());
        }
    }
    false
}

/// The values that each body binds, by their ports: those where a wire starts, notches left out (they stand for a value
/// of a body around). As `crate::ports::Values`, by the index of the port, which a read keeps. The names of the lines that draw no
/// node have no port: `binds` and `resolve` ask the drawing for them.
pub(crate) struct Bound<'a> {
    by_name: HashMap<(usize, &'a str), usize>,
}

impl<'a> Bound<'a> {
    pub(crate) fn of(drawing: &'a Drawing) -> Bound<'a> {
        let mut by_name = HashMap::new();
        for (index, port) in drawing.ports.iter().enumerate().filter(|(_, port)| !port.input && !port.notch && !port.name.is_empty()) {
            by_name.entry((port.body, port.name.as_str())).or_insert(index);
        }
        Bound { by_name }
    }

    /// Whether `body` binds `name`, by a port or by a line that draws no node.
    fn binds(&self, drawing: &Drawing, body: usize, name: &str) -> bool {
        drawing.binds(body, name, self.port(drawing, body, name))
    }

    /// The port that gives `name` in `body`, when one does.
    fn port<'d>(&self, drawing: &'d Drawing, body: usize, name: &str) -> Option<&'d Port> {
        self.by_name.get(&(body, name)).and_then(|&port| drawing.ports.get(port))
    }

    /// What `name` names in `body`, in the nearest body around that binds the name: the port of a value, or the line of a second name
    /// (`k = x`), which hides an outer value of that name (R-3). A port comes before a line: a name that is an input and an output of the
    /// function reads the input, beside `err = e1` (R-2).
    pub(crate) fn resolve(&self, drawing: &Drawing, body: usize, name: &str) -> Option<Source> {
        chain(drawing, body).into_iter().find_map(|found| match self.by_name.get(&(found, name)) {
            Some(&port) => Some(Source::Port(port)),
            None => self.binds(drawing, found, name).then_some(Source::Line(found)),
        })
    }
}

/// What the line of a second name reads: `a` for `k = a`, `s` for `m = s.low`.
pub(crate) struct LineRead<'d> {
    /// The body of the line, and the name that the line binds there.
    pub body: usize,
    pub name: &'d str,
    pub value: &'d str,
    pub source: Source,
}

/// Every read of the drawing that has no port: that of each line of a second name whose value is known.
pub(crate) fn line_reads<'d>(drawing: &'d Drawing, bound: &Bound<'_>) -> Vec<LineRead<'d>> {
    let lines = drawing.bodies.iter().enumerate().flat_map(|(body, found)| found.undrawn_names.iter().map(move |line| (body, line)));
    lines
        .filter_map(|(body, (name, (shown, _)))| {
            let value = value_of(shown);
            Some(LineRead { body, name, value, source: bound.resolve(drawing, body, value)? })
        })
        .collect()
}

/// Every read of the drawing by a port: each input that a wire reaches, by the value or the line of the second name that the input reads;
/// each order wire, by the node it waits for, the value when no node makes it, or the line of the second name it waits for.
pub(crate) fn reads(drawing: &Drawing, bound: &Bound<'_>) -> Vec<Read> {
    let mut found: Vec<Read> = drawing
        .ports
        .iter()
        .enumerate()
        .filter(|(_, port)| port.input && !port.order && port.holds == Holds::Wire && !port.value.is_empty())
        .filter_map(|(reader, port)| {
            let source = bound.resolve(drawing, port.body, &port.value)?;
            Some(Read { reader, source, order: false })
        })
        .collect();
    let keys: HashMap<&str, usize> = drawing.placed.iter().enumerate().map(|(at, placed)| (placed.key.as_str(), at)).collect();
    // The `after:` of each node, by its name, at which the entry of an order wire ends: `z.after`, `@6.after` (`command_names`).
    let orders: HashMap<&str, usize> =
        drawing.ports.iter().enumerate().filter(|(_, port)| port.order).map(|(index, port)| (port.name.as_str(), index)).collect();
    for wire in drawing.groups.iter().filter_map(|group| group.wire.as_ref()) {
        let node = wire.from_node.as_deref().and_then(|key| keys.get(key).copied());
        for (value, end) in wire.entries.iter().flatten().filter_map(|entry| entry.split_once(" -> ")) {
            let Some(&reader) = orders.get(end) else { continue };
            let source = match (bound.resolve(drawing, wire.body, value), node) {
                (Some(Source::Port(_)), Some(node)) => Source::Node(node),
                // A label (`after: #mul`) names the node itself.
                (None, Some(node)) if value.starts_with('#') => Source::Node(node),
                // A value that no node makes, or a second name, whose line stays.
                (Some(source), _) => source,
                // A value whose port bears another name. When its wire leaves a notch, the value is further out, and is not judged here.
                (None, _) if wire.starts => Source::Line(wire.body),
                (None, _) => continue,
            };
            found.push(Read { reader, source, order: true });
        }
    }
    found
}

//! Nodes dragged over another frame (notation 2.4, "Moving nodes into another frame"; commands.md 6.7, `node.reframe`):
//! while the drag lasts, the canvas outlines the frame under the pointer and says why it refuses the nodes, from the
//! drawing alone, as `node.reframe` would; the command judges it again at the drop (architecture 12.6). What crosses an
//! edge is judged as a wire is (`crate::wiring`): each value that the nodes read or make, from where it is made to where
//! it is read once they moved.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use crate::ports::{Refusal, around, chain, is_plain, value_of};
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
    /// The port that gives it, through the lines of second names (`k = a`), and one that reads it whole outside the loops, by their index in
    /// [`Drawing::ports`]: their types choose the passages (notation 2.5). Without such a reader, or where the lines take a field of what the
    /// port gives, one port twice, whose type asks for the type that the value has.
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

/// What reads: a port (an input, the `after:` of a node, a part of a frame), or the line of a second name, by its body and the name that the line
/// binds there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reader<'d> {
    Port(usize),
    Line((usize, &'d str)),
}

/// A read: what reads, the name that it reads (`a` for the line `k = a`, `s` for `m = s.low`), and what that name names. An array or a range has a
/// read for each value.
pub(crate) struct Read<'d> {
    pub reader: Reader<'d>,
    pub name: &'d str,
    pub source: Source,
    /// Whether the reader takes the value whole, neither a field of the value nor the value among others ([`Port::in_parts`]).
    pub whole: bool,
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
    let bound = Bound::of(drawing, |port| port.body);
    if let Some(port) = made.iter().find(|port| bound.binds(drawing, body, &port.name)) {
        return refused("name.taken", format!("`{}` is a value of that frame already: rename one of them, then move the node", port.name));
    }
    let reads = reads(drawing, &bound);
    // The lines of second names (`k = a`) are points of the search for a cycle, numbered after the nodes. None of them moves.
    let lines = (drawing.placed.len()..).zip(&reads).filter_map(|(number, read)| match read.reader {
        Reader::Line(line) => Some((line, number)),
        Reader::Port(_) => None,
    });
    let numbers: HashMap<(usize, &str), usize> = lines.collect();
    let spot_of_line = |(body, name): (usize, &str)| Spot { body, node: numbers.get(&(body, name)).copied() };
    let spot_of_port = |port: &Port| match port.placed {
        Some(placed) if !port.frame => Spot { body: at(placed), node: Some(placed) },
        _ => Spot { body: port.body, node: None },
    };
    let spot_of_reader = |reader: Reader<'_>| match reader {
        Reader::Port(port) => drawing.ports.get(port).map(spot_of_port),
        Reader::Line(line) => Some(spot_of_line(line)),
    };
    // `name`: the name that the reader reads, by which a line is found.
    let spot_of_source = |source: Source, name: &str| match source {
        Source::Node(node) => Some(Spot { body: at(node), node: Some(node) }),
        Source::Line(body) => Some(spot_of_line((body, name))),
        Source::Port(port) => drawing.ports.get(port).map(spot_of_port),
    };
    let moves = |spot: Spot| spot.node.is_some_and(|node| moved.contains(&node));
    // What each name read names once the nodes moved, from where its reader then is.
    let named = Bound::of(drawing, |port| if of_moved(port) { body } else { port.body })
        .sources(drawing, reads.iter().map(|read| (spot_of_reader(read.reader).map_or(body, |spot| spot.body), read.name)));
    let mut ways = Ways::of(drawing);
    // Each value that leaves loops, by its name, with the read that takes the value out of the most of them, and those loops.
    let mut left: BTreeMap<&str, (usize, Vec<usize>)> = BTreeMap::new();
    // What depends on what once the nodes moved, in the body that both ends see, and whether the move changes that edge.
    let mut edges: Vec<(usize, usize, bool)> = Vec::new();
    // The values that a structure gives after the move, by their names where the nodes were, each with how many structures it leaves at most.
    let mut given: HashMap<&str, usize> = HashMap::new();
    // `node.reframe` judges the order wires last, after the cycles.
    let mut order_crosses = false;
    for (rank, (read, named)) in reads.iter().zip(named).enumerate() {
        let (Some(source), Some(target)) = (spot_of_source(read.source, read.name), spot_of_reader(read.reader)) else { continue };
        let changed = moves(source) || moves(target);
        // The nodes that hold the two ends in the body that both see, and what the value leaves on its way: how many structures, and which loops.
        let (mut ends, mut structures, mut exits): (_, _, &[usize]) = ((source.node, target.node), 0, &[]);
        if source.body != target.body {
            let way = ways.between(source.body, target.body);
            ends = (way.out_of.or(source.node), way.into.or(target.node));
            (structures, exits) = (way.structures, way.exits.as_slice());
        }
        let leaves = structures > 0;
        let crossing = moves(source) != moves(target);
        // Another value of that name, in a body between the source and the reader, hides the source from the reader (R-3).
        let hiding = named.and_then(|named| spot_of_source(named, read.name)).filter(|named| !leaves && named.body != source.body);
        if hiding.is_some_and(moves) {
            return refused(
                "wire.out_of_scope",
                format!("in that frame, the node moved would hide `{}` from what reads it: rename one of them first", read.name),
            );
        }
        if hiding.is_some() && crossing && !read.order {
            return refused("wire.out_of_scope", format!("`{}` cannot be seen from there: a value of the same name hides it (R-3)", read.name));
        }
        if crossing && leaves && read.order {
            // An order wire does not leave a structure (R-17): the node waited for is in a body around the waiter.
            order_crosses = true;
        } else if crossing && leaves {
            // The structure that gives the value reads the value, from another of its arms or by an input of its own.
            if ends.0 == ends.1 {
                return refused("wire.cycle", CYCLE.to_owned());
            }
            if left.get(read.name).map_or(0, |(_, known)| known.len()) < exits.len() {
                left.insert(read.name, (rank, exits.to_vec()));
            }
        }
        // What waits by an `after:` depends on what it waits for (spec 5.2). Past the edges of structures, that is a value which they give to another
        // reader, as far out; without one, the `after:` names nothing there, and the order wire alone is refused.
        if leaves && !read.order {
            let known = given.entry(read.name).or_default();
            *known = structures.max(*known);
        } else if leaves && given.get(read.name).is_none_or(|known| *known < structures) {
            continue;
        }
        if let (Some(from_node), Some(to_node)) = ends {
            edges.push((from_node, to_node, changed));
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
        return refused("wire.cycle", CYCLE.to_owned());
    }
    if order_crosses {
        return refused("wire.out_of_scope", "an order wire (`after:`) would cross the edge of a structure, which it does not (R-17)".to_owned());
    }
    Reframing::Takes { leaving: leaving(drawing, &reads, left) }
}

/// The values of `left`, each with the two ports whose types choose its passages. A line has no port: the port that gives its value is found
/// through the lines, and so is a port that reads its value.
fn leaving(drawing: &Drawing, reads: &[Read<'_>], left: BTreeMap<&str, (usize, Vec<usize>)>) -> Vec<Leaving> {
    // The walk of the reads is as long as the drawing: none when no value leaves a loop.
    if left.is_empty() {
        return Vec::new();
    }
    let givers = givers(reads);
    // By the port that gives a value, the first port that reads the whole value through lines.
    let mut read_through: HashMap<usize, usize> = HashMap::new();
    for (read, giver) in reads.iter().zip(&givers) {
        if let (Reader::Port(reader), Source::Line(_), Some((giver, true))) = (read.reader, read.source, *giver)
            && read.whole
            && !read.order
        {
            read_through.entry(giver).or_insert(reader);
        }
    }
    let typed = |port: usize| drawing.ports.get(port).is_some_and(|port| port.ty.is_some());
    let of_value = |(value, (rank, exits)): (&str, (usize, Vec<usize>))| {
        let read = reads.get(rank)?;
        let (giver, whole) = givers.get(rank).copied().flatten()?;
        let reader = match read.reader {
            Reader::Port(port) => Some(port),
            Reader::Line(_) => read_through.get(&giver).copied(),
        };
        let (source, reader) = match reader.filter(|_| read.whole) {
            Some(reader) if whole => (giver, reader),
            // The lines take a field, whose type only what reads the field can say.
            Some(reader) if typed(reader) => (reader, reader),
            // Nothing says a type that suits the value but the value itself.
            _ => (giver, giver),
        };
        Some(Leaving { value: value.to_owned(), source, reader, exits })
    };
    left.into_iter().filter_map(of_value).collect()
}

/// For each read, the port that gives the value through the lines of second names, and whether these lines take that value whole. None for an
/// order wire that waits for a label, and for names that read one another in a ring, in a file with an error.
fn givers(reads: &[Read<'_>]) -> Vec<Option<(usize, bool)>> {
    let mut givers = vec![None; reads.len()];
    let mut of_line: HashMap<(usize, &str), Vec<usize>> = HashMap::new();
    let mut pending: Vec<(usize, usize, bool)> = Vec::new();
    for (rank, read) in reads.iter().enumerate() {
        match read.source {
            Source::Port(port) => pending.push((rank, port, true)),
            Source::Line(body) => of_line.entry((body, read.name)).or_default().push(rank),
            Source::Node(_) => {}
        }
    }
    while let Some((rank, port, whole)) = pending.pop() {
        let (Some(read), Some(giver)) = (reads.get(rank), givers.get_mut(rank)) else { continue };
        *giver = Some((port, whole));
        if let Reader::Line(line) = read.reader {
            let readers = of_line.get(&line).into_iter().flatten();
            pending.extend(readers.map(|&reader| (reader, port, whole && read.whole)));
        }
    }
    givers
}

/// Why a move that closes a cycle is refused.
const CYCLE: &str = "the move would close a cycle: a structure would read what it gives (spec 6.2)";

/// How a value goes from the body where it is made to the body where it is read. Structures do not move, so a drag changes no way.
pub(crate) struct Way {
    /// In the body that both see, the structure that holds the maker, and the one that holds the reader; none for an end that stands in that body
    /// itself.
    pub out_of: Option<usize>,
    pub into: Option<usize>,
    /// How many structures the value leaves, and the bodies of the loops among them, from the inside out.
    structures: usize,
    exits: Vec<usize>,
}

/// The ways between bodies, each worked out once, however many values take it.
pub(crate) struct Ways<'a> {
    drawing: &'a Drawing,
    known: HashMap<(usize, usize), Way>,
}

impl<'a> Ways<'a> {
    pub(crate) fn of(drawing: &'a Drawing) -> Ways<'a> {
        Ways { drawing, known: HashMap::new() }
    }

    /// The way from the body `from` to the body `to`.
    pub(crate) fn between(&mut self, from: usize, to: usize) -> &Way {
        let drawing = self.drawing;
        self.known.entry((from, to)).or_insert_with(|| {
            let (from, to) = (chain(drawing, from), chain(drawing, to));
            let shared = from.iter().rev().zip(to.iter().rev()).take_while(|(from, to)| from == to).count();
            let left = from.get(..from.len() - shared).unwrap_or_default();
            let entered = to.get(..to.len() - shared).unwrap_or_default();
            let holder = |bodies: &[usize]| drawing.bodies.get(*bodies.last()?)?.owner;
            let exits = left.iter().copied().filter(|&body| drawing.bodies.get(body).is_some_and(|found| found.looping)).collect();
            Way { out_of: holder(left), into: holder(entered), structures: left.len(), exits }
        })
    }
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
/// node have no port: `binds` and `sources` ask the drawing for them.
pub(crate) struct Bound<'a> {
    by_name: HashMap<(usize, &'a str), usize>,
}

/// A body in the walk of [`Bound::sources`]: the names that it binds, the names asked there, each with its place among the answers, and the bodies
/// of its structures.
#[derive(Default)]
struct Scope<'a> {
    binds: Vec<(&'a str, Source)>,
    asked: Vec<(usize, &'a str)>,
    inside: Vec<usize>,
}

impl<'a> Bound<'a> {
    /// `body_of`: the body where each port stands, which a move can change.
    pub(crate) fn of(drawing: &'a Drawing, body_of: impl Fn(&Port) -> usize) -> Bound<'a> {
        let mut by_name = HashMap::new();
        for (index, port) in drawing.ports.iter().enumerate().filter(|(_, port)| !port.input && !port.notch && !port.name.is_empty()) {
            by_name.entry((body_of(port), port.name.as_str())).or_insert(index);
        }
        Bound { by_name }
    }

    /// Whether `body` binds `name`, by a port or by a line that draws no node.
    fn binds(&self, drawing: &Drawing, body: usize, name: &str) -> bool {
        drawing.binds(body, name, self.by_name.get(&(body, name)).and_then(|&port| drawing.ports.get(port)))
    }

    /// What each name of `asked` names in its body, by the nearest body around that binds the name: the port of a value, or the line of a second
    /// name (`k = x`), which hides an outer value of that name (R-3). A port comes before a line: a name that is an input and an output of the
    /// function reads the input, beside `err = e1` (R-2). One walk of the bodies answers for all the names, so a name costs as much in a deep body
    /// as in the body of the function.
    pub(crate) fn sources(&self, drawing: &'a Drawing, asked: impl Iterator<Item = (usize, &'a str)>) -> Vec<Option<Source>> {
        let mut scopes: Vec<Scope<'a>> = drawing.bodies.iter().map(|_| Scope::default()).collect();
        for (&(body, name), &port) in &self.by_name {
            if let Some(scope) = scopes.get_mut(body) {
                scope.binds.push((name, Source::Port(port)));
            }
        }
        // The bodies to walk, each with whether the walk leaves the body.
        let mut pending: Vec<(usize, bool)> = Vec::new();
        for (body, found) in drawing.bodies.iter().enumerate() {
            let lines = found.undrawn_names.keys().map(String::as_str).filter(|&name| !self.by_name.contains_key(&(body, name)));
            if let Some(scope) = scopes.get_mut(body) {
                scope.binds.extend(lines.map(|name| (name, Source::Line(body))));
            }
            match around(drawing, body) {
                Some(outer) => {
                    if let Some(scope) = scopes.get_mut(outer) {
                        scope.inside.push(body);
                    }
                }
                None => pending.push((body, false)),
            }
        }
        let mut answers = Vec::new();
        for (at, (body, name)) in asked.enumerate() {
            answers.push(None);
            if let Some(scope) = scopes.get_mut(body) {
                scope.asked.push((at, name));
            }
        }
        // For each name, what the bodies around bind to that name, the nearest last.
        let mut seen: HashMap<&str, Vec<Source>> = HashMap::new();
        while let Some((body, left)) = pending.pop() {
            let Some(scope) = scopes.get(body) else { continue };
            if left {
                for (name, _) in &scope.binds {
                    if let Some(sources) = seen.get_mut(name) {
                        sources.pop();
                    }
                }
                continue;
            }
            for &(name, source) in &scope.binds {
                seen.entry(name).or_default().push(source);
            }
            for &(at, name) in &scope.asked {
                if let Some(answer) = answers.get_mut(at) {
                    *answer = seen.get(name).and_then(|sources| sources.last().copied());
                }
            }
            pending.push((body, true));
            pending.extend(scope.inside.iter().map(|&inner| (inner, false)));
        }
        answers
    }
}

/// Every read of the drawing: each input that a wire reaches, by each value or line of a second name that the input reads; each line of a
/// second name whose value is known; then each order wire, by the node it waits for, the value when no node makes it, or the line of the second
/// name it waits for.
pub(crate) fn reads<'d>(drawing: &'d Drawing, bound: &Bound<'d>) -> Vec<Read<'d>> {
    let by_ports =
        drawing.ports.iter().enumerate().filter(|(_, port)| port.input && !port.order && port.holds == Holds::Wire && !port.value.is_empty());
    let by_ports = by_ports.flat_map(|(at, port)| {
        let whole = port.in_parts.is_empty().then_some(&port.value);
        whole.into_iter().chain(&port.in_parts).map(move |value| (Reader::Port(at), port.body, value.as_str(), whole.is_some()))
    });
    let by_lines = drawing.bodies.iter().enumerate().flat_map(|(body, found)| found.undrawn_names.iter().map(move |line| (body, line)));
    let by_lines = by_lines.map(|(body, (name, (shown, _)))| (Reader::Line((body, name.as_str())), body, value_of(shown), !shown.contains('.')));
    let asked: Vec<(Reader<'d>, usize, &'d str, bool)> = by_ports.chain(by_lines).collect();
    let sources = bound.sources(drawing, asked.iter().map(|&(_, body, name, _)| (body, name)));
    let mut found: Vec<Read<'d>> = asked
        .into_iter()
        .zip(sources)
        .filter_map(|((reader, _, name, whole), source)| Some(Read { reader, name, source: source?, whole, order: false }))
        .collect();
    let keys: HashMap<&str, usize> = drawing.placed.iter().enumerate().map(|(at, placed)| (placed.key.as_str(), at)).collect();
    // The `after:` of each node, by its name, at which the entry of an order wire ends: `z.after`, `@6.after` (`command_names`).
    let orders: HashMap<&str, usize> =
        drawing.ports.iter().enumerate().filter(|(_, port)| port.order).map(|(index, port)| (port.name.as_str(), index)).collect();
    let mut waits = Vec::new();
    for wire in drawing.groups.iter().filter_map(|group| group.wire.as_ref()) {
        let ends = wire.entries.iter().flatten().filter_map(|entry| entry.split_once(" -> "));
        waits.extend(ends.filter_map(|(name, end)| Some((*orders.get(end)?, name, wire))));
    }
    let sources = bound.sources(drawing, waits.iter().map(|&(_, name, wire)| (wire.body, name)));
    for ((reader, name, wire), source) in waits.into_iter().zip(sources) {
        let node = wire.from_node.as_deref().and_then(|key| keys.get(key).copied());
        let source = match (source, node) {
            (Some(Source::Port(_)), Some(node)) => Source::Node(node),
            // A label (`after: #mul`) names the node itself.
            (None, Some(node)) if name.starts_with('#') => Source::Node(node),
            // A value that no node makes, or a second name, whose line stays.
            (Some(source), _) => source,
            // A value whose port bears another name. When its wire leaves a notch, the value is further out, and is not judged here.
            (None, _) if wire.starts => Source::Line(wire.body),
            (None, _) => continue,
        };
        found.push(Read { reader: Reader::Port(reader), name, source, whole: true, order: true });
    }
    found
}

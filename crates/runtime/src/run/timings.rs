//! Where the real time of a run went (cli.md 6.2, `--timings`): one thread runs the diagram, so each moment of that thread goes to one node,
//! the one that it works on. Nothing here is made, and the clock is not read for it, in a run that does not ask for it.

use std::collections::HashMap;
use std::rc::Rc;

use labcraft_graph::Id;
use labcraft_ir::{FunctionId, Node, Program};
use labcraft_types::Name;

use super::machine::TaskId;

/// The time of a node or of a function, in nanoseconds of real time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spent {
    /// `own`, and that of all it holds or calls. What calls itself counts once.
    pub total: u64,
    /// The work on the node itself, without the nodes inside it and without the function it calls; of a function, that of its nodes.
    pub own: u64,
    /// In real time: from when the node starts to wait (`time.wait`, an instrument, a queue, a lock) until it goes on, in neither of the
    /// other two; of a function, that of its nodes. Waits overlap, so it can be more than the run.
    pub waited: u64,
}

#[derive(Clone, Debug)]
pub struct FunctionTime {
    pub function: FunctionId,
    pub calls: u64,
    pub spent: Spent,
}

#[derive(Clone, Debug)]
pub struct NodeTime {
    pub function: FunctionId,
    pub node: Name,
    /// The statement of the node, in the file of its function.
    pub origin: Id,
    /// How many times it ran, those that it skipped on an error left out.
    pub runs: u64,
    pub spent: Spent,
}

/// The times of a run, up to its end: the functions that it called and the nodes that it reached, the largest `own` first.
#[derive(Clone, Debug, Default)]
pub struct Timings {
    pub functions: Vec<FunctionTime>,
    pub nodes: Vec<NodeTime>,
}

/// What is going on around a node: the calls and the structures that hold it, and their functions, each once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Around {
    Function(FunctionId),
    /// By its place in [`Timer::nodes`].
    Node(usize),
}

/// A node of an instance: its place in [`Timer::nodes`], and what is around it.
pub(super) type At = (usize, Rc<[Around]>);

/// What a run measures as it goes.
pub(super) struct Timer {
    functions: Vec<FunctionTime>,
    nodes: Vec<NodeTime>,
    /// Since when the thread works on what it does now.
    pub(super) since: u64,
    /// The task that the node that runs now made to wait.
    pub(super) made: Option<TaskId>,
    /// In real time, the tasks that wait: since when, and the place of their node.
    waits: HashMap<TaskId, (u64, usize)>,
}

impl Timer {
    pub(super) fn new(program: &Program) -> Self {
        let functions = (0..program.functions.len())
            .filter_map(|index| u32::try_from(index).ok())
            .map(|index| FunctionTime { function: FunctionId(index), calls: 0, spent: Spent::default() })
            .collect();
        Timer { functions, nodes: Vec::new(), since: 0, made: None, waits: HashMap::new() }
    }

    /// The place of the first of these nodes of `function`: the others follow it.
    pub(super) fn places(&mut self, function: FunctionId, nodes: &[Node]) -> usize {
        let first = self.nodes.len();
        self.nodes.extend(nodes.iter().map(|node| NodeTime { function, node: node.name, origin: node.origin, runs: 0, spent: Spent::default() }));
        first
    }

    pub(super) fn called(&mut self, function: FunctionId) {
        if let Some(found) = self.functions.get_mut(function.0 as usize) {
            found.calls = found.calls.saturating_add(1);
        }
    }

    pub(super) fn ran(&mut self, place: usize) {
        if let Some(node) = self.nodes.get_mut(place) {
            node.runs = node.runs.saturating_add(1);
        }
    }

    pub(super) fn skipped(&mut self, place: usize) {
        if let Some(node) = self.nodes.get_mut(place) {
            node.runs = node.runs.saturating_sub(1);
        }
    }

    /// The thread worked on this node until `now`.
    pub(super) fn worked(&mut self, (place, around): &At, now: u64) {
        let spent = now.saturating_sub(self.since);
        let mut inside_itself = false;
        for at in around.iter() {
            let total = match at {
                Around::Function(function) => self.functions.get_mut(function.0 as usize).map(|found| &mut found.spent.total),
                Around::Node(node) => {
                    inside_itself |= node == place;
                    self.nodes.get_mut(*node).map(|found| &mut found.spent.total)
                }
            };
            if let Some(total) = total {
                *total = total.saturating_add(spent);
            }
        }
        let Some(node) = self.nodes.get_mut(*place) else { return };
        node.spent.own = node.spent.own.saturating_add(spent);
        if !inside_itself {
            node.spent.total = node.spent.total.saturating_add(spent);
        }
        if let Some(function) = self.functions.get_mut(node.function.0 as usize) {
            function.spent.own = function.spent.own.saturating_add(spent);
        }
    }

    pub(super) fn waits(&mut self, task: TaskId, place: usize, now: u64) {
        self.waits.insert(task, (now, place));
    }

    pub(super) fn goes_on(&mut self, task: TaskId, now: u64) {
        let Some((since, place)) = self.waits.remove(&task) else { return };
        self.waited(place, now.saturating_sub(since));
    }

    fn waited(&mut self, place: usize, time: u64) {
        let Some(node) = self.nodes.get_mut(place) else { return };
        node.spent.waited = node.spent.waited.saturating_add(time);
        if let Some(function) = self.functions.get_mut(node.function.0 as usize) {
            function.spent.waited = function.spent.waited.saturating_add(time);
        }
    }

    /// The times when the run ends at `now`, which ends the waits.
    pub(super) fn end(mut self, now: u64) -> Timings {
        for (since, place) in std::mem::take(&mut self.waits).into_values() {
            self.waited(place, now.saturating_sub(since));
        }
        let Timer { mut functions, mut nodes, .. } = self;
        functions.retain(|function| function.calls > 0);
        nodes.retain(|node| node.runs > 0 || node.spent != Spent::default());
        functions.sort_by_key(|function| std::cmp::Reverse(function.spent.own));
        nodes.sort_by_key(|node| std::cmp::Reverse(node.spent.own));
        Timings { functions, nodes }
    }
}

/// `around`, with what a structure or a call adds to it for the nodes that it holds.
pub(super) fn inside(around: &Rc<[Around]>, adds: impl IntoIterator<Item = Around>) -> Rc<[Around]> {
    let new: Vec<Around> = adds.into_iter().filter(|at| !around.contains(at)).collect();
    if new.is_empty() { Rc::clone(around) } else { around.iter().copied().chain(new).collect() }
}

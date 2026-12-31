//! `--timings` (cli.md 6.7) on a clock of the test, which moves only where a node ends, by the time that the test gives the node, and where
//! a wait in real time jumps to its end: every expected time is a sum by hand of those.

use std::cell::Cell;
use std::rc::Rc;

use super::*;
use crate::json::Describe;
use crate::run::{Outputs, Spent, Timings};

struct Clock(Rc<Cell<u64>>);

impl Control for Clock {
    fn real_ns(&mut self) -> u64 {
        self.0.get()
    }
    fn wait(&mut self, _: &Wake, _: u64, until: Option<u64>) {
        self.0.set(self.0.get().max(until.unwrap()));
    }
}

/// Each node takes its time, by its name, on the thread of the run.
struct Takes<'a> {
    clock: Rc<Cell<u64>>,
    names: &'a Interner,
    ms: &'a [(&'a str, u64)],
}

impl Observer for Takes<'_> {
    fn ran(&mut self, _: i64, _: u64, node: &Node, _: &[u64], _: Outputs<'_>, _: &dyn Describe) {
        let name = self.names.resolve(node.name);
        let ms = self.ms.iter().find(|(known, _)| *known == name).map_or(0, |(_, ms)| *ms);
        self.clock.set(self.clock.get() + ms * MS as u64);
    }
}

/// The times of a run of the first file, `function calls total own waited` and `function.node runs total own waited` in milliseconds.
fn times(files: &[(&str, &str)], inputs: Vec<Value>, settings: Settings, ms: &[(&str, u64)]) -> (RunEnd, Vec<String>, Vec<String>) {
    let mut names = Interner::new();
    let checked = checked(files, &mut names);
    let start = checked.files.iter().position(|file| file.shown == files[0].0).unwrap();
    let program = lower_for_run(&checked, start, &mut names).unwrap();
    let clock = Rc::new(Cell::new(0));
    let mut takes = Takes { clock: Rc::clone(&clock), names: &names, ms };
    let settings = Settings { timings: true, ..settings };
    let given = Run { program: &program, names: &names, files: &checked.files, natives: &[], inputs, settings, context: Context::default() };
    let end = run(given, &mut Clock(clock), &mut takes);
    let text = |spent: &Spent| [spent.total, spent.own, spent.waited].map(|ns| (ns / MS as u64).to_string()).join(" ");
    let shown = |function: labcraft_ir::FunctionId| program.functions[function.0 as usize].shown.to_string();
    let Timings { functions, nodes } = end.timings.as_ref().unwrap();
    let functions = functions.iter().map(|at| format!("{} {} {}", shown(at.function), at.calls, text(&at.spent))).collect();
    let nodes = nodes.iter().map(|at| format!("{}.{} {} {}", shown(at.function), names.resolve(at.node), at.runs, text(&at.spent))).collect();
    (end, functions, nodes)
}

#[test]
fn a_function_called_in_a_loop_has_its_calls_and_its_time() {
    let main =
        "labcraft 1\n\nfn main(x: f64) -> (y: f64) {\n    y = for i in 0..3, carry a = x {\n        b = step(a)\n        next a = b\n    }\n}\n";
    let step = "labcraft 1\n\nuse core\n\nfn step(x: f64) -> (y: f64) {\n    s = core.add(x, 1.0)\n    y = core.mul(s, 2.0)\n}\n";
    let ms = [("s", 5), ("y", 2), ("b", 1)];
    let (end, functions, nodes) = times(&[("main.lcf", main), ("step.lcf", step)], vec![Value::F64(1.0)], Settings::default(), &ms);
    assert_eq!(end.status, Status::Ok);
    // Each of the 3 calls: `s` 5 ms and `y` 2 ms in `step`, then `b` 1 ms in `main`; the loop `y` of `main` 2 ms once.
    assert_eq!(functions, ["step 3 21 21 0", "main 1 26 5 0"]);
    assert_eq!(nodes, ["step.s 3 15 15 0", "step.y 3 6 6 0", "main.b 3 24 3 0", "main.y 1 26 2 0"]);
}

#[test]
fn a_function_that_calls_itself_counts_once() {
    let source = "labcraft 1\n\nuse core\n\nfn f(n: i32) -> (y: i32) {\n    zero = core.le(n, 0)\n    y = match zero {\n        true => {\n            yield n\n        }\n        false => {\n            m = core.sub(n, 1)\n            r = f(m)\n            yield r\n        }\n    }\n}\n";
    let (end, functions, nodes) = times(&[("f.lcf", source)], vec![Value::I32(2)], Settings::default(), &[("zero", 1), ("m", 10), ("r", 100)]);
    assert_eq!(end.status, Status::Ok, "{:?}", end.fault);
    // `f` runs for 2, 1 and 0: `zero` 3 times, `m` and `r` twice. The outer `y` holds all but the first `zero`, the outer `r` all but the
    // first `last` and the first `m`.
    assert_eq!(functions, ["f 3 223 223 0"]);
    assert_eq!(nodes, ["f.r 2 212 200 0", "f.m 2 20 20 0", "f.zero 3 3 3 0", "f.y 3 222 0 0"]);
}

#[test]
fn a_node_that_skips_is_in_no_count() {
    let source = "labcraft 1\n\nuse errors\nuse time\n\nfn f() -> (err: error) {\n    e = errors.make(code: 1, message: \"no\", category: io.timeout)\n    err = time.wait(1 s, err: e)\n}\n";
    let (end, _, nodes) = times(&[("f.lcf", source)], vec![], Settings::default(), &[("e", 3), ("err", 1)]);
    assert_eq!(end.status, Status::Error);
    assert_eq!(nodes, ["f.e 1 3 3 0", "f.err 0 1 1 0"]);
}

const WAITS: &str = "labcraft 1\n\nuse errors\nuse time\n\nfn f() -> (err: error) {\n    a = time.wait(100 ms)\n    b = time.wait(50 ms)\n    err = errors.merge(a, b)\n}\n";

#[test]
fn in_real_time_a_wait_is_apart_and_waits_overlap() {
    let (end, functions, nodes) = times(&[("f.lcf", WAITS)], vec![], real_time(0), &[("b", 7), ("err", 2)]);
    assert_eq!(end.status, Status::Ok);
    // Both wait from 0: `b` goes on at 50 ms and works for 7, `a` goes on at 100 ms.
    assert_eq!(nodes, ["f.b 1 7 7 50", "f.err 1 2 2 0", "f.a 1 0 0 100"]);
    assert_eq!(functions, ["f 1 9 9 150"]);
}

#[test]
fn in_deterministic_mode_a_wait_takes_no_real_time() {
    let (_, functions, _) = times(&[("f.lcf", WAITS)], vec![], Settings::default(), &[("b", 7), ("err", 2)]);
    assert_eq!(functions, ["f 1 9 9 0"]);
}

#[test]
fn a_run_that_an_abort_ends_gives_its_times_up_to_there() {
    let settings = Settings { timeout: Some(60 * MS), ..real_time(0) };
    let (end, functions, nodes) = times(&[("f.lcf", WAITS)], vec![], settings, &[("b", 7)]);
    assert_eq!(end.status, Status::Aborted);
    // `b` goes on at 50 ms and works until 57; `a` still waits when the timeout comes, at 60.
    assert_eq!(nodes, ["f.b 1 7 7 50", "f.a 1 0 0 60"]);
    assert_eq!(functions, ["f 1 7 7 110"]);
}

#[test]
fn a_run_without_timings_has_none() {
    assert!(ran(WAITS, vec![]).end.timings.is_none());
}

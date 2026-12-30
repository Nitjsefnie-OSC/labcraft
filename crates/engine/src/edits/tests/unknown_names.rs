//! The commands on a name that `check` does not know (#1381; notation 3.4): its node is selected, moved, deleted and rewired, and the
//! name, or the input that nothing has, is taken away. Each text expected is written by hand from commands.md 6.7 and 9.1.

use std::sync::Arc;

use serde_json::{Value, json};

use super::{bench, error_codes, ok, text};
use crate::{Memory, Session};

const HALF: (&str, &str) = ("half.lcf", "labcraft 1\n\nuse core\n\nfn half(x: f64) -> (y: f64) {\n    y = core.mul(x, 0.5)\n}\n");
const STEP: (&str, &str) = ("Step.lct", "labcraft 1\n\ntype Step = struct { high: f64 }\n");
const STATE: (&str, &str) = ("State.lct", "labcraft 1\n\ntype State = enum { Init, Stop }\n");
const AGAIN: (&str, &str) = ("again.lcf", "labcraft 1\n\nfn again(s: State) -> (t: State) {\n    t = s\n}\n");

/// The code of the name; the program, as [`project`] takes it; the command; the line that it leaves, and whether the name is gone with it.
type Row<'a> = (&'a str, (&'a str, &'a str, &'a str, &'a [(&'a str, &'a str)]), (&'a str, Value), &'a str, bool);

/// The project of `main.lcf`, whose body is `line`, open on its diagram.
fn project(uses: &str, signature: &str, line: &str, others: &[(&str, &str)]) -> (Session, Arc<Memory>, String) {
    let main = format!("labcraft 1\n\n{uses}fn main{signature} {{\n    {line}\n}}\n");
    let files: Vec<(&str, &str)> = [("main.lcf", main.as_str())].iter().chain(others).copied().collect();
    let (mut session, memory) = bench(&files);
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let entry = ok(&mut session, "view.show_function", json!({ "function": "main" }));
    assert_eq!(entry["drawn"], json!(true), "{main}");
    (session, memory, main)
}

#[test]
fn an_unknown_name_is_rewired_and_taken_away() {
    let ends = "(x: f64, d: duration) -> (y: f64)";
    let of_a_step = "(v: f64, step: Step) -> (y: bool)";
    let core = "use core\n\n";
    let connect = |from: &str, to: &str| ("wire.connect", json!({ "from": from, "to": to, "replace": true }));
    let write = |to: &str, value: &str| ("input.set_constant", json!({ "to": to, "value": value, "replace": true }));
    let clear = |to: &str| ("input.clear_constant", json!({ "to": to }));
    let cut = |wire: &str| ("wire.disconnect", json!({ "wire": wire }));
    #[rustfmt::skip]
    let rows: Vec<Row<'_>> = vec![
        ("LC2002", ("", ends, "y = gone(x, d)", &[]), cut("x -> y.0"), "y = gone(?, d)", false),
        ("LC2002", ("", ends, "y = gone(x, d)", &[]), connect("x", "y.1"), "y = gone(x, x)", false),
        ("LC2002", ("", ends, "y = gone(x, d)", &[]), write("y.1", "2 s"), "y = gone(x, 2 s)", false),
        ("LC2002", ("", ends, "y = gone(x, wait: d)", &[]), write("y.wait", "2 s"), "y = gone(x, wait: 2 s)", false),
        ("LC2009", ("", ends, "y = half(x, wait: 30 s)", &[HALF]), clear("y.wait"), "y = half(x)", true),
        ("LC2009", ("", ends, "y = half(x, wait: d)", &[HALF]), cut("d -> y.wait"), "y = half(x)", true),
        ("LC2001", (core, ends, "y = core.add(x, bias)", &[]), clear("y.b"), "y = core.add(x)", true),
        ("LC2001", (core, ends, "y = core.add(x, bias)", &[]), connect("x", "y.b"), "y = core.add(x, x)", true),
        ("LC2001", (core, ends, "y = core.add(x, bias)", &[]), write("y.b", "1.0"), "y = core.add(x, 1.0)", true),
        ("LC2008", (core, ends, "y = core.add(x, 2 Vx)", &[]), clear("y.b"), "y = core.add(x)", true),
        ("LC2006", (core, of_a_step, "y = core.ge(v, step.low)", &[STEP]), cut("step -> y.b"), "y = core.ge(v)", true),
        ("LC2006", (core, of_a_step, "y = core.ge(v, step.low)", &[STEP]), connect("v", "y.b"), "y = core.ge(v, v)", true),
        ("LC2006", ("", "(x: f64) -> (y: Step)", "y = Step { high: x, middle: 1.0 }", &[STEP]), clear("y.middle"), "y = Step { high: x }", true),
        ("LC2006", ("", "(x: f64) -> (y: Step)", "y = Step { middle: x, high: x }", &[STEP]), cut("x -> y.middle"), "y = Step { high: x }", true),
        ("LC2006", ("", "() -> (y: Step)", "y = Step { middle: 1.0 }", &[STEP]), clear("y.middle"), "y = Step { middle: ? }", false),
        ("LC2101", ("", "(x: f64) -> (y: Step)", "y = Step { high: x, middle: ? }", &[STEP]), cut("x -> y.high"), "y = Step { high: ?, middle: ? }", false),
        ("LC2007", ("", "() -> (y: State)", "y = again(State.Report)", &[AGAIN, STATE]), write("y.s", "State.Init"), "y = again(State.Init)", true),
        ("LC2001", ("use time\n\n", "(e: error) -> (y: error)", "y = time.wait(2 s, after: (e, e9))", &[]), clear("y.after"), "y = time.wait(2 s, after: e)", true),
        ("LC2011", ("use time\n\n", "() -> (y: error)", "y = time.wait(2 s, after: #shut)", &[]), clear("y.after"), "y = time.wait(2 s)", true),
        ("LC2010", ("use ui\n\n", "() -> (y: bool)", "y = ui.get(halt)", &[]), ("input.set_element", json!({ "to": "y.element", "element": null })), "y = ui.get(?)", true),
    ];
    for (code, (uses, signature, line, others), (id, mut params), left, gone) in rows {
        let (mut session, memory, main) = project(uses, signature, line, others);
        assert!(error_codes(&mut session).iter().any(|found| found == code), "{code}: {main}");
        params["file"] = json!("main.lcf");
        ok(&mut session, id, params);
        assert_eq!(text(&memory, "/p/main.lcf"), main.replace(line, left), "{id}: {line}");
        assert_eq!(error_codes(&mut session).iter().any(|found| found == code), !gone, "{id}: {left}");
    }
}

#[test]
fn a_node_with_an_unknown_name_is_selected_moved_and_deleted() {
    let ends = "(x: f64, step: Step) -> (y: f64)";
    let rows = [
        ("LC2002", "", "y = gone(x)"),
        ("LC2003", "", "y = Gone { x: x }"),
        ("LC2004", "use gone\n\n", "y = gone.half(x)"),
        ("LC2005", "", "y = gone.half(x)"),
        ("LC2009", "", "y = half(x, wait: 30 s)"),
        ("LC2001", "use core\n\n", "y = core.add(x, bias)"),
        ("LC2006", "use core\n\n", "y = core.add(x, step.low)"),
        ("LC2008", "use core\n\n", "y = core.with_unit(x, [Vx])"),
        ("LC2010", "use ui\n\n", "y = ui.get(halt)"),
    ];
    for (code, uses, line) in rows {
        let (mut session, memory, main) = project(uses, ends, line, &[HALF, STEP]);
        assert!(error_codes(&mut session).iter().any(|found| found == code), "{code}: {main}");
        ok(&mut session, "view.select", json!({ "function": "main", "nodes": ["y"] }));
        ok(&mut session, "node.move", json!({ "file": "main.lcf", "nodes": ["y"], "by": [16, 8] }));
        let moved = text(&memory, "/p/main.lcf");
        assert!(moved.strip_prefix(&main).is_some_and(|layout| layout.starts_with("\nlayout {\n    node y at (")), "{moved}");
        ok(&mut session, "node.delete", json!({ "file": "main.lcf", "nodes": ["y"] }));
        let left = text(&memory, "/p/main.lcf");
        assert!(!left.contains(line) && !left.contains("node y"), "{left}");
        assert!(code == "LC2004" || !error_codes(&mut session).iter().any(|found| found == code), "{left}");
    }
}

/// A value that only another body binds is not known where it is read (R-3): its name is cleared there, and is a wire where it is bound.
#[test]
fn a_name_that_only_another_body_binds_is_cleared_as_unknown() {
    let body = "m = match b {
        true => {
            bias = core.neg(x)
            yield bias
        }
        false => yield bias
    }
    y = core.add(m, bias)";
    for (params, from, left) in [
        (json!({ "file": "main.lcf", "to": "y.b" }), "core.add(m, bias)", "core.add(m)"),
        (json!({ "file": "main.lcf", "to": "m", "arm": "false" }), "false => yield bias", "false => yield ?"),
    ] {
        let (mut session, memory, main) = project("use core\n\n", "(x: f64, b: bool) -> (y: f64)", body, &[]);
        ok(&mut session, "input.clear_constant", params);
        assert_eq!(text(&memory, "/p/main.lcf"), main.replace(from, left));
    }
    let (mut session, memory, main) = project("use core\n\n", "(x: f64, b: bool) -> (y: f64)", body, &[]);
    let error = session.execute("input.clear_constant", &json!({ "file": "main.lcf", "to": "m", "arm": "true" })).unwrap_err();
    assert_eq!(error.code, "params.invalid", "{}", error.message);
    assert_eq!(text(&memory, "/p/main.lcf"), main);
}

/// Nothing says what an unknown function takes: an input that the text does not write is no input.
#[test]
fn a_command_on_an_input_that_is_not_there_is_refused_and_writes_nothing() {
    for (line, to) in [("y = gone(x, d)", "y.2"), ("y = gone(x, d)", "y.wait"), ("y = half(x, wait: d)", "y.delay")] {
        let (mut session, memory, main) = project("", "(x: f64, d: duration) -> (y: f64)", line, &[HALF]);
        let error = session.execute("wire.connect", &json!({ "file": "main.lcf", "from": "x", "to": to })).unwrap_err();
        assert_eq!(error.code, "edit.unknown", "{line}, {to}: {}", error.message);
        assert_eq!(text(&memory, "/p/main.lcf"), main);
    }
}

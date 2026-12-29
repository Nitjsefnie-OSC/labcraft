//! The output of a node that only gives the `next x` of a loop, named `node.output` (commands.md 9.2, #1134): the command gives it the name
//! that the node would have had (N-14), and `next x` reads that name. The texts expected are written by hand from that rule and from the
//! canonical order of a loop body (spec 5.2): its lines by their names once what they read is there, then the `next`, then the `collect`,
//! then the `until`.

use serde_json::{Value, json};

use super::kept_entries::check;
use super::{Author, ok, refused, session, text};

/// A function of two outputs.
const PAIR: &str = "labcraft 1\n\nfn pair(v: f64) -> (low: f64, high: f64) {\n    low = v\n    high = v\n}\n";

/// A loop with one carry `t`, whose body is `lines`; `twice` has a hole to wire. Its lines start at line 7.
fn looping(lines: &[&str]) -> String {
    let lines: String = lines.iter().map(|line| format!("        {line}\n")).collect();
    format!("labcraft 1\n\nuse core\n\nfn h(a: f64) -> (total: f64) {{\n    total = for i in 0..5, carry t = 0.0 {{\n{lines}    }}\n}}\n")
}

fn with(body: &str, entries: &[&str]) -> String {
    let lines: String = entries.iter().map(|entry| format!("    {entry}\n")).collect();
    if entries.is_empty() { body.to_owned() } else { format!("{body}\nlayout {{\n{lines}}}\n") }
}

/// `command` on `before` writes `after` and gives the name `output`; one undo gives every byte back.
#[track_caller]
fn writes(before: &str, command: &str, mut params: Value, after: &str, output: &str) {
    let (mut session, memory) = session();
    memory.put("/p/pair.lcf", PAIR);
    memory.put("/p/h.lcf", before);
    params["file"] = json!("h.lcf");
    let done = ok(&mut session, command, params);
    assert_eq!(text(&memory, "/p/h.lcf"), after, "{command}");
    assert_eq!(done["names"]["output"], output, "{done}");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
}

/// `command` on `before` is refused with `code`, and nothing is written.
#[track_caller]
fn refuses(before: &str, command: &str, mut params: Value, code: &str) {
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", before);
    params["file"] = json!("h.lcf");
    let error = refused(&mut session, &Author::User, command, params);
    assert_eq!(error.code, code, "{}", error.to_json());
    assert_eq!(text(&memory, "/p/h.lcf"), before);
}

/// The case of the issue, by `@N`, by the label, which stays on the line of the node, and by the name of another output. The other outputs stay,
/// wherever the one that gives the `next` stands.
#[test]
fn the_output_that_gives_a_next_takes_a_name_when_wired() {
    const HOLE: &str = "twice = core.mul(?, 2.0)";
    let rows = [
        ("next t = core.add(t, a)", "@8.result", ["sum = core.add(t, a)", "twice = core.mul(sum, 2.0)", "next t = sum"], "sum"),
        ("#acc: next t = core.add(t, a)", "#acc.result", ["#acc: sum = core.add(t, a)", "twice = core.mul(sum, 2.0)", "next t = sum"], "sum"),
        ("next t, high = pair(t)", "high.low", ["low, high = pair(t)", "twice = core.mul(low, 2.0)", "next t = low"], "low"),
        ("next t, _ = pair(t)", "@8.low", ["low, _ = pair(t)", "twice = core.mul(low, 2.0)", "next t = low"], "low"),
        ("next t = 1.0", "@8.value", ["constant = 1.0", "twice = core.mul(constant, 2.0)", "next t = constant"], "constant"),
    ];
    for (node, from, after, output) in rows {
        writes(&looping(&[HOLE, node]), "wire.connect", json!({ "from": from, "to": "twice.a" }), &looping(&after), output);
    }
    // The line of `low` is an ordinary one, before `twice`.
    let second = looping(&["low, next t = pair(t)", HOLE]);
    let after = looping(&["low, high = pair(t)", "twice = core.mul(high, 2.0)", "next t = high"]);
    writes(&second, "wire.connect", json!({ "from": "low.high", "to": "twice.a" }), &after, "high");
}

/// The entries of `layout` go on naming the node, its wires and the wire to the `next`, which started at the label while its value had no name
/// (spec 11). A line whose first output was `_` keeps its own the same way.
#[test]
fn the_entries_of_the_node_follow_the_name_that_its_output_takes() {
    let twice = "twice = core.mul(?, 2.0)";
    let labelled = |from: &str, to: &str| [format!("wire {from} -> total{to} via (120, 48)"), "wire t -> #acc via (24, 48)".to_owned()];
    let written = |lines: &[&str], entries: &[String]| {
        let entries: Vec<&str> = std::iter::once("node #acc at (40, 40)").chain(entries.iter().map(String::as_str)).collect();
        with(&looping(lines), &entries)
    };
    let after = written(&["#acc: sum = core.add(t, a)", "twice = core.mul(sum, 2.0)", "next t = sum"], &labelled("sum", ".t"));
    for end in [".t", ""] {
        let before = written(&[twice, "#acc: next t = core.add(t, a)"], &labelled("#acc", end));
        assert_eq!(check(&before).iter().filter(|found| found.starts_with("LC5")).count(), 0, "{before}");
        writes(&before, "wire.connect", json!({ "from": "#acc.result", "to": "twice.a" }), &after, "sum");
    }
    assert_eq!(check(&after).iter().filter(|found| found.starts_with("LC5")).count(), 0, "{after}");
    let rows =
        [([twice, "next t, high = pair(t)"].as_slice(), "next t = low"), (["_, high = pair(t)", twice, "next t = high"].as_slice(), "next t = high")];
    for (before, last) in rows {
        let entries = |node: &str| [format!("node {node} at (40, 40)"), format!("wire t -> {node} via (24, 48)")];
        let text = |lines: &[&str], node: &str| with(&looping(lines), &entries(node).each_ref().map(String::as_str));
        let after = text(&["low, high = pair(t)", "twice = core.mul(low, 2.0)", last], "low");
        writes(&text(before, "high"), "wire.connect", json!({ "from": "high.low", "to": "twice.a" }), &after, "low");
    }
}

/// Out of the loop, left open, and as a part of the loop, from the same name.
#[test]
fn the_value_of_a_next_goes_where_another_value_goes() {
    let inside = ["next t = core.add(t, a)"];
    let program = |outputs: &str, body: &[&str], reader: &str| {
        let lines: String = body.iter().map(|line| format!("        {line}\n")).collect();
        format!(
            "labcraft 1\n\nuse core\n\nfn h(a: f64) -> (total: f64, y: f64) {{\n    {outputs} = for i in 0..5, carry t = 0.0 {{\n{lines}    }}\n    \
             y = core.neg({reader})\n}}\n"
        )
    };
    let before = program("total", &inside, "?");
    let out = json!({ "from": "@7.result", "to": "y.x", "through": "last" });
    let after = program("total, sum2", &["sum = core.add(t, a)", "next t = sum", "last sum"], "sum2");
    writes(&before, "wire.connect", out, &after, "sum2");
    refuses(&before, "wire.connect", json!({ "from": "@7.result", "to": "y.x" }), "wire.out_of_scope");
    let collected = program("total, sum2", &["sum = core.add(t, a)", "next t = sum", "collect sum"], "?");
    writes(&before, "structure.add_collect", json!({ "structure": "total", "value": "@7.result" }), &collected, "sum2");
    let open = with(&looping(&["sum = core.add(t, a)", "next t = sum"]), &["wire sum -> ? at (200, 120)"]);
    writes(&looping(&inside), "wire.leave", json!({ "from": "@7.result", "at": [200, 120] }), &open, "sum");
}

/// The condition of an `until`, and the array of a clause, from the same name.
#[test]
fn the_value_of_a_next_is_a_condition_or_goes_through_a_loop() {
    let found = |lines: &str| {
        format!("labcraft 1\n\nuse core\n\nfn h(xs: [f64]) -> (over: bool) {{\n    over = for x in xs, carry b = false {{\n{lines}    }}\n}}\n")
    };
    let after = found("        gt = core.gt(x, 1.0)\n        next b = gt\n        until gt\n");
    let until = json!({ "structure": "over", "value": "@7.result" });
    writes(&found("        next b = core.gt(x, 1.0)\n"), "structure.add_until", until, &after, "gt");
    let nested = |first: &str, clause: &str, last: &str| {
        format!(
            "labcraft 1\n\nuse array\n\nfn h(xs: [f64]) -> (ys: [f64], z: f64) {{\n    ys, z = for i in 0..3, carry k = xs {{\n{first}        \
             w = for j in 0..2{clause} {{\n            last 1.0\n        }}\n{last}        last w\n    }}\n}}\n"
        )
    };
    let before = nested("", "", "        next k = array.reverse(k)\n");
    let clause = json!({ "structure": "w", "over": "@10.array", "name": "each" });
    let after = nested("        array2 = array.reverse(k)\n", ", each in array2", "        next k = array2\n");
    writes(&before, "structure.add_clause", clause, &after, "array2");
}

/// Its own `next` is wired already: over it, `replace` changes nothing, and names nothing.
#[test]
fn the_output_that_gives_a_next_is_wired_to_it_already() {
    let before = looping(&["next t = core.add(t, a)"]);
    refuses(&before, "wire.connect", json!({ "from": "@7.result", "to": "total.next.t" }), "wire.occupied");
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", before.as_str());
    ok(&mut session, "wire.connect", json!({ "file": "h.lcf", "from": "@7.result", "to": "total.next.t", "replace": true }));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
}

/// `next t = n` makes no value: `n` is the name of what it reads.
#[test]
fn a_line_that_only_passes_a_value_to_a_next_has_no_output() {
    let body = looping(&["n = core.add(t, a)", "twice = core.mul(?, 2.0)", "next t = n"]);
    refuses(&body, "wire.connect", json!({ "from": "@9.value", "to": "twice.a" }), "edit.unknown");
}

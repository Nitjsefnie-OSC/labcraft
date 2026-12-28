//! `node.reframe` (commands.md 6.7, visual notation 2.4, #208). Each expected text is written by hand from the rule of
//! commands.md 6.7 ("What crosses the edges", "Out of an arm", `through`), N-14 for the names, notation 2.4 for a value
//! bound to an output of the function, and spec 5.2 for the order of the lines (by name among those ready; `collect` and
//! `last` after the others in a loop body). The cases are those of the sheet of the owner (2026-11-25): A, B, C, D.

use std::collections::{BTreeMap, HashSet};

use super::{FILE, gives, refused, run, text};
use crate::{Op, Passage, Point, StructureKind, Through, Within};

fn reframe(nodes: &[&str], inside: Option<&str>, arm: Option<&str>) -> Op {
    Op::NodeReframe {
        file: super::FILE.to_owned(),
        nodes: nodes.iter().map(|node| (*node).to_owned()).collect(),
        within: Within { inside: inside.map(str::to_owned), arm: arm.map(str::to_owned) },
        at: None,
        through: BTreeMap::new(),
    }
}

fn with_through(op: Op, pairs: &[(&str, Through)]) -> Op {
    match op {
        Op::NodeReframe { file, nodes, within, at, .. } => {
            Op::NodeReframe { file, nodes, within, at, through: pairs.iter().map(|(name, through)| ((*name).to_owned(), through.clone())).collect() }
        }
        other => other,
    }
}

fn with_at(op: Op, at: Point) -> Op {
    match op {
        Op::NodeReframe { file, nodes, within, through, .. } => Op::NodeReframe { file, nodes, within, at: Some(at), through },
        other => other,
    }
}

/// Commands.md 6.7 and spec 11: `w` and the node `t` that reads it leave the arm, and the wire between them keeps its route, counted 8 further
/// each way as `w` goes from (40, 80) to (48, 88). The node of the other arm is named `t` too, so the one moved gets a label, which that
/// route follows.
#[test]
fn a_route_between_nodes_moved_follows_the_label_of_its_end() {
    let before = "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    y = match c {\n        true => {\n            w = core.abs(x)\n            t = core.add(w, 1)\n            yield t\n        }\n        false => {\n            u = core.abs(x)\n            t = core.mul(u, 2)\n            yield t\n        }\n    }\n}\n\nlayout {\n    node w at (40, 80)\n    wire w -> t.a via (104, 96)\n}\n";
    let after = "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    w = core.abs(x)\n    #t: t = core.add(w, 1)\n    y = match c {\n        true => yield t\n        false => {\n            u = core.abs(x)\n            t = core.mul(u, 2)\n            yield t\n        }\n    }\n}\n\nlayout {\n    node w at (48, 88)\n    wire w -> #t.a via (112, 104)\n}\n";
    gives(before, with_at(reframe(&["w", "@9"], None, None), Point { x: 48, y: 88 }), after);
}

const ARM: &str = "use core

fn f(x: f64, on: bool) -> (y: f64) {
    o = core.mul(x, 2)
    y = match on {
        true => {
            s = core.add(x, o)
            yield s
        }
        false => yield x
    }
}
";

/// Case A: what the node reads enters by the edge; nothing else changes.
#[test]
fn a_node_moved_into_an_arm_reads_what_enters_it() {
    let edited = gives(
        ARM,
        reframe(&["o"], Some("y"), Some("true")),
        "use core

fn f(x: f64, on: bool) -> (y: f64) {
    y = match on {
        true => {
            o = core.mul(x, 2)
            s = core.add(x, o)
            yield s
        }
        false => yield x
    }
}
",
    );
    assert_eq!(edited.lists.get("nodes"), Some(&vec!["o".to_owned()]));
    assert_eq!(edited.lists.get("outputs"), Some(&Vec::new()));
}

/// With `at`, the node is fixed at the grid point nearest `at`, in its new frame (notation 2.4).
#[test]
fn a_node_moved_with_at_is_fixed_on_the_grid_of_its_new_frame() {
    let before = format!("{ARM}\nlayout {{\n    node o at (40, 80)\n}}\n");
    gives(
        &before,
        with_at(reframe(&["o"], Some("y"), Some("true")), Point { x: 100, y: 50 }),
        "use core

fn f(x: f64, on: bool) -> (y: f64) {
    y = match on {
        true => {
            o = core.mul(x, 2)
            s = core.add(x, o)
            yield s
        }
        false => yield x
    }
}

layout {
    node o at (104, 48)
}
",
    );
}

const READ_OUTSIDE: &str = "use core

fn f(x: f64, on: bool) -> (y: f64, z: f64) {
    o = core.mul(x, 2)
    y = match on {
        true => {
            s = core.add(x, o)
            yield s
        }
        false => yield x
    }
    z = core.add(y, o)
}
";

/// Case B: a value read outside leaves by an output of the `match`, which keeps its name; inside, a suffix; the other arm
/// yields a hole.
#[test]
fn a_value_moved_into_an_arm_and_read_outside_leaves_by_an_output() {
    let edited = gives(
        READ_OUTSIDE,
        reframe(&["o"], Some("y"), Some("true")),
        "use core

fn f(x: f64, on: bool) -> (y: f64, z: f64) {
    y, o = match on {
        true => {
            o2 = core.mul(x, 2)
            s = core.add(x, o2)
            yield (s, o2)
        }
        false => yield (x, ?)
    }
    z = core.add(y, o)
}
",
    );
    assert_eq!(edited.lists.get("outputs"), Some(&vec!["o".to_owned()]));
    assert!(edited.renamed.iter().any(|renamed| renamed.from == "o" && renamed.to == "o2"), "{:?}", edited.renamed);
}

/// An error category is no value (R-1): inside the arm the value takes a suffix with its readers, and `power.overload` stays.
#[test]
fn a_value_moved_into_an_arm_leaves_the_category_of_its_name() {
    gives(
        "use core
use errors

fn f(x: f64, on: bool) -> (made: error, y: f64, z: f64) {
    power = core.mul(x, 2)
    made, y = match on {
        true => {
            e = errors.make(power.overload)
            s = core.add(x, power)
            yield (e, s)
        }
        false => yield (none, x)
    }
    z = core.add(y, power)
}
",
        reframe(&["power"], Some("made"), Some("true")),
        "use core
use errors

fn f(x: f64, on: bool) -> (made: error, y: f64, z: f64) {
    made, y, power = match on {
        true => {
            e = errors.make(power.overload)
            power2 = core.mul(x, 2)
            s = core.add(x, power2)
            yield (e, s, power2)
        }
        false => yield (none, x, ?)
    }
    z = core.add(y, power)
}
",
    );
}

/// Case D: inside the arm, `z` would read `y`, the output of its own structure.
#[test]
fn a_node_moved_into_the_structure_whose_output_it_reads_is_a_cycle() {
    let error = refused(READ_OUTSIDE, reframe(&["z"], Some("y"), Some("true")), "wire.cycle");
    assert!(error.message.contains("its own output"), "{}", error.message);
}

const LOOP: &str = "use core

fn f(xs: [f64], g: f64) -> (t: [f64], p: f64) {
    p = core.mul(g, 2)
    t = for x in xs {
        s = core.mul(x, g)
        collect s
    }
}
";

/// Case C: a value bound to an output of the function leaves the loop as `through` says, a `last`; inside, it takes the
/// name of its node (`product` for `core.mul`, N-14 and notation 2.4).
#[test]
fn a_value_moved_into_a_loop_and_read_outside_leaves_as_through_says() {
    gives(
        LOOP,
        with_through(reframe(&["p"], Some("t"), None), &[("p", Through::All(Passage::Last))]),
        "use core

fn f(xs: [f64], g: f64) -> (t: [f64], p: f64) {
    t, p = for x in xs {
        product = core.mul(g, 2)
        s = core.mul(x, g)
        collect s
        last product
    }
}
",
    );
}

/// Without `through`, a value that would leave a loop is refused, as a wire out of a loop is.
#[test]
fn a_value_that_would_leave_a_loop_needs_through() {
    refused(LOOP, reframe(&["p"], Some("t"), None), "wire.out_of_scope");
}

/// Out of an arm, a node that reads a value of the arm: that value leaves by an output, the arm yielding it.
#[test]
fn a_node_moved_out_of_an_arm_takes_out_what_it_reads_there() {
    gives(
        "use core

fn f(x: f64, on: bool) -> (y: f64) {
    y = match on {
        true => {
            a = core.mul(x, 2)
            b = core.add(a, 1)
            yield a
        }
        false => yield x
    }
}
",
        reframe(&["b"], None, None),
        "use core

fn f(x: f64, on: bool) -> (y: f64) {
    y, a = match on {
        true => {
            a2 = core.mul(x, 2)
            yield (a2, a2)
        }
        false => yield (x, ?)
    }
    b = core.add(a, 1)
}
",
    );
}

/// Out of an arm, a node whose value the arm yields and that reads a value of the arm: the structure would read its own
/// output.
#[test]
fn a_node_moved_out_of_an_arm_that_yields_it_is_a_cycle_when_it_reads_the_arm() {
    refused(
        "use core

fn f(x: f64, on: bool) -> (y: f64) {
    y = match on {
        true => {
            a = core.mul(x, 2)
            b = core.add(a, 1)
            yield b
        }
        false => yield x
    }
}
",
        reframe(&["b"], None, None),
        "wire.cycle",
    );
}

/// Spec 5.2 orders the lines from the syntax alone, so `[A]` reads `A` and `[V]` reads `V`, though they are units (R-5). In one
/// body, `A` and `V` would wait for one another, and the body would have no canonical order.
#[test]
fn a_node_moved_beside_one_that_waits_for_it_by_a_unit_alone_is_a_cycle() {
    let error = refused(
        "use core

fn f(raw: f64, ok: bool) -> (y: f64) {
    A = core.with_unit(raw, [V])
    m = match ok {
        true => {
            V = core.with_unit(raw, [A])
            r = core.unitless(V, [A])
            yield r
        }
        false => yield raw
    }
    p = core.unitless(A, [V])
    y = core.add(m, p)
}
",
        reframe(&["V"], None, None),
        "wire.cycle",
    );
    assert_eq!(error.parameter, None);
}

/// A name bound in a sub-body hides the outer one (R-3): the `a` that the line `V` reads is its own, so `V` does not wait for
/// the line `a` beside it, and naming the unit `V` in the node moved closes no cycle.
#[test]
fn a_node_moved_beside_a_body_that_hides_a_name_it_waits_for_moves() {
    gives(
        "use core

fn f(raw: f64 = 2.0, xs: [f64] = [1.0, 2.0], flag: bool = true) -> (o: f64, y: f64) {
    o = for x in xs {
        V = for z in xs {
            a = core.abs(z)
            last a
        }
        a = core.with_unit(V, [V])
        b = core.unitless(a, [V])
        last b
    }
    y = match flag {
        true => {
            s = core.with_unit(raw, [V])
            t = core.unitless(s, [V])
            yield t
        }
        false => yield raw
    }
}
",
        reframe(&["s"], None, None),
        "use core

fn f(raw: f64 = 2.0, xs: [f64] = [1.0, 2.0], flag: bool = true) -> (o: f64, y: f64) {
    o = for x in xs {
        V = for z in xs {
            a = core.abs(z)
            last a
        }
        a = core.with_unit(V, [V])
        b = core.unitless(a, [V])
        last b
    }
    s = core.with_unit(raw, [V])
    y = match flag {
        true => {
            t = core.unitless(s, [V])
            yield t
        }
        false => yield raw
    }
}
",
    );
}

/// A line waits for the others alone (spec 5.2): `V` names itself by its unit, and moves.
#[test]
fn a_node_that_has_the_name_of_its_unit_moves() {
    gives(
        "use core

fn f(raw: f64, ok: bool) -> (y: f64) {
    V = core.with_unit(raw, [V])
    y = match ok {
        true => {
            s = core.unitless(V, [V])
            yield s
        }
        false => yield raw
    }
}
",
        reframe(&["V"], Some("y"), Some("true")),
        "use core

fn f(raw: f64, ok: bool) -> (y: f64) {
    y = match ok {
        true => {
            V = core.with_unit(raw, [V])
            s = core.unitless(V, [V])
            yield s
        }
        false => yield raw
    }
}
",
    );
}

/// A name of the new frame that hides what the node reads (R-3).
#[test]
fn a_node_moved_where_a_carry_hides_what_it_reads_is_refused() {
    let error = refused(
        "use core

fn f(x: f64, e: f64) -> (y: f64, w: f64) {
    w = core.add(x, e)
    y = loop carry e = 0.0 {
        n = core.add(e, 1)
        next e = n
        until ?
    }
}
",
        with_through(reframe(&["w"], Some("y"), None), &[("w", Through::All(Passage::Last))]),
        "wire.out_of_scope",
    );
    assert!(error.message.contains("R-3"), "{}", error.message);
}

/// A value of the same name in the new frame.
#[test]
fn a_node_moved_where_its_name_is_taken_is_refused() {
    refused(
        "use core

fn f(x: f64, on: bool) -> (y: f64, z: f64) {
    o = core.mul(x, 2)
    y = match on {
        true => {
            o = core.add(x, 1)
            yield o
        }
        false => yield x
    }
    z = core.add(o, 1)
}
",
        // The outer `o`, by its line: `labcraft 1`, a blank line, `use core`, a blank line, `fn f`, then it.
        reframe(&["@6"], Some("y"), Some("true")),
        "name.taken",
    );
}

/// The parameters: nodes of one frame, no structure among them, another frame than theirs, `through` for a loop left.
#[test]
fn node_reframe_refuses_what_it_does_not_do() {
    let parameter = |op: Op| refused(ARM, op, "params.invalid").parameter;
    assert_eq!(parameter(reframe(&[], Some("y"), None)), Some("nodes"), "no node");
    assert_eq!(parameter(reframe(&["o", "s"], Some("y"), None)), Some("nodes"), "two frames");
    assert_eq!(parameter(reframe(&["y"], None, None)), Some("nodes"), "a structure");
    assert_eq!(parameter(reframe(&["s"], Some("y"), Some("true"))), Some("inside"), "its own frame");
    let through = with_through(reframe(&["o"], Some("y"), Some("true")), &[("o", Through::All(Passage::Last))]);
    assert_eq!(parameter(through), Some("through"), "no loop left");
    assert_eq!(parameter(reframe(&["o"], Some("o"), None)), Some("inside"), "not a structure");
    refused(ARM, reframe(&["o"], Some("y"), Some("maybe")), "edit.unknown");
}

/// An order wire from a value moved into an arm, to a node that stays outside it, would cross the edge (R-17): refused,
/// and the value is not taken out instead. When that node reads the value as an argument too, the value leaves the arm for the argument
/// alone: the order wire still would cross the edge.
#[test]
fn a_node_moved_away_from_what_waits_for_it_is_refused() {
    let waits = "use core

fn f(x: f64, on: bool) -> (y: f64, z: f64) {
    a = core.mul(x, 2)
    y = match on {
        true => yield x
        false => yield x
    }
    z = core.neg(x, after: a)
}
";
    for before in [waits, &waits.replace("core.neg(x, after: a)", "core.add(a, 1, after: a)")] {
        let error = refused(before, reframe(&["a"], Some("y"), Some("true")), "wire.out_of_scope");
        assert!(error.message.contains("R-17"), "{}", error.message);
    }
}

/// Places far apart that the file gives (a hostile file): the second node would go past the bounds of a coordinate
/// (spec 11), which is refused as for `at`, and nothing overflows.
#[test]
fn nodes_moved_with_at_stay_within_the_bounds_of_a_coordinate() {
    let before = "use core

fn f(x: f64, on: bool) -> (y: f64) {
    o = core.mul(x, 2)
    p = core.add(x, 1)
    y = match on {
        true => {
            s = core.add(o, p)
            yield s
        }
        false => yield x
    }
}

layout {
    node o at (9223372036854775807, 0)
    node p at (-9223372036854775807, 0)
}
";
    let error = refused(before, with_at(reframe(&["o", "p"], Some("y"), Some("true")), Point { x: 0, y: 0 }), "params.invalid");
    assert_eq!(error.parameter, Some("at"), "{error:?}");
}

/// The view a node is shown in stays (spec 11, "View of a node"): without `at`, its entry keeps only the view.
#[test]
fn a_node_moved_keeps_its_view() {
    let before = format!("{ARM}\nlayout {{\n    node o at (40, 80) view standard\n}}\n");
    gives(
        &before,
        reframe(&["o"], Some("y"), Some("true")),
        "use core

fn f(x: f64, on: bool) -> (y: f64) {
    y = match on {
        true => {
            o = core.mul(x, 2)
            s = core.add(x, o)
            yield s
        }
        false => yield x
    }
}

layout {
    node o view standard
}
",
    );
}

/// Commands.md 6.7 and spec 11: with `at`, a constant keeps its size, whether the entries of the structure that it enters or leaves stay (`on`)
/// or go (`x`, which `n` alone reads inside).
#[test]
fn a_constant_moved_with_at_keeps_its_size_beside_the_routes_of_a_structure() {
    let program = |outside: &str, arm: &str, entries: &str| {
        format!(
            "use core\n\nfn h(x: f64, on: bool) -> (y: f64) {{\n{outside}    y = match on {{\n        true => {arm}\n        false => yield 2.0\n    }}\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    let at = Point { x: 40, y: 120 };
    let (before, after) = ("    node k at (16, 200) size (96, 48)\n", "    node k at (40, 120) size (96, 48)\n");
    let (stays, goes) = ("    wire on -> y via (8, 8)\n", "    wire x -> y.x via (8, 8)\n");
    let k_inside = "{\n            k = \"text\"\n            yield 1.0\n        }";
    let both_inside = "{\n            k = \"text\"\n            n = core.abs(x)\n            yield 1.0\n        }";
    each_gives(vec![
        (
            "into the structure",
            program("    k = \"text\"\n", "yield 1.0", &format!("{before}{stays}")),
            with_at(reframe(&["k"], Some("y"), Some("true")), at),
            program("", k_inside, &format!("{after}{stays}")),
        ),
        (
            "out of it, with the last reader of a value",
            program("", both_inside, &format!("{before}{goes}")),
            with_at(reframe(&["k", "n"], None, None), at),
            program("    k = \"text\"\n    n = core.abs(x)\n", "yield 1.0", after),
        ),
    ]);
}

/// Spec 11: `e = 2.5` gives the output `e` a constant, which makes no node (R-4), so `node e` is the entry of the constant of the arm. The
/// constant takes a label as it moves, since two lines have its name (commands.md 9.2): no `node e` stays, which would name nothing (`LC5004`),
/// and with `at` the size goes along.
#[test]
fn a_constant_that_has_the_name_of_an_output_leaves_no_entry_behind() {
    let program = |first: &str, second: &str, layout: &str| {
        format!(
            "fn p(ok: bool) -> (e: f64) {{\n    _ = match ok {{\n        true => {{\n{first}        }}\n        false => {{\n{second}        }}\n    }}\n    \
             e = 2.5\n}}\n{layout}"
        )
    };
    let before = program("            e = \"text\"\n", "", "\nlayout {\n    node e at (40, 80) size (96, 48)\n}\n");
    let after = |layout: &str| program("", "            #e: e = \"text\"\n", layout);
    let into_the_other_arm = || reframe(&["@6"], Some("@4"), Some("false"));
    each_gives(vec![
        ("without a place", before.clone(), into_the_other_arm(), after("")),
        (
            "with a place",
            before,
            with_at(into_the_other_arm(), Point { x: 48, y: 120 }),
            after("\nlayout {\n    node #e at (48, 120) size (96, 48)\n}\n"),
        ),
    ]);
}

/// In the body of the function, a line named as an output gives that output (R-2): a value of that name moved there would
/// wire the output, which only a wire does (notation 2.4), so the move is refused, as `value.rename` refuses that name.
#[test]
fn a_value_named_as_an_output_is_not_moved_into_the_body_of_the_function() {
    refused(
        "use core

fn f(x: f64, on: bool) -> (y: f64, z: f64) {
    y = match on {
        true => {
            z = core.mul(x, 2)
            s = core.add(z, 1)
            yield s
        }
        false => yield x
    }
}
",
        reframe(&["z"], None, None),
        "name.taken",
    );
}

/// The notifier of an arm of an `events`, moved into another arm of it while a node outside reads it too: the value leaves
/// the arm by an output of the structure, which reads it by its source, though no operand holds it (spec 6.5), so it would
/// read what it gives, as the canvas says (`soak_bench`, 0.7.0).
#[test]
fn a_notifier_moved_into_the_events_that_waits_on_it_is_a_cycle() {
    refused(
        "use notifier

fn f() -> (y: bool, z: bool) {
    quit = notifier.new(initial: false)
    z = notifier.latest(quit)
    y = events {
        quit(q) => yield q
        stop => yield true
    }
}

panel {
    control stop: button
}
",
        reframe(&["quit"], Some("y"), Some("stop")),
        "wire.cycle",
    );
}

/// The same in the `events` of a loop, as the HMI of `soak_bench` is: the value leaves the arm, then the loop by a `last`,
/// so the loop would give what its `events` waits on.
#[test]
fn a_notifier_moved_into_the_events_of_a_loop_that_waits_on_it_is_a_cycle() {
    refused(
        "use core
use notifier

fn f() -> (y: bool, z: bool) {
    quit = notifier.new(initial: false)
    z = notifier.latest(quit)
    y = loop carry k = 0 {
        halt = events {
            quit(q) => yield q
            stop => yield true
        }
        next k = core.add(k, 1)
        until halt
    }
}

panel {
    control stop: button
}
",
        with_through(reframe(&["quit"], Some("halt"), Some("stop")), &[("quit", Through::All(Passage::Last))]),
        "wire.cycle",
    );
}

/// The same move with no other reader outside (#665): the source of the arm reads the notifier in the frame of the
/// `events`, so the value leaves the arm by an output of the structure as for another reader, and the structure would wait
/// on what it gives. Accepted, the source would name a value of its own arm, which the frame does not see (`LC2010`).
#[test]
fn a_notifier_that_only_its_events_reads_moved_into_it_is_a_cycle() {
    refused(
        "use notifier

fn f() -> (y: bool) {
    quit = notifier.new(initial: false)
    y = events {
        quit(q) => yield q
        stop => yield true
    }
}

panel {
    control stop: button
}
",
        reframe(&["quit"], Some("y"), Some("stop")),
        "wire.cycle",
    );
}

/// A value moved into the loop of an `events` and named as the notifier that an arm waits on: it would hide that notifier
/// from the source (R-3), as from a node that reads it there (#665).
#[test]
fn a_node_moved_where_it_hides_the_source_of_an_arm_is_refused() {
    let error = refused(
        "use core
use notifier

fn f(on: bool) -> (y: i64, h: bool, z: i64) {
    quit = notifier.new(initial: false)
    y, h = loop carry k = 0 {
        halt = events {
            quit(q) => yield q
            stop => yield true
        }
        next k = core.add(k, 1)
        last halt
        until halt
    }
    z = match on {
        true => {
            quit = core.add(1, 2)
            yield 0
        }
        false => yield 1
    }
}

panel {
    control stop: button
}
",
        // The inner `quit`, by its line: `labcraft 1`, a blank line, two `use`, a blank line, `fn f`, twelve lines, then it.
        reframe(&["@19"], Some("y"), None),
        "wire.out_of_scope",
    );
    assert!(error.message.contains("hide `quit`"), "{}", error.message);
}

/// A notifier moved into a loop beside the `events` that waits on it: the source reads it from outside the loop, so it
/// leaves the loop as `through` says, as for a node that reads it there (#665).
#[test]
fn a_notifier_moved_away_from_its_events_leaves_by_through() {
    let before = "use core
use notifier

fn f() -> (y: bool, n: i64) {
    quit = notifier.new(initial: false)
    n = loop carry k = 0 {
        next k = core.add(k, 1)
        until true
    }
    y = events {
        quit(q) => yield q
        stop => yield true
    }
}

panel {
    control stop: button
}
";
    refused(before, reframe(&["quit"], Some("n"), None), "wire.out_of_scope");
    gives(
        before,
        with_through(reframe(&["quit"], Some("n"), None), &[("quit", Through::All(Passage::Last))]),
        "use core
use notifier

fn f() -> (y: bool, n: i64) {
    n, quit = loop carry k = 0 {
        quit2 = notifier.new(initial: false)
        next k = core.add(k, 1)
        last quit2
        until true
    }
    y = events {
        quit(q) => yield q
        stop => yield true
    }
}

panel {
    control stop: button
}
",
    );
}

/// A notifier made inside the loop and named as the one outside, which it hides (R-3): its `events` waits on the one inside,
/// so the loop does not read what it gives, and a structure made around it is no cycle.
#[test]
fn a_source_that_names_a_value_of_its_own_body_is_no_cycle() {
    let before = super::text(
        "use core
use notifier

fn f() -> (y: bool, z: bool) {
    y, quit = loop carry k = 0 {
        quit = notifier.new(initial: false)
        halt = events {
            quit(q) => yield q
            stop => yield true
        }
        next k = core.add(k, 1)
        last quit
        until halt
    }
    z = notifier.latest(quit)
}

panel {
    control stop: button
}
",
    );
    let surround = Op::StructureSurround {
        file: super::FILE.to_owned(),
        kind: StructureKind::Loop,
        nodes: vec!["y".to_owned()],
        selector: None,
        over: None,
        arm: None,
        within: Within::default(),
        at: None,
        size: None,
    };
    if let Err(error) = super::run(&before, surround) {
        panic!("{error:?}");
    }
}

/// Spec R-2: the `events` in the other arm waits on the input `quit`, not on the notifier moved, which gives the output of that name, so the
/// `match` does not read what it gives. The output leaves the arm by the `match`, the other arm yielding a hole. Inside, the notifier is
/// named `value`, since the judge of these tests does not know the outputs of `notifier.new`.
#[test]
fn a_notifier_moved_beside_an_events_that_waits_on_the_input_of_its_name_is_no_cycle() {
    gives(
        "use notifier

fn f(quit: notifier<bool>, ok: bool) -> (quit: notifier<bool>, y: bool) {
    quit = notifier.new(initial: false)
    y = match ok {
        true => yield true
        false => {
            h = events {
                quit(q) => yield q
            }
            yield h
        }
    }
}
",
        reframe(&["quit"], Some("y"), Some("true")),
        "use notifier

fn f(quit: notifier<bool>, ok: bool) -> (quit: notifier<bool>, y: bool) {
    y, quit = match ok {
        true => {
            value = notifier.new(initial: false)
            yield (true, value)
        }
        false => {
            h = events {
                quit(q) => yield q
            }
            yield (h, ?)
        }
    }
}
",
    );
}

/// Spec R-2: the line `v` gives the output `v`, and whatever reads `v` reads the input, wherever the line goes. Moved, the line takes the name
/// of its node (notation 2.4), and the nodes read the input still: the node moved itself, those of its new frame, and those that wait for `v`
/// in an `after:`. The entries of the node moved follow its name, and the routes from the input to the nodes that stay are kept (spec 11).
#[test]
fn a_node_that_gives_the_output_of_an_input_moves_and_each_node_reads_the_input() {
    let into_y = |nodes: &[&str]| reframe(nodes, Some("y"), Some("true"));
    let mut wrong = Vec::new();
    for (case, before, op, after) in [
        (
            "a node of the new frame reads the input",
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, y: f64) {\n    v = core.abs(x)\n    y = match ok {\n        true => {\n            a = core.add(v, 1)\n            yield a\n        }\n        false => yield v\n    }\n}\n",
            into_y(&["v"]),
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, y: f64) {\n    y, v = match ok {\n        true => {\n            a = core.add(v, 1)\n            abs = core.abs(x)\n            yield (a, abs)\n        }\n        false => yield (v, ?)\n    }\n}\n",
        ),
        (
            "the node moved reads the input, in a loop",
            "use core\n\nfn f(xs: [f64], v: f64) -> (t: [f64], v: f64) {\n    t = for x in xs {\n        s = core.mul(x, v)\n        collect s\n    }\n    v = core.add(v, 1)\n}\n",
            with_through(reframe(&["v"], Some("t"), None), &[("v", Through::All(Passage::Last))]),
            "use core\n\nfn f(xs: [f64], v: f64) -> (t: [f64], v: f64) {\n    t, v = for x in xs {\n        s = core.mul(x, v)\n        sum = core.add(v, 1)\n        collect s\n        last sum\n    }\n}\n",
        ),
        (
            "nodes wait for the input",
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, w: f64, y: f64, z: f64) {\n    v = core.abs(x)\n    w = core.add(x, 2, after: v)\n    y = match ok {\n        true => yield x\n        false => yield 0.0\n    }\n    z = core.add(x, 1, after: v)\n}\n",
            into_y(&["v", "w"]),
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, w: f64, y: f64, z: f64) {\n    y, v, w = match ok {\n        true => {\n            abs = core.abs(x)\n            sum = core.add(x, 2, after: v)\n            yield (x, abs, sum)\n        }\n        false => yield (0.0, ?, ?)\n    }\n    z = core.add(x, 1, after: v)\n}\n",
        ),
        (
            "the error chain",
            "use visa\n\nfn f(s: visa.Session, x: f64, ok: bool, err: error) -> (y: f64, err: error) {\n    err = visa.close(s, err: err)\n    y = match ok {\n        true => yield x\n        false => yield 0.0\n    }\n}\n",
            into_y(&["err"]),
            "use visa\n\nfn f(s: visa.Session, x: f64, ok: bool, err: error) -> (y: f64, err: error) {\n    y, err = match ok {\n        true => {\n            value = visa.close(s, err: err)\n            yield (x, value)\n        }\n        false => yield (0.0, ?)\n    }\n}\n",
        ),
        (
            "two outputs of inputs",
            "use core\n\nfn f(u: f64, v: f64, ok: bool) -> (u: f64, v: f64, y: f64) {\n    u = core.add(v, 1)\n    v = core.add(u, 2)\n    y = match ok {\n        true => yield u\n        false => yield v\n    }\n}\n",
            into_y(&["u", "v"]),
            "use core\n\nfn f(u: f64, v: f64, ok: bool) -> (u: f64, v: f64, y: f64) {\n    y, u, v = match ok {\n        true => {\n            sum = core.add(v, 1)\n            sum2 = core.add(u, 2)\n            yield (u, sum, sum2)\n        }\n        false => yield (v, ?, ?)\n    }\n}\n",
        ),
        (
            "a label of the name",
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, y: f64) {\n    #v: v = core.add(v, 1)\n    y = match ok {\n        true => yield x\n        false => yield 0.0\n    }\n}\n\nlayout {\n    node #v at (40, 80) view standard\n}\n",
            into_y(&["#v"]),
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, y: f64) {\n    y, v = match ok {\n        true => {\n            #v: sum = core.add(v, 1)\n            yield (x, sum)\n        }\n        false => yield (0.0, ?)\n    }\n}\n\nlayout {\n    node #v view standard\n}\n",
        ),
        (
            "a route between two nodes moved with `at`",
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, y: f64) {\n    a = core.abs(x)\n    v = core.add(v, a)\n    y = match ok {\n        true => yield x\n        false => yield 0.0\n    }\n}\n\nlayout {\n    node a at (40, 80)\n    node v at (160, 80)\n    wire a -> v.b via (120, 96)\n    wire v -> v.a via (24, 96)\n}\n",
            with_at(into_y(&["a", "v"]), Point { x: 48, y: 88 }),
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, y: f64) {\n    y, v = match ok {\n        true => {\n            a = core.abs(x)\n            sum = core.add(v, a)\n            yield (x, sum)\n        }\n        false => yield (0.0, ?)\n    }\n}\n\nlayout {\n    node a at (48, 88)\n    node sum at (168, 88)\n    wire a -> sum.b via (128, 104)\n}\n",
        ),
        (
            "the entries of layout",
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, w: f64, y: f64) {\n    v = core.add(v, 1)\n    w = core.abs(v)\n    y = match ok {\n        true => {\n            a = core.mul(v, 2)\n            yield a\n        }\n        false => yield x\n    }\n}\n\nlayout {\n    node v at (40, 80) view standard\n    wire v -> a via (24, 40)\n    wire v -> v via (24, 96)\n    wire v -> w via (24, 160)\n}\n",
            into_y(&["v"]),
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, w: f64, y: f64) {\n    w = core.abs(v)\n    y, v = match ok {\n        true => {\n            a = core.mul(v, 2)\n            sum = core.add(v, 1)\n            yield (a, sum)\n        }\n        false => yield (x, ?)\n    }\n}\n\nlayout {\n    node sum view standard\n    wire v -> a via (24, 40)\n    wire v -> w via (24, 160)\n}\n",
        ),
    ] {
        match run(&text(before), op) {
            Ok(edited) if edited.texts.get(FILE) == Some(&text(after)) => {}
            other => wrong.push(format!("{case}: {other:?}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Spec R-3: another line `v`, in a body around the new frame, hides the input `v`, and the node moved would read that line. In the new frame
/// itself, that line has the name of the value moved.
#[test]
fn a_node_that_gives_the_output_of_an_input_does_not_move_where_a_line_hides_the_input() {
    let program = |arm: &str| {
        format!(
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, y: f64) {{\n    v = core.add(v, 1)\n    y = match ok {{\n        true => {{\n            v = core.abs(x)\n{arm}        }}\n        false => yield x\n    }}\n}}\n"
        )
    };
    let around = program(
        "            t = match ok {\n                true => yield v\n                false => yield x\n            }\n            yield t\n",
    );
    // The outer `v`, by its line: `labcraft 1`, a blank line, `use core`, a blank line, `fn f`, then it.
    let error = refused(&around, reframe(&["@6"], Some("t"), Some("true")), "wire.out_of_scope");
    assert!(error.message.contains("names another value (R-3)"), "{}", error.message);
    refused(&program("            yield v\n"), reframe(&["@6"], Some("y"), Some("true")), "name.taken");
}

/// Commands.md 6.7: the node moved keeps the name of its value. The line `v` gives no output, so the input `v` makes it a value defined twice
/// (R-3), an error that the move takes away: in the arm, the line hides the input.
#[test]
fn a_node_that_has_the_name_of_an_input_alone_keeps_it() {
    let program = |line: &str, arm: &str| {
        format!(
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (y: f64) {{\n{line}    y = match ok {{\n        true => {arm}\n        false => yield 0.0\n    }}\n}}\n"
        )
    };
    let before = program("    v = core.abs(x)\n", "yield x");
    let after = program("", "{\n            v = core.abs(x)\n            yield x\n        }");
    gives(&before, reframe(&["v"], Some("y"), Some("true")), &after);
}

/// Spec R-3: in the arm, the node `w` reads the line `v`, which hides the input `v`. Moved out of that arm, or into the arm of another
/// structure, it reads that value still, which leaves by an output of a name of its own, since the input has the name `v`.
#[test]
fn a_node_moved_away_from_a_line_that_hides_an_input_reads_that_line() {
    let program = |arm: &str, output: &str, given: &str, z: &str, w: &str| {
        format!(
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (y: f64, z: f64) {{\n    y{output} = match ok {{\n        true => {{\n{arm}        }}\n        false => yield {given}\n    }}\n{w}    z = match ok {{\n        true => {z}\n        false => yield x\n    }}\n}}\n"
        )
    };
    let before = program("            v = core.abs(x)\n            w = core.add(v, 1)\n            yield v\n", "", "x", "yield v", "");
    let left = "            v2 = core.abs(x)\n            yield (v2, v2)\n";
    let w = "w = core.add(v2_2, 1)\n";
    gives(&before, reframe(&["w"], None, None), &program(left, ", v2_2", "(x, ?)", "yield v", &format!("    {w}")));
    let in_the_other = format!("{{\n            {w}            yield v\n        }}");
    gives(&before, reframe(&["w"], Some("z"), Some("true")), &program(left, ", v2_2", "(x, ?)", &in_the_other, ""));
}

/// The notifier moved into the loop whose `events` waits on it: inside, it takes a name of its own (N-14), which the source
/// of the arm takes too, since the frame of the `events` sees it (spec 6.5); outside, the loop gives it by its `last`.
#[test]
fn a_notifier_moved_into_the_loop_of_its_events_is_renamed_in_its_source() {
    gives(
        "use core
use notifier

fn f() -> (y: bool, z: bool) {
    quit = notifier.new(initial: false)
    z = notifier.latest(quit)
    y = loop carry k = 0 {
        halt = events {
            quit(q) => yield q
            stop => yield true
        }
        next k = core.add(k, 1)
        until halt
    }
}

panel {
    control stop: button
}
",
        with_through(reframe(&["quit"], Some("y"), None), &[("quit", Through::All(Passage::Last))]),
        "use core
use notifier

fn f() -> (y: bool, z: bool) {
    y, quit = loop carry k = 0 {
        quit2 = notifier.new(initial: false)
        halt = events {
            quit2(q) => yield q
            stop => yield true
        }
        next k = core.add(k, 1)
        last quit2
        until halt
    }
    z = notifier.latest(quit)
}

panel {
    control stop: button
}
",
    );
}

/// Each case: the function before, the command, and the function after, whole.
#[track_caller]
fn each_gives(cases: Vec<(&str, String, Op, String)>) {
    let mut wrong = Vec::new();
    for (case, before, op, after) in cases {
        match run(&text(&before), op) {
            Ok(edited) if edited.texts.get(FILE) == Some(&text(&after)) => {}
            Ok(edited) => wrong.push(format!("{case}:\n{}", edited.texts.get(FILE).map(String::as_str).unwrap_or_default())),
            Err(error) => wrong.push(format!("{case}: {error:?}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Commands.md 6.7 and spec R-3: a value that leaves a structure takes a suffix inside, "its readers there following", and each other place
/// reads what it read. A line hides the input, or the value of a body around, that has its name only from the places of its own frame: moved
/// beside a place that reads the other value, the line leaves that place its value, whether the place is an argument, an `after:` or the
/// source of an arm (6.5), and the places that read the line follow it out of a `match` or out of a loop.
#[test]
fn a_value_moved_beside_a_place_that_reads_another_one_of_its_name_leaves_that_place_its_value() {
    let of_v = |z: &str| {
        format!(
            "use core\n\nfn h(v: f64, x: f64, ok: bool) -> (y: f64, z: f64) {{\n    y = match ok {{\n        true => {{\n            v = core.abs(x)\n            a = core.add(v, 1)\n            yield a\n        }}\n        false => yield x\n    }}\n{z}}}\n"
        )
    };
    let left = |z: &str| {
        format!(
            "use core\n\nfn h(v: f64, x: f64, ok: bool) -> (y: f64, z: f64) {{\n{z}    y = match ok {{\n        true => {{\n            a = core.add(v2_2, 1)\n            yield a\n        }}\n        false => yield x\n    }}\n}}\n"
        )
    };
    let arm_of_b = |given: &str, lines: &str, yielded: &str, other: &str| {
        format!(
            "    z{given} = match ok {{\n        true => {{\n{lines}            yield {yielded}\n        }}\n        false => yield {other}\n    }}\n"
        )
    };
    let of_tock = |lines: &str| format!("use notifier\n\nfn h(tock: notifier<f64>, x: f64, ok: bool) -> (y: f64, z: f64) {{\n{lines}}}\n");
    // The same function, where a line of its body makes the outer `v`. No line comes before that one: it waits for the input `x` alone.
    let made = |function: String| {
        function.replacen(
            "(v: f64, x: f64, ok: bool) -> (y: f64, z: f64) {\n",
            "(x: f64, ok: bool) -> (y: f64, z: f64) {\n    v = core.mul(x, 2)\n",
            1,
        )
    };
    let into_z = |nodes: &[&str]| reframe(nodes, Some("z"), Some("true"));
    each_gives(vec![
        (
            "an argument",
            of_v(&arm_of_b("", "            b = core.add(v, 2)\n", "b", "x")),
            into_z(&["v"]),
            left(&arm_of_b(", v2_2", "            b = core.add(v, 2)\n            v2 = core.abs(x)\n", "(b, v2)", "(x, ?)")),
        ),
        (
            // The inner `v`, by its line: the outer one is the sixth, then the `match`, its arm, and the inner one.
            "an argument that reads a line of the body of the function",
            made(of_v(&arm_of_b("", "            b = core.add(v, 2)\n", "b", "x"))),
            into_z(&["@9"]),
            made(left(&arm_of_b(", v2_2", "            b = core.add(v, 2)\n            v2 = core.abs(x)\n", "(b, v2)", "(x, ?)"))),
        ),
        (
            "an order wire",
            of_v(&arm_of_b("", "            b = core.add(x, 2, after: v)\n", "b", "x")),
            into_z(&["v"]),
            left(&arm_of_b(", v2_2", "            b = core.add(x, 2, after: v)\n            v2 = core.abs(x)\n", "(b, v2)", "(x, ?)")),
        ),
        (
            "the source of an arm",
            of_tock(
                "    y = loop {\n        tock = notifier.new(initial: 9.5)\n        got = events {\n            tock(value) => yield value\n        }\n        last got\n        until true\n    }\n    z = match ok {\n        true => yield x\n        false => yield 1.0\n    }\n",
            ),
            into_z(&["tock"]),
            of_tock(
                "    z, tock2_2 = match ok {\n        true => {\n            tock2 = notifier.new(initial: 9.5)\n            yield (x, tock2)\n        }\n        false => yield (1.0, ?)\n    }\n    y = loop {\n        got = events {\n            tock2_2(value) => yield value\n        }\n        last got\n        until true\n    }\n",
            ),
        ),
        (
            "an argument in a loop",
            of_v("    z = loop {\n        b = core.add(v, 2)\n        last b\n        until true\n    }\n"),
            with_through(reframe(&["v"], Some("z"), None), &[("v", Through::All(Passage::Last))]),
            left("    z, v2_2 = loop {\n        b = core.add(v, 2)\n        v2 = core.abs(x)\n        last b\n        last v2\n        until true\n    }\n"),
        ),
        (
            // The outer `y`, by its line: `labcraft 1`, a blank line, `use core`, a blank line, `fn h`, then it.
            "a value that gives an output",
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64, z: f64) {\n    y = core.abs(x)\n    z = match ok {\n        true => {\n            y = core.add(x, 1)\n            t = match ok {\n                true => {\n                    b = core.add(y, 2)\n                    yield b\n                }\n                false => yield y\n            }\n            yield t\n        }\n        false => yield x\n    }\n}\n".to_owned(),
            reframe(&["@6"], Some("t"), Some("true")),
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64, z: f64) {\n    z, y = match ok {\n        true => {\n            y = core.add(x, 1)\n            t, abs2 = match ok {\n                true => {\n                    abs = core.abs(x)\n                    b = core.add(y, 2)\n                    yield (b, abs)\n                }\n                false => yield (y, ?)\n            }\n            yield (t, abs2)\n        }\n        false => yield (x, ?)\n    }\n}\n".to_owned(),
        ),
        (
            "an order wire between two nodes moved",
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64, z: f64) {\n    a = core.abs(x)\n    w = core.add(x, 2, after: a)\n    y = match ok {\n        true => yield x\n        false => yield 0.0\n    }\n    z = core.add(a, w)\n}\n".to_owned(),
            reframe(&["a", "w"], Some("y"), Some("true")),
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64, z: f64) {\n    y, a, w = match ok {\n        true => {\n            a2 = core.abs(x)\n            w2 = core.add(x, 2, after: a2)\n            yield (x, a2, w2)\n        }\n        false => yield (0.0, ?, ?)\n    }\n    z = core.add(a, w)\n}\n".to_owned(),
        ),
    ]);
}

/// Spec 11 and R-3: the line `v`, which the node `w` takes out of its arm, is renamed inside, and the entries of `layout` that name that line
/// follow: its place, the wire to the node `s`, the wire into the structure `t` with the input that the line names there, and an open wire. The
/// entry from the input `v` stays, and the entries of a structure follow the name of its line.
#[test]
fn the_entries_of_a_value_renamed_inside_follow_it_and_those_of_the_input_of_its_name_stay() {
    let program = |arm: &str, output: &str, given: &str, w: &str, entries: &str| {
        format!(
            "use core\n\nfn h(v: f64, x: f64, ok: bool) -> (y: f64, z: f64) {{\n    y{output} = match ok {{\n        true => {{\n{arm}        }}\n        false => yield {given}\n    }}\n{w}    z = core.abs(v)\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    let t = |v: &str| format!("            t = match ok {{\n                true => yield {v}\n                false => yield x\n            }}\n");
    let w = "    w = core.add(v2_2, 1)\n";
    each_gives(vec![
        (
            "a node",
            program(
                "            v = core.abs(x)\n            s = core.add(v, 2)\n            w = core.add(v, 1)\n            yield s\n",
                "",
                "x",
                "",
                "    node v at (40, 80)\n    wire v -> s.a via (24, 40)\n    wire v -> w.a via (24, 96)\n    wire v -> z via (24, 160)\n",
            ),
            reframe(&["w"], None, None),
            program(
                "            v2 = core.abs(x)\n            s = core.add(v2, 2)\n            yield (s, v2)\n",
                ", v2_2",
                "(x, ?)",
                w,
                "    node v2 at (40, 80)\n    wire v -> z via (24, 160)\n    wire v2 -> s.a via (24, 40)\n",
            ),
        ),
        (
            "a structure",
            program(
                &format!("            v = core.abs(x)\n{}            w = core.add(v, 1)\n            yield t\n", t("v")),
                "",
                "x",
                "",
                "    wire v -> t.v via (24, 40)\n    wire v -> z via (24, 160)\n",
            ),
            reframe(&["w"], None, None),
            program(
                &format!("            v2 = core.abs(x)\n{}            yield (t, v2)\n", t("v2")),
                ", v2_2",
                "(x, ?)",
                w,
                "    wire v -> z via (24, 160)\n    wire v2 -> t.v2 via (24, 40)\n",
            ),
        ),
        (
            // `a` names the first input of `core.add` too, which is no value and keeps its name.
            "a node with an input of the name of the value",
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    y = match ok {\n        true => {\n            a = core.abs(x)\n            v = core.mul(x, 2)\n            s = core.add(a, v)\n            w = core.add(a, 1)\n            yield s\n        }\n        false => yield x\n    }\n}\n\nlayout {\n    wire a -> s.a via (24, 40)\n    wire v -> s.b via (24, 96)\n}\n".to_owned(),
            reframe(&["w"], None, None),
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    y, a = match ok {\n        true => {\n            a2 = core.abs(x)\n            v = core.mul(x, 2)\n            s = core.add(a2, v)\n            yield (s, a2)\n        }\n        false => yield (x, ?)\n    }\n    w = core.add(a, 1)\n}\n\nlayout {\n    wire a2 -> s.a via (24, 40)\n    wire v -> s.b via (24, 96)\n}\n".to_owned(),
        ),
        (
            // The line `v` alone binds the name: the wire that `check` still calls open (`LC5025`) starts there.
            "an open wire",
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    y = match ok {\n        true => {\n            v = core.abs(x)\n            s = core.add(v, 2)\n            w = core.add(v, 1)\n            yield s\n        }\n        false => yield x\n    }\n}\n\nlayout {\n    wire v -> ? via (24, 40) at (100, 64)\n}\n".to_owned(),
            reframe(&["w"], None, None),
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    y, v = match ok {\n        true => {\n            v2 = core.abs(x)\n            s = core.add(v2, 2)\n            yield (s, v2)\n        }\n        false => yield (x, ?)\n    }\n    w = core.add(v, 1)\n}\n\nlayout {\n    wire v2 -> ? via (24, 40) at (100, 64)\n}\n".to_owned(),
        ),
        (
            // The value leaves as a carry, whose output goes before that of a `last` (spec 6.2) and names the line. The output `n` of the
            // function keeps its name, and so does the end of the route to that output.
            "a loop whose line takes another name",
            "use core\n\nfn h(k: f64, x: f64) -> (n: f64, y: f64, z: f64) {\n    n = loop {\n        b = core.add(k, 2)\n        last b\n        until true\n    }\n    v = core.abs(x)\n    y = core.add(v, 1)\n    z = core.abs(n)\n}\n\nlayout {\n    frame n size (320, 200)\n    node n at (40, 80)\n    wire k -> n.k via (24, 40)\n    wire n -> n via (8, 8)\n    wire n -> z.x via (24, 160)\n}\n".to_owned(),
            with_through(reframe(&["v"], Some("n"), None), &[("v", Through::All(Passage::Carry))]),
            "use core\n\nfn h(k: f64, x: f64) -> (n: f64, y: f64, z: f64) {\n    v, n = loop carry v2_2 = ? {\n        b = core.add(k, 2)\n        v2 = core.abs(x)\n        next v2_2 = v2\n        last b\n        until true\n    }\n    y = core.add(v, 1)\n    z = core.abs(n)\n}\n\nlayout {\n    frame v size (320, 200)\n    node v at (40, 80)\n    wire k -> v.k via (24, 40)\n    wire n -> n via (8, 8)\n    wire n -> z.x via (24, 160)\n}\n".to_owned(),
        ),
    ]);
}

/// Spec 6.2: the output of a carry goes before that of a `last`. The `n` that the loop makes inside leaves by a carry, so the output `n` of the
/// loop is no longer its first one, and `y` reads that output still, as an argument or by an `after:`.
#[test]
fn a_loop_that_takes_a_carry_gives_its_other_outputs_to_their_readers_still() {
    let before = |y: &str| {
        format!(
            "use core\n\nfn h(x: f64) -> (y: f64) {{\n    n = loop {{\n        n = core.abs(x)\n        w = core.add(n, 1)\n        last n\n        until true\n    }}\n    y = {y}\n}}\n"
        )
    };
    let after = |y: &str| {
        format!(
            "use core\n\nfn h(x: f64) -> (y: f64) {{\n    n2_2, n = loop carry n2_2 = ? {{\n        n2 = core.abs(x)\n        next n2_2 = n2\n        last n2\n        until true\n    }}\n    w = core.add(n2_2, 1)\n    y = {y}\n}}\n"
        )
    };
    let out = || with_through(reframe(&["w"], None, None), &[("n", Through::All(Passage::Carry))]);
    let (reads, waits) = ("core.add(n, 2)", "core.abs(x, after: n)");
    each_gives(vec![("an argument", before(reads), out(), after(reads)), ("an order wire", before(waits), out(), after(waits))]);
}

/// Spec R-3 and commands.md 6.7: nothing outside reads the line `v`, so the line keeps its name, and would hide the input `v` from `b` in the
/// new frame. The move is refused whether `b` reads the input as an argument or waits for the input.
#[test]
fn a_node_moved_where_it_hides_a_value_from_an_argument_or_an_order_wire_is_refused() {
    let mut wrong = Vec::new();
    for call in ["core.add(v, 2)", "core.add(x, 2, after: v)"] {
        let before = format!(
            "use core\n\nfn h(v: f64, x: f64, ok: bool) -> (y: f64, z: f64) {{\n    y = match ok {{\n        true => {{\n            v = core.abs(x)\n            yield x\n        }}\n        false => yield x\n    }}\n    z = match ok {{\n        true => {{\n            b = {call}\n            yield b\n        }}\n        false => yield x\n    }}\n}}\n"
        );
        match run(&text(&before), reframe(&["v"], Some("z"), Some("true"))) {
            Err(error) if error.code == "wire.out_of_scope" && error.message.contains("hide `v`") => {}
            other => wrong.push(format!("{call}: {other:?}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Commands.md 6.7: "a move that would make a structure read its own output" is `wire.cycle`. The name in an `after:`, a value or a label, is
/// an input of its line, and of each structure that holds the line (spec 5.2): in an arm of the `match` that gives `on`, or deeper in that arm,
/// the node `n` would make that `match` wait for itself. That cycle is refused before the order wire from `n` to `s`, which would leave the arm
/// (R-17).
#[test]
fn a_node_that_waits_for_a_structure_does_not_move_into_that_structure() {
    let mut wrong = Vec::new();
    for (inside, arm) in [
        ("y", "true => yield (x, ok)"),
        (
            "t",
            "true => {\n            t = match ok {\n                true => yield x\n                false => yield w\n            }\n            yield (t, ok)\n        }",
        ),
    ] {
        for (label, waited) in [("", "on"), ("#m: ", "#m")] {
            let before = format!(
                "use core\n\nfn h(x: f64, w: f64, ok: bool) -> (y: f64) {{\n    {label}y, on = match ok {{\n        {arm}\n        false => yield (w, ok)\n    }}\n    n = core.abs(x, after: {waited})\n    s = core.abs(w, after: n)\n}}\n"
            );
            match run(&text(&before), reframe(&["n"], Some(inside), Some("true"))) {
                Err(error) if error.code == "wire.cycle" => {}
                other => wrong.push(format!("{inside}, after: {waited}: {other:?}")),
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Spec R-17: an order wire enters a structure as another wire does. The node `n` moves beside the line that makes the value for which `n`
/// waits, or into a structure that does not make that value.
#[test]
fn a_node_that_waits_moves_where_it_sees_the_value_that_it_waits_for() {
    let nested = |lines: &str| {
        format!(
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {{\n    y = match ok {{\n        true => {{\n            a = core.abs(x)\n{lines}            yield t\n        }}\n        false => yield x\n    }}\n}}\n"
        )
    };
    let apart = |n: &str, arm: &str| {
        format!(
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64, z: f64) {{\n    a = core.abs(x)\n{n}    y = match ok {{\n        true => {arm}\n        false => yield 0.0\n    }}\n    z = core.abs(a)\n}}\n"
        )
    };
    let n = "n = core.add(x, 1, after: a)\n";
    each_gives(vec![
        (
            "beside",
            nested(&format!(
                "            t = match ok {{\n                true => {{\n                    {n}                    yield n\n                }}\n                false => yield x\n            }}\n"
            )),
            reframe(&["n"], Some("y"), Some("true")),
            nested(&format!(
                "            {n}            t = match ok {{\n                true => yield n\n                false => yield x\n            }}\n"
            )),
        ),
        (
            "into another structure",
            apart(&format!("    {n}"), "yield x"),
            reframe(&["n"], Some("y"), Some("true")),
            apart("", &format!("{{\n            {n}            yield x\n        }}")),
        ),
    ]);
}

/// Commands.md 6.7 and spec 11: the nodes `w` and `t` of the first arm go to the body of the function. The route into the node `t` of the
/// other arm stays as written, whether the two values have one name or not, and whether that `t` has a label or not; the route between the
/// two nodes goes as far as `w`, 8 each way, and a route from outside to one of them goes. A node moved whose name another node has takes a
/// label.
#[test]
fn a_node_moved_leaves_the_route_of_another_node_of_its_name() {
    let before = |w: &str, second: &str, entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    y = match c {{\n        true => {{\n            {w}w = core.abs(x)\n            t = core.add(w, 1)\n            yield t\n        }}\n        false => {{\n{second}            yield t\n        }}\n    }}\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    let after = |w: &str, second: &str, entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    {w}w = core.abs(x)\n    #t: t = core.add(w, 1)\n    y = match c {{\n        true => yield t\n        false => {{\n{second}            yield t\n        }}\n    }}\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    let second = |value: &str, label: &str| format!("            {value} = core.abs(x)\n            {label}t = core.abs({value})\n");
    // The nodes of the first arm, by their lines: `labcraft 1`, a blank line, `use core`, a blank line, `fn f`, the `match`, its arm, then the two nodes.
    let out = |at: Option<Point>| match at {
        Some(at) => with_at(reframe(&["@8", "@9"], None, None), at),
        None => reframe(&["@8", "@9"], None, None),
    };
    let far = Some(Point { x: 400, y: 400 });
    let stays = |value: &str, end: &str| format!("    wire {value} -> {end}.x via (24, 40)\n");
    each_gives(vec![
        (
            "a value of another name",
            before("", &second("u", ""), &stays("u", "t")),
            out(far),
            after("", &second("u", ""), &format!("    node w at (400, 400)\n{}", stays("u", "t"))),
        ),
        (
            "a value of the same name",
            before("", &second("w", ""), &stays("w", "t")),
            out(far),
            after("#w: ", &second("w", ""), &format!("    node #w at (400, 400)\n{}", stays("w", "t"))),
        ),
        (
            "a label on the node that stays",
            before("", &second("w", "#k: "), &stays("w", "#k")),
            out(far),
            after("#w: ", &second("w", "#k: "), &format!("    node #w at (400, 400)\n{}", stays("w", "#k"))),
        ),
        (
            "beside the route between the nodes moved",
            before("#w: ", &second("w", ""), &format!("    node #w at (40, 80)\n    wire w -> t.a via (104, 96)\n{}", stays("w", "t"))),
            out(Some(Point { x: 48, y: 88 })),
            after("#w: ", &second("w", ""), &format!("    node #w at (48, 88)\n    wire w -> #t.a via (112, 104)\n{}", stays("w", "t"))),
        ),
        (
            "without a place, beside the routes of the nodes moved",
            before("", &second("u", ""), &format!("{}    wire w -> t.a via (104, 96)\n    wire x -> w via (8, 8)\n", stays("u", "t"))),
            out(None),
            after("", &second("u", ""), &stays("u", "t")),
        ),
    ]);
}

/// Commands.md 6.7: past what the command may read of the entries (`OutputWires`), their names alone say which routes go. Each `aI` is a name of
/// the wire of `v`, and each `wire aI -> d.I` needs a reading of all the elements of `d`: 800 names are past what is allowed, 8 are not. The
/// entries of `d`, which has the name of no node moved, stay both times, and the route between `w` and the `t` moved goes as far as they do, 8
/// across and 24 down. The one into the node `t` that stays, whose name a node moved has too, is known as its own with 8 names, and goes with 800.
#[test]
fn past_the_budget_the_route_of_a_node_that_has_the_name_of_a_node_moved_goes() {
    let program = |names: usize, moved: &str, arm: &str, w: &str, last: &str| {
        let lines: String = (0..names).map(|at| format!("    a{at:04} = v\n")).collect();
        let wires: String = (0..names).map(|at| format!("    wire a{at:04} -> d.{at} via (8, 8)\n")).collect();
        let array = vec!["v"; names].join(", ");
        text(&format!(
            "use core\n\nfn f(v: f64, x: f64, c: bool) -> (y: f64) {{\n{lines}    d = [{array}]\n{moved}    y = match c {{\n        true => {arm}\n        false => {{\n            u = core.abs(x)\n            t = core.abs(u)\n            yield t\n        }}\n    }}\n}}\n\nlayout {{\n    node w at {w}\n{wires}{last}}}\n"
        ))
    };
    let stays = "    wire u -> t.x via (24, 40)\n";
    let arm = "{\n            w = core.abs(x)\n            t = core.add(w, 1)\n            yield t\n        }";
    let moved = "    w = core.abs(x)\n    #t: t = core.add(w, 1)\n";
    let (between, shifted) = ("    wire w -> t.a via (104, 96)\n", "    wire w -> #t.a via (112, 120)\n");
    for (names, kept) in [(8, stays), (800, "")] {
        // The names start on line 6, then `d`, the `match` and its arm: `w` and `t` are on the fourth and the fifth line after the names.
        let nodes = [format!("@{}", 9 + names), format!("@{}", 10 + names)];
        let op = with_at(reframe(&nodes.each_ref().map(String::as_str), None, None), Point { x: 48, y: 104 });
        let edited = run(&program(names, "", arm, "(40, 80)", &format!("{stays}{between}")), op).unwrap_or_else(|error| panic!("{error:?}"));
        let after = program(names, moved, "yield t", "(48, 104)", &format!("{kept}{shifted}"));
        assert!(edited.texts.get(FILE) == Some(&after), "{names} names: the last entries are not {kept:?} and {shifted:?}");
    }
}

/// Commands.md 9.1 and architecture 12.7: `v` leaves the outer `t`, as in the test on the inputs below, and each of its names `aI` has an entry to
/// the inner `t`. The entries read before the budget ends name their input, `t.aI`, the others stay as written, and none goes.
#[test]
fn past_the_budget_a_route_that_would_name_its_input_stays_as_written() {
    const NAMES: usize = 1000;
    const READS: usize = 100;
    let program = |more: usize| {
        let lines: String = (0..NAMES).map(|at| format!("            a{at:04} = v\n")).collect();
        let wires: String = (0..NAMES).map(|at| format!("    wire a{at:04} -> t via (8, 8)\n")).collect();
        let (reads, more) = (["v"; READS].join(", "), vec!["1"; more + 1].join(", "));
        text(&format!(
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {{\n    t = match ok {{\n        true => {{\n            v = core.abs(x)\n{lines}            n = core.neg(v)\n            p = [{more}]\n            t = match ok {{\n                true => {{\n                    u = [{reads}]\n                    yield 1.0\n                }}\n                false => yield 2.0\n            }}\n            yield t\n        }}\n        false => yield 0.0\n    }}\n    y = core.abs(t)\n}}\n\nlayout {{\n{wires}}}\n"
        ))
    };
    let mut wrong = Vec::new();
    // Of 262,144, an entry costs 3 * 100 + 2 before the move, the last 100 for its input, and 3 * 100 + 10 when it is tried with `aI` and `v2`, so
    // about 855 entries are tried and 835 answered. `p` takes 100 more each time: over four times, the budget ends once at least in those last 100.
    for more in [0, READS, 2 * READS, 3 * READS] {
        let edited = run(&program(more), reframe(&["n"], None, None)).unwrap_or_else(|error| panic!("{error:?}"));
        let after = edited.texts.get(FILE).map(String::as_str).unwrap_or_default();
        let lines: HashSet<&str> = after.lines().collect();
        let count = |entry: &dyn Fn(usize) -> String| (0..NAMES).filter(|at| lines.contains(entry(*at).as_str())).count();
        let named = count(&|at| format!("    wire a{at:04} -> t.a{at:04} via (8, 8)"));
        let as_written = count(&|at| format!("    wire a{at:04} -> t via (8, 8)"));
        let entries = lines.iter().filter(|line| line.starts_with("    wire ")).count();
        if named == 0 || as_written == 0 || named + as_written != NAMES || entries != NAMES {
            wrong.push(format!("{more} more: {named} name their input, {as_written} are as written, of {NAMES}, in {entries} entries"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Spec 11: an entry starts at the value that its node reads, not at another value of that name (R-3), and ends at the node or at the output
/// of the function to which that value goes, not at another node of that name. A route goes with the wire: a second name of a value moved
/// (`b = a`) is on the wire that leaves the arm, and a value that no node reads in a structure any more does not enter that structure.
#[test]
fn a_route_goes_with_its_own_wire_when_a_node_is_moved() {
    let held = |z: &str, entries: &str, y: &str| {
        format!(
            "use core\n\nfn h(v: f64, x: f64, ok: bool) -> (w: f64, y: f64, z: f64) {{\n    w = core.add(v, 2)\n    y = match ok {{\n        true => {y}\n        false => yield x\n    }}\n    z = match ok {{\n        true => {{\n            b = core.abs(x)\n{z}            yield b\n        }}\n        false => yield x\n    }}\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    let v_and_a = "            v = core.abs(x)\n            a = core.add(v, 1)\n";
    let output = |w: &str, y: &str| {
        format!(
            "use core\n\nfn h(x: f64, ok: bool) -> (w: f64, y: f64, z: f64) {{\n    a = core.abs(x)\n    w = match ok {{\n        true => {{\n            b = core.abs(x)\n{w}            yield b\n        }}\n        false => yield x\n    }}\n    y = match ok {{\n        true => {y}\n        false => yield x\n    }}\n    z = core.add(a, 2)\n}}\n\nlayout {{\n    wire a -> z.a via (24, 40)\n    wire z -> z via (24, 160)\n}}\n"
        )
    };
    each_gives(vec![
        (
            "from an input that has the name of a value moved",
            held(
                "",
                "    node v at (40, 80)\n    wire v -> a.a via (104, 96)\n    wire v -> w.a via (24, 160)\n",
                &format!("{{\n{v_and_a}            yield x\n        }}"),
            ),
            with_at(reframe(&["v", "a"], Some("z"), Some("true")), Point { x: 48, y: 88 }),
            held(v_and_a, "    node v at (48, 88)\n    wire v -> a.a via (112, 104)\n    wire v -> w.a via (24, 160)\n", "yield x"),
        ),
        (
            // The inner `z`, by its line: eleven lines after the one of `a`, the sixth.
            "to a node, and to an output, that have the name of a node moved",
            output("", "{\n            v = core.abs(x)\n            z = core.add(v, 1)\n            yield x\n        }"),
            reframe(&["v", "@17"], Some("w"), Some("true")),
            output("            v = core.abs(x)\n            #z: z = core.add(v, 1)\n", "yield x"),
        ),
        (
            "by a second name of a value moved",
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64, z: f64) {\n    a = core.abs(x)\n    b = a\n    y = match ok {\n        true => yield x\n        false => yield x\n    }\n    z = core.abs(b)\n}\n\nlayout {\n    wire b -> z.x via (24, 40)\n}\n".to_owned(),
            reframe(&["a"], Some("y"), Some("true")),
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64, z: f64) {\n    y, a = match ok {\n        true => {\n            a2 = core.abs(x)\n            yield (x, a2)\n        }\n        false => yield (x, ?)\n    }\n    b = a\n    z = core.abs(b)\n}\n".to_owned(),
        ),
        (
            // `b = a` gives the wire of `a` a second name, so the wire to `s` comes from outside the new frame.
            "to a node moved, by a second name moved with it",
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    a = core.abs(x)\n    b = a\n    s = core.abs(b)\n    y = match ok {\n        true => yield x\n        false => yield x\n    }\n}\n\nlayout {\n    node s at (40, 80)\n    wire b -> s.x via (24, 40)\n}\n".to_owned(),
            with_at(reframe(&["s", "b"], Some("y"), Some("true")), Point { x: 48, y: 104 }),
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    a = core.abs(x)\n    y = match ok {\n        true => {\n            b = a\n            s = core.abs(b)\n            yield x\n        }\n        false => yield x\n    }\n}\n\nlayout {\n    node s at (48, 104)\n}\n".to_owned(),
        ),
        (
            // `w` and `t` go 8 across and 24 down, with the route between them.
            "from a node moved to one that stays, with a place",
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    y = match ok {\n        true => {\n            w = core.abs(x)\n            t = core.add(w, 1)\n            u = core.mul(w, 2)\n            yield u\n        }\n        false => yield x\n    }\n}\n\nlayout {\n    node w at (40, 80)\n    wire w -> t.a via (104, 96)\n    wire w -> u.a via (24, 40)\n}\n".to_owned(),
            with_at(reframe(&["w", "t"], None, None), Point { x: 48, y: 104 }),
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    w = core.abs(x)\n    t = core.add(w, 1)\n    y = match ok {\n        true => {\n            u = core.mul(w, 2)\n            yield u\n        }\n        false => yield x\n    }\n}\n\nlayout {\n    node w at (48, 104)\n    wire w -> t.a via (112, 120)\n}\n".to_owned(),
        ),
        (
            "to the structure whose arm yields the value of a node moved out",
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    y = match ok {\n        true => {\n            s = core.abs(x)\n            yield s\n        }\n        false => yield x\n    }\n}\n\nlayout {\n    wire s -> y via (24, 40)\n}\n".to_owned(),
            reframe(&["s"], None, None),
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    s = core.abs(x)\n    y = match ok {\n        true => yield s\n        false => yield x\n    }\n}\n".to_owned(),
        ),
        (
            "from the label of a node moved, beside one from the label of a node that stays",
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    y = match ok {\n        true => {\n            #a: a = core.abs(x)\n            #k: k = core.mul(x, 2)\n            p = core.add(x, 1, after: #a)\n            q = core.add(x, 2, after: #k)\n            yield p\n        }\n        false => yield x\n    }\n}\n\nlayout {\n    wire #a -> p.after via (24, 40)\n    wire #k -> q.after via (24, 96)\n}\n".to_owned(),
            reframe(&["#a"], None, None),
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    #a: a = core.abs(x)\n    y = match ok {\n        true => {\n            #k: k = core.mul(x, 2)\n            p = core.add(x, 1, after: #a)\n            q = core.add(x, 2, after: #k)\n            yield p\n        }\n        false => yield x\n    }\n}\n\nlayout {\n    wire #k -> q.after via (24, 96)\n}\n".to_owned(),
        ),
        (
            // The inner `match`, by its line: `labcraft 1`, a blank line, `use core`, a blank line, `fn h`, the outer one, its arm, `n`, then it.
            // `x` goes to the `t` of the other arm alone, then into the `t` that takes `n` too, and the entry fits both (`LC5006`).
            "to a node, when the value enters a structure of its name too",
            "use core\n\nfn h(x: f64, k: f64, ok: bool) -> (y: f64) {\n    y = match ok {\n        true => {\n            n = core.abs(x)\n            t = match ok {\n                true => yield k\n                false => yield 0.0\n            }\n            yield t\n        }\n        false => {\n            t = core.abs(x)\n            yield t\n        }\n    }\n}\n\nlayout {\n    wire x -> t via (24, 40)\n}\n".to_owned(),
            reframe(&["n"], Some("@9"), Some("true")),
            "use core\n\nfn h(x: f64, k: f64, ok: bool) -> (y: f64) {\n    y = match ok {\n        true => {\n            t = match ok {\n                true => {\n                    n = core.abs(x)\n                    yield k\n                }\n                false => yield 0.0\n            }\n            yield t\n        }\n        false => {\n            t = core.abs(x)\n            yield t\n        }\n    }\n}\n".to_owned(),
        ),
        (
            // Line 8 of the file is the outer `w`. `go` then goes to that `w` twice, as the source of an arm and by `b`, and never to the inner `w`.
            "to a structure that the value enters by another input too, beside a node of its name",
            "use core\nuse notifier\n\nfn h(go: notifier<bool>, quit: notifier<bool>, x: f64) -> (w: f64) {\n    b = notifier.latest(go)\n    w = events {\n        go(on) => yield x\n        quit(q) => {\n            w = core.abs(x)\n            yield w\n        }\n    }\n}\n\nlayout {\n    wire go -> w.go via (24, 40)\n}\n".to_owned(),
            reframe(&["b"], Some("@8"), Some("quit(q)")),
            "use core\nuse notifier\n\nfn h(go: notifier<bool>, quit: notifier<bool>, x: f64) -> (w: f64) {\n    w = events {\n        go(on) => yield x\n        quit(q) => {\n            b = notifier.latest(go)\n            w = core.abs(x)\n            yield w\n        }\n    }\n}\n\nlayout {\n    wire go -> w.go via (24, 40)\n}\n".to_owned(),
        ),
        (
            // Line 8 of the file is the inner `t`, which takes the order wire away from the loop `t`.
            "to a structure, when its last reader is a node of its name",
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    #k: k = core.abs(x)\n    t = loop {\n        t = core.add(x, 1, after: #k)\n        last x\n        until true\n    }\n    u = match ok {\n        true => yield x\n        false => yield 0.0\n    }\n    y = core.add(t, u)\n}\n\nlayout {\n    wire #k -> t via (24, 40)\n}\n".to_owned(),
            reframe(&["@8"], Some("u"), Some("true")),
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    #k: k = core.abs(x)\n    t = loop {\n        last x\n        until true\n    }\n    u = match ok {\n        true => {\n            #t: t = core.add(x, 1, after: #k)\n            yield x\n        }\n        false => yield 0.0\n    }\n    y = core.add(t, u)\n}\n".to_owned(),
        ),
        (
            // Line 8 of the file is the inner `match`, and line 18 the node `w`. The value of that node leaves by the outer `match`, which takes the
            // name `w`, and whose selector is `on`: the entry would name the wire to that selector.
            "to a structure, when the one around it takes its name",
            "use core\n\nfn h(x: f64, on: bool, ok: bool) -> (w: f64) {\n    _ = match on {\n        true => {\n            w = match ok {\n                true => {\n                    n = core.not(on)\n                    yield x\n                }\n                false => yield 0.0\n            }\n        }\n        false => {}\n    }\n    w = core.add(x, 1)\n}\n\nlayout {\n    wire on -> w via (24, 40)\n}\n".to_owned(),
            reframe(&["@18"], Some("@8"), Some("true")),
            "use core\n\nfn h(x: f64, on: bool, ok: bool) -> (w: f64) {\n    w = match on {\n        true => {\n            w, sum2 = match ok {\n                true => {\n                    n = core.not(on)\n                    sum = core.add(x, 1)\n                    yield (x, sum)\n                }\n                false => yield (0.0, ?)\n            }\n            yield sum2\n        }\n        false => yield ?\n    }\n}\n".to_owned(),
        ),
        (
            "into a structure that the last reader leaves",
            "use core\n\nfn h(k: f64, x: f64, ok: bool) -> (y: f64) {\n    y = match ok {\n        true => {\n            n = core.abs(k)\n            yield x\n        }\n        false => yield x\n    }\n}\n\nlayout {\n    wire k -> y.k via (8, 8)\n    wire x -> y.x via (8, 24)\n}\n".to_owned(),
            reframe(&["n"], None, None),
            "use core\n\nfn h(k: f64, x: f64, ok: bool) -> (y: f64) {\n    n = core.abs(k)\n    y = match ok {\n        true => yield x\n        false => yield x\n    }\n}\n\nlayout {\n    wire x -> y.x via (8, 24)\n}\n".to_owned(),
        ),
        (
            // The inner `match` of `y`, by its line: `labcraft 1`, a blank line, `use core`, a blank line, `fn h`, `y`, its arm, `#b`, then it.
            // `x` enters that `t` too now, and the input `a` tells the wire of the entry (commands.md 9.1).
            "to a node, when the value enters a structure of its name by another input",
            beside("", "            #b: b = core.neg(x)\n", "core.add(x, 1.0)", "    wire x -> t via (8, 8)\n"),
            reframe(&["#b"], Some("@9"), Some("true")),
            beside("                    #b: b = core.neg(x)\n", "", "core.add(x, 1.0)", "    wire x -> t.a via (8, 8)\n"),
        ),
        (
            "to a node, when its entry names the input before",
            beside("", "            #b: b = core.neg(x)\n", "core.add(x, 1.0)", "    wire x -> t.a via (8, 8)\n"),
            reframe(&["#b"], Some("@9"), Some("true")),
            beside("                    #b: b = core.neg(x)\n", "", "core.add(x, 1.0)", "    wire x -> t.a via (8, 8)\n"),
        ),
    ]);
}

/// The lines `inside` the structure `t` of the arm of `y`, those `before` it in that arm, and another node `t`, with the `entries` of `layout`.
fn beside(inside: &str, before: &str, reader: &str, entries: &str) -> String {
    let layout = if entries.is_empty() { String::new() } else { format!("\nlayout {{\n{entries}}}\n") };
    format!(
        "use core\n\nfn h(x: f64, ok: bool) -> (y: f64, z: f64) {{\n    y = match ok {{\n        true => {{\n{before}            t = match ok {{\n                true => {{\n{inside}                    g = core.abs(1.0)\n                    yield g\n                }}\n                false => yield 2.0\n            }}\n            yield t\n        }}\n        false => yield 0.0\n    }}\n    z = match ok {{\n        true => {{\n            t = {reader}\n            yield t\n        }}\n        false => yield 1.0\n    }}\n}}\n{layout}"
    )
}

/// Commands.md 9.1: an entry names the wire that it named, "by its input when it must", and goes "when no entry can name that wire any more".
/// `n` leaves the outer `t`, which gives `v` as an output now: the wire of `v2` to that `yield` has the ends of the entry too. The input is written
/// as spec 11 names it, with the name that the value takes inside where it names the input, and one value given to several places has an entry
/// for each, up to 64.
#[test]
fn a_route_names_the_input_of_its_wire_when_its_value_leaves_a_structure_of_the_name_of_its_node() {
    // `%`: the value that leaves the outer `t`.
    let leaves = |reader: &str, ends: &[&str]| {
        let entries: String = ends.iter().map(|end| format!("    wire v2 -> {end} via (24, 40)\n")).collect();
        let layout = if ends.is_empty() { String::new() } else { format!("\nlayout {{\n{entries}}}\n") };
        let before = format!(
            "use core\nuse string\n\nfn h(x: f64, ok: bool) -> (y: f64) {{\n    t = match ok {{\n        true => {{\n            v = core.abs(x)\n            n = core.neg(v)\n            t = {}\n            yield t\n        }}\n        false => yield 0.0\n    }}\n    y = core.abs(t)\n}}\n\nlayout {{\n    wire v -> t via (24, 40)\n}}\n",
            reader.replace('%', "v")
        );
        let after = format!(
            "use core\nuse string\n\nfn h(x: f64, ok: bool) -> (y: f64) {{\n    t, v = match ok {{\n        true => {{\n            v2 = core.abs(x)\n            t = {}\n            yield (t, v2)\n        }}\n        false => yield (0.0, ?)\n    }}\n    n = core.neg(v)\n    y = core.abs(t)\n}}\n{layout}",
            reader.replace('%', "v2")
        );
        (before, after)
    };
    let many = format!("[{}]", ["%"; 65].join(", "));
    let rows: [(&str, &str, &[&str]); 10] = [
        ("an argument", "core.add(%, 1.0)", &["t.a"]),
        // An error of `check`, in a file under repair: one input, so one entry.
        ("an argument given twice", "core.add(a: %, a: %)", &["t.a"]),
        ("the selector", "match % {\n                true => yield 1.0\n                false => yield 2.0\n            }", &["t.0"]),
        (
            "a structure that the value enters",
            "match ok {\n                true => {\n                    u = core.mul(%, %)\n                    yield u\n                }\n                false => yield 2.0\n            }",
            &["t.v2"],
        ),
        ("two elements of an array", "[%, 1.0, %]", &["t.0", "t.2"]),
        ("a value of a variant", "Reading.Value(%)", &["t.0"]),
        ("two values of a variadic parameter", "string.concat(\"a\", %, %)", &["t.parts.0", "t.parts.1"]),
        ("an order wire", "core.add(1.0, 2.0, after: %)", &["t.after"]),
        // More places than a command names one by one: the entry stays as it is.
        ("65 elements of an array", &many, &["t"]),
        // From inside, to a `yield`, which no entry can name beside another one. `t.v2` would be the wire outside.
        ("a `yield`", "match ok {\n                true => yield %\n                false => yield 2.0\n            }", &[]),
    ];
    let cases = rows.into_iter().map(|(case, reader, ends)| {
        let (before, after) = leaves(reader, ends);
        (case, before, reframe(&["n"], None, None), after)
    });
    each_gives(cases.collect());
}

/// The rule of the test above where a structure comes to read the value (`#b`), or to have the name of the node (`w`).
#[test]
fn a_route_keeps_its_input_beside_a_structure_that_the_value_enters_now() {
    let enters = |reader: &str, before: &str, after: &str| {
        let b = "#b: b = core.neg(x)\n";
        (beside("", &format!("            {b}"), reader, before), beside(&format!("                    {b}"), "", reader, after))
    };
    let into_t = || reframe(&["#b"], Some("@9"), Some("true"));
    // Without a number, an entry names the wire to the input without a name (spec 11), here the element.
    let (array, array_after) = enters("[1.0, x]", "    wire x -> t via (8, 8)\n", "    wire x -> t via (8, 8)\n");
    let both = "    wire x -> t.a via (8, 8)\n    wire x -> t.b via (8, 24)\n";
    let (two, two_after) = enters("core.mul(x, x)", both, both);
    // The entry names the notch of `x`, and both structures have one now. The selector is another wire, which has no entry.
    let notch = "match x {\n                true => {\n                    u = core.abs(x)\n                    yield u\n                }\n                false => yield 1.0\n            }";
    let (notch, notch_after) = enters(notch, "    wire x -> t.x via (8, 8)\n", "");
    // `b` alone reads `x`, in the `t` of `y`, then in the one of `z`, on line 22.
    let of_z = |lines: &str| {
        format!(
            "match ok {{\n                true => {{\n{lines}                    u = core.abs(2.0)\n                    yield u\n                }}\n                false => yield 3.0\n            }}"
        )
    };
    let b = "                    #b: b = core.neg(x)\n";
    let (from_y, in_z) = (beside(b, "", &of_z(""), "    wire x -> t via (8, 8)\n"), beside("", "", &of_z(b), ""));
    // `b` is before the loop `t`, on line 7, or in it. The other `t` reads no `x`.
    let carried = |outside: &str, inside: &str, end: &str| {
        format!(
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64, z: f64) {{\n{outside}    t = loop carry c = x {{\n{inside}        next c = core.mul(c, 2.0)\n        until true\n    }}\n    y = core.abs(t)\n    z = match ok {{\n        true => {{\n            t = core.abs(1.0)\n            yield t\n        }}\n        false => yield 1.0\n    }}\n}}\n\nlayout {{\n    wire x -> {end} via (24, 40)\n}}\n"
        )
    };
    // The first `match`, on line 6, gives no value until the output `w`, on line 12, moves into it.
    let named = |first: &str, w: &str, end: &str| {
        format!(
            "use core\n\nfn h(k: f64, x: f64, on: bool) -> (w: f64, z: f64) {{\n    {first}\n    }}\n{w}    z = match on {{\n        true => {{\n            w = core.mul(x, 2)\n            yield w\n        }}\n        false => yield x\n    }}\n}}\n\nlayout {{\n    wire x -> {end} via (24, 40)\n}}\n"
        )
    };
    each_gives(vec![
        ("an element of an array", array, into_t(), array_after),
        ("two inputs, each with its entry", two, into_t(), two_after),
        ("the notch of the selector", notch, into_t(), notch_after),
        ("a wire that goes, when another structure of that name takes the value", from_y, reframe(&["#b"], Some("@22"), Some("true")), in_z),
        (
            "to the structure that the value enters, beside a node of its name",
            carried("    b = core.neg(x)\n", "", "t"),
            reframe(&["b"], Some("@7"), None),
            carried("", "        b = core.neg(x)\n", "t.c"),
        ),
        (
            "beside a structure that takes the name of the node",
            named("_ = match on {\n        true => {\n            p = core.abs(x)\n        }\n        false => {}", "    w = core.add(k, 1)\n", "w"),
            reframe(&["@12"], Some("@6"), Some("true")),
            named(
                "w = match on {\n        true => {\n            p = core.abs(x)\n            sum = core.add(k, 1)\n            yield sum\n        }\n        false => yield ?",
                "",
                "w.a",
            ),
        ),
    ]);
}

/// Commands.md 9.1, spec 5.1 and 11: `b = x` gives the wire of `x` a second name, and `wire b -> t` is the route of `x` into `t`. The node `b` of
/// `t`, on line 11, goes beside `t`: its value enters `t` now, and is another one of that name. When no node of `t` reads `x` any more, the wire
/// of the entry is gone, and the entry goes. When one still does, the entry stays. When a node of `t` reads the new `b` too, both wires enter by
/// the name `b`, and the entry names its own one by `x`, the other name of that value.
#[test]
fn a_route_by_a_second_name_does_not_go_to_another_value_of_that_name() {
    let program = |beside: &str, inside: &str, entry: &str| {
        let layout = if entry.is_empty() { String::new() } else { format!("\nlayout {{\n    {entry} via (8, 8)\n}}\n") };
        format!(
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64, z: f64) {{\n    b = x\n    y = match ok {{\n        true => {{\n{beside}            t = match ok {{\n                true => {{\n{inside}                    yield u\n                }}\n                false => yield 0.0\n            }}\n            yield t\n        }}\n        false => yield 1.0\n    }}\n    z = core.abs(b)\n}}\n{layout}"
        )
    };
    let (b, labelled) = ("                    b = core.abs(x)\n", "            #b: b = core.abs(x)\n");
    let (of_b, of_x) = ("                    u = core.neg(b)\n", "                    u = core.neg(x)\n");
    let of_both = "                    u = core.add(b, x)\n";
    let out = || reframe(&["@11"], Some("y"), Some("true"));
    // The variable of a loop is bound by the head of its body, not by a line. `n` leaves `t` for that body.
    let looped = |beside: &str, inside: &str| {
        format!(
            "use core\n\nfn h(xs: [f64], ok: bool) -> (y: [f64]) {{\n    y = for k in xs {{\n{beside}        t = match ok {{\n            true => {{\n{inside}                u = core.neg(k)\n                yield u\n            }}\n            false => yield 0.0\n        }}\n        collect t\n    }}\n}}\n\nlayout {{\n    wire k -> t via (8, 8)\n}}\n"
        )
    };
    each_gives(vec![
        ("without an input", program("", &format!("{b}{of_b}"), "wire b -> t"), out(), program(labelled, of_b, "")),
        ("with its input", program("", &format!("{b}{of_b}"), "wire b -> t.b"), out(), program(labelled, of_b, "")),
        ("beside a reader of each", program("", &format!("{b}{of_both}"), "wire b -> t"), out(), program(labelled, of_both, "wire b -> t.x")),
        (
            "beside a reader of each, with its input",
            program("", &format!("{b}{of_both}"), "wire b -> t.b"),
            out(),
            program(labelled, of_both, "wire b -> t.x"),
        ),
        ("beside another reader", program("", &format!("{b}{of_x}"), "wire b -> t"), out(), program(labelled, of_x, "wire b -> t")),
        (
            "from the variable of a loop",
            looped("", "                n = core.abs(k)\n"),
            reframe(&["n"], Some("y"), None),
            looped("        n = core.abs(k)\n", ""),
        ),
    ]);
}

/// Commands.md 9.1 and spec R-2: the output `a` gives the wire of `v` a second name, by which no node reads it, since `a` read is the input. So
/// `wire a -> y.v` is the route of `v`: it goes when `v` enters `y` no more, though the input `a` enters `y` still, and stays while `v` does. An
/// input that is no name of a value tells the wire of such an entry as it does for any other.
#[test]
fn a_route_by_the_name_of_an_output_does_not_go_to_the_input_of_that_name() {
    let program = |outside: &str, inside: &str, layout: &str| {
        format!(
            "use core\n\nfn h(a: f64, ok: bool) -> (a: f64, y: f64) {{\n    v = core.abs(a)\n{outside}    y = match ok {{\n        true => {{\n{inside}            yield u\n        }}\n        false => yield 0.0\n    }}\n    a = v\n}}\n{layout}"
        )
    };
    let route = "\nlayout {\n    wire a -> y.v via (8, 8)\n}\n";
    let n = "n = core.neg(v)\n";
    let case = |u: &str, left: &str| {
        let u = format!("            u = {u}\n");
        (program("", &format!("            {n}{u}"), route), reframe(&["n"], None, None), program(&format!("    {n}"), &u, left))
    };
    let ((gone, out, without), (kept, again, with)) = (case("core.neg(a)", ""), case("core.add(a, v)", route));
    // `x` is the output now, `t` in `z` reads `v`, and `#b` takes the input `x` into the other `t`, on line 10.
    let called = |beside: &str, inside: &str, end: &str| {
        format!(
            "use core\n\nfn h(x: f64, ok: bool) -> (x: f64, y: f64, z: f64) {{\n    v = core.abs(x)\n    y = match ok {{\n        true => {{\n{beside}            t = match ok {{\n                true => {{\n{inside}                    g = core.abs(1.0)\n                    yield g\n                }}\n                false => yield 2.0\n            }}\n            yield t\n        }}\n        false => yield 0.0\n    }}\n    z = match ok {{\n        true => {{\n            t = core.add(v, 1.0)\n            yield t\n        }}\n        false => yield 1.0\n    }}\n    x = v\n}}\n\nlayout {{\n    wire x -> {end} via (8, 8)\n}}\n"
        )
    };
    let b = "#b: b = core.neg(x)\n";
    each_gives(vec![
        ("the last reader of the value", gone, out, without),
        ("beside another reader", kept, again, with),
        (
            "to a node, when the input enters a structure of its name",
            called(&format!("            {b}"), "", "t"),
            reframe(&["#b"], Some("@10"), Some("true")),
            called("", &format!("                    {b}"), "t.a"),
        ),
    ]);
}

/// Commands.md 6.7: the readers of a value that leaves a structure follow it inside, at each place where one of them reads it.
#[test]
fn a_reader_that_names_a_value_many_times_follows_it_everywhere() {
    let before = |reader: &str| {
        format!(
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {{\n    y = match ok {{\n        true => {{\n            v = core.abs(x)\n            b = core.neg(v)\n            w = core.mul(x, 2)\n            a = {reader}\n            yield a\n        }}\n        false => yield x\n    }}\n}}\n"
        )
    };
    let after = |reader: &str| {
        format!(
            "use core\n\nfn h(x: f64, ok: bool) -> (y: f64) {{\n    y, v = match ok {{\n        true => {{\n            v2 = core.abs(x)\n            w = core.mul(x, 2)\n            a = {reader}\n            yield (a, v2)\n        }}\n        false => yield (x, ?)\n    }}\n    b = core.neg(v)\n}}\n"
        )
    };
    let out = || reframe(&["b"], None, None);
    each_gives(vec![
        ("an order wire", before("core.add(x, 1, after: (v, w, v))"), out(), after("core.add(x, 1, after: (v2, w, v2))")),
        ("an array", before("core.abs([v, w, v])"), out(), after("core.abs([v2, w, v2])")),
    ]);
}

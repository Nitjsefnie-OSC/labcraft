//! `node.reframe` (commands.md 6.7, visual notation 2.4, #208). Each expected text is written by hand from the rule of
//! commands.md 6.7 ("What crosses the edges", "Out of an arm", `through`), N-14 for the names, notation 2.4 for a value
//! bound to an output of the function, and spec 5.2 for the order of the lines (by name among those ready; `collect` and
//! `last` after the others in a loop body). The cases are those of the sheet of the owner (2026-11-25): A, B, C, D.

use std::collections::BTreeMap;

use super::{gives, refused};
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
/// and the value is not taken out instead.
#[test]
fn a_node_moved_away_from_what_waits_for_it_is_refused() {
    let error = refused(
        "use core

fn f(x: f64, on: bool) -> (y: f64, z: f64) {
    a = core.mul(x, 2)
    y = match on {
        true => yield x
        false => yield x
    }
    z = core.neg(x, after: a)
}
",
        reframe(&["a"], Some("y"), Some("true")),
        "wire.out_of_scope",
    );
    assert!(error.message.contains("R-17"), "{}", error.message);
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

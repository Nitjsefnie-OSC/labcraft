//! A name that `check` does not know (notation 3.4; #1381): the function is drawn with that name in a dashed pill, or the block of the
//! function or the type dashed, and loses nothing else. Each program is one of the issue, cut down to what matters, before the edit that
//! leaves a name behind and after it.

use super::*;
use crate::shape::Area;
use crate::size::HOLE_TOKEN;
use crate::{Detail, extent};

/// The codes; the files before the edit, if there is one, and after it; the names not known; the wires that go with them.
type Row<'a> = (&'a [&'a str], Vec<(&'a str, &'a str)>, Vec<(&'a str, &'a str)>, &'a [&'a str], &'a [&'a str]);

/// Higher than any pill, lower than any block, in hundredths.
const PILL: i64 = 2000;

fn said(shape: &Shape) -> Option<String> {
    let Shape::Text { runs, .. } = shape else { return None };
    Some(runs.iter().map(|run| run.text.as_str()).collect())
}

fn dashed(shape: &Shape) -> Option<Area> {
    let Shape::Rect { x, y, width, height, paint, .. } = shape else { return None };
    (paint.dashed && paint.stroke == Some(crate::shape::Colour::Token(HOLE_TOKEN))).then_some((*x, *y, *width, *height))
}

/// The names in a dashed pill, and those of the blocks dashed, each `block NAME`, sorted.
fn unknown(drawing: &crate::Drawing) -> Vec<String> {
    let mut found = Vec::new();
    for group in &drawing.groups {
        for (index, shape) in group.shapes.iter().enumerate() {
            let Some((.., height)) = dashed(shape) else { continue };
            let name = group.shapes[index..].iter().find_map(said).expect("a name");
            found.push(if height < PILL { name } else { format!("block {name}") });
        }
    }
    found.sort_unstable();
    found
}

/// The lines that have a node.
fn nodes(drawing: &crate::Drawing) -> Vec<&str> {
    let mut nodes: Vec<&str> = drawing.placed.iter().map(|node| node.name.as_str()).collect();
    nodes.sort_unstable();
    nodes
}

/// The nodes that a wire reaches, each with the value it brings: an unknown function names its terminals by their places.
fn ends(drawing: &crate::Drawing) -> std::collections::BTreeSet<String> {
    let wires = drawing.groups.iter().filter_map(|group| group.wire.as_ref());
    let node = |to: &str| to.rsplit_once('.').map_or(to, |(node, _)| node).to_owned();
    wires.flat_map(|wire| wire.to.iter().map(move |to| format!("{} -> {}", wire.value, node(to)))).collect()
}

#[test]
fn an_unknown_name_is_drawn_as_written_and_nothing_else_is_lost() {
    const STEP: &str = "labcraft 1\n\ntype Step = struct { low: f64, high: f64 }\n";
    const STATE: &str = "labcraft 1\n\ntype State = enum { Init, Report }\n";
    const HALF: &str = "labcraft 1\n\nuse core\n\nfn half(x: f64, wait: duration) -> (y: f64) {\n    y = core.mul(x, 0.5)\n}\n";
    const GET: &str = "labcraft 1\n\nuse ui\n\nfn main() -> (y: bool) {\n    y = ui.get(halt)\n}\n\npanel {\n    control halt: switch\n}\n";
    const GET_LEFT: &str = "labcraft 1\n\nuse ui\n\nfn main() -> (y: bool) {\n    y = ui.get(halt)\n}\n";
    const GET_WHOLE: &str = "labcraft 1\n\nuse ui\n\nfn main() -> (y: bool) {\n    y = ui.get(halt)\n}\n\nlayout {\n    node y view standard\n}\n";
    const FIELD: &str = "labcraft 1\n\nuse core\n\nfn main(v: f64, step: Step) -> (y: bool) {\n    y = core.ge(v, step.low)\n}\n";
    const VARIANT: &str = "labcraft 1\n\nfn main(s: State) -> (y: f64, t: State) {\n    y = match s {\n        State.Report => yield 1.0\n        _ => yield 2.0\n    }\n    t = again(State.Report)\n}\n";
    const AGAIN: &str = "labcraft 1\n\nfn again(s: State) -> (t: State) {\n    t = s\n}\n";
    const ARGUMENT: &str = "labcraft 1\n\nfn main(x: f64) -> (y: f64) {\n    y = half(x, wait: 30 s)\n}\n";
    const WIRED: &str = "labcraft 1\n\nfn main(x: f64, d: duration) -> (y: f64) {\n    y = half(x, wait: d)\n}\n";
    const OF_A_TYPE: &str =
        "labcraft 1\n\nfn main() -> (y: f64) {\n    y = match State.Init {\n        State.Report => yield 1.0\n        _ => yield 2.0\n    }\n}\n";
    const LIBRARY: &str = "labcraft 1\n\nuse maths\n\nfn main(x: f64, d: duration) -> (y: f64) {\n    y = maths.half(x, d)\n}\n";
    const VALUE: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.add(x, bias)\n}\n";
    const LABEL: &str =
        "labcraft 1\n\nuse time\n\nfn main() -> (err: error) {\n    e1 = time.wait(1 s)\n    err = time.wait(2 s, after: (e1, #shut, e9))\n}\n";
    const UNIT: &str =
        "labcraft 1\n\nuse core\n\nfn main(x: f64[Vx]) -> (y: f64, z: bool) {\n    y = core.with_unit(3.0, [Qx])\n    z = core.lt(x, 2 Vx)\n}\n";
    const UNIT_WHOLE: &str =
        "labcraft 1\n\nuse core\n\nfn main() -> (y: f64) {\n    y = core.with_unit(3.0, [Qx])\n}\n\nlayout {\n    node y view standard\n}\n";
    const WAIT_FOR: &str = "labcraft 1\n\nuse ui\n\nfn wait_for(stop: element bool) -> (y: bool) {\n    y = ui.get(stop)\n}\n";
    const ELEMENT_FIELD: &str =
        "labcraft 1\n\nfn main() -> (y: bool) {\n    y = wait_for(stop: limits.armed)\n}\n\npanel {\n    control limits: switch\n}\n";
    const ELEMENT_GONE: &str = "labcraft 1\n\nfn main() -> (y: bool) {\n    y = wait_for(stop: limit)\n}\n\npanel {\n    control limits: switch\n}\n";
    const CHANNEL: &str =
        "labcraft 1\n\nuse queue\n\nfn main() -> (err: error) {\n    q, e1 = queue.new<Sample>(8)\n    err = queue.close(q, err: e1)\n}\n";
    const BUILT: &str = "labcraft 1\n\nfn main(x: f64) -> (y: f64) {\n    s = Step { low: x, high: 2.0, middle: 1.0 }\n    y = s.low\n}\n";
    const TYPES: &str =
        "labcraft 1\n\nfn main(c: Gone, a: f64[Vx], d: [Gone]) -> (w: Gone, b: f64[Vx], e: [Gone]) {\n    w = c\n    b = a\n    e = d\n}\n";
    let step = ("Step.lct", STEP);
    #[rustfmt::skip]
    let rows: Vec<Row<'_>> = vec![
        (&["LC2010"], vec![("main.lcf", GET)], vec![("main.lcf", GET_LEFT)], &["halt"], &[]),
        (&["LC2010"], vec![("main.lcf", GET)], vec![("main.lcf", GET_WHOLE)], &["halt"], &[]),
        (&["LC2006"], vec![("main.lcf", FIELD), step], vec![("main.lcf", FIELD), ("Step.lct", "labcraft 1\n\ntype Step = struct { high: f64 }\n")], &[".low"], &[]),
        (&["LC2007"], vec![("main.lcf", VARIANT), ("again.lcf", AGAIN), ("State.lct", STATE)], vec![("main.lcf", VARIANT), ("again.lcf", AGAIN), ("State.lct", "labcraft 1\n\ntype State = enum { Init, Stop }\n")], &["Report", "Report"], &[]),
        (&["LC2009"], vec![("main.lcf", ARGUMENT), ("half.lcf", HALF)], vec![("main.lcf", ARGUMENT), ("half.lcf", "labcraft 1\n\nuse core\n\nfn half(x: f64) -> (y: f64) {\n    y = core.mul(x, 0.5)\n}\n")], &["wait: 30 s"], &[]),
        (&["LC2009"], vec![("main.lcf", WIRED), ("half.lcf", HALF)], vec![("main.lcf", WIRED), ("half.lcf", "labcraft 1\n\nuse core\n\nfn half(x: f64) -> (y: f64) {\n    y = core.mul(x, 0.5)\n}\n")], &["wait:"], &[]),
        (&["LC2002"], vec![("main.lcf", WIRED), ("half.lcf", HALF)], vec![("main.lcf", WIRED)], &["block half"], &[]),
        (&["LC2001", "LC2007"], vec![("main.lcf", OF_A_TYPE), ("State.lct", STATE)], vec![("main.lcf", OF_A_TYPE)], &["Report", "State.Init"], &[]),
        (&["LC2004"], vec![("main.lcf", LIBRARY), ("maths/half.lcf", HALF)], vec![("main.lcf", LIBRARY)], &["block half"], &[]),
        (&["LC2005"], vec![], vec![("main.lcf", "labcraft 1\n\nfn main(x: f64) -> (y: f64) {\n    y = maths.half(x)\n}\n")], &["block half"], &[]),
        (&["LC2001"], vec![("main.lcf", "labcraft 1\n\nuse core\n\nfn main(x: f64, bias: f64) -> (y: f64) {\n    y = core.add(x, bias)\n}\n")], vec![("main.lcf", VALUE)], &["bias"], &["bias -> y"]),
        (&["LC2001", "LC2011"], vec![], vec![("main.lcf", LABEL)], &["#shut, e9"], &[]),
        (&["LC2008"], vec![], vec![("main.lcf", UNIT)], &["2 Vx", "[Vx]", "\u{2192}Qx"], &[]),
        (&["LC2008"], vec![], vec![("main.lcf", UNIT_WHOLE)], &["[Qx]"], &[]),
        (&["LC2003", "LC2008"], vec![], vec![("main.lcf", TYPES)], &["Gone", "Gone", "[Gone]", "[Gone]", "[Vx]", "[Vx]"], &[]),
        (&["LC5023"], vec![], vec![("main.lcf", ELEMENT_FIELD), ("wait_for.lcf", WAIT_FOR)], &[], &[]),
        (&["LC2010"], vec![], vec![("main.lcf", ELEMENT_GONE), ("wait_for.lcf", WAIT_FOR)], &["limit"], &[]),
        (&["LC2003"], vec![], vec![("main.lcf", CHANNEL)], &["Sample"], &[]),
        (&["LC2006"], vec![], vec![("main.lcf", BUILT), step], &["middle: 1.0"], &[]),
        (&["LC2003"], vec![("main.lcf", "labcraft 1\n\nfn main(x: f64) -> (y: f64) {\n    s = Step { low: x, high: 2.0 }\n    y = s.low\n}\n"), step], vec![("main.lcf", "labcraft 1\n\nfn main(x: f64) -> (y: f64) {\n    s = Step { low: x, high: 2.0 }\n    y = s.low\n}\n")], &["block Step"], &[]),
    ];
    for (codes, before, after, expected, lost) in rows {
        let text = after[0].1;
        let drawing = drawing_that_says(&after, codes);
        assert!(!drawing.undrawn, "{text}");
        assert_eq!(unknown(&drawing), expected, "{text}");
        if before.is_empty() {
            continue;
        }
        let whole = drawing_that_says(&before, &[]);
        assert_eq!(nodes(&drawing), nodes(&whole), "{text}");
        let gone: Vec<String> = ends(&whole).difference(&ends(&drawing)).cloned().collect();
        assert_eq!(gone, lost, "{text}");
    }
}

/// An input whose unit is not known (`LC2008`), without a default and with one: the unit stays in its pill beside the name, inside, and
/// what stands outside (notation 2) is a grey `?`, since nothing is wrong there, and the default, which is not known either, 19 from
/// the edge. The squares are full.
#[test]
fn an_unknown_unit_of_an_input_is_inside_and_its_default_outside() {
    let text = "labcraft 1\n\nuse core\n\nfn main(v: f64[Vx], low: f64[Vx] = 2 Vx) -> (y: bool) {\n    y = core.ge(v, low)\n}\n";
    let drawing = drawing_that_says(&[("main.lcf", text)], &["LC2008"]);
    assert_eq!(unknown(&drawing), ["2 Vx", "[Vx]", "[Vx]"]);
    let left = drawing.bodies[0].frame.0;
    let edge = drawing.groups.iter().find(|group| group.terminals.is_some()).unwrap();
    let ends: Vec<i64> = edge.shapes.iter().filter_map(dashed).filter(|pill| pill.0 < left).map(|(x, _, width, _)| x + width).collect();
    assert_eq!(ends, [left - 1900]);
    let marks = edge.shapes.iter().filter(|shape| said(shape).is_some_and(|text| text == "?")).filter_map(|shape| match shape {
        Shape::Text { runs, .. } => runs.first().map(|run| run.token),
        _ => None,
    });
    assert_eq!(marks.collect::<Vec<_>>(), ["ink.muted"]);
    let full = |shape: &&Shape| matches!(shape, Shape::Rect { x, width: 1200, paint, .. } if *x == left - 600 && paint.fill.is_some() && paint.stroke.is_none());
    assert_eq!(edge.shapes.iter().filter(full).count(), 2);
}

fn meet(a: Area, b: Area) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// #1381, "a pill must not cover a name or a wire": in the frame of a loop and of an arm, beside other pills, over a block, for the
/// terminals of a frame. The pill of a field or of an input stands on its own wire, and that of a default on the wire of its input.
#[test]
fn the_pill_of_an_unknown_name_covers_no_other_name_and_no_wire() {
    let main = "labcraft 1

use core
use time

fn main(v: f64[V], w: f64[Vx], mode: Mode = Mode.Quick, r: Range, g: [Gone]) -> (a: f64[V], b: bool, k: [Gone], err: error) {
    #open: e1 = time.wait(1 s, after: (e0, #shut, e8))
    total = for i in 0..count, x in readings, carry sum = start {
        next sum = core.add(sum, r.offset)
        until halted
    }
    m = match mode {
        Mode.Fast => yield 1 V
        Mode.Quick => yield bias
        _ => yield v
    }
    t = Range { low: v, high: 2 V, middle: v, last: 1.5 V }
    h = core.ge(r.offset, total)
    a = core.select(h, m, 2 Vx)
    b = pressed
    k = g
    err = time.wait(delay, err: e1)
}
";
    let files = [
        ("main.lcf", main),
        ("Mode.lct", "labcraft 1\n\ntype Mode = enum { Fast, Slow }\n"),
        ("Range.lct", "labcraft 1\n\ntype Range = struct { low: f64[V], high: f64[V] }\n"),
    ];
    let (checked, names) = checked(&files);
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!("{:?}", checked.report.diagnostics())
    };
    let area = |shape: &Shape| {
        let (left, top, right, bottom) = extent(shape);
        (left, top, right - left, bottom - top)
    };
    let mut pills = 0;
    for (at, group) in drawing.groups.iter().enumerate() {
        for (index, pill) in group.shapes.iter().enumerate() {
            let Some(pill) = dashed(pill).filter(|&(.., height)| height < PILL) else { continue };
            pills += 1;
            let name = group.shapes[index..].iter().position(|shape| said(shape).is_some()).map(|after| index + after);
            for (other, group_of) in drawing.groups.iter().enumerate() {
                for (rank, shape) in group_of.shapes.iter().enumerate() {
                    match shape {
                        Shape::Text { detail, .. } if (other, Some(rank)) != (at, name) && *detail != Detail::Title => {
                            assert!(!meet(pill, area(shape)), "{pill:?} covers {:?}", said(shape));
                        }
                        Shape::Wire { points, .. } if other != at && !(group.terminals.is_some() && points[0].1 == pill.1 + pill.3 / 2) => {
                            for pair in points.windows(2) {
                                let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
                                let run = (x0.min(x1), y0.min(y1), (x0 - x1).abs().max(1), (y0 - y1).abs().max(1));
                                assert!(!meet(pill, run), "{pill:?} covers the wire {:?} {run:?}", group_of.wire);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    assert!(pills >= 15, "{pills} pills");
}

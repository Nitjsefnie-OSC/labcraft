//! A field of a struct (notation 2.7, "A field of a struct"; 3.3; acceptance-0.8.0.md, scenario 7). The struct is the
//! `Step` of `examples/Step.lct`. What is expected is worked out by hand: its fields in the order of its declaration, the
//! three `f64[V]` that an input of `f64[V]` takes and the two texts that it does not (spec 3.3), and past the pill of
//! `.high`, the wire of a number, its family and its colour (notation 4.1, 4.3), up to its terminal.

use super::{checked, drawing_with, graph, index_of};
use crate::graph::{Base, End, Family};
use crate::{DiagramLimits, Drawn, Shape, ViewState, draw, fields_for};

const STEP: &str =
    "labcraft 1\n\ntype Step = struct {\n    name: string,\n    route: string,\n    voltage: f64[V],\n    low: f64[V],\n    high: f64[V],\n}\n";

const MAIN: &str = "labcraft 1\n\nuse core\n\nfn main(step: Step, volts: f64[V]) -> (under: bool) {\n    under = core.lt(volts, step.high)\n}\n";

fn drawn(by_type: bool) -> crate::Drawing {
    let (checked, names) = checked(&[("main.lcf", MAIN), ("Step.lct", STEP)]);
    assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
    let view = ViewState { appearance: crate::Appearance { by_type, ..Default::default() }, fields: true, ..ViewState::default() };
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &view, &DiagramLimits::default()) else { panic!() };
    drawing
}

/// The input of `core.lt` that reads `step.high`, and the terminal where `step` starts.
fn ends(drawing: &crate::Drawing) -> (&crate::Port, &crate::Port) {
    let input = drawing.ports.iter().find(|port| port.input && port.name == "under.b").unwrap();
    let source = drawing.ports.iter().find(|port| !port.input && port.name == "step").unwrap();
    (input, source)
}

/// Scenario 7, 1: the fields of `step` offered to an input of `f64[V]`: `.voltage`, `.low` and `.high` fit, no other.
#[test]
fn the_fields_that_fit_an_input_are_the_fields_of_its_type() {
    let drawing = drawn(false);
    let (input, source) = ends(&drawing);
    let offered = fields_for(&drawing, source, input);
    let paths: Vec<&str> = offered.iter().map(|field| field.path.as_str()).collect();
    assert_eq!(paths, ["name", "route", "voltage", "low", "high"]);
    let fitting: Vec<&str> = offered.iter().filter(|field| field.refusal.is_none()).map(|field| field.path.as_str()).collect();
    assert_eq!(fitting, ["voltage", "low", "high"]);
    assert_eq!(offered[0].ty, "string");
    assert_eq!(offered[2].ty, "f64[V]");
    // The input knows the field it reads, and where its pill is, which a click opens the list on.
    assert_eq!(input.field, "high");
    assert!(input.pill.is_some_and(|(x, _, width, _)| x + width < input.x), "{:?} at {}", input.pill, input.x);
    // A wire of the value itself, by a drag, is refused there: the drop offers the fields instead.
    let verdicts = crate::wiring(&drawing, drawing.ports.iter().position(|port| std::ptr::eq(port, source)).unwrap());
    let at = drawing.ports.iter().position(|port| std::ptr::eq(port, input)).unwrap();
    assert!(matches!(verdicts[at], Some(crate::Verdict::Refused { wrong_type: true, .. })), "{:?}", verdicts[at]);
}

/// The fields are the window's: an export lists none (notation 2.7). A field whose path is longer than a gesture would
/// write is left out, and the list keeps its bound.
#[test]
fn an_export_lists_no_field_and_a_long_path_is_left_out() {
    let (plain, names) = checked(&[("main.lcf", MAIN), ("Step.lct", STEP)]);
    let Drawn::Drawing(export) = draw(&plain, index_of(&plain, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!()
    };
    assert!(export.fields.iter().all(Vec::is_empty), "{:?}", export.fields);
    let long = "n".repeat(crate::graph::LONGEST_FIELD_PATH + 1);
    let ty = format!("labcraft 1\n\ntype Step = struct {{\n    {long}: string,\n    high: f64[V],\n}}\n");
    let (long_named, names) = checked(&[("main.lcf", MAIN), ("Step.lct", &ty)]);
    let view = ViewState { fields: true, ..ViewState::default() };
    let Drawn::Drawing(drawing) = draw(&long_named, index_of(&long_named, "main.lcf"), &names, &view, &DiagramLimits::default()) else { panic!() };
    let listed: Vec<&str> = drawing.fields.iter().flatten().map(|field| field.path.as_str()).collect();
    assert_eq!(listed, ["high"]);
}

/// Scenario 7, 4: past the pill, the wire is a stub of the family of the field up to its terminal, in its colour in the
/// mode; before it, the wire of the struct, which stops at the pill. An image has the stub too.
#[test]
fn past_the_pill_the_wire_has_the_family_and_the_colour_of_the_field() {
    for by_type in [false, true] {
        let drawing = drawn(by_type);
        let (input, _) = ends(&drawing);
        let (x, y, width, _) = input.pill.unwrap();
        let group = super::wire_of(&drawing, "step");
        let wires: Vec<(&Vec<(i64, i64)>, crate::WireStyle)> = group
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Wire { points, style } => Some((points, *style)),
                _ => None,
            })
            .collect();
        let style = |base: Base| crate::size::by_type(by_type, || crate::size::wire_style(Family { base, dimensions: 0 }, crate::frame_fill(0)));
        let terminal = (input.x, input.y);
        let stub = wires.iter().find(|(points, _)| points.last() == Some(&terminal)).expect("a wire reaches the terminal");
        assert_eq!(stub.1, style(Base::Number), "the stub, by_type {by_type}");
        assert_eq!(stub.0.first(), Some(&(x + width, terminal.1)), "it starts at the right edge of the pill");
        let trunk = wires.iter().find(|(_, style_of)| *style_of == style(Base::Struct)).expect("the wire of the struct");
        assert!(trunk.0.last().is_some_and(|&(end_x, _)| end_x <= x + width && end_x >= x), "{:?} for a pill from {x} at {y}", trunk.0);
        if by_type {
            assert_eq!(stub.1.token, "type.number");
            assert_eq!(trunk.1.token, "type.struct");
        }
    }
}

/// The files of the programs that read a `Limits`, or that convert: `body` is that of `main`.
fn files_of(signature: &str, body: &str) -> [(&'static str, String); 6] {
    let taking = |name: &str, ty: &str| format!("labcraft 1\n\nfn {name}(v: {ty}) -> (w: {ty}) {{\n    w = v\n}}\n");
    let limits = "labcraft 1\n\ntype Limits = struct {\n    low: f64,\n    mv: f64[mV],\n    on: bool,\n    n: i32,\n    last_index: i32,\n    inner: Inner,\n}\n";
    [
        ("main.lcf", format!("labcraft 1\n\nuse core\n\nfn main{signature} {{\n{body}}}\n")),
        ("Limits.lct", limits.to_owned()),
        ("Inner.lct", "labcraft 1\n\ntype Inner = struct { low: f64, high: f64 }\n".to_owned()),
        ("plain.lcf", taking("plain", "f64")),
        ("volts.lcf", taking("volts", "f64[V]")),
        ("millivolts.lcf", taking("millivolts", "f64[mV]")),
    ]
}

/// The pills of `main`, each after the terminal that its wire reaches, with its whole conversion: `y.x .low`, `n →V (f64[mV]→f64[V])`.
fn pills(signature: &str, body: &str) -> Vec<String> {
    let files = files_of(signature, body);
    let (checked, names) = checked(&files.each_ref().map(|(shown, text)| (*shown, text.as_str())));
    assert!(checked.report.diagnostics().is_empty(), "{:?}\n{body}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let shown = |(&(body, wire), pill): (&(usize, usize), &crate::graph::Pill)| {
        let of = &graph.bodies[body];
        let end = match of.wires[wire].to {
            End::Node { node, terminal } => format!("{}.{}", graph.nodes[node].key, graph.nodes[node].inputs[terminal].name),
            End::Right(at) => of.right[at].terminal.name.clone(),
            end => format!("{end:?}"),
        };
        let conversion = pill.conversion.as_ref().map(|whole| format!(" ({whole})")).unwrap_or_default();
        format!("{end} {}{conversion}", pill.text)
    };
    let mut found: Vec<String> = graph.pills.iter().map(shown).collect();
    found.sort();
    found
}

/// Two programs that read one field: by a second name, and by its path where it is read.
const BY_NAME_OR_BY_PATH: [(&str, &str, &str, &[&str]); 7] = [
    ("(s: Limits) -> (y: f64)", "    m = s.low\n    y = core.abs(m)\n", "    y = core.abs(s.low)\n", &["y.x .low"]),
    ("(s: Limits) -> (y: f64)", "    m = s.inner\n    n = m.low\n    y = core.abs(n)\n", "    y = core.abs(s.inner.low)\n", &["y.x .inner.low"]),
    ("(s: Limits) -> (y: f64)", "    m = s\n    y = core.abs(m.low)\n", "    y = core.abs(s.low)\n", &["y.x .low"]),
    ("(s: Limits) -> (y: f64)", "    m = s.inner\n    y = core.abs(m.low)\n", "    y = core.abs(s.inner.low)\n", &["y.x .inner.low"]),
    (
        "(s: Limits) -> (y: f64, z: f64)",
        "    m = s.low\n    y = core.abs(m)\n    z = core.neg(m)\n",
        "    y = core.abs(s.low)\n    z = core.neg(s.low)\n",
        &["y.x .low", "z.x .low"],
    ),
    // In the structure where it is read, the line reads the struct at its notch.
    (
        "(s: Limits) -> (y: f64)",
        "    y = loop carry c = 0.0 {\n        m = s.low\n        t = core.add(c, m)\n        next c = t\n        until true\n    }\n",
        "    y = loop carry c = 0.0 {\n        t = core.add(c, s.low)\n        next c = t\n        until true\n    }\n",
        &["t.b .low"],
    ),
    (
        "(s: Limits) -> (y: f64)",
        "    y = loop carry c = 0.0 {\n        m = s.low\n        over = core.gt(c, 1.0)\n        next c = m\n        until over\n    }\n",
        "    y = loop carry c = 0.0 {\n        over = core.gt(c, 1.0)\n        next c = s.low\n        until over\n    }\n",
        &["next c .low"],
    ),
];

/// Notation 3.3: the pill has every field read since the terminal where the wire starts, once, whether a reader writes it or a line that
/// gives a second name (`m = s.low`), and stands where that of the path written at the reader does.
#[test]
fn the_pill_of_a_field_is_that_of_a_path_whatever_name_reads_it() {
    for (signature, by_name, by_path, expected) in BY_NAME_OR_BY_PATH {
        assert_eq!(pills(signature, by_path), expected, "{by_path}");
        assert_eq!(pills(signature, by_name), expected, "{by_name}");
    }
}

/// Notation 2.7, "A field of a struct": the wire of a struct goes up to the pill and the stub of the field past it, also when a second
/// name reads the field: the wires, the tooltips and the pill that a click opens are those of the path written at the reader.
#[test]
fn a_field_read_by_a_second_name_is_drawn_as_its_path_is() {
    for (signature, by_name, by_path, _) in BY_NAME_OR_BY_PATH {
        let [named, written] = [by_name, by_path].map(|body| {
            let files = files_of(signature, body);
            let drawing = drawing_with(&files.each_ref().map(|(shown, text)| (*shown, text.as_str())));
            let shapes = drawing.groups.iter().flat_map(|group| &group.shapes);
            let wires: Vec<Shape> = shapes.filter(|shape| matches!(shape, Shape::Wire { .. })).cloned().collect();
            let hints: Vec<String> = drawing.hints.iter().map(|hint| hint.text.clone()).collect();
            let read: Vec<_> =
                drawing.ports.iter().filter(|port| port.input).map(|port| (port.name.clone(), port.field.clone(), port.pill)).collect();
            (wires, hints, read)
        });
        assert_eq!(named, written, "{by_name}");
    }
}

/// Notation 4.2: a conversion that a line which gives a second name makes (`n = x`) shows before what reads that name too, in one pill
/// with the fields and with the conversion of the reader, from the type where the wire starts to the one that the terminal takes; none
/// when the two are one type, which leaves nothing to say. The types are those of the signatures.
#[test]
fn the_pill_of_a_conversion_goes_from_the_start_of_the_wire_to_what_reads_it() {
    let volts = "(f64[mV]\u{2192}f64[V])";
    let to_volts = |end: &str| format!("{end} \u{2192}V {volts}");
    let rows: [(&str, &str, Vec<String>); 6] = [
        ("(x: f64[mV]) -> (n: f64[V], y: f64[V])", "    n = x\n    y = core.abs(n)\n", vec![to_volts("n"), to_volts("y.x")]),
        ("(s: Limits) -> (n: f64[V], y: f64[V])", "    n = s.mv\n    y = core.abs(n)\n", vec![to_volts("n .mv"), to_volts("y.x .mv")]),
        (
            "(x: i16) -> (n: i32, y: f64)",
            "    n = x\n    y = plain(n)\n",
            vec!["n \u{2192} (i16\u{2192}i32)".to_owned(), "y.v \u{2192} (i16\u{2192}f64)".to_owned()],
        ),
        ("(x: f64[mV]) -> (n: f64[V], y: f64[mV])", "    n = x\n    y = millivolts(n)\n", vec![to_volts("n")]),
        ("(s: Limits) -> (n: f64[V], y: f64[mV])", "    n = s.mv\n    y = millivolts(n)\n", vec![to_volts("n .mv"), "y.v .mv".to_owned()]),
        // The conversion that the reader makes by itself.
        ("(s: Limits) -> (y: f64[V])", "    m = s.mv\n    y = volts(m)\n", vec![to_volts("y.v .mv")]),
    ];
    for (signature, body, expected) in rows {
        assert_eq!(pills(signature, body), expected, "{body}");
    }
    // Whole in the tooltip of each terminal, and in `data-conversion` (cli.md 7.2).
    let files = files_of("(x: f64[mV]) -> (n: f64[V], y: f64[V], z: f64[V])", "    n = x\n    y = core.abs(n)\n    z = core.neg(n)\n");
    let drawing = drawing_with(&files.each_ref().map(|(shown, text)| (*shown, text.as_str())));
    let whole = "f64[mV]\u{2192}f64[V]";
    assert_eq!(drawing.hints.iter().filter(|hint| hint.text.ends_with(&format!("converted: {whole}"))).count(), 3);
    assert_eq!(super::wire_into(&drawing, "z.x").map(|wire| wire.conversions.clone()), Some(vec![whole.to_owned(); 3]));
}

/// Notation 3.3 and 5: a value given a second name outside a structure and read inside enters it under that name, so what stands on its wire
/// shows once, before the edge, the outermost one of several; inside, only what a line or a reader there adds, from the notch on. A
/// selector is the notch of its value.
#[test]
fn a_second_name_that_enters_a_structure_shows_its_way_before_the_edge() {
    let looped = |lines: &str, read: &str| {
        format!("{lines}    y = loop carry c = 0.0 {{\n        t = core.add(c, {read})\n        next c = t\n        until true\n    }}\n")
    };
    let limits = "(s: Limits) -> (y: f64)";
    let nested = "    m = s.low\n    y = loop {\n        w = match on {\n            true => {\n                t = core.abs(m)\n                \
                  yield t\n            }\n            false => yield 0.0\n        }\n        last w\n        until true\n    }\n";
    let selected = "    m = s.on\n    y = match m {\n        true => {\n            t = core.not(m)\n            yield t\n        }\n        \
                    false => yield false\n    }\n";
    let volts = "\u{2192}V (f64[mV]\u{2192}f64[V])";
    let rows: [(&str, String, Vec<String>); 7] = [
        (limits, looped("    m = s.low\n", "m"), vec!["y.s.low .low".to_owned()]),
        (limits, looped("    m = s.inner\n", "m.low"), vec!["t.b .low".to_owned(), "y.s.inner .inner".to_owned()]),
        (limits, looped("    m = s.inner\n    n = m.low\n", "n"), vec!["y.m.low .inner.low".to_owned()]),
        (
            "(s: Limits) -> (y: f64, z: f64)",
            looped("    m = s.low\n    z = core.abs(m)\n", "m"),
            vec!["y.s.low .low".to_owned(), "z.x .low".to_owned()],
        ),
        ("(s: Limits, on: bool) -> (y: f64)", nested.to_owned(), vec!["y.s.low .low".to_owned()]),
        ("(s: Limits) -> (y: bool)", selected.to_owned(), vec!["y.m .on".to_owned()]),
        (
            "(x: f64[mV], c0: f64[V]) -> (n: f64[V], y: f64[V])",
            looped("    n = x\n", "n").replace("c = 0.0", "c = c0"),
            vec![format!("n {volts}"), format!("y.x {volts}")],
        ),
    ];
    for (signature, body, expected) in rows {
        assert_eq!(pills(signature, &body), expected, "{body}");
    }
}

/// The edge of the loop takes `s.low`, a number, as on its notch inside: before it, the wire of the struct up to the pill, then the stub
/// of the field. The pill has room of its own beside the block that stands before the loop. The wire is of all `s`, so the notch of the
/// field has no `Port::group`.
#[test]
fn the_wire_of_a_second_name_is_that_of_the_struct_up_to_the_pill_before_the_edge() {
    let body = "    a = core.abs(1.0)\n    m = s.inner.low\n    y = loop carry c = a {\n        t = core.add(c, m)\n        next c = t\n        \
                until true\n    }\n";
    let files = files_of("(s: Limits) -> (y: f64)", body);
    let drawing = drawing_with(&files.each_ref().map(|(shown, text)| (*shown, text.as_str())));
    let edge = drawing.ports.iter().find(|port| port.input && port.name.is_empty() && port.caption == "s.inner.low").unwrap();
    assert_eq!(edge.field, "inner.low");
    let (left, _, width, _) = edge.pill.unwrap();
    let before = drawing.placed.iter().find(|placed| placed.name == "a").unwrap();
    assert!(before.x + before.width < left && left + width < edge.x, "{left}, {width} between {} and {}", before.x + before.width, edge.x);
    let wire = super::wire_into(&drawing, "y.s.inner.low").unwrap();
    assert_eq!(wire.from.as_deref(), Some("fn.s"));
    let style = |base: Base| crate::size::wire_style(Family { base, dimensions: 0 }, crate::frame_fill(0));
    let ends = |shape: &Shape, at: (i64, i64), of: Base| matches!(shape, Shape::Wire { points, style: found } if points.last() == Some(&at) && *found == style(of));
    let shapes = || drawing.groups.iter().flat_map(|group| &group.shapes);
    assert!(shapes().any(|shape| ends(shape, (left, edge.y), Base::Struct) || ends(shape, (left + width, edge.y), Base::Struct)), "up to the pill");
    assert!(shapes().any(|shape| ends(shape, (edge.x, edge.y), Base::Number)), "past the pill");
    let hints = drawing.hints.iter().filter(|hint| hint.text == "s.inner.low: f64").count();
    assert_eq!(hints, 2, "the terminal and the notch");
    let notch = drawing.ports.iter().find(|port| port.notch && port.caption == "s.inner.low").expect("the notch");
    let value = drawing.ports.iter().find(|port| !port.input && port.name == "s").expect("the input `s` of the function");
    assert!(value.group.is_some(), "`s` has the group of its wire");
    assert_eq!(notch.group, None, "the notch of a field has none");
}

/// Notation 2.2: a pill stands before the structure that its wire enters, in room of its own, clear of the block before it: at a carry and at a
/// selector, by a path and by a second name; at a range of two fields, whichever is the longer.
#[test]
fn the_pill_before_an_input_of_a_structure_covers_no_block() {
    let looped = |lines: &str, start: &str| {
        format!(
            "    a = core.abs(1.0)\n{lines}    y, z = loop carry d = a, carry c = {start} {{\n        t = core.add(c, d)\n        next d = t\n        \
             next c = d\n        until true\n    }}\n"
        )
    };
    let chosen = |lines: &str, on: &str| {
        format!("    a = core.abs(1.0)\n{lines}    y = match {on} {{\n        true => yield a\n        false => yield 0.0\n    }}\n")
    };
    let ranged =
        |bounds: &str| format!("    a = core.abs(1.0)\n    y = for i in {bounds} {{\n        t = core.add(a, 1.0)\n        collect t\n    }}\n");
    let (two, one, many) = ("(s: Limits) -> (y: f64, z: f64)", "(s: Limits) -> (y: f64)", "(s: Limits) -> (y: [f64])");
    for (signature, body) in [
        (two, looped("", "s.inner.low")),
        (two, looped("    m = s.inner.low\n", "m")),
        (one, chosen("", "s.on")),
        (one, chosen("    m = s.on\n", "m")),
        (many, ranged("s.last_index..s.n")),
        (many, ranged("s.n..s.last_index")),
    ] {
        let files = files_of(signature, &body);
        let drawing = drawing_with(&files.each_ref().map(|(shown, text)| (*shown, text.as_str())));
        // The pills that the wires draw, a box each; the box of a constant is of its node.
        let shapes = drawing.groups.iter().filter(|group| group.wire.is_some()).flat_map(|group| &group.shapes);
        let left = shapes.filter_map(|shape| match shape {
            Shape::Rect { x, paint, .. } if paint.fill_token() == Some("pill.fill") => Some(*x),
            _ => None,
        });
        let left = left.min();
        let before = drawing.placed.iter().find(|placed| placed.name == "a").unwrap();
        let right = before.x + before.width;
        assert!(left.is_some_and(|left| left > right), "a pill from {left:?}, a block up to {right}\n{body}");
    }
}

/// No pill where a line says nothing of the value: a second name alone, of an error too, and an order wire, which carries no value.
/// `yield`, `last`, `collect` and `until` show none yet, whoever reads the field, and the wire of `m` to them is that of a number.
#[test]
fn what_shows_no_pill() {
    let limits = "(s: Limits, on: bool) -> (y: f64)";
    let in_an_arm = |lines: &str| format!("    y = match on {{\n        true => {{\n{lines}        }}\n        false => yield 0.0\n    }}\n");
    for (signature, body) in [
        ("(x: f64) -> (y: f64)", "    m = x\n    y = core.abs(m)\n".to_owned()),
        ("(e: error) -> (err: error)", "    e1 = e\n    err = e1\n".to_owned()),
        ("(s: Limits, x: f64) -> (y: f64)", "    m = s.low\n    y = core.abs(x, after: m)\n".to_owned()),
        (limits, in_an_arm("            yield s.low\n")),
        (limits, in_an_arm("            m = s.low\n            yield m\n")),
        (limits, "    y = loop {\n        m = s.low\n        last m\n        until on\n    }\n".to_owned()),
        ("(s: Limits, xs: [f64]) -> (y: [f64])", "    y = for x in xs {\n        m = s.low\n        collect m\n    }\n".to_owned()),
        ("(s: Limits, x: f64) -> (y: f64)", "    y = loop {\n        m = s.on\n        last x\n        until m\n    }\n".to_owned()),
    ] {
        assert_eq!(pills(signature, &body), Vec::<String>::new(), "{body}");
    }
    let files = files_of(limits, &in_an_arm("            m = s.low\n            yield m\n"));
    let (checked, names) = checked(&files.each_ref().map(|(shown, text)| (*shown, text.as_str())));
    let graph = graph(&checked, &names, "main.lcf");
    let given = graph.bodies.iter().skip(1).flat_map(|body| &body.wires).find(|wire| matches!(wire.to, End::Right(_)));
    assert_eq!(given.map(|wire| wire.family), Some(Family { base: Base::Number, dimensions: 0 }));
}

/// A chain of second names, as long as the file, is followed one link at a time: its last name has the pill of its first line.
#[test]
fn a_long_chain_of_second_names_keeps_its_field() {
    let links = 5_000;
    let lines: String = (1..links).map(|at| format!("    a{at} = a{}\n", at - 1)).collect();
    let body = format!("    a0 = s.low\n{lines}    y = core.abs(a{})\n", links - 1);
    assert_eq!(pills("(s: Limits) -> (y: f64)", &body), ["y.x .low"]);
}

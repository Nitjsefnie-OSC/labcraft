//! The units of the inputs and the outputs of a function, as their type writes them (spec 3.3, "Name of the result"): the text follows the name
//! that is shown, not where the value came from. `mV/V`, `V/kV` and `mm/m` are one unit, whose own name is `mm/m`.

use std::fmt::Write as _;

use labcraft_types::{MAX_NESTING, Unit, parse_unit};

use super::drawing_with;
use crate::values::title_of;
use crate::{Drawing, Port};

const MAIN: &str = "labcraft 1

use core

fn main(bridge: f64[mV/V], ramp: f64[mV/s], cells: [f64[mV/V]], on: bool) -> (out: f64[mV/V], peak: f64[mV/V], every: [f64[mV/V]], bare: f64[mV/s]) {
    out = gain(bridge)
    half = gain(bridge)
    second = bridge
    peak = match on {
        true => {
            sum = core.add(half, second)
            yield sum
        }
        false => yield bridge
    }
    every = cells
    bare = ramp
}
";
const GAIN: &str = "labcraft 1\n\nfn gain(value: f64[V/kV]) -> (scaled: f64[V/kV]) {\n    scaled = value\n}\n";

/// The unit and the type that a port shows.
fn shown<'d>(drawing: &'d Drawing, port: &'d Port) -> (Option<&'d str>, &'d str) {
    (port.unit.as_deref(), port.ty.and_then(|ty| drawing.types.get(ty)).map_or("", String::as_str))
}

/// What the ports that `is` picks show: all of them the same.
#[track_caller]
fn the_port(drawing: &Drawing, is: impl Fn(&Port) -> bool) -> (Option<&str>, &str) {
    let mut found = drawing.ports.iter().filter(|port| is(port)).map(|port| shown(drawing, port));
    let first = found.next().expect("such a port");
    assert!(found.all(|other| other == first));
    first
}

#[test]
fn each_name_shows_the_units_that_its_own_type_writes() {
    let drawing = drawing_with(&[("main.lcf", MAIN), ("gain.lcf", GAIN)]);
    let of_function = |caption: &str| the_port(&drawing, |port| port.frame && port.placed.is_none() && port.caption == caption);
    assert_eq!(of_function("bridge"), (Some("mV/V"), "f64[mV/V]"));
    assert_eq!(of_function("ramp"), (Some("mV/s"), "f64[mV/s]"));
    assert_eq!(of_function("cells"), (None, "[f64[mV/V]]"));
    assert_eq!(of_function("out"), (Some("mV/V"), "f64[mV/V]"));
    assert_eq!(of_function("bare"), (Some("mV/s"), "f64[mV/s]"));
    // A call shows the names of what it calls, with the units of its signature, whatever its line binds.
    for name in ["out", "half"] {
        assert_eq!(the_port(&drawing, |port| port.input && port.name == format!("{name}.value")), (Some("V/kV"), "f64[V/kV]"), "{name}");
        assert_eq!(the_port(&drawing, |port| !port.input && !port.frame && port.name == name), (Some("V/kV"), "f64[V/kV]"), "{name}");
    }
    // The result of an operation has no type that writes its unit, nor has a name of the body, though it holds such a value.
    assert_eq!(the_port(&drawing, |port| !port.input && !port.frame && port.name == "sum"), (Some("mm/m"), "f64[mm/m]"));
    let inside = |caption: &str| the_port(&drawing, |port| port.notch && port.caption == caption);
    assert_eq!(inside("half"), (Some("mm/m"), "f64[mm/m]"));
    // Where an input enters a structure, and what a structure gives an output of the function, by their names.
    assert_eq!(inside("bridge"), (Some("mV/V"), "f64[mV/V]"));
    assert_eq!(the_port(&drawing, |port| !port.input && !port.frame && port.name == "peak"), (Some("mV/V"), "f64[mV/V]"));
    // The type under the pointer is that of the terminal where the wire starts.
    let wire =
        |value: &str| drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.value == value).map(|wire| wire.ty.as_str());
    assert_eq!((wire("ramp"), wire("half"), wire("sum")), (Some("f64[mV/s]"), Some("f64[V/kV]"), Some("f64[mm/m]")));
}

/// The values of a run are found by the types that the trace writes, which name each value by what its line binds: `half`, that `gain` gives as
/// `scaled`, is a name of the body.
#[test]
fn the_values_of_a_trace_are_read_in_the_units_that_it_writes() {
    let cell = "labcraft 1\n\ntype Cell = struct {\n    ratio: f64[mV/V],\n    slope: f64[mm/m],\n}\n";
    let main = MAIN.replace("ramp: ", "cell: Cell, ramp: ");
    let drawing = drawing_with(&[("main.lcf", &main), ("gain.lcf", GAIN), ("Cell.lct", cell)]);
    let inputs: Vec<(&str, &str)> = drawing.trace.inputs.iter().map(|input| (input.name.as_str(), input.ty.as_str())).collect();
    assert_eq!(inputs, [("bridge", "f64[mV/V]"), ("cell", "Cell"), ("ramp", "f64[mV/s]"), ("cells", "[f64[mV/V]]"), ("on", "bool")]);
    let wires = drawing.trace.nodes.iter().flat_map(|node| &node.wires);
    let mut wires: Vec<(&str, &str)> = wires.map(|wire| (wire.name.as_str(), wire.ty.as_str())).collect();
    wires.sort_unstable();
    assert_eq!(wires, [("half", "f64[mm/m]"), ("out", "f64[mV/V]"), ("peak", "f64[mV/V]"), ("sum", "f64[mm/m]")]);
    for (json, ty, text) in [
        (r#""2.0 mV/V""#, "f64[mV/V]", "2.0 mV/V"),
        (r#""2.0 mm/m""#, "f64[mm/m]", "2.0 mm/m"),
        (r#"["2.0 mV/V","3.0 mV/V"]"#, "[f64[mV/V]]", "[2.0 mV/V, 3.0 mV/V]"),
        // The input writes `ratio` as the declaration of its type does, a name of the body by the name of the unit.
        (r#"{"ratio":"1.0 mV/V","slope":"4.0 mm/m"}"#, "Cell", "Cell { ratio: 1.0 mV/V, slope: 4.0 mm/m }"),
        (r#"{"ratio":"1.0 mm/m","slope":"4.0 mm/m"}"#, "Cell", "Cell { ratio: 1.0 mm/m, slope: 4.0 mm/m }"),
        // Another unit does not fit the type: the JSON stays as it is.
        (r#"["2.0 V"]"#, "[f64[mV/V]]", r#"["2.0 V"]"#),
    ] {
        assert_eq!(title_of(json, ty, &drawing.trace.types), text, "{json}: {ty}");
    }
}

/// A name of a body inside is another value than the output of its name: the trace writes its unit by its name.
#[test]
fn a_name_inside_a_loop_is_read_by_the_name_of_its_unit() {
    let main = "labcraft 1\n\nuse core\n\nfn main(vs: [f64[mV/V]]) -> (y: f64[mV/V]) {\n    _, y = for v in vs, carry acc = 0.0 mm/m {\n        y = core.add(v, acc)\n        next acc = y\n        last y\n    }\n}\n";
    let drawing = drawing_with(&[("main.lcf", main)]);
    let wires = drawing.trace.nodes.iter().flat_map(|node| &node.wires).filter(|wire| wire.name == "y");
    let mut types: Vec<&str> = wires.map(|wire| wire.ty.as_str()).collect();
    types.sort_unstable();
    assert_eq!(types, ["f64[mV/V]", "f64[mm/m]"]);
}

/// Each unit that a terminal of the function shows reads back to the unit that its type writes, in a signature of every product, quotient and
/// power of these units.
#[test]
fn each_unit_shown_reads_back_to_the_unit_of_its_type() {
    let names = ["V", "mV", "kW", "h", "s", "mm", "kg", "A", "Hz", "min"];
    let mut written: Vec<String> = Vec::new();
    for a in names {
        for b in names {
            written.extend([format!("{a}*{b}"), format!("{a}/{b}"), format!("{a}^2/{b}"), format!("{a}/({b}*K)"), format!("1/{a}/{b}^2")]);
        }
    }
    let (mut inputs, mut outputs, mut lines) = (String::new(), String::new(), String::new());
    for (at, unit) in written.iter().enumerate() {
        let comma = if at == 0 { "" } else { ", " };
        write!(inputs, "{comma}i{at}: f64[{unit}]").unwrap();
        write!(outputs, "{comma}o{at}: f64[{unit}]").unwrap();
        writeln!(lines, "    o{at} = i{at}").unwrap();
    }
    let drawing = drawing_with(&[("main.lcf", &format!("labcraft 1\n\nfn main({inputs}) -> ({outputs}) {{\n{lines}}}\n"))]);
    let mut spelled = 0;
    for (at, text) in written.iter().enumerate() {
        let unit = parse_unit(text, MAX_NESTING).unwrap();
        for name in [format!("i{at}"), format!("o{at}")] {
            let (shown, ty) = the_port(&drawing, |port| port.frame && port.caption == name);
            if unit == Unit::ONE {
                assert_eq!((shown, ty), (None, "f64"), "{text}");
                continue;
            }
            let shown = shown.unwrap_or_else(|| panic!("no unit: {text}"));
            assert_eq!(parse_unit(shown, MAX_NESTING), Ok(unit), "{shown}: {text}");
            assert_eq!(ty, format!("f64[{shown}]"));
            spelled += usize::from(shown != unit.to_string());
        }
    }
    assert!(spelled > written.len(), "{spelled} of them are written otherwise than by the name of the unit");
}

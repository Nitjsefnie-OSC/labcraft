//! The whole text of a value (notation 6.1), as the tooltip of its wire gives it. The JSON is that of commands.md 5, and each
//! text expected is written by hand from cli.md 6.7 and spec 5.4.

use super::drawing_with;
use crate::values::title_of;

const MAIN: &str = "labcraft 1

fn main(
    volts: [f64[V]],
    texts: [string],
    grid: [i32; 2],
    wave: waveform<f64[V]>,
    one: Reading,
    many: [Reading],
    held: Held,
    rest: Rest,
    shape: Shape,
    shapes: [Shape],
    raw: bytes,
    phasor: c128[V],
    err: error,
    ok: bool,
) -> (out: bool) {
    out = ok
}
";
const READING: &str = "labcraft 1\n\ntype Reading = struct {\n    name: string,\n    volt: f64[V],\n}\n";
const SHAPE: &str = "labcraft 1\n\ntype Shape = enum {\n    Dot,\n    Disc(f64[V], string),\n}\n";
const HELD: &str = "labcraft 1

type Held = struct {
    volts: [f64[V]],
    at: timestamp,
    took: duration,
    count: u64,
}
";
const REST: &str = "labcraft 1

type Rest = struct {
    raw: bytes,
    phasor: c128[V],
    err: error,
    shape: Shape,
    ok: bool,
}
";

/// The title of each value, by its JSON and its type.
fn titled(values: &[(&str, &str, &str)]) {
    let drawing = drawing_with(&[("main.lcf", MAIN), ("Reading.lct", READING), ("Shape.lct", SHAPE), ("Held.lct", HELD), ("Rest.lct", REST)]);
    for (json, ty, text) in values {
        assert_eq!(title_of(json, ty, &drawing.trace.types), *text, "{json}: {ty}");
    }
}

#[test]
fn a_value_that_holds_others_is_written_as_run_writes_it() {
    let held = r#"{"volts":["1.0 V"],"at":"1970-01-01T00:00:00.100000000Z","took":"0.1 s","count":"9007199254740993"}"#;
    let rest = r#"{"raw":{"base64":"Cv8="},"phasor":{"re":"1.0 V","im":"-0.5 V"},"err":null,"shape":"Shape.Dot","ok":true}"#;
    titled(&[
        (r#"["5.0 V","6.0 V"]"#, "[f64[V]]", "[5.0 V, 6.0 V]"),
        ("[]", "[f64[V]]", "[]"),
        ("[[1,2],[3,4]]", "[i32; 2]", "[[1, 2], [3, 4]]"),
        // A `string` that reads as a number keeps its quotes, and a control is written with its escape.
        (r#"["5.0 V","a\nb","\u001b"]"#, "[string]", r#"["5.0 V", "a\nb", "\u{1b}"]"#),
        (r#"{"name":"15.0 W","volt":"5.0 V"}"#, "Reading", r#"Reading { name: "15.0 W", volt: 5.0 V }"#),
        (
            r#"[{"name":"5.0 V","volt":"nan V"},{"name":"","volt":"-inf V"}]"#,
            "[Reading]",
            r#"[Reading { name: "5.0 V", volt: nan V }, Reading { name: "", volt: -inf V }]"#,
        ),
        (held, "Held", "Held { volts: [1.0 V], at: 1970-01-01T00:00:00.100000000Z, took: 0.1 s, count: 9007199254740993 }"),
        (rest, "Rest", "Rest { raw: 0aff, phasor: 1.0 - 0.5i V, err: none, shape: Shape.Dot, ok: true }"),
        (
            r#"{"t0":"1970-01-01T00:00:00.000000000Z","dt":"0.001 s","samples":["0.0 V","0.5 V"]}"#,
            "waveform<f64[V]>",
            "{ t0: 1970-01-01T00:00:00.000000000Z, dt: 0.001 s, samples: [0.0 V, 0.5 V] }",
        ),
        (r#"{"Shape.Disc":["2.0 V","2.0 V"]}"#, "Shape", r#"Shape.Disc(2.0 V, "2.0 V")"#),
        (r#"["Shape.Dot",{"Shape.Disc":["2.0 V","x"]}]"#, "[Shape]", r#"[Shape.Dot, Shape.Disc(2.0 V, "x")]"#),
        (r#"{"base64":"Cv8D"}"#, "bytes", "0aff03"),
        (r#"{"re":"1.0 V","im":"-0.5 V"}"#, "c128[V]", "1.0 - 0.5i V"),
    ]);
}

/// An error inside a struct is written as `Run` does, with those merged into it; its place is in the JSON of the error alone.
#[test]
fn an_error_keeps_its_place_only_when_it_is_alone() {
    let other = r#"{"category":"visa","code":0,"message":"","origin":{"function":"f","node":"n","file":"f.lcf","line":3,"callers":[]}}"#;
    let error = format!(r#"{{"category":"io.timeout","code":-7,"message":"no answer","others":[{other}]}}"#);
    let rest = format!(r#"{{"raw":{{"base64":""}},"phasor":{{"re":"0.0 V","im":"0.0 V"}},"err":{error},"shape":"Shape.Dot","ok":false}}"#);
    let text = "Rest { raw: , phasor: 0.0 + 0.0i V, err: io.timeout (-7): no answer; visa, shape: Shape.Dot, ok: false }";
    titled(&[(&rest, "Rest", text), (&error, "error", &labcraft_types::cut_text(&error))]);
}

/// What the trace cut (commands.md 5): as `Run` cuts it where the trace gives the length, else the mark of the trace.
#[test]
fn a_value_that_the_trace_cut_says_how_much_there_is() {
    let cut = |text: &str| format!("{text}\n(cut by the trace)");
    titled(&[
        (r#"{"$len":65,"$head":["1.0 V","2.0 V"]}"#, "[f64[V]]", &cut("[1.0 V, 2.0 V, \u{2026} 65 elements in all]")),
        (r#"{"$len":70,"$head":[[1,2],{"$len":80,"$head":[3]}]}"#, "[i32; 2]", &cut("[[1, 2], [3, \u{2026} 80 in all], \u{2026} 70 in all]")),
        (r#"[{"$len":1001,"$head":"5.0 V"}]"#, "[string]", &cut("[\"5.0 V\"\u{2026} 1001 code points in all]")),
        (r#"{"$len":1001,"$head":{"base64":"Cv8D"}}"#, "bytes", &cut("0aff03\u{2026} 1001 bytes in all")),
        (r#"["1.0 V",{"$cut":true}]"#, "[f64[V]]", &cut(r#"[1.0 V, {"$cut":true}]"#)),
        (r#"[{"name":"a","volt":{"$cut":true}},{"$cut":true}]"#, "[Reading]", &cut(r#"[Reading { name: "a", volt: {"$cut":true} }, {"$cut":true}]"#)),
        (r#"{"name":"5.0 V","$cut":true}"#, "Reading", &cut(r#"Reading { name: "5.0 V", "$cut":true }"#)),
        (r#"{"Shape.Disc":["2.0 V",{"$cut":true}]}"#, "Shape", &cut(r#"Shape.Disc(2.0 V, {"$cut":true})"#)),
        (r#"{"$cut":true}"#, "Reading", &cut(r#"{"$cut":true}"#)),
    ]);
}

/// A type that the program does not know, and a value that does not fit its type, keep the JSON: the file changed after the run.
#[test]
fn a_value_whose_type_is_not_known_keeps_its_json() {
    let kept = [
        (r#"{"name":"15.0 W","volt":"5.0 V"}"#, "Gone"),
        (r#"["5.0 V"]"#, "[f64[A]]"),
        // Another unit, another field, a field more, a field less, another variant, too many values, another kind of value.
        (r#"["5.0 V","6.0 mV"]"#, "[f64[V]]"),
        (r#"{"name":"15.0 W","amp":"5.0 V"}"#, "Reading"),
        (r#"{"name":"15.0 W","volt":"5.0 V","more":1}"#, "Reading"),
        (r#"{"name":"15.0 W"}"#, "Reading"),
        (r#"["Shape.Square"]"#, "[Shape]"),
        (r#"{"Shape.Disc":["2.0 V","x",1]}"#, "Shape"),
        (r#"[[1,2],3]"#, "[i32; 2]"),
        (r#"{"name":15.0,"volt":"5.0 V"}"#, "Reading"),
    ];
    titled(&kept.map(|(json, ty)| (json, ty, json)));
}

/// Only what a tooltip shows is read, and a value deeper than a trace writes ends no stack.
#[test]
fn a_long_or_deep_value_is_read_no_further_than_it_shows() {
    let long = format!("[{}", r#""1.0 V","#.repeat(10_000));
    let deep = "[".repeat(100_000);
    let shown = format!("[{}", "1.0 V, ".repeat(30)).chars().take(199).collect::<String>() + "\u{2026}";
    let kept = labcraft_types::cut_text(&deep).into_owned();
    // The array never ends: reading it whole would refuse it.
    titled(&[(&long, "[f64[V]]", &shown), (&deep, "[i32; 2]", &kept)]);
}

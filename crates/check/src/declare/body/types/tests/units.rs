//! The unit of an input or an output of a function in what a message says, as its type writes it (spec 3.3, "Name of the result"). By hand:
//! `mV/s` is named `m^2*g/s^4/A`, and `mV/V` is named `mm/m`.

use labcraft_types::with_named_units;

use super::{diagnostics, program};

/// The functions that a body here calls.
const CALLED: [(&str, &str); 4] = [
    ("takes.lcf", "fn takes(slope: f64[mV/s]) -> (n: i32) {\n    n = 1\n}"),
    ("makes.lcf", "fn makes() -> (slope: f64[mV/s]) {\n    slope = 1 mV/s\n}"),
    ("each.lcf", "fn each(slopes: f64[mV/s]...) -> (n: i32) {\n    n = 1\n}"),
    ("applies.lcf", "fn applies(f: fn(f64[mV/s]) -> (f64[V])) -> (n: i32) {\n    n = 1\n}"),
];

/// What the one mistake of this file says: its message, then its types, then its fixes and what they write.
fn said(text: &str) -> String {
    let mut files = vec![("f.lcf", text)];
    files.extend_from_slice(&CALLED);
    let found = diagnostics(&files);
    let [diagnostic] = found.as_slice() else { panic!("{text}\n{found:#?}") };
    let mut said = vec![diagnostic.message.clone()];
    said.extend(diagnostic.expected.iter().chain(&diagnostic.found).cloned());
    said.extend(diagnostic.related.iter().map(|related| related.message.clone()));
    for fix in &diagnostic.fixes {
        said.push(fix.title.clone());
        said.extend(fix.edits.iter().map(|edit| edit.text.clone()));
    }
    said.join("\n")
}

/// Each text with the inputs, the outputs and the body that give it, and nothing of the name of the unit beside it.
#[test]
fn a_message_on_an_input_or_an_output_shows_its_unit_as_its_type_writes_it() {
    let rows = [
        // Of two wires, the first and the second.
        ("v: f64[V], r: f64[mV/s]", "y: f64[V]", "y = core.add(v, r)", "`f64[V]` and `f64[mV/s]` have different dimensions"),
        ("v: f64[V], r: f64[mV/s]", "y: f64[V]", "y = core.add(r, v)", "`f64[mV/s]` and `f64[V]` have different dimensions"),
        // An output, an input of a function that is called, and what it gives.
        ("r: f64[mV/s]", "y: f64[V]", "y = r", "`y` has the type `f64[V]`, and this is `f64[mV/s]`"),
        ("v: f64[V]", "y: f64[mV/s]", "y = v", "`y` has the type `f64[mV/s]`, and this is `f64[V]`"),
        ("v: f64[V]", "n: i32", "n = takes(v)", "`slope` expects `f64[mV/s]`, and this is `f64[V]`"),
        ("v: f64[V]", "n: i32", "n = each(1 mV/s, v)", "`slopes` expects `f64[mV/s]`, and this is `f64[V]`"),
        ("", "y: f64[V]", "y = makes()", "`y` has the type `f64[V]`, and this is `f64[mV/s]`"),
        ("g: fn(f64[V]) -> (f64[V])", "n: i32", "n = applies(g)", "the type expected, `fn(f64[mV/s]) -> (f64[V])`"),
        ("g: fn(f64[mV/s]) -> (f64[V]), v: f64[V]", "y: f64[V]", "y = core.call(g, v)", "expects `f64[mV/s]`, and this is `f64[V]`"),
        // An arm, an element, a carry.
        ("c: bool, r: f64[mV/s], v: f64[V]", "", "x = match c {\ntrue => yield r\nfalse => yield v\n}", "this arm decides the type: `f64[mV/s]`"),
        ("c: bool, r: f64[mV/s], v: f64[V]", "", "x = match c {\ntrue => yield v\nfalse => yield r\n}", "this arm gives `f64[mV/s]`"),
        ("r: f64[mV/s], v: f64[V]", "", "x = [r, v]", "one type, `f64[mV/s]`, and this one is `f64[V]`"),
        ("r: f64[mV/s], v: f64[V]", "", "x = loop carry c = v {\nnext c = r\nuntil true\n}", "`carry c: f64[mV/s] = …`"),
        ("r: f64[mV/s]", "", "x = loop carry c: f64[V] = r {\nnext c = c\nuntil true\n}", "its initial value is `f64[mV/s]`"),
        // What is made of it: an array and its rows, the array of a variadic input.
        ("rs: [f64[mV/s]], v: f64[V]", "", "x = array.push(rs, v)", "`item` expects `f64[mV/s]`, and this is `f64[V]`"),
        ("rows: [f64[mV/s]; 2], v: f64[V]", "", "x = array.push(rows, v)", "`item` expects `[f64[mV/s]]`, and this is `f64[V]`"),
        ("rs: [f64[mV/s]], vs: [f64[V]]", "", "x = array.concat(rs, vs)", "expects `[f64[mV/s]]`, and this is `[f64[V]]`"),
        ("rs: f64[mV/s]...", "y: f64[V]", "y = rs", "this is `[f64[mV/s]]`"),
        // A field, a structure, a template.
        ("r: f64[mV/s]", "y: f64[V]", "y = r.top", "a value of type `f64[mV/s]` has no fields"),
        ("r: f64[mV/s]", "", "x = match r {\n_ => yield 1\n}", "this is `f64[mV/s]`"),
        ("r: f64[mV/s]", "", "x = for i in r {\ncollect i\n}", "this is `f64[mV/s]`"),
        ("r: f64[mV/s]", "t: string", "t = string.format(\"{r:x}\", r: r)", "this is `f64[mV/s]`"),
        // The unit that a fix writes.
        ("", "y: f64[mV/V]", "y = 5", "Write `5 mV/V`"),
        ("r: f64[mV/V]", "y: f64[mV/V]", "y = core.add(r, 5)", "Write `5 mV/V`"),
        ("x: f64[mV/V] = 5", "", "_ = 1", "Write `5 mV/V`"),
        ("x: f64", "y: f64[mV/s]", "y = x", "x2 = core.with_unit(x, [mV/s])"),
        ("r: f64[mV/s]", "y: f64", "y = r", "r2 = core.unitless(r, [mV/s])"),
        ("r: f64[mV/s]", "y: f64", "y = core.unitless(r, [V])", "such as `[mV/s]`, and this is `[V]`"),
        // Nested too deep to read back in a fix, which writes the name then.
        ("", "y: f64[(((((((((mV*s)))))))))]", "y = 5", "no dimension (3.4)\n5 mWb"),
        ("x: f64", "y: f64[(((((((((mV*s)))))))))]", "y = x", "x2 = core.with_unit(x, [mWb])"),
        ("r: f64[(((((((((mV*s)))))))))]", "y: f64", "y = r", "r2 = core.unitless(r, [mWb])"),
        ("r: f64[(((((((((mV*s)))))))))]", "y: f64", "y = core.unitless(r, [V])", "Use `[mWb]`\n[mWb]"),
    ];
    let differ: Vec<String> = rows
        .iter()
        .filter_map(|(inputs, outputs, body, wanted)| {
            let said = said(&program(inputs, outputs, body));
            let names_a_unit = !wanted.contains("s^4") && ["s^4", "mm/m"].iter().any(|name| said.contains(name));
            (!said.contains(wanted) || names_a_unit).then(|| format!("{body}: wanted {wanted}\n{said}\n"))
        })
        .collect();
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// The text follows the name that is shown, and not where the value came from.
#[test]
fn another_name_in_a_body_keeps_the_name_of_its_unit() {
    let rows = [
        ("r: f64[mV/s]", "y: f64[V]", "k = r\ny = k", "this is `f64[m^2*g/s^4/A]`"),
        ("r: f64[mV/s]", "y: f64[V]", "y = core.neg(r)", "this is `f64[m^2*g/s^4/A]`"),
        ("", "y: f64[V]", "k = makes()\ny = k", "this is `f64[m^2*g/s^4/A]`"),
        ("v: f64[V]", "", "x = loop carry c: f64[mV/s] = v {\nnext c = c\nuntil true\n}", "`c` has the type `f64[m^2*g/s^4/A]`"),
        // A name of a loop that is the name of the output too.
        (
            "rs: [f64[mV/s]]",
            "y: f64[mV/s]",
            "_ = for r in rs {\ny = core.neg(r)\nz = y.top\n}\ny = 1 mV/s",
            "of type `f64[m^2*g/s^4/A]` has no fields",
        ),
    ];
    for (inputs, outputs, body, wanted) in rows {
        let said = said(&program(inputs, outputs, body));
        assert!(said.contains(wanted), "{body}: {said}");
    }
}

#[test]
fn an_element_with_the_name_of_an_input_shows_its_unit_as_the_signature_writes_it() {
    let rows = [
        ("r: f64[mV/s]", "", "_ = 1", "control r: text_box", "`r` has the type `f64[mV/s]` from the signature"),
        ("v: f64[V]", "y: f64[mV/s]", "y = 1 mV/s\n_ = ui.set(y, v)", "indicator y: numeric", "`value` expects `f64[mV/s]`, and this is `f64[V]`"),
    ];
    for (inputs, outputs, body, item, wanted) in rows {
        let said = said(&format!("use ui\n\nfn f({inputs}) -> ({outputs}) {{\n{body}\n}}\n\npanel {{\n{item}\n}}"));
        assert!(said.contains(wanted), "{body}: {said}");
    }
}

/// A unit in another spelling is one type: a message differs in the text of the unit alone. A type with several numbers shows the spelling
/// of each at its own place.
#[test]
fn a_message_says_the_same_of_two_spellings() {
    let shapes =
        ["U", "[U]", "[U; 2]", "[[U]]", "[[U]; 2]", "queue<U>", "waveform<U>", "fn(f64[V], U) -> (U, f64[V])", "[fn([f64[V]], U) -> (f64[V]); 2]"];
    let bodies = [
        "y = a",
        "x = array.push(a, 1 A)\ny = \"\"",
        "x = array.push(b, a)\ny = \"\"",
        "x = array.concat(a, b)\ny = \"\"",
        "x = core.add(a, b)\ny = \"\"",
        "x = [a, b]\ny = \"\"",
        "x = a.top\ny = \"\"",
    ];
    let all = |unit: &str, shape: &str, body: &str| {
        let text = program(&format!("a: {}, b: [f64[A]]", shape.replace('U', &format!("f64[{unit}]"))), "y: string", body);
        let mut said: Vec<String> = Vec::new();
        for diagnostic in diagnostics(&[("f.lcf", &text)]) {
            said.push(with_named_units(&diagnostic.message));
            said.extend(diagnostic.expected.iter().chain(&diagnostic.found).map(|ty| with_named_units(ty)));
        }
        said
    };
    for shape in shapes {
        for body in bodies {
            let (written, named) = (all("mV/s", shape, body), all("m^2*g/s^4/A", shape, body));
            assert!(!named.is_empty(), "{shape}: {body}");
            assert_eq!(written, named, "{shape}: {body}");
        }
    }
}

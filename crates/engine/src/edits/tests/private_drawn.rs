//! A function that writes a name private to another library (`LC2027`; notation 3.4, #1435): it is drawn as when the name is public, but
//! for the marks, and the node that bears the name is edited as any other. Each text expected is written by hand from commands.md 6.7
//! and 9.1.

use super::members::project;
use super::*;

const MEAS: [(&str, &str); 6] = [
    ("meas/to_volts.lcf", "labcraft 1\n\nuse core\n\nfn to_volts(raw: f64) -> (volts: f64) {\n    volts = core.mul(raw, 0.5)\n}\n"),
    ("meas/mode_of.lcf", "labcraft 1\n\nfn mode_of(raw: f64) -> (mode: Mode) {\n    mode = Mode.Held(raw)\n}\n"),
    (
        "meas/level.lcf",
        "labcraft 1\n\nfn level(mode: Mode) -> (volts: f64) {\n    volts = match mode {\n        Mode.Held(v) => yield v\n        _ => yield 0.0\n    }\n}\n",
    ),
    ("meas/Mode.lct", "labcraft 1\n\ntype Mode = enum { Fast, Slow, Held(f64) }\n"),
    ("meas/Raw.lct", "labcraft 1\n\ntype Raw = struct { counts: f64 }\n"),
    ("meas/labcraft.toml", "name = \"meas\"\n"),
];

const PRIVATE: &str = "name = \"meas\"\nprivate = [\"to_volts\", \"Mode\", \"Raw\"]\n";

/// The project of `main.lcf`, whose body is `body`, open on its diagram: the text of that file, and its picture when it is drawn.
fn open(manifest: &str, signature: &str, body: &str) -> (Session, Arc<Memory>, String, Arc<labcraft_diagram::Drawing>) {
    let uses: String = ["core", "meas", "queue"]
        .iter()
        .filter(|name| body.contains(&format!("{name}.")) || signature.contains(&format!("{name}.")))
        .map(|name| format!("use {name}\n"))
        .collect();
    let main = format!("labcraft 1\n\n{uses}\nfn main{signature} {{\n    {body}\n}}\n");
    let (mut session, memory) = project(&MEAS);
    memory.put("/p/meas/labcraft.toml", manifest);
    memory.put("/p/main.lcf", main.as_str());
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let entry = ok(&mut session, "view.show_function", json!({ "function": "main" }));
    assert_eq!(entry["drawn"], json!(true), "{main}");
    let drawing = session.view().main.drawing.clone().unwrap();
    (session, memory, main, drawing)
}

/// The nodes that the marks of `LC2027` outline, sorted; `-` for the frame of the function, which a name in its signature marks.
fn outlined(drawing: &labcraft_diagram::Drawing) -> Vec<&str> {
    let marks = drawing.marks.iter().filter(|mark| mark.code == "LC2027");
    let mut found: Vec<&str> = marks
        .flat_map(|mark| match mark.nodes.as_slice() {
            [] => vec!["-"],
            nodes => nodes.iter().map(|&node| drawing.placed[node].name.as_str()).collect(),
        })
        .collect();
    found.sort_unstable();
    found
}

#[test]
fn a_private_name_is_drawn_as_a_public_one_in_each_place_that_writes_it() {
    let ends = "(x: f64) -> (y: f64)";
    let held = "y = match m {\n        meas.Mode.Held(v) => yield v\n        _ => yield 1.0\n    }";
    let matched = format!("m = meas.mode_of(x)\n    {held}");
    let rows: [(&str, &str, &[&str]); 12] = [
        (ends, "y = meas.to_volts(x)", &["y"]),
        (ends, "y = core.call(meas.to_volts, x)", &["y"]),
        (ends, "r = meas.Raw { counts: x }\n    y = r.counts", &["r"]),
        ("() -> (y: f64)", "y = meas.level(meas.Mode.Fast)", &["y"]),
        (ends, "m = meas.Mode.Held(x)\n    y = meas.level(m)", &["m"]),
        ("() -> (y: f64)", "m = meas.Mode.Fast\n    y = meas.level(m)", &["m"]),
        (ends, &matched, &["y"]),
        ("() -> (err: error)", "q, e = queue.new<meas.Raw>(8)\n    err = queue.close(q, err: e)", &["q"]),
        ("(r: meas.Raw) -> (same: meas.Raw)", "same = r", &["-", "-"]),
        ("(m: meas.Mode = meas.Mode.Slow) -> (y: f64)", "y = meas.level(m)", &["-", "-"]),
        // What a private name does not have has no word of its own, and is drawn as a name that is not known.
        (ends, "y = meas.Raw(x)", &["y"]),
        (ends, "m = meas.Mode.Gone(x)\n    y = meas.level(m)", &["m"]),
    ];
    for (signature, body, marked) in rows {
        let (.., private) = open(PRIVATE, signature, body);
        let (.., public) = open(MEAS[5].1, signature, body);
        assert_eq!(outlined(&private), marked, "{signature} {body}");
        assert_eq!(outlined(&public), Vec::<&str>::new(), "{signature} {body}");
        let whole = |drawing: &labcraft_diagram::Drawing| labcraft_diagram::Drawing { marks: Vec::new(), ..drawing.clone() };
        assert_eq!(whole(&private), whole(&public), "{signature} {body}");
    }
}

#[test]
fn a_node_with_a_private_name_is_rewired() {
    let ends = "(x: f64, z: f64) -> (y: f64)";
    let none = "(x: f64, z: f64) -> ()";
    let connect = |to: &str| ("wire.connect", json!({ "from": "z", "to": to, "replace": true }));
    let write = |to: &str| ("input.set_constant", json!({ "to": to, "value": "2.0", "replace": true }));
    let clear = |to: &str| ("input.clear_constant", json!({ "to": to }));
    let cut = |wire: &str| ("wire.disconnect", json!({ "wire": wire }));
    // The line, the command, the line that it leaves, and whether the private name goes with it.
    let rows = [
        (ends, "y = meas.to_volts(x)", connect("y.raw"), "y = meas.to_volts(z)", false),
        (ends, "y = meas.to_volts(x)", write("y.raw"), "y = meas.to_volts(2.0)", false),
        (ends, "y = meas.to_volts(x)", cut("x -> y.raw"), "y = meas.to_volts()", false),
        (none, "r = meas.Raw { counts: x }", connect("r.counts"), "r = meas.Raw { counts: z }", false),
        (none, "r = meas.Raw { counts: x }", cut("x -> r.counts"), "r = meas.Raw { counts: ? }", false),
        (ends, "y = core.call(meas.to_volts, x)", clear("y.function"), "y = core.call(?, x)", true),
        (ends, "y = meas.level(meas.Mode.Fast)", clear("y.mode"), "y = meas.level()", true),
    ];
    for (signature, line, (id, mut params), left, gone) in rows {
        let (mut session, memory, main, _) = open(PRIVATE, signature, line);
        params["file"] = json!("main.lcf");
        ok(&mut session, id, params);
        assert_eq!(text(&memory, "/p/main.lcf"), main.replace(line, left), "{id}: {line}");
        assert_eq!(error_codes(&mut session).iter().any(|found| found == "LC2027"), !gone, "{id}: {left}");
    }
}

#[test]
fn a_node_with_a_private_name_is_selected_moved_and_deleted() {
    for (node, line) in [
        ("y", "y = meas.to_volts(x)"),
        ("y", "y = core.call(meas.to_volts, x)"),
        ("y", "y = meas.level(meas.Mode.Fast)"),
        ("r", "r = meas.Raw { counts: x }"),
        ("m", "m = meas.Mode.Held(x)"),
    ] {
        let signature = if node == "y" { "(x: f64) -> (y: f64)" } else { "(x: f64) -> ()" };
        let (mut session, memory, main, _) = open(PRIVATE, signature, line);
        ok(&mut session, "view.select", json!({ "function": "main", "nodes": [node] }));
        assert_eq!(session.view().main.selection.nodes, [node]);
        ok(&mut session, "node.move", json!({ "file": "main.lcf", "nodes": [node], "by": [16, 8] }));
        let moved = text(&memory, "/p/main.lcf");
        assert!(moved.strip_prefix(&main).is_some_and(|layout| layout.starts_with(&format!("\nlayout {{\n    node {node} at ("))), "{moved}");
        ok(&mut session, "node.delete", json!({ "file": "main.lcf", "nodes": [node] }));
        let left = text(&memory, "/p/main.lcf");
        assert!(!left.contains(line) && !left.contains(&format!("node {node}")), "{left}");
        assert!(!error_codes(&mut session).iter().any(|found| found == "LC2027"), "{left}");
    }
}

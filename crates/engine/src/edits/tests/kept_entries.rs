//! What a `wire` entry of `layout` names once a command has drawn or removed another wire of its value to its node (commands.md 9.1, "Each wire
//! keeps its route"). The entries expected are worked out by hand from that rule and from spec 11: `x = y` gives the wire of `y` a second name, and
//! of several wires, an entry without an input designates the one that reaches an input without a name.

use labcraft_types::{Interner, Limits};
use serde_json::{Value, json};

use super::{on_path, session, text, wires_of};

/// `h` is a second name of the wire of `x`, which enters `t`: the entry names that wire, the only one from `x` to `t`.
const ENTERS: &str = "labcraft 1

use core

fn h(x: f64, ok: bool) -> (y: f64) {
    t = match ok {
        true => {
            h = x
            d = core.neg(h)
            n = core.abs(h)
            yield n
        }
        false => yield 2.0
    }
    y = core.abs(t)
}

layout {
    wire x -> t via (8, 8)
}
";

/// As [`ENTERS`], without the second name.
const ENTERS_BY_ITS_NAME: &str = "labcraft 1

use core

fn h(x: f64, ok: bool) -> (y: f64) {
    t = match ok {
        true => {
            d = core.neg(x)
            n = core.abs(x)
            yield n
        }
        false => yield 2.0
    }
    y = core.abs(t)
}

layout {
    wire x -> t via (8, 8)
}
";

/// As [`ENTERS`], with a node outside that can read `h`.
const READ_OUTSIDE: &str = "labcraft 1

use core

fn h(x: f64, ok: bool) -> (y: f64) {
    t = match ok {
        true => {
            h = x
            n = core.abs(h)
            yield n
        }
        false => yield 2.0
    }
    p = core.add(t, 1.0)
    y = p
}

layout {
    wire x -> t via (8, 8)
}
";

/// The arm yields `h` too: of the two wires from `x` to `t`, the entry names the one of the `yield`.
const YIELDS: &str = "labcraft 1

use core

fn h(x: f64, ok: bool) -> (y: f64) {
    t, u = match ok {
        true => {
            h = x
            n = core.abs(h)
            yield (n, h)
        }
        false => yield (2.0, 1.0)
    }
    p = core.add(t, u)
    y = p
}

layout {
    wire x -> t via (8, 8)
}
";

/// The points of the long routes: 64 copies are over the 4 MiB of `--max-file-size`.
const MANY: usize = 20_000;
/// 64 copies of a route of so many points are just under it.
const UNDER: usize = 5_000;
/// A text longer than this is given by its size.
const LONG: usize = 10_000;

/// A command on `h.lcf`: its answer, and the file before and after it.
struct Done {
    command: String,
    answer: String,
    written: bool,
    before: String,
    after: String,
}

fn run(before: &str, id: &str, mut params: Value) -> Done {
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", before);
    params["file"] = json!("h.lcf");
    let result = session.execute(id, &params);
    let written = result.is_ok();
    let answer = result.map_or_else(|error| format!("refused, {}: {}", error.code, error.message), |_| "written".to_owned());
    Done { command: format!("{id} {params}"), answer, written, before: before.to_owned(), after: text(&memory, "/p/h.lcf") }
}

impl Done {
    /// The command, its answer and the file after it.
    fn rows(&self) -> String {
        let size = |text: &str| format!("{} bytes, {} entries", text.len(), entries(text).len());
        let file = if self.after.len() > LONG {
            format!("ROW before: {}\nROW after: {}\n", size(&self.before), size(&self.after))
        } else {
            self.after.lines().map(|line| format!("ROW | {line}\n")).collect()
        };
        format!("ROW {}\nROW answer: {}\n{file}", self.command, self.answer)
    }
}

/// The `wire` entries of a text, in its order.
fn entries(text: &str) -> Vec<&str> {
    text.lines().filter_map(|line| line.strip_prefix("    ")).filter(|line| line.starts_with("wire ")).collect()
}

/// What `check` says of `h.lcf` with this text, each code with its message.
fn check(program: &str) -> Vec<String> {
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", program);
    let report = super::ok(&mut session, "library.check", json!({}));
    let found = report["diagnostics"].as_array().into_iter().flatten().filter(|found| found["file"] == "h.lcf");
    found.map(|found| format!("{}: {}", found["code"].as_str().unwrap_or_default(), found["message"])).collect()
}

/// `program` with one more entry, after those that it has.
fn beside(program: &str, entry: &str) -> String {
    format!("{}    {entry}\n}}\n", program.strip_suffix("}\n").unwrap_or(program))
}

/// `program` with the constant `0.0` in the place of its hole.
fn filled(program: &str) -> String {
    program.replace('?', "0.0")
}

/// A route of `count` points of 11 bytes each, with the space before them.
fn route(count: usize) -> String {
    (0..count).map(|at| format!(" ({}, {})", 105 + at % 100, 113 + at / 100)).collect()
}

/// `x` in `places` places of one `string.concat`, with these entries. The terminal and the node are fixed, so that a wire more moves neither.
fn concat(places: usize, wires: &str) -> String {
    format!(
        "labcraft 1\n\nuse string\n\nfn h(x: string) -> (y: string) {{\n    p = string.concat({})\n    y = p\n}}\n\nlayout {{\n    input x at 104\n    \
         node p at (400, 40)\n{wires}}}\n",
        vec!["x"; places].join(", ")
    )
}

/// `x` in 64 places of `p`, one entry for all of them.
fn one_route(count: usize) -> String {
    concat(64, &format!("    wire x -> p via{}\n", route(count)))
}

/// `x` in one more place of `p`: the entry of [`one_route`] would name 65 wires, and named 64.
fn one_place_more(count: usize) -> Done {
    run(&one_route(count), "wire.connect", json!({ "from": "x", "to": "p.parts.64" }))
}

/// `x` in 64 places of the `t` of `z`, one entry for all of them. The node `b`, which reads `x`, stands beside a structure named `t`, on line 9.
fn beside_a_structure(count: usize) -> String {
    format!(
        "labcraft 1

use string

fn h(x: string, ok: bool) -> (y: string, z: string) {{
    y = match ok {{
        true => {{
            b = string.concat(x)
            t = match ok {{
                true => {{
                    g = string.concat(\"a\", \"b\")
                    yield g
                }}
                false => yield \"c\"
            }}
            yield t
        }}
        false => yield \"d\"
    }}
    z = match ok {{
        true => {{
            t = string.concat({})
            yield t
        }}
        false => yield \"e\"
    }}
}}

layout {{
    wire x -> t via{}
}}
",
        vec!["x"; 64].join(", "),
        route(count)
    )
}

/// `b` goes into the structure `t`, and so does `x`: the entry of [`beside_a_structure`] no longer tells its wires from that one.
fn into_the_structure(count: usize) -> Done {
    run(&beside_a_structure(count), "node.reframe", json!({ "nodes": ["b"], "inside": "@9", "arm": "true" }))
}

/// Control: the programs are in canonical form, and `check` finds nothing in them.
#[test]
fn the_programs_are_right() {
    let mut wrong = Vec::new();
    for (name, program) in [
        ("ENTERS", ENTERS.to_owned()),
        ("ENTERS_BY_ITS_NAME", ENTERS_BY_ITS_NAME.to_owned()),
        ("READ_OUTSIDE", READ_OUTSIDE.to_owned()),
        ("YIELDS", YIELDS.to_owned()),
        ("one_route(3)", one_route(3)),
        ("one_route(UNDER)", one_route(UNDER)),
        ("one_route(MANY)", one_route(MANY)),
        ("beside_a_structure(3)", beside_a_structure(3)),
        ("beside_a_structure(MANY)", beside_a_structure(MANY)),
    ] {
        let canonical = labcraft_format::format(program.as_bytes(), &mut Interner::default(), &Limits::default()).text.as_ref() == Some(&program);
        let found = check(&program);
        println!("ROW {name}: canonical {canonical}, check {found:?}");
        if !canonical || !found.is_empty() {
            wrong.push(format!("ROW {name}: canonical {canonical}, check {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `d` leaves the arm, which then yields `h` too: a second wire from `x` to `t`, to an input without a name. The entry named the wire that enters
/// `t`, so it takes the input of that wire, as `e -> m` becomes `e -> m.e` in commands.md 9.1.
#[test]
fn an_entry_names_its_input_once_a_node_moved_makes_the_arm_yield_a_second_name() {
    let done = run(ENTERS, "node.reframe", json!({ "nodes": ["d"] }));
    println!("{}", done.rows());
    assert!(done.written, "the command is refused\n{}", done.rows());
    assert_eq!(entries(&done.after), ["wire x -> t.x via (8, 8)"], "the entry names another wire\n{}", done.rows());
}

/// The same, when a wire to a node outside, or a new output of the structure, makes the arm yield `h`.
#[test]
fn an_entry_names_its_input_once_another_command_makes_the_arm_yield_a_second_name() {
    let mut wrong = Vec::new();
    for (id, params) in [
        ("wire.connect", json!({ "from": "h", "to": "p.b", "replace": true })),
        ("structure.add_yield", json!({ "structure": "t", "arm": "true", "value": "h" })),
    ] {
        let done = run(READ_OUTSIDE, id, params);
        println!("{}", done.rows());
        if !done.written || entries(&done.after) != ["wire x -> t.x via (8, 8)"] {
            wrong.push(done.rows());
        }
    }
    assert!(wrong.is_empty(), "the entry names another wire: {} of 2 commands\n{}", wrong.len(), wrong.join("\n"));
}

/// The reverse: the command removes the `yield` that the entry names, and the wire that enters `t` still joins the two, so the entry goes
/// (commands.md 9.1).
#[test]
fn an_entry_goes_with_the_yield_of_a_second_name() {
    let mut wrong = Vec::new();
    for (id, params) in [
        ("wire.disconnect", json!({ "wire": "h -> u", "arm": "true" })),
        ("wire.connect", json!({ "from": "n", "to": "u", "arm": "true", "replace": true })),
    ] {
        let done = run(YIELDS, id, params);
        println!("{}", done.rows());
        if !done.written || !entries(&done.after).is_empty() {
            wrong.push(done.rows());
        }
    }
    assert!(wrong.is_empty(), "the entry names another wire: {} of 2 commands\n{}", wrong.len(), wrong.join("\n"));
}

/// Before the move, `x -> t` and `x -> t.x` are one wire, which has one entry (spec 11).
#[test]
fn before_the_move_the_entry_names_the_wire_that_enters() {
    let found = check(&beside(ENTERS, "wire x -> t.x via (16, 16)"));
    println!("ROW check: {found:?}");
    assert!(matches!(found.as_slice(), [one] if one.starts_with("LC5007: ")), "ROW check: {found:?}");
}

/// After it, the same line gives nothing. As long as the command leaves `wire x -> t`, this shows that the entry names the wire of the `yield`; an
/// entry left as `wire x -> t.x` gives `LC5007` here.
#[test]
fn after_the_move_the_entry_names_another_wire_than_the_one_that_enters() {
    let done = run(ENTERS, "node.reframe", json!({ "nodes": ["d"] }));
    let found = check(&beside(&filled(&done.after), "wire x -> t.x via (16, 16)"));
    println!("{}ROW check: {found:?}", done.rows());
    assert!(done.written && found.is_empty(), "{}ROW check: {found:?}", done.rows());
}

/// Control: the entry that the command should write is right in the file that it gives.
#[test]
fn the_entry_with_its_input_is_right_after_the_move() {
    let done = run(ENTERS, "node.reframe", json!({ "nodes": ["d"] }));
    let by_hand = filled(&done.after).replace("wire x -> t via", "wire x -> t.x via");
    let found = check(&by_hand);
    println!("{}ROW check: {found:?}", done.rows());
    assert!(done.written && entries(&by_hand) == ["wire x -> t.x via (8, 8)"] && found.is_empty(), "{}ROW check: {found:?}", done.rows());
}

/// Control: without the second name, the arm yields nothing more, and the entry still names the only wire from `x` to `t`.
#[test]
fn the_entry_stays_when_the_node_moved_reads_the_value_by_its_own_name() {
    let done = run(ENTERS_BY_ITS_NAME, "node.reframe", json!({ "nodes": ["d"] }));
    let expected = ENTERS_BY_ITS_NAME.replace("            d = core.neg(x)\n", "").replace("    t = match", "    d = core.neg(x)\n    t = match");
    println!("{}", done.rows());
    assert!(done.written, "the command is refused\n{}", done.rows());
    assert_eq!(done.after, expected, "{}", done.rows());
}

/// One wire more to `p` is a small change of a file of 0.21 MiB, far from the limit.
#[test]
fn a_wire_to_one_place_more_is_written_beside_a_long_route() {
    let done = one_place_more(MANY);
    println!("{}", done.rows());
    assert!(done.written, "the command is refused\n{}", done.rows());
}

/// So is a node that enters a structure.
#[test]
fn a_node_enters_a_structure_beside_a_long_route() {
    let done = into_the_structure(MANY);
    println!("{}", done.rows());
    assert!(done.written, "the command is refused\n{}", done.rows());
}

/// A command refused writes nothing: the file has the bytes that it had.
#[test]
fn a_command_refused_beside_a_long_route_leaves_the_file() {
    let mut wrong = Vec::new();
    for done in [one_place_more(MANY), into_the_structure(MANY)] {
        println!("{}", done.rows());
        if !done.written && done.after != done.before {
            wrong.push(done.rows());
        }
    }
    assert!(wrong.is_empty(), "a command refused changed the file\n{}", wrong.join("\n"));
}

/// Control: with a shorter route, each of the 64 wires has an entry of its own, with all the points, and the 65th has none.
#[test]
fn a_shorter_route_has_an_entry_for_each_place() {
    let mut wrong = Vec::new();
    for count in [3, UNDER] {
        let done = one_place_more(count);
        println!("{}", done.rows());
        let mut expected: Vec<String> = (0..64).map(|at| format!("wire x -> p.parts.{at} via{}", route(count))).collect();
        expected.sort();
        let mut found = entries(&done.after);
        found.sort_unstable();
        let rest: String = done.after.lines().filter(|line| !line.starts_with("    wire ")).map(|line| format!("{line}\n")).collect();
        if !done.written || found != expected || rest != concat(65, "") {
            wrong.push(done.rows());
        }
    }
    assert!(wrong.is_empty(), "{} of 2 routes\n{}", wrong.len(), wrong.join("\n"));
}

/// Which wires of `h.lcf` the drawing of the session takes through the point (8, 8) of their frame.
fn drawn(program: &str) -> String {
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", program);
    let wires = wires_of(&mut session, "h.lcf", program);
    let row = |wire: &labcraft_edit::WireDrawn| {
        format!("ROW drawn `{}`, in body {}, through (8, 8): {}, {:?}\n", wire.name, wire.body, on_path(&wire.path, (800, 800)), wire.path)
    };
    if wires.is_empty() { "ROW drawn: no wire\n".to_owned() } else { wires.iter().map(row).collect() }
}

/// No defect: it always fails, so that the rows are shown.
#[test]
fn print_the_rows() {
    let second = "wire x -> t.x via (16, 16)";
    let moved = run(ENTERS, "node.reframe", json!({ "nodes": ["d"] }));
    let removed = run(YIELDS, "wire.disconnect", json!({ "wire": "h -> u", "arm": "true" }));
    let replaced = run(YIELDS, "wire.connect", json!({ "from": "n", "to": "u", "arm": "true", "replace": true }));
    let mut rows = String::new();
    for (name, program) in [
        ("the entry names the wire that enters", ENTERS),
        ("`node.reframe` of `d`", moved.after.as_str()),
        ("the entry names the `yield`", YIELDS),
        ("`wire.disconnect` of the `yield`", removed.after.as_str()),
        ("`wire.connect` in place of the `yield`", replaced.after.as_str()),
    ] {
        let program = filled(program);
        rows += &format!("ROW === {name}\n");
        rows += &format!("ROW check: {:?}\nROW check with `{second}` beside: {:?}\n", check(&program), check(&beside(&program, second)));
        rows += &drawn(&program);
    }
    for done in [
        moved,
        run(ENTERS_BY_ITS_NAME, "node.reframe", json!({ "nodes": ["d"] })),
        run(READ_OUTSIDE, "wire.connect", json!({ "from": "h", "to": "p.b", "replace": true })),
        run(READ_OUTSIDE, "structure.add_yield", json!({ "structure": "t", "arm": "true", "value": "h" })),
        removed,
        replaced,
        one_place_more(3),
        one_place_more(UNDER),
        one_place_more(MANY),
        into_the_structure(3),
        into_the_structure(UNDER),
        into_the_structure(MANY),
    ] {
        let found = check(&done.after);
        rows += &format!("ROW ===\n{}ROW check: {found:?}\n", done.rows());
    }
    panic!("ROWS\n{rows}");
}

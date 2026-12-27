//! A probe: how long `reframing` alone takes for one node dragged over another frame of a large file. `osc-probe.sh` builds it at two
//! versions and runs each row in a process of its own: `osc_times ROW` prints
//! `ROW|VERDICT|LEAST|MIDDLE|LINES|BODIES|PORTS|BYTES|PREPARED`, the least and the middle of three times in microseconds, then the lines of
//! second names (`k = x`), the bodies and the ports of the drawing, the bytes of the file, and the milliseconds of its check and drawing.
//! `osc_times` alone prints the names of the rows.

use std::borrow::Cow;
use std::fmt::Write;
use std::hint::black_box;
use std::time::Instant;

use labcraft_check::{Content, Found, Libraries, LibrarySource, Origin, SourceFile, check};
use labcraft_diagram::{DiagramLimits, Drawing, Drawn, Reframing, ViewState, draw, reframing};
use labcraft_types::{Interner, Limits, Severity};

/// The size of a file that the default limits take, less what closes the structures after the lines.
const ROOM: usize = 4 * 1024 * 1024 - 16 * 1024;
/// The lines of the table of the issue.
const LINES: usize = 300_000;
/// The terminals that a drawing takes by default (`LC7002`), less those of the structures themselves.
const TERMINALS: usize = 99_000;

/// What the lines read, in the innermost arm of the nested `match`es.
#[derive(Clone, Copy)]
enum Reads {
    /// `r0 = s`, `r1 = s`…, one value of the function.
    One,
    /// `r0 = s0`, `r1 = s1`…: values of the body of the function, or of the arm around the innermost one.
    OfTheFunction,
    OfTheArmAround,
    /// `r0 = s`, `r1 = r0`, `r2 = r1`…, and the arm yields the last one.
    OneAnother,
}

/// A row: its name, its file, the node dragged and the frame, by the name of its structure and its arm.
struct Row {
    name: String,
    text: String,
    node: &'static str,
    frame: (String, &'static str),
}

/// The names of the rows, in the order of the table: what is written, and the depth of the innermost arm.
const ROWS: [&str; 19] = [
    "one-value/2",
    "one-value/20",
    "one-value/60",
    "dragged-value/2",
    "dragged-value/20",
    "dragged-value/60",
    "into-the-arm/2",
    "into-the-arm/60",
    "chain/2",
    "chain/60",
    "values-of-function/2",
    "values-of-function/20",
    "values-of-function/60",
    "values-around/2",
    "values-around/20",
    "values-around/60",
    "few-values-around/60",
    "arms",
    "ordinary",
];

fn row(name: &str) -> Option<Row> {
    let (kind, depth) = name.split_once('/').unwrap_or((name, "0"));
    let depth: usize = depth.parse().ok()?;
    let beside = || ("w".to_owned(), "true");
    let (text, node, frame) = match kind {
        "one-value" => (nested(depth, Reads::One, LINES, "x"), "b", beside()),
        // `a`, which every line reads.
        "dragged-value" => (nested(depth, Reads::One, LINES, "a"), "a", beside()),
        "into-the-arm" => (nested(depth, Reads::One, LINES, "x"), "b", (format!("y{}", depth - 1), "true")),
        "chain" => (nested(depth, Reads::OneAnother, LINES, "x"), "b", beside()),
        // A value enters each frame on its way by two terminals, one on each side of the edge.
        "values-of-function" => (nested(depth, Reads::OfTheFunction, TERMINALS / (2 * depth), "x"), "b", beside()),
        "values-around" => (nested(depth, Reads::OfTheArmAround, TERMINALS / 2, "x"), "b", beside()),
        "few-values-around" => (nested(depth, Reads::OfTheArmAround, 5_000, "x"), "b", beside()),
        "arms" => (arms(), "b", beside()),
        "ordinary" => (ordinary(), "b", beside()),
        _ => return None,
    };
    Some(Row { name: name.to_owned(), text, node, frame })
}

/// What every file starts with: `a`, which a row can read, `b`, which nothing reads but the output `z`, and `w`, a small `match` that takes
/// the node dragged.
const START: &str = "labcraft 1

use core

fn main(x: f64, on: bool, n: i32) -> (y: f64, z: f64) {
a = core.abs(x)
b = core.neg(x)
w = match on {
true => {
t = core.neg(x)
yield t
}
false => yield x
}
z = core.add(b, w)
";

/// `depth` nested `match`es, `y0` around `y1` and so on, with at most `most` lines in the innermost arm, as many as the file holds. `value`:
/// what they read, or what the values that they read name.
fn nested(depth: usize, reads: Reads, most: usize, value: &str) -> String {
    let mut text = START.to_owned();
    // `r7 = s7` in the innermost arm needs `s7 = x` further out: both lines, at their longest.
    let count = match reads {
        Reads::OfTheFunction | Reads::OfTheArmAround => most.min(ROOM / 32),
        Reads::One | Reads::OneAnother => most,
    };
    for level in 0..depth {
        let outer = match reads {
            Reads::OfTheFunction => level == 0,
            Reads::OfTheArmAround => level + 1 == depth,
            Reads::One | Reads::OneAnother => false,
        };
        for index in (0..count).filter(|_| outer) {
            let _ = writeln!(text, "s{index} = {value}");
        }
        let _ = writeln!(text, "y{level} = match on {{\ntrue => {{");
    }
    let mut last = "x".to_owned();
    for index in 0..count {
        let line = match reads {
            Reads::One => format!("r{index} = {value}\n"),
            Reads::OfTheFunction | Reads::OfTheArmAround => format!("r{index} = s{index}\n"),
            Reads::OneAnother => format!("r{index} = {last}\n"),
        };
        if text.len() + line.len() > ROOM {
            break;
        }
        text.push_str(&line);
        if matches!(reads, Reads::OneAnother) {
            last = format!("r{index}");
        }
    }
    for level in (0..depth).rev() {
        let _ = writeln!(text, "yield {last}\n}}\nfalse => yield x\n}}");
        last = format!("y{level}");
    }
    text.push_str("y = y0\n}\n");
    text
}

/// A `match` of as many arms as a drawing takes, each with one line that reads a value of the function.
fn arms() -> String {
    let mut text = START.to_owned();
    text.push_str("y = match n {\n");
    // A value read in an arm has a terminal in that arm.
    for index in 0..TERMINALS {
        let _ = writeln!(text, "{index} => {{\nr = x\nyield 1.0\n}}");
    }
    text.push_str("_ => yield 1.0\n}\n}\n");
    text
}

/// A file as people write them, large: 1,500 small `match`es in rows of 20 that read one another, four nodes and one second name in each.
fn ordinary() -> String {
    let mut text = START.to_owned();
    for index in 0..1_500 {
        let before = if index % 20 == 0 { "x".to_owned() } else { format!("p{}", index - 1) };
        let _ = writeln!(
            text,
            "p{index} = match on {{\ntrue => {{\nc = core.add({before}, x)\nd = core.mul(c, x)\nk = d\ne = core.add(k, c)\nyield e\n}}\n\
             false => {{\nf = core.neg({before})\nyield f\n}}\n}}"
        );
    }
    text.push_str("y = p1499\n}\n");
    text
}

struct Nothing;

impl Libraries for Nothing {
    fn find(&self, _: &str, _: Origin) -> Found {
        Found::NotFound
    }
}

/// The drawing of the file as the window shows it, or why there is none.
fn drawing_of(text: &str) -> Result<Drawing, String> {
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    root.files.push(SourceFile { shown: "main.lcf".to_owned(), content: Content::Bytes(Cow::Owned(text.as_bytes().to_vec())) });
    let mut names = Interner::new();
    let checked = check(root, &Nothing, &mut names, &Limits::default());
    let Some(file) = checked.files.iter().position(|file| file.shown == "main.lcf") else { return Err("no file".to_owned()) };
    if checked.counts_of(file).errors > 0 {
        let error = checked.report.diagnostics().iter().find(|found| found.severity() == Severity::Error);
        return Err(format!("not checked: {}", error.map(|error| format!("{}: {}", error.code().as_str(), error.message)).unwrap_or_default()));
    }
    let view = ViewState { scrolling: true, fold_constructions: true, tabs: true, fields: true, ..ViewState::default() };
    match draw(&checked, file, &names, &view, &DiagramLimits::default()) {
        Drawn::Drawing(drawing) => Ok(drawing),
        Drawn::NotDrawn(why) => Err(format!("not drawn: {}", why.first().map(|found| found.message.clone()).unwrap_or_default())),
    }
}

/// The verdict of one drag, and three times of it, the least first, in microseconds.
fn timed(drawing: &Drawing, row: &Row) -> Option<(String, Vec<u128>)> {
    let placed = |name: &str| drawing.placed.iter().position(|placed| placed.name == name);
    let node = placed(row.node)?;
    let owner = placed(&row.frame.0)?;
    let body = drawing.bodies.iter().position(|body| body.owner == Some(owner) && body.arm == row.frame.1)?;
    let mut verdict = String::new();
    let mut times = Vec::new();
    for _ in 0..3 {
        let started = Instant::now();
        let said = black_box(reframing(black_box(drawing), black_box(&[node]), black_box(body)));
        times.push(started.elapsed().as_micros());
        verdict = match said {
            Reframing::Takes { leaving } if leaving.is_empty() => "takes".to_owned(),
            Reframing::Takes { leaving } => format!("takes, {} out of loops", leaving.len()),
            Reframing::Refused(refusal) => refusal.code.to_owned(),
        };
    }
    times.sort_unstable();
    Some((verdict, times))
}

fn measured(name: &str) -> String {
    let Some(row) = row(name) else { return format!("{name}|no such row|||||||") };
    let started = Instant::now();
    let drawing = match drawing_of(&row.text) {
        Ok(drawing) => drawing,
        Err(why) => return format!("{name}|{}||||||{}|", why.replace(['|', '\n'], " "), row.text.len()),
    };
    let prepared = started.elapsed().as_millis();
    let Some((verdict, times)) = timed(&drawing, &row) else { return format!("{name}|no such node or frame||||||{}|", row.text.len()) };
    let lines: usize = drawing.bodies.iter().map(|body| body.undrawn_names.len()).sum();
    let (bodies, ports, bytes) = (drawing.bodies.len(), drawing.ports.len(), row.text.len());
    format!("{}|{verdict}|{}|{}|{lines}|{bodies}|{ports}|{bytes}|{prepared}", row.name, times[0], times[1])
}

fn main() {
    let Some(name) = std::env::args().nth(1) else {
        ROWS.iter().for_each(|name| println!("{name}"));
        return;
    };
    // The stack that a host gives the parser and `check`.
    let worker = std::thread::Builder::new().stack_size(labcraft_format::STACK_SIZE).spawn(move || println!("{}", measured(&name)));
    if !matches!(worker.map(|worker| worker.join()), Ok(Ok(()))) {
        std::process::exit(1);
    }
}

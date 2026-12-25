//! The memory that `structure.surround` takes around deep structures: what it keeps for the routes grows with what the nodes read, not
//! with the depth of the structures around them. One test, since the peak that Linux gives (`VmHWM`) is that of the process.

use std::collections::BTreeSet;

use labcraft_edit::{Callable, Files, Input, Judge, Kind, Lookup, Op, StructureKind, Within, apply};
use labcraft_types::{Diagnostic, Limits};

const FILE: &str = "f.lcf";
const LOOPS: usize = 240;
const CALLS: usize = 1500;
/// The bound of `tests/harness/tests/bounds.rs`.
const BYTES: u64 = 512 * 1024 * 1024;

/// A judge that knows `core.add` (spec A.1), and draws nothing.
struct Add;

impl Judge for Add {
    fn callable(&self, _: &str, call: &str) -> Lookup {
        if call != "core.add" {
            return Lookup::Unknown(Vec::new());
        }
        let input = |name: &str| Input { name: name.to_owned(), required: true, variadic: false, named_only: false, element: false, literal: None };
        Lookup::Found(Callable {
            kind: Kind::Function,
            library: Some("core".to_owned()),
            inputs: vec![input("a"), input("b")],
            outputs: vec!["result".to_owned()],
            generics: 0,
        })
    }

    fn errors(&self, _: &str, _: &str) -> Vec<Diagnostic> {
        Vec::new()
    }
}

/// `LOOPS` loops, one in the other, the innermost around a chain of `CALLS` calls.
fn program() -> String {
    let mut text = String::from("labcraft 1\n\nuse core\n\nfn f(x: f64, xs: [f64]) -> (y: f64) {\n");
    text.extend((0..LOOPS).map(|depth| format!("s{depth} = for i{depth} in xs {{\n")));
    text.push_str("a0 = core.add(x, 1)\n");
    text.extend((1..CALLS).map(|call| format!("a{call} = core.add(a{}, 1)\n", call - 1)));
    text.push_str(&format!("last a{}\n}}\n", CALLS - 1));
    text.extend((1..LOOPS).rev().map(|depth| format!("last s{depth}\n}}\n")));
    text.push_str("y = s0\n}\n");
    text
}

/// The entry of a route between two calls of the innermost loop, and in each loop that of the wire that ends at its `last`: the
/// outermost loop is named `outermost`.
fn routes(outermost: &str) -> BTreeSet<String> {
    let mut routes = BTreeSet::from([
        "    wire a0 -> a1.a via (16, 24)".to_owned(),
        format!("    wire a{} -> s{} via (16, 24)", CALLS - 1, LOOPS - 1),
        format!("    wire s1 -> {outermost} via (16, 24)"),
    ]);
    routes.extend((1..LOOPS - 1).map(|depth| format!("    wire s{} -> s{depth} via (16, 24)", depth + 1)));
    routes
}

/// The peak of the resident memory of this process, in bytes.
fn peak_memory() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix("VmHWM:"))?;
    let kilobytes: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    Some(kilobytes * 1024)
}

/// The text that `structure.surround` gives with a `match` around the outermost loop. Run with `--nocapture` for the peak.
fn surrounded(case: &str, before: &str) -> String {
    let op = Op::StructureSurround {
        file: FILE.to_owned(),
        kind: StructureKind::Match,
        nodes: vec!["s0".to_owned()],
        selector: Some("?".to_owned()),
        over: None,
        arm: None,
        within: Within::default(),
        at: None,
        size: None,
    };
    let mut files = Files::new();
    files.insert(FILE, before);
    let edited = apply(&files, &op, &Add, &Limits::default());
    if cfg!(target_os = "linux") {
        let peak = peak_memory().unwrap();
        println!("{case}: peak of {} MiB", peak / (1024 * 1024));
        assert!(peak < BYTES, "{case}: peak of {} MiB", peak / (1024 * 1024));
    }
    edited.unwrap().texts.remove(FILE).unwrap()
}

/// Commands.md 9.6: the outermost loop is read outside, so it takes the name `s0_2` in the `match` (N-14), and each route is in a frame
/// that the `match` holds: it stays as written, with that name. The peak never goes down, so the case with routes comes last.
fn surrounds_deep_loops() {
    let program = program();
    let after = surrounded("no layout", &program);
    assert!(after.contains("\n            s0_2 = for i0 in xs {\n"));

    let entries: Vec<String> = routes("s0").into_iter().collect();
    let after = surrounded("a route in each loop", &format!("{program}\nlayout {{\n{}\n}}\n", entries.join("\n")));
    let kept: BTreeSet<String> = after.lines().filter(|line| line.starts_with("    wire ")).map(str::to_owned).collect();
    assert_eq!(kept, routes("s0_2"));
}

#[test]
fn the_memory_of_surround_does_not_grow_with_the_depth_of_the_structures() {
    std::thread::Builder::new().stack_size(labcraft_format::STACK_SIZE).spawn(surrounds_deep_loops).unwrap().join().unwrap();
}

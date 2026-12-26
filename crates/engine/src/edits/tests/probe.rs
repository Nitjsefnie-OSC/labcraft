//! A probe, never merged: what a copy and a new function write for generated programs, with every `wire` entry that `check` takes.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use super::*;

const PROGRAMS: &str = include_str!("probe_programs.json");

/// The code and the line of each error of the two files, and of each entry that `check` warns of.
fn said(session: &mut Session, file: &str) -> Vec<(String, usize)> {
    let report = ok(session, "library.check", json!({}));
    let found = report["diagnostics"].as_array().into_iter().flatten().filter(|found| found["file"] == file);
    found
        .filter(|found| found["severity"] == "error" || ["LC5004", "LC5006", "LC5007"].contains(&found["code"].as_str().unwrap_or_default()))
        .map(|found| (found["code"].as_str().unwrap_or_default().to_owned(), found["span"]["start"]["line"].as_u64().or(found["line"].as_u64()).unwrap_or(0) as usize))
        .collect()
}

fn names(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '#')) {
        if word.starts_with(|c: char| c.is_ascii_lowercase()) && !word.contains('.') && !word.contains('#') && labcraft_format::is_name(word) {
            found.insert(word.to_owned());
        }
    }
    found
}

/// The function without its layout, by its first line and a hash, and the entries of its wires.
fn brief(text: &str) -> Value {
    let (function, layout) = text.split_once("\nlayout {\n").unwrap_or((text, ""));
    let head = function.lines().find(|line| line.starts_with("fn ")).unwrap_or_default();
    let wires: Vec<&str> = layout.lines().filter_map(|line| line.strip_prefix("    wire ")).collect();
    let nodes: String = layout.lines().filter(|line| !line.starts_with("    wire ")).collect();
    json!({ "head": head, "body": &sha(function)[7..19], "wires": wires, "nodes": &sha(&nodes)[7..19] })
}

fn probe(part: usize, parts: usize) {
    let given: Value = serde_json::from_str(PROGRAMS).unwrap();
    let mut out = String::new();
    for (at, program) in given["programs"].as_array().unwrap().iter().enumerate().take(1100).filter(|(at, _)| at % parts == part) {
        let mut interner = labcraft_types::Interner::new();
        let Some(program) = labcraft_format::format(program.as_str().unwrap().as_bytes(), &mut interner, &Limits::default()).text else { continue };
        let (mut session, memory) = session();
        memory.put("/p/Mode.lct", given["mode"].as_str().unwrap());
        memory.put("/p/p.lcf", program.as_str());
        if said(&mut session, "p.lcf").iter().any(|_| true) {
            continue;
        }
        // Every value to every line and label, bare and by the name of the value: `check` leaves those that name one wire.
        let body = program.split_once("\nfn ").map_or("", |(_, body)| body).split("\n\npanel {").next().unwrap_or_default();
        let values = names(body);
        let mut ends = BTreeSet::new();
        for line in body.lines().filter(|line| line.contains(" = ")) {
            let (left, _) = line.split_once(" = ").unwrap();
            let left = left.trim();
            let (label, left) = left.strip_prefix('#').and_then(|left| left.split_once(": ")).map_or((None, left), |(label, left)| (Some(label), left));
            if let Some(label) = label {
                ends.insert(format!("#{label}"));
            } else if let Some(name) = left.split(", ").find(|name| labcraft_format::is_name(name)) {
                ends.insert(name.to_owned());
            }
        }
        let mut entries: Vec<String> = Vec::new();
        for value in &values {
            for end in &ends {
                entries.push(format!("{value} -> {end}"));
                entries.push(format!("{value} -> {end}.{value}"));
                for input in ["a", "b", "x", "err"] {
                    if input != value && entries.len() % 3 == 0 {
                        entries.push(format!("{value} -> {end}.{input}"));
                    }
                }
            }
        }
        entries.sort();
        entries.dedup();
        let with = |entries: &[String]| {
            let lines: String = entries.iter().enumerate().map(|(at, entry)| format!("    wire {entry} via ({}, {})\n", 1000 + 8 * at, 8 * at)).collect();
            let text = format!("{}\nlayout {{\n{lines}}}\n", program);
            labcraft_format::format(text.as_bytes(), &mut labcraft_types::Interner::new(), &Limits::default()).text.unwrap()
        };
        let mut text = with(&entries);
        for _ in 0..40 {
            memory.put("/p/p.lcf", text.as_str());
            let bad: BTreeSet<usize> = said(&mut session, "p.lcf").into_iter().map(|(_, line)| line).collect();
            if bad.is_empty() {
                break;
            }
            text = text.lines().enumerate().filter(|(at, _)| !bad.contains(&(at + 1))).map(|(_, line)| format!("{line}\n")).collect();
        }
        let clean = said(&mut session, "p.lcf");
        if !clean.is_empty() || !text.contains("    wire ") {
            writeln!(out, "PROBE X {at} {clean:?}").unwrap();
            continue;
        }
        writeln!(out, "PROBE P {at} {}", json!(text)).unwrap();
        // The lines that start a node, by how far they are in: some alone, some two by two.
        let mut by_indent: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
        let mut frames: Vec<Vec<usize>> = Vec::new();
        for (line, one) in text.lines().enumerate().skip_while(|(_, line)| !line.starts_with("fn ")).skip(1).take_while(|(_, line)| *line != "}") {
            let indent = one.len() - one.trim_start().len();
            let trimmed = one.trim_start();
            by_indent.retain(|depth, lines| {
                let stays = *depth <= indent;
                if !stays {
                    frames.push(std::mem::take(lines));
                }
                stays
            });
            let no_node = ["next ", "collect ", "last ", "until ", "yield ", "}", ")"].iter().any(|start| trimmed.starts_with(start));
            if !no_node && !trimmed.contains(" => ") && trimmed.contains(" = ") {
                by_indent.entry(indent).or_default().push(line + 1);
            }
        }
        frames.extend(by_indent.into_values());
        let mut chosen: Vec<Vec<usize>> = Vec::new();
        for frame in &frames {
            chosen.extend(frame.iter().map(|one| vec![*one]));
            chosen.extend(frame.windows(2).map(<[usize]>::to_vec));
            if frame.len() > 2 {
                chosen.push(frame.clone());
            }
        }
        let step = chosen.len().div_ceil(8).max(1);
        for nodes in chosen.into_iter().skip(at % step).step_by(step) {
            let named: Vec<String> = nodes.iter().map(|line| format!("@{line}")).collect();
            let copied = match session.execute("fragment.copy", &json!({ "file": "p.lcf", "nodes": named })) {
                Ok(copied) => brief(copied["text"].as_str().unwrap_or_default()),
                Err(error) => json!(error.code),
            };
            writeln!(out, "PROBE C {at} {nodes:?} {copied}").unwrap();
            match session.execute("function.extract", &json!({ "file": "p.lcf", "nodes": named, "name": "made" })) {
                Err(error) => writeln!(out, "PROBE E {at} {nodes:?} {}", json!({ "error": error.code })).unwrap(),
                Ok(given) => {
                    let (caller, made) = (super::text(&memory, "/p/p.lcf"), super::text(&memory, "/p/made.lcf"));
                    let found = (said(&mut session, "p.lcf"), said(&mut session, "made.lcf"));
                    let line = json!({ "caller": brief(&caller), "made": brief(&made), "renamed": given["renamed"], "in_caller": found.0, "in_made": found.1, "text": if found.1.iter().any(|(code, _)| code != "LC5004") { made.as_str() } else { "" } });
                    writeln!(out, "PROBE E {at} {nodes:?} {line}").unwrap();
                    ok(&mut session, "history.undo", json!({}));
                    assert_eq!(super::text(&memory, "/p/p.lcf"), text, "undo");
                }
            }
        }
    }
    panic!("the output of the probe\n{out}");
}

#[test]
fn probe_part_0() {
    probe(0, 4);
}

#[test]
fn probe_part_1() {
    probe(1, 4);
}

#[test]
fn probe_part_2() {
    probe(2, 4);
}

#[test]
fn probe_part_3() {
    probe(3, 4);
}

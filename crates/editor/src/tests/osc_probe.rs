//! A probe: "Make it a notch" in the menu of each carry of the programs that the probe of the engine wrote in `OSC_NOTCHES`, beside what
//! `structure.inline_carry` said there. It fails on no difference: it prints them. `osc-probe.sh` runs it, after that of the engine.

use std::collections::BTreeMap;

use super::*;

/// The cases of each class printed with their program, and those of the plain programs.
const SAMPLES: usize = 3;
const PLAIN_SAMPLES: usize = 12;

#[test]
fn osc_the_menu_of_a_carry_and_the_command_agree() {
    let Ok(path) = std::env::var("OSC_NOTCHES") else { return };
    let most = if std::env::var("OSC_PLAIN").is_ok_and(|text| text == "1") { PLAIN_SAMPLES } else { SAMPLES };
    let programs = std::fs::read_to_string(path).unwrap();
    // The view of the window, as the session of the engine draws it.
    let view = ViewState { scrolling: true, fold_constructions: true, tabs: true, fields: true, ..ViewState::default() };
    let mut counts: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut samples: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    // After the words of the harness, which end no line.
    println!();
    for line in programs.lines() {
        let program: serde_json::Value = serde_json::from_str(line).unwrap();
        let text_of = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
        let files: Vec<(String, String)> = program["files"].as_array().unwrap().iter().map(|file| (text_of(&file[0]), text_of(&file[1]))).collect();
        let given: Vec<(&str, &str)> = files.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
        let drawn = drawing_of(&given, &view);
        let index = program["program"].as_u64().unwrap();
        for carry in program["carries"].as_array().unwrap() {
            let (structure, name) = (text_of(&carry["structure"]), text_of(&carry["carry"]));
            let (command, message) = (text_of(&carry["code"]), text_of(&carry["message"]));
            let (canvas, why) = offered(&drawn, &structure, &name);
            let class = (canvas.to_owned(), command.clone());
            *counts.entry(class.clone()).or_insert(0) += 1;
            if (canvas == "offered") == (command == "ok") {
                continue;
            }
            println!("case | {index:05} | carry | {canvas} | {command} | {name} of {structure}");
            let kept = samples.entry(class).or_default();
            if kept.len() < most {
                let text: String = files[0].1.lines().map(|line| format!("\n    | {line}")).collect();
                let said = format!("\n    the menu: {why}\n    the command: {message}");
                kept.push(format!("sample | carry | {canvas} | {command} | {index:05} | {name} of {structure}{said}{text}"));
            }
        }
    }
    for sample in samples.values().flatten() {
        println!("{sample}");
    }
    for ((canvas, command), count) in &counts {
        let agrees = (canvas == "offered") == (command == "ok");
        println!("class | carry | {canvas} | {command} | {count}{}", if agrees { "" } else { " | DIFFERS" });
    }
    assert!(!counts.is_empty(), "no carry: nothing was compared");
}

/// "Make it a notch" for the terminal of the carry `name` on the left edge of `structure`: offered, or greyed and why.
fn offered(drawn: &Drawing, structure: &str, name: &str) -> (&'static str, String) {
    let part = format!("carry {name}");
    let of = |port: &labcraft_diagram::Port| port.placed.is_some_and(|placed| drawn.placed[placed].name == structure);
    let Some(at) = drawn.ports.iter().position(|port| !port.input && port.frame && port.part == part && of(port)) else {
        return ("no terminal", String::new());
    };
    let menu = drawn.ports[at].placed.and_then(|placed| parts::PartsMenu::of(drawn, placed, None, Some(at), &|_| true));
    let items = menu.map(|menu| menu.of_the_part()).unwrap_or_default();
    let Some(item) = items.into_iter().find(|item| item.entry == Entry::MakeNotch) else { return ("no entry", String::new()) };
    match item.why {
        None => ("offered", String::new()),
        Some(why) if why.contains("starts from a hole") => ("greyed for a hole", why),
        Some(why) if why.contains("writes its type") => ("greyed for its type", why),
        Some(why) if why.contains("(R-3)") => ("greyed for a hidden name", why),
        Some(why) => ("greyed", why),
    }
}

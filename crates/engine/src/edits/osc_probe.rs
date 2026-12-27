//! A probe: on generated programs, what the canvas says of a gesture from the drawing beside what the command says of it. It fails on
//! no difference: it prints them. `osc-probe.sh` runs it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use labcraft_diagram::{Drawing, FieldOf, Holds, Port, Reframing, Verdict, field_wiring, reframing, refusal_of, wiring};
use labcraft_types::{Interner, Limits, Severity};
use serde_json::{Map, Value, json};

use super::{SessionJudge, Texts, apply_one};
use crate::{CommandError, Config, Memory, Session, Shipped, Still, Workspace};

mod programs;

const FILE: &str = "main.lcf";
/// The programs judged between two looks at the clock.
const BATCH: u64 = 100;
/// The cases of each class printed with their program, and those of the plain programs.
const SAMPLES: usize = 3;
const PLAIN_SAMPLES: usize = 12;
/// The longest line printed, in characters.
const WIDTH: usize = 260;

/// A gesture of the kind `kind`, what the canvas says of it and what the command says.
type Class = (&'static str, String, String);

struct Case {
    class: Class,
    gesture: String,
    /// The message of the command.
    message: String,
    /// As [`Answer::written`].
    written: String,
}

/// What the gestures on one program gave.
#[derive(Default)]
struct Found {
    counts: BTreeMap<Class, usize>,
    /// Those where the canvas and the command differ.
    cases: Vec<Case>,
    seen: HashSet<String>,
}

impl Found {
    /// A gesture counted once, however many ports of the drawing stand for it.
    fn add(&mut self, class: Class, gesture: String, answer: Option<&Answer>, differs: bool) {
        if !self.seen.insert(format!("{} {gesture} {}", class.0, class.1)) {
            return;
        }
        *self.counts.entry(class.clone()).or_insert(0) += 1;
        if differs {
            let (message, written) = answer.map(|answer| (answer.message.clone(), answer.written.clone())).unwrap_or_default();
            self.cases.push(Case { class, gesture, message, written });
        }
    }
}

struct Judged {
    text: String,
    shapes: Vec<&'static str>,
    found: Found,
    /// Each carry, with what `structure.inline_carry` says of it, for the menu of the editor.
    carries: Vec<Value>,
}

enum Outcome {
    /// Not a program that `check` accepts: why, and its text.
    Dropped(String, String),
    Judged(Box<Judged>),
}

/// What a command says.
#[derive(Clone)]
struct Answer {
    /// `ok`, or the code of its refusal, with `:through` when it asks how a value leaves a loop.
    code: String,
    message: String,
    /// The text of the program that it writes, when [`Commands::shows`].
    written: String,
}

impl Answer {
    fn takes(&self) -> bool {
        self.code.starts_with("ok")
    }
}

/// The commands on the program, whose text they never change; each judged once.
struct Commands<'a> {
    session: &'a mut Session,
    known: HashMap<String, Answer>,
    /// Whether the text that each command writes is kept.
    shows: bool,
}

impl Commands<'_> {
    fn run(&mut self, id: &str, params: &Value) -> Answer {
        let key = format!("{id} {params}");
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        let (session, shows) = (&mut *self.session, self.shows);
        // As `edits::edit` runs it, without the write.
        let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<String, CommandError> {
            let command = crate::registry::command(id).unwrap();
            let judged = crate::params::judge(command, params)?;
            apply_one(session, id, &judged, &mut Texts::default())
                .map(|edited| if shows { edited.texts.into_values().collect() } else { String::new() })
        }));
        let answer = match outcome {
            Ok(Ok(written)) => Answer { code: "ok".to_owned(), message: String::new(), written },
            Ok(Err(error)) => {
                let through = if error.parameter.as_deref() == Some("through") { ":through" } else { "" };
                Answer { code: format!("{}{through}", error.code), message: error.message, written: String::new() }
            }
            Err(_) => Answer { code: "PANIC".to_owned(), message: String::new(), written: String::new() },
        };
        self.known.insert(key, answer.clone());
        answer
    }

    /// `node.reframe` of nodes that the canvas refuses: each value that would leave a loop goes out as a `last`, so that the command is
    /// not refused for a parameter that the canvas had no reason to give.
    fn reframe_as_needed(&mut self, mut params: Value) -> Answer {
        let mut answer = self.run("node.reframe", &params);
        for _ in 0..8 {
            if answer.code != "wire.out_of_scope:through" {
                break;
            }
            let Some(value) = answer.message.split('`').nth(1).map(str::to_owned) else { break };
            params["through"][value.as_str()] = json!("last");
            answer = self.run("node.reframe", &params);
            if answer.takes() {
                answer.code = "ok:through".to_owned();
            }
        }
        answer
    }
}

#[test]
#[allow(clippy::disallowed_methods)]
fn osc_canvas_and_commands_agree() {
    let number = |name: &str, default: u64| std::env::var(name).ok().and_then(|text| text.parse().ok()).unwrap_or(default);
    let (wanted, seconds) = (number("OSC_PROGRAMS", 1_600), number("OSC_SECONDS", 420));
    let plain = std::env::var("OSC_PLAIN").is_ok_and(|text| text == "1");
    let most = if plain { PLAIN_SAMPLES } else { SAMPLES };
    let started = Instant::now();
    let workers = std::thread::available_parallelism().map_or(4, |count| count.get()).min(8);
    let mut shapes: BTreeMap<&str, usize> = programs::SHAPES.iter().map(|shape| (*shape, 0)).collect();
    let mut dropped: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut counts: BTreeMap<Class, usize> = BTreeMap::new();
    let mut samples: BTreeMap<Class, Vec<String>> = BTreeMap::new();
    let mut notches = String::new();
    let (mut next, mut valid) = (0, 0);
    // After the words of the harness, which end no line.
    println!();
    show();
    while valid < wanted && next < wanted * 4 {
        if started.elapsed() > Duration::from_secs(seconds) {
            println!("STOPPED | before program {next:05}, after {seconds} s: compare two logs up to the lower of these numbers");
            break;
        }
        let mut batch: Vec<(u64, Outcome)> = std::thread::scope(|scope| {
            let judging = |worker: usize| {
                let mine = (next..next + BATCH).skip(worker).step_by(workers);
                move || mine.map(|index| (index, outcome_of(index, plain, false))).collect::<Vec<_>>()
            };
            let handles: Vec<_> = (0..workers)
                .map(|worker| std::thread::Builder::new().stack_size(labcraft_format::STACK_SIZE).spawn_scoped(scope, judging(worker)).unwrap())
                .collect();
            handles.into_iter().flat_map(|handle| handle.join().unwrap()).collect()
        });
        batch.sort_by_key(|(index, _)| *index);
        for (index, outcome) in batch {
            let judged = match outcome {
                Outcome::Judged(judged) => judged,
                Outcome::Dropped(why, text) => {
                    dropped.entry(why).or_default().push(format!("{index:05}\n{text}"));
                    continue;
                }
            };
            valid += 1;
            for &shape in &judged.shapes {
                *shapes.entry(shape).or_insert(0) += 1;
            }
            for (class, count) in &judged.found.counts {
                *counts.entry(class.clone()).or_insert(0) += count;
            }
            // Where both refuse, a count by program and by class; otherwise every case.
            let mut codes: BTreeMap<&Class, usize> = BTreeMap::new();
            for case in &judged.found.cases {
                let (kind, canvas, command) = &case.class;
                if canvas_takes(canvas) || command.starts_with("ok") || *kind == "sides" || command == "PANIC" {
                    println!("{}", cut(&format!("case | {index:05} | {kind} | {canvas} | {command} | {}", case.gesture)));
                } else {
                    *codes.entry(&case.class).or_insert(0) += 1;
                }
                let kept = samples.entry(case.class.clone()).or_default();
                if kept.len() < most {
                    let mut sample = cut(&format!("sample | {kind} | {canvas} | {command} | {index:05} | {}", case.gesture));
                    if !case.message.is_empty() {
                        sample.push_str(&format!("\n{}", cut(&format!("    the command: {}", case.message))));
                    }
                    for line in judged.text.lines() {
                        sample.push_str(&format!("\n{}", cut(&format!("    | {line}"))));
                    }
                    kept.push(sample);
                }
            }
            for ((kind, canvas, command), count) in codes {
                println!("codes | {index:05} | {kind} | {canvas} | {command} | {count}");
            }
            if !judged.carries.is_empty() {
                let files: Vec<(&str, &str)> = std::iter::once((FILE, judged.text.as_str())).chain(programs::TYPES).collect();
                notches.push_str(&format!("{}\n", json!({ "program": index, "files": files, "carries": judged.carries })));
            }
        }
        next += BATCH;
    }
    for sample in samples.values().flatten() {
        println!("{sample}");
    }
    println!("programs | generated {next} | valid {valid} | dropped {}", dropped.values().map(Vec::len).sum::<usize>());
    for (why, texts) in &dropped {
        println!("dropped | {why} | {}", texts.len());
        for line in texts.iter().take(2).flat_map(|text| text.lines()) {
            println!("    | {line}");
        }
    }
    for shape in programs::SHAPES {
        println!("shape | {shape} | {}", shapes.get(shape).copied().unwrap_or(0));
    }
    for ((kind, canvas, command), count) in &counts {
        let agrees = if *kind == "sides" { canvas == command } else { canvas_takes(canvas) == command.starts_with("ok") };
        println!("class | {kind} | {canvas} | {command} | {count}{}", if agrees { "" } else { " | DIFFERS" });
    }
    if let Ok(path) = std::env::var("OSC_NOTCHES") {
        std::fs::write(path, notches).unwrap();
    }
    eprintln!("the comparison took {} s", started.elapsed().as_secs());
    assert!(valid > 0, "no program is valid: nothing was compared");
}

/// The programs that `OSC_SHOW` lists by their number among the default ones (`536,649`), and the text that the command writes for each
/// gesture that the canvas refuses for a cycle and the command takes.
fn show() {
    let listed = std::env::var("OSC_SHOW").unwrap_or_default();
    for index in listed.split(',').filter_map(|number| number.trim().parse::<u64>().ok()) {
        let outcome = std::thread::scope(|scope| {
            let judging = move || outcome_of(index, false, true);
            std::thread::Builder::new().stack_size(labcraft_format::STACK_SIZE).spawn_scoped(scope, judging).unwrap().join().unwrap()
        });
        let print = |text: &str| text.lines().for_each(|line| println!("{}", cut(&format!("show |     {line}"))));
        match outcome {
            Outcome::Dropped(why, text) => {
                println!("show | {index:05} | dropped: {why}");
                print(&text);
            }
            Outcome::Judged(judged) => {
                println!("show | {index:05} | the program");
                print(&judged.text);
                for case in &judged.found.cases {
                    let (kind, canvas, command) = &case.class;
                    if ["wire", "notch", "drag", "drag of two"].contains(kind) && canvas == "wire.cycle" && command.starts_with("ok") {
                        println!("{}", cut(&format!("show | {index:05} | {kind} | {canvas} | {command} | {} | writes", case.gesture)));
                        print(&case.written);
                    }
                }
            }
        }
    }
}

fn canvas_takes(canvas: &str) -> bool {
    canvas.starts_with("takes")
}

/// A line cut at [`WIDTH`] characters.
fn cut(line: &str) -> String {
    if line.chars().count() <= WIDTH { line.to_owned() } else { line.chars().take(WIDTH).chain(['…']).collect() }
}

/// The program `index`, `plain` or a default one, judged; `shows`: with the texts that the commands write.
fn outcome_of(index: u64, plain: bool, shows: bool) -> Outcome {
    catch_unwind(AssertUnwindSafe(|| judged(index, plain, shows)))
        .unwrap_or_else(|_| Outcome::Dropped("PANIC of the check, the drawing or the canvas".to_owned(), programs::program(index, plain).0))
}

fn judged(index: u64, plain: bool, shows: bool) -> Outcome {
    let (raw, shapes) = programs::program(index, plain);
    let limits = Limits::default();
    let mut names = Interner::new();
    let Some(text) = labcraft_format::format(raw.as_bytes(), &mut names, &limits).text else {
        return Outcome::Dropped("the text does not read".to_owned(), raw);
    };
    let memory = Arc::new(Memory::new());
    memory.put("/p/main.lcf", text.as_str());
    for (name, declared) in programs::TYPES {
        memory.put(format!("/p/{name}"), declared);
    }
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits,
        shipped: Shipped::default(),
        natives: Vec::new(),
        clock: Arc::new(Still),
        process: 0,
    };
    let ws: Arc<dyn Workspace> = memory;
    let mut session = Session::new(ws, config, false).unwrap();
    let root = session.root.clone();
    let report = &session.checked(&root).unwrap().checked.report;
    if let Some(error) = report.diagnostics().iter().find(|diagnostic| diagnostic.severity() == Severity::Error) {
        return Outcome::Dropped(format!("{}: {}", error.code().as_str(), said(&error.message)), text);
    }
    let Some(drawing) = drawn(&session, &text) else { return Outcome::Dropped("not drawn".to_owned(), text) };
    let mut found = Found::default();
    let mut commands = Commands { session: &mut session, known: HashMap::new(), shows };
    wires(&drawing, &mut commands, &mut found);
    fields(&drawing, &mut commands, &mut found);
    drags(&drawing, &mut commands, &mut found);
    let carries = carries(&drawing, &mut commands);
    Outcome::Judged(Box::new(Judged { text, shapes: shapes.into_iter().collect(), found, carries }))
}

/// A message without the names it quotes, so that one mistake is one reason.
fn said(message: &str) -> String {
    message.split('`').step_by(2).collect::<Vec<_>>().join("…")
}

/// The drawing that the window shows of the program, checked before.
fn drawn(session: &Session, text: &str) -> Option<Arc<Drawing>> {
    let kept = session.kept_root().unwrap();
    let memory = BTreeMap::new();
    let judge = SessionJudge {
        session,
        kept: (&kept.checked).into(),
        memory: &memory,
        typed: Default::default(),
        drawn: Default::default(),
        with_use_known: Default::default(),
    };
    judge.drawing(FILE, text)
}

/// Every output against every input, from both ends, and `wire.connect` of what the window sends.
fn wires(drawing: &Drawing, commands: &mut Commands<'_>, found: &mut Found) {
    let verdicts: Vec<Vec<Option<Verdict>>> = (0..drawing.ports.len()).map(|from| wiring(drawing, from)).collect();
    for (from, source) in drawing.ports.iter().enumerate().filter(|(_, port)| !port.input) {
        for (to, target) in drawing.ports.iter().enumerate().filter(|(_, port)| port.input) {
            // The window ends no wire on the terminal that faces its start.
            if source.placed.is_some() && source.placed == target.placed && (source.x, source.y) == (target.x, target.y) {
                continue;
            }
            let (from_output, from_input) = (verdicts[from][to].as_ref(), verdicts[to][from].as_ref());
            let Some(verdict) = from_output.or(from_input) else { continue };
            let (there, back) = (shown(from_output), shown(from_input));
            let differs = there != back;
            found.add(("sides", there, back), gesture(drawing, source, target, None), None, differs);
            let kind = if target.order {
                "order"
            } else if source.notch {
                "notch"
            } else {
                "wire"
            };
            connect(drawing, commands, found, kind, (source, target), verdict, None);
        }
    }
}

/// Every field of a struct that an output gives, against every input that takes a field.
fn fields(drawing: &Drawing, commands: &mut Commands<'_>, found: &mut Found) {
    for (from, source) in drawing.ports.iter().enumerate().filter(|(_, port)| !port.input && !port.notch) {
        let Some(of) = source.ty.and_then(|ty| drawing.fields.get(ty)) else { continue };
        for field in of {
            for (target, verdict) in drawing.ports.iter().zip(field_wiring(drawing, from, field)) {
                if let Some(verdict) = verdict {
                    connect(drawing, commands, found, "field", (source, target), &verdict, Some(field));
                }
            }
        }
    }
}

/// What the canvas says of one wire beside `wire.connect` (`Wiring::drop_on`, `Wiring::intent` and `send_wire` of the window). Out of
/// loops, the `through` that the window sends; for a wire refused, the one that it would send.
fn connect(
    drawing: &Drawing,
    commands: &mut Commands<'_>,
    found: &mut Found,
    kind: &'static str,
    (source, target): (&Port, &Port),
    verdict: &Verdict,
    field: Option<&FieldOf>,
) {
    let exits = match verdict {
        Verdict::Takes { exits, .. } => exits.clone(),
        Verdict::Refused { .. } if target.order => Vec::new(),
        Verdict::Refused { .. } => loops_left(drawing, source.body, target.body),
    };
    let through = passages(drawing, source, target, &exits);
    let mut canvas = shown(Some(verdict));
    // Out of loops, the canvas judges the type of what the passages give.
    if canvas_takes(&canvas) && !through.is_empty() {
        let collects = through.iter().filter(|passage| **passage == "collect").count();
        let carried = field.map_or((source.ty, source.family.as_str()), |field| (field.ty, field.family.as_str()));
        if let Some(refusal) = refusal_of(drawing, carried, target, collects) {
            canvas = format!("{}:out", refusal.code);
        }
    }
    let mut from = start_name(drawing, source);
    if let Some(field) = field {
        from = format!("{from}.{}", field.path);
    }
    let replace = matches!(target.holds, Holds::Wire | Holds::Constant(_)) && !target.order;
    let mut params = json!({ "file": FILE, "from": from, "to": target.name, "replace": replace });
    if !target.arm.is_empty() {
        params["arm"] = json!(target.arm);
    }
    if !through.is_empty() {
        params["through"] = json!(through);
    }
    let answer = commands.run("wire.connect", &params);
    compared(found, kind, canvas, &answer, gesture(drawing, source, target, field));
}

fn compared(found: &mut Found, kind: &'static str, canvas: String, answer: &Answer, gesture: String) {
    // A verdict with nothing after its code beside the same code: `:out` and `:through` say where the refusal comes from.
    let bare = |code: &str| code.split(':').next().unwrap_or_default().to_owned();
    let agree = canvas_takes(&canvas) == answer.takes() && (answer.takes() || bare(&canvas) == bare(&answer.code));
    found.add((kind, canvas, answer.code.clone()), gesture, Some(answer), !agree);
}

/// Every node, and a few pairs of nodes of one body, into every other body.
fn drags(drawing: &Drawing, commands: &mut Commands<'_>, found: &mut Found) {
    let named = |node: &usize| !drawing.placed[*node].name.is_empty();
    let mut moved: Vec<Vec<usize>> = (0..drawing.placed.len()).filter(named).map(|node| vec![node]).collect();
    for body in 0..drawing.bodies.len() {
        let simple = |node: &usize| drawing.placed[*node].body == body && drawing.placed[*node].holds.is_empty();
        let nodes: Vec<usize> = (0..drawing.placed.len()).filter(named).filter(simple).collect();
        moved.extend(nodes.windows(2).take(2).map(|pair| pair.to_vec()));
    }
    for nodes in &moved {
        let names: Vec<&str> = nodes.iter().map(|&node| drawing.placed[node].name.as_str()).collect();
        for body in 0..drawing.bodies.len() {
            // The window offers neither the frame of the nodes nor one that they hold.
            let held = chain(drawing, body).iter().any(|around| nodes.iter().any(|&node| drawing.placed[node].holds.contains(around)));
            if held || body == drawing.placed[nodes[0]].body {
                continue;
            }
            let verdict = reframing(drawing, nodes, body);
            // Without `at`, the place of the drop, which decides no refusal here and costs a drawing.
            let mut params = json!({ "file": FILE, "nodes": names });
            if let Some(owner) = drawing.bodies[body].owner {
                params["inside"] = json!(drawing.placed[owner].name);
                if !drawing.bodies[body].arm.is_empty() {
                    params["arm"] = json!(drawing.bodies[body].arm);
                }
            }
            let (canvas, answer) = match &verdict {
                Reframing::Takes { leaving } => {
                    let through: Map<String, Value> = leaving
                        .iter()
                        .map(|value| {
                            let (source, reader) = (&drawing.ports[value.source], &drawing.ports[value.reader]);
                            (value.value.clone(), json!(passages(drawing, source, reader, &value.exits)))
                        })
                        .collect();
                    let canvas = if through.is_empty() { "takes" } else { "takes:out" };
                    if !through.is_empty() {
                        params["through"] = Value::Object(through);
                    }
                    (canvas, commands.run("node.reframe", &params))
                }
                Reframing::Refused(refusal) => (refusal.code, commands.reframe_as_needed(params)),
            };
            let gesture = format!("{}@{} into {}", names.join(" + "), place(drawing, drawing.placed[nodes[0]].body), place(drawing, body));
            compared(found, if nodes.len() > 1 { "drag of two" } else { "drag" }, canvas.to_owned(), &answer, gesture);
        }
    }
}

/// Each carry of a loop that a command names, with what `structure.inline_carry` says: the editor compares them with its menu.
fn carries(drawing: &Drawing, commands: &mut Commands<'_>) -> Vec<Value> {
    let mut said = Vec::new();
    for port in drawing.ports.iter().filter(|port| port.frame && !port.input) {
        let (Some(carry), Some(placed)) = (port.part.strip_prefix("carry "), port.placed) else { continue };
        let structure = drawing.placed[placed].name.as_str();
        if structure.is_empty() {
            continue;
        }
        let answer = commands.run("structure.inline_carry", &json!({ "file": FILE, "structure": structure, "carry": carry }));
        said.push(json!({ "structure": structure, "carry": carry, "code": answer.code, "message": answer.message }));
    }
    said
}

/// What the canvas says, in a word: `none` when the port is no end of the wire.
fn shown(verdict: Option<&Verdict>) -> String {
    match verdict {
        None => "none".to_owned(),
        Some(Verdict::Takes { replaces, exits }) => {
            let out = if exits.is_empty() { String::new() } else { format!(":out of {}", exits.len()) };
            format!("takes{}{out}", if *replaces { ":replace" } else { "" })
        }
        Some(Verdict::Refused { refusal, .. }) => refusal.code.to_owned(),
    }
}

/// A wire, by the names of the commands and the body of each end.
fn gesture(drawing: &Drawing, source: &Port, target: &Port, field: Option<&FieldOf>) -> String {
    let notch = if source.notch { "notch " } else { "" };
    let field = field.map(|field| format!(".{}", field.path)).unwrap_or_default();
    let arm = if target.arm.is_empty() { String::new() } else { format!("[{}]", target.arm) };
    let from = format!("{notch}{}{field}@{}", start_name(drawing, source), place(drawing, source.body));
    format!("{from} -> {}{arm}@{}", target.name, place(drawing, target.body))
}

/// A body, by its structure, its arm and its rank.
fn place(drawing: &Drawing, body: usize) -> String {
    let found = &drawing.bodies[body];
    found.owner.map_or_else(|| "main".to_owned(), |owner| format!("{}[{}]#{body}", drawing.placed[owner].name, found.arm))
}

/// A body and those around it, from the inside out.
fn chain(drawing: &Drawing, body: usize) -> Vec<usize> {
    let (mut bodies, mut at) = (vec![body], body);
    while let Some(owner) = drawing.bodies[at].owner {
        at = drawing.placed[owner].body;
        bodies.push(at);
    }
    bodies
}

/// The loops that a wire from a body to another leaves, from the inside out.
fn loops_left(drawing: &Drawing, from: usize, to: usize) -> Vec<usize> {
    let around = chain(drawing, to);
    chain(drawing, from).into_iter().take_while(|body| !around.contains(body)).filter(|&body| drawing.bodies[body].looping).collect()
}

/// `start_name` of `crates/editor/src/wiring.rs`, which the engine does not see.
fn start_name(drawing: &Drawing, source: &Port) -> String {
    let elsewhere = drawing.ports.iter().any(|port| !port.input && !port.notch && port.name == source.name && port.body != source.body);
    let node = source.placed.and_then(|placed| drawing.placed.get(placed)).filter(|node| !node.name.is_empty() && node.body == source.body);
    match node {
        Some(node) if elsewhere && !source.input && !source.frame && !source.caption.is_empty() && source.caption != "_" => {
            format!("{}.{}", node.name, source.caption)
        }
        _ => source.name.clone(),
    }
}

/// `passages` of `crates/editor/src/wiring.rs`, without Alt, which the engine does not see.
fn passages(drawing: &Drawing, source: &Port, input: &Port, exits: &[usize]) -> Vec<&'static str> {
    if exits.is_empty() {
        return Vec::new();
    }
    let text = |ty: Option<usize>| ty.and_then(|ty| drawing.types.get(ty)).cloned().unwrap_or_default();
    let (found, wanted) = (text(source.ty), text(input.ty));
    let count = exits.len();
    let chosen: Vec<&'static str> = if !found.is_empty() && wanted == found {
        vec!["last"; count]
    } else if !found.is_empty() && wanted == format!("{}{found}{}", "[".repeat(count), "]".repeat(count)) {
        vec!["collect"; count]
    } else {
        exits.iter().map(|&at| if drawing.bodies[at].each { "collect" } else { "last" }).collect()
    };
    let carried = |passage: &str, at: usize| found == "error" && passage == "last" && !drawing.bodies[at].parallel;
    chosen.into_iter().zip(exits).map(|(passage, &at)| if carried(passage, at) { "carry" } else { passage }).collect()
}

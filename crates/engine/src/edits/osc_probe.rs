//! A probe: on generated programs, what the canvas says of nodes dragged over another frame beside what `node.reframe` says at the drop,
//! and whether the text that the command writes checks as the one before did. It fails on no difference: it prints them. `osc-probe.sh`
//! runs it, and `osc_join.py` joins the logs of two versions.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use labcraft_diagram::{Drawing, Reframing, reframing};
use labcraft_types::{Interner, Limits, Report, Severity};
use serde_json::{Map, Value, json};

use super::{SessionJudge, Texts, apply_one, check_root_with};
use crate::{CommandError, Config, Memory, Session, Shipped, Still, Workspace};

mod programs;
use programs::Part;

/// `leaving_through` and `passages` of the window, which the engine does not see. `osc-probe.sh` copies the text of each from
/// `crates/editor/src` of the version under test, so that the `through` sent here is the one that the window sends.
mod window {
    use labcraft_diagram::{Drawing, Leaving};

    mod wiring {
        use labcraft_diagram::{Drawing, Port};

        include!("osc_probe/passages.in");
    }

    include!("osc_probe/leaving_through.in");
}

const FILE: &str = "main.lcf";
/// The programs judged between two looks at the clock.
const BATCH: u64 = 100;
/// The cases of each class printed with their program.
const SAMPLES: usize = 4;
/// The code of a hole (spec 5.1), which `node.reframe` writes in the other arms of a `match` that a value leaves (commands.md 6.7).
const HOLE: &str = "LC2101";

/// What the canvas says, what the command says, and the diagnostics that the text written has and the text before had not.
type Class = (String, String, String);

/// The count of each code in a report, and whether the code is a warning.
type Codes = BTreeMap<(&'static str, bool), usize>;

/// One drag: nodes of one frame over another one.
struct Drag {
    /// The nodes by their names (`a+b`), and the frame by its number in the drawing: the same in two versions.
    nodes: String,
    body: usize,
    /// The frame by its structure and its arm.
    frame: String,
    class: Class,
    /// The message of the command, and the text that the command writes.
    message: String,
    written: String,
}

impl Drag {
    /// Whether the canvas and the command differ: one takes and the other refuses, or their codes differ.
    fn differs(&self) -> bool {
        let (canvas, command, _) = &self.class;
        let takes = canvas.starts_with("takes");
        // `:through` says which parameter the refusal is about.
        takes != command.starts_with("ok") || (!takes && command.split(':').next() != Some(canvas.as_str()))
    }

    /// Whether both take, and the text written has a new error other than a hole.
    fn writes_an_error(&self) -> bool {
        !self.differs() && self.class.2.split(',').any(|code| code != "-" && !code.starts_with(HOLE) && !code.ends_with('w'))
    }
}

struct Judged {
    text: String,
    shapes: BTreeSet<&'static str>,
    drags: Vec<Drag>,
}

enum Outcome {
    /// Not a program that `check` accepts: why, and its text.
    Dropped(String, String),
    Judged(Box<Judged>),
}

/// What the command says.
#[derive(Clone)]
struct Answer {
    /// `ok`, or the code of its refusal, with `:through` when it asks how a value leaves a loop.
    code: String,
    message: String,
    written: String,
    /// As the third part of [`Class`].
    fresh: String,
}

impl Answer {
    fn refused(code: String, message: String) -> Answer {
        Answer { code, message, written: String::new(), fresh: "-".to_owned() }
    }
}

/// The command on the program, whose text it never changes; the same parameters are judged once.
struct Commands<'a> {
    session: &'a mut Session,
    before: Codes,
    known: HashMap<String, Answer>,
}

impl Commands<'_> {
    fn reframe(&mut self, params: &Value) -> Answer {
        let key = params.to_string();
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        let (session, before) = (&mut *self.session, &self.before);
        // As `edits::edit` runs it, without the write.
        let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<(String, String), CommandError> {
            let command = crate::registry::command("node.reframe").unwrap();
            let judged = crate::params::judge(command, params)?;
            let edited = apply_one(session, "node.reframe", &judged, &mut Texts::default())?;
            let written: String = edited.texts.into_values().collect();
            let files = BTreeMap::from([(session.root.join(FILE), written.clone().into_bytes())]);
            let fresh = fresh(before, &codes(&check_root_with(session, &files).report));
            Ok((written, fresh))
        }));
        let answer = match outcome {
            Ok(Ok((written, fresh))) => Answer { code: "ok".to_owned(), message: String::new(), written, fresh },
            Ok(Err(error)) => {
                let through = if error.parameter.as_deref() == Some("through") { ":through" } else { "" };
                Answer::refused(format!("{}{through}", error.code), error.message)
            }
            Err(_) => Answer::refused("PANIC".to_owned(), String::new()),
        };
        self.known.insert(key, answer.clone());
        answer
    }

    /// The command for nodes that the canvas refuses: each value that would leave a loop goes out as a `last`, so that the command is not
    /// refused for a parameter that the canvas had no reason to give.
    fn reframe_as_needed(&mut self, mut params: Value) -> Answer {
        let mut answer = self.reframe(&params);
        for _ in 0..16 {
            if answer.code != "wire.out_of_scope:through" {
                break;
            }
            let Some(value) = answer.message.split('`').nth(1).map(str::to_owned) else { break };
            params["through"][value.as_str()] = json!("last");
            answer = self.reframe(&params);
            if answer.code == "ok" {
                answer.code = "ok:through".to_owned();
            }
        }
        answer
    }
}

fn codes(report: &Report) -> Codes {
    let mut found = Codes::new();
    for diagnostic in report.diagnostics() {
        *found.entry((diagnostic.code().as_str(), diagnostic.severity() != Severity::Error)).or_insert(0) += 1;
    }
    found
}

/// The codes that `after` has more often than `before`, a warning with a `w` after its code; `-` without one.
fn fresh(before: &Codes, after: &Codes) -> String {
    let more: Vec<String> = after
        .iter()
        .filter(|(code, count)| before.get(*code).is_none_or(|known| known < *count))
        .map(|((code, warning), _)| format!("{code}{}", if *warning { "w" } else { "" }))
        .collect();
    if more.is_empty() { "-".to_owned() } else { more.join(",") }
}

#[test]
#[allow(clippy::disallowed_methods)]
fn osc_the_canvas_and_node_reframe_agree() {
    let number = |name: &str, default: u64| std::env::var(name).ok().and_then(|text| text.parse().ok()).unwrap_or(default);
    let (wanted, seconds) = (number("OSC_PROGRAMS", 2_000), number("OSC_SECONDS", 210));
    // `default:536,plain:12`: programs printed whole, with what the command writes for each drag that differs.
    let shown = std::env::var("OSC_SHOW").unwrap_or_default();
    let shown: BTreeSet<&str> = shown.split(',').map(str::trim).collect();
    // The number of each class, in every part, by which the line of a program names the class of each of its drags.
    let mut numbers: BTreeMap<Class, usize> = BTreeMap::new();
    // After the words of the harness, which end no line.
    println!();
    for of_part in programs::PARTS {
        let part = of_part.name;
        let started = Instant::now();
        let mut run = Run { part, numbers: &mut numbers, counts: BTreeMap::new(), samples: BTreeMap::new(), shapes: BTreeMap::new() };
        let mut dropped: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let (mut next, mut valid) = (0, 0);
        while valid < wanted && next < wanted * 4 {
            if started.elapsed() > Duration::from_secs(seconds) {
                println!("STOPPED | {part} | before program {next:05}, after {seconds} s: two logs join up to the lower of these numbers");
                break;
            }
            for (index, outcome) in batch(next, of_part) {
                match outcome {
                    Outcome::Judged(judged) => {
                        valid += 1;
                        run.print(index, &judged, shown.contains(format!("{part}:{index}").as_str()));
                    }
                    Outcome::Dropped(why, text) => dropped.entry(why).or_default().push(format!("{index:05}\n{text}")),
                }
            }
            next += BATCH;
        }
        run.end();
        println!("programs | {part} | generated {next} | valid {valid} | dropped {}", dropped.values().map(Vec::len).sum::<usize>());
        for (why, texts) in &dropped {
            println!("dropped | {part} | {why} | {}", texts.len());
            texts.iter().take(2).flat_map(|text| text.lines()).for_each(|line| println!("    | {line}"));
        }
        println!("took | {part} | {} s", started.elapsed().as_secs());
        assert!(valid > 0, "no program is valid: nothing was compared");
    }
}

/// The programs from `first`, judged on every core, in the order of their numbers.
fn batch(first: u64, part: Part) -> Vec<(u64, Outcome)> {
    let workers = std::thread::available_parallelism().map_or(4, |count| count.get()).min(8);
    let mut found: Vec<(u64, Outcome)> = std::thread::scope(|scope| {
        let judging = |worker: usize| {
            let mine = (first..first + BATCH).skip(worker).step_by(workers);
            move || mine.map(|index| (index, outcome_of(index, part))).collect::<Vec<_>>()
        };
        let handles: Vec<_> = (0..workers)
            .map(|worker| std::thread::Builder::new().stack_size(labcraft_format::STACK_SIZE).spawn_scoped(scope, judging(worker)).unwrap())
            .collect();
        handles.into_iter().flat_map(|handle| handle.join().unwrap()).collect()
    });
    found.sort_by_key(|(index, _)| *index);
    found
}

/// What one part of the programs gave, printed as it comes.
struct Run<'a> {
    part: &'static str,
    numbers: &'a mut BTreeMap<Class, usize>,
    counts: BTreeMap<Class, usize>,
    samples: BTreeMap<Class, usize>,
    shapes: BTreeMap<&'static str, usize>,
}

impl Run<'_> {
    /// `verdicts`: every drag of the program, by its nodes, its frame and the number of its class. `case`: a drag on which the canvas and
    /// the command differ. `wrote`: one that both take, whose text has a new error. The first ones of a class come with their program.
    fn print(&mut self, index: u64, judged: &Judged, shown: bool) {
        let part = self.part;
        for &shape in &judged.shapes {
            *self.shapes.entry(shape).or_insert(0) += 1;
        }
        let mut verdicts = format!("verdicts | {part} | {index:05} |");
        for drag in &judged.drags {
            let next = self.numbers.len();
            let number = *self.numbers.entry(drag.class.clone()).or_insert(next);
            *self.counts.entry(drag.class.clone()).or_insert(0) += 1;
            verdicts.push_str(&format!(" {}>{}:{number}", drag.nodes, drag.body));
        }
        println!("{verdicts}");
        if shown {
            println!("show | {part} | {index:05}");
            judged.text.lines().for_each(|line| println!("    | {line}"));
        }
        let shapes = judged.shapes.iter().copied().collect::<Vec<_>>().join(" ");
        for drag in &judged.drags {
            let word = match (drag.differs(), drag.writes_an_error()) {
                (true, _) => "case",
                (_, true) => "wrote",
                _ => continue,
            };
            let (canvas, command, fresh) = &drag.class;
            let line = format!("{part} | {index:05} | {} | {}#{} | {canvas} | {command} | {fresh}", drag.nodes, drag.frame, drag.body);
            println!("{word} | {line} | {shapes}");
            let kept = self.samples.entry(drag.class.clone()).or_insert(0);
            *kept += 1;
            if *kept <= SAMPLES || shown {
                println!("sample | {line}\n    the command: {}", drag.message);
                if !shown {
                    judged.text.lines().for_each(|line| println!("    | {line}"));
                }
                if !drag.written.is_empty() {
                    println!("    it writes:");
                    drag.written.lines().for_each(|line| println!("    > {line}"));
                }
            }
        }
    }

    fn end(&self) {
        let part = self.part;
        for (shape, count) in &self.shapes {
            println!("shape | {part} | {shape} | {count}");
        }
        for (class, count) in &self.counts {
            let (canvas, command, fresh) = class;
            println!("class | {part} | {} | {canvas} | {command} | {fresh} | {count}", self.numbers[class]);
        }
    }
}

/// The program `index` of a part, judged.
fn outcome_of(index: u64, part: Part) -> Outcome {
    catch_unwind(AssertUnwindSafe(|| judged(index, part)))
        .unwrap_or_else(|_| Outcome::Dropped("PANIC of the check, the drawing or the canvas".to_owned(), programs::program(index, part).0))
}

fn judged(index: u64, part: Part) -> Outcome {
    let (raw, shapes) = programs::program(index, part);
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
    let before = codes(report);
    let Some(drawing) = drawn(&session, &text) else { return Outcome::Dropped("not drawn".to_owned(), text) };
    let mut commands = Commands { session: &mut session, before, known: HashMap::new() };
    let drags = drags(&drawing, &mut commands);
    Outcome::Judged(Box::new(Judged { text, shapes, drags }))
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

/// Every node that a command names, and a few pairs of nodes of one body, over every other body. A structure is left out: neither the
/// canvas nor the command moves one.
fn drags(drawing: &Drawing, commands: &mut Commands<'_>) -> Vec<Drag> {
    let simple = |node: &usize| drawing.placed[*node].holds.is_empty() && !drawing.placed[*node].name.is_empty();
    let mut moved: Vec<Vec<usize>> = (0..drawing.placed.len()).filter(simple).map(|node| vec![node]).collect();
    for body in 0..drawing.bodies.len() {
        let nodes: Vec<usize> = (0..drawing.placed.len()).filter(simple).filter(|&node| drawing.placed[node].body == body).collect();
        moved.extend(nodes.windows(2).take(3).map(|pair| pair.to_vec()));
    }
    let mut found = Vec::new();
    for nodes in &moved {
        for body in (0..drawing.bodies.len()).filter(|&body| body != drawing.placed[nodes[0]].body) {
            found.push(drag(drawing, commands, nodes, body));
        }
    }
    found
}

fn drag(drawing: &Drawing, commands: &mut Commands<'_>, nodes: &[usize], body: usize) -> Drag {
    let names: Vec<&str> = nodes.iter().map(|&node| drawing.placed[node].name.as_str()).collect();
    // Without `at`, the place of the drop, which decides no refusal here and costs a drawing.
    let mut params = json!({ "file": FILE, "nodes": names });
    let mut frame = "main".to_owned();
    if let Some(owner) = drawing.bodies[body].owner {
        let (inside, arm) = (&drawing.placed[owner].name, &drawing.bodies[body].arm);
        params["inside"] = json!(inside);
        if !arm.is_empty() {
            params["arm"] = json!(arm);
        }
        frame = format!("{inside}[{arm}]");
    }
    let (canvas, answer) = match reframing(drawing, nodes, body) {
        Reframing::Takes { leaving } => {
            let through = window::leaving_through(drawing, &leaving, false);
            let passages: BTreeSet<&str> = through.iter().flat_map(|(_, passages)| passages.iter().copied()).collect();
            let canvas =
                if through.is_empty() { "takes".to_owned() } else { format!("takes, out by {}", passages.into_iter().collect::<Vec<_>>().join("+")) };
            // As the IDE writes the parameters (`Intent::Reframe`).
            let through: Map<String, Value> = through.into_iter().map(|(value, passages)| (value, json!(passages))).collect();
            if !through.is_empty() {
                params["through"] = Value::Object(through);
            }
            (canvas, commands.reframe(&params))
        }
        Reframing::Refused(refusal) => (refusal.code.to_owned(), commands.reframe_as_needed(params)),
    };
    let Answer { code, message, written, fresh } = answer;
    Drag { nodes: names.join("+"), body, frame, class: (canvas, code, fresh), message, written }
}

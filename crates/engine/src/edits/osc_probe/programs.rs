//! The programs of the probe: whole texts of a function `main`, drawn from a fixed seed and their number alone. A body reads only what it
//! can read, so that most of them are valid. They hold often what the canvas and `node.reframe` judged apart: values read second or third in
//! an array and as the bounds of a range, `after:` with one name or several, second names (`k = x`) at both ends of a structure, and
//! names that hide an outer one (R-3).

use std::collections::{BTreeSet, HashSet};

/// The types that the programs name, in files of their own.
pub(super) const TYPES: [(&str, &str); 2] = [
    ("Step.lct", "labcraft 1\n\ntype Step = struct { low: f64, high: f64 }\n"),
    ("Reading.lct", "labcraft 1\n\ntype Reading = enum { Value(f64), Over }\n"),
];

/// A part of the programs, by what they may hold.
#[derive(Clone, Copy)]
pub(super) struct Part {
    pub name: &'static str,
    /// A name bound twice: one that hides an outer one (R-3), or an output with the name of an input (R-2).
    twice: bool,
    /// `after:`.
    orders: bool,
    /// Labels (`#l1: b = …`), which `after: #l1` names: not in `default`, whose programs never change.
    labels: bool,
}

/// Without `after:` no order wire explains what is said of a program, and without a name bound twice no hidden name does.
pub(super) const PARTS: [Part; 4] = [
    Part { name: "default", twice: true, orders: true, labels: false },
    Part { name: "plain", twice: false, orders: false, labels: false },
    Part { name: "ordered", twice: false, orders: true, labels: true },
    Part { name: "named", twice: true, orders: false, labels: false },
];

const POOL: [&str; 14] = ["a", "b", "c", "e", "k", "m", "n", "p", "q", "s", "u", "v", "x", "y"];

/// SplitMix64 (Steele, Lea and Flood, 2014).
struct Rng(u64);

impl Rng {
    fn draw(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, count: usize) -> usize {
        (self.draw() % count.max(1) as u64) as usize
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.draw() % 100 < percent
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ty {
    Number,
    Whole,
    Truth,
    /// `[f64]`, and `[[f64]]`, which a `collect` of an array gives.
    List,
    Rows,
    Step,
    Reading,
    Error,
}

/// What binds a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How {
    /// A second name: `k = x`, `m = s.low`.
    Line,
    Constant,
    Node,
    Carry,
    Clause,
    Pattern,
    Input,
}

#[derive(Clone, Debug)]
struct Named {
    name: String,
    ty: Ty,
    how: How,
}

/// A body: the names it binds, those it reads from around, which it cannot bind any more, and the labels of its lines.
#[derive(Default)]
struct Frame {
    bound: Vec<Named>,
    read: HashSet<String>,
    labels: Vec<String>,
}

struct Writer {
    rng: Rng,
    part: Part,
    /// Every name bound so far, in any body.
    used: HashSet<String>,
    /// From the body of the function to the one being written.
    frames: Vec<Frame>,
    /// The outputs of the function, and those that nothing gives yet.
    outputs: Vec<(String, Ty)>,
    pending: Vec<(String, Ty)>,
    /// How many lines may still come.
    left: usize,
    fresh: usize,
    labelled: usize,
    shapes: BTreeSet<&'static str>,
}

/// The program `index` of a part, not in its canonical form, and what it holds.
pub(super) fn program(index: u64, part: Part) -> (String, BTreeSet<&'static str>) {
    let rng = Rng(0x0953_u64.wrapping_add(index.wrapping_mul(0xD134_2543_DE82_EF95)));
    let mut writer = Writer {
        rng,
        part,
        used: HashSet::new(),
        frames: vec![Frame::default()],
        outputs: Vec::new(),
        pending: Vec::new(),
        left: 16,
        fresh: 0,
        labelled: 0,
        shapes: BTreeSet::new(),
    };
    let text = writer.function();
    (text, writer.shapes)
}

impl Writer {
    fn function(&mut self) -> String {
        let first = if self.rng.chance(60) { "x" } else { "k" };
        let mut inputs = vec![(first, Ty::Number)];
        let mut others = vec![
            ("on", Ty::Truth),
            ("on", Ty::Truth),
            ("n", Ty::Whole),
            ("n", Ty::Whole),
            ("n", Ty::Whole),
            ("xs", Ty::List),
            ("s", Ty::Step),
            ("r", Ty::Reading),
            ("err", Ty::Error),
            ("q", Ty::Number),
        ];
        for _ in 0..1 + self.rng.below(3) {
            let at = self.rng.below(others.len());
            let chosen = others.swap_remove(at);
            others.retain(|(name, _)| *name != chosen.0);
            inputs.push(chosen);
        }
        for (name, ty) in &inputs {
            self.used.insert((*name).to_owned());
            self.frames[0].bound.push(Named { name: (*name).to_owned(), ty: *ty, how: How::Input });
        }
        let mut outputs = vec![("y", Ty::Number)];
        if self.part.twice && inputs.contains(&("err", Ty::Error)) && self.rng.chance(75) {
            outputs.push(("err", Ty::Error));
        } else if self.part.twice && self.rng.chance(15) {
            outputs.push((first, Ty::Number));
        } else if self.rng.chance(40) {
            outputs.push(("z", [Ty::Number, Ty::Truth, Ty::List][self.rng.below(3)]));
        }
        self.outputs = outputs.iter().map(|(name, ty)| ((*name).to_owned(), *ty)).collect();
        self.pending = self.outputs.clone();
        let mut body = String::new();
        let lines = 4 + self.rng.below(4);
        self.lines(&mut body, 0, lines);
        // The outputs that no line gives yet: a line that gives one (R-2), or a node.
        for (name, ty) in std::mem::take(&mut self.pending) {
            if ty == Ty::Number && self.rng.chance(35) {
                let (a, b) = (self.operand(Ty::Number), self.operand(Ty::Number));
                body.push_str(&format!("{name} = core.add({a}, {b})\n"));
            } else {
                let value = if ty == Ty::List { self.list("array-in-line") } else { self.operand(ty) };
                if !value.starts_with('[') {
                    self.shapes.insert("line-gives-output");
                }
                body.push_str(&format!("{name} = {value}\n"));
            }
        }
        let written = |list: &[(&str, Ty)]| list.iter().map(|(name, ty)| format!("{name}: {}", type_text(*ty))).collect::<Vec<_>>().join(", ");
        let array = if body.contains("array.") { "use array\n" } else { "" };
        let time = if body.contains("time.") { "use time\n" } else { "" };
        format!("labcraft 1\n\n{array}use core\n{time}\nfn main({}) -> ({}) {{\n{body}}}\n", written(&inputs), written(&outputs))
    }

    /// The names seen from the body being written, from the inside out, the last bound first.
    fn visible(&self, keep: impl Fn(&Named) -> bool) -> Vec<Named> {
        let mut seen = HashSet::new();
        let all = self.frames.iter().rev().flat_map(|frame| frame.bound.iter().rev());
        all.filter(|named| seen.insert(named.name.as_str())).filter(|named| keep(named)).cloned().collect()
    }

    /// The body being written reads `named`: each body from it to the one that binds the name.
    fn read(&mut self, named: &Named) {
        let mut crossed = false;
        for frame in self.frames.iter_mut().rev() {
            if frame.bound.iter().any(|known| known.name == named.name) {
                break;
            }
            frame.read.insert(named.name.clone());
            crossed = true;
        }
        if crossed && named.how == How::Line {
            self.shapes.insert("line-read-inside");
        }
    }

    /// One of these names, a second name often, the last bound often.
    fn choose(&mut self, mut known: Vec<Named>) -> Option<Named> {
        let seconds: Vec<usize> = (0..known.len()).filter(|&at| known[at].how == How::Line).collect();
        let at = if !seconds.is_empty() && self.rng.chance(45) {
            seconds[self.rng.below(seconds.len())]
        } else if self.rng.chance(40) {
            0
        } else {
            self.rng.below(known.len())
        };
        let named = if known.is_empty() { None } else { Some(known.swap_remove(at)) };
        if let Some(named) = &named {
            self.read(named);
        }
        named
    }

    fn pick(&mut self, ty: Ty) -> Option<Named> {
        let known = self.visible(|named| named.ty == ty);
        self.choose(known)
    }

    /// `s.low`, when a struct is seen.
    fn field(&mut self) -> Option<String> {
        let step = self.pick(Ty::Step)?;
        if step.how == How::Line {
            self.shapes.insert("field-by-line");
        }
        Some(format!("{}.{}", step.name, if self.rng.chance(50) { "low" } else { "high" }))
    }

    fn operand(&mut self, ty: Ty) -> String {
        if ty == Ty::Number && self.rng.chance(20) {
            if let Some(path) = self.field() {
                self.shapes.insert("field");
                return path;
            }
        } else if ty == Ty::Number && self.rng.chance(6) {
            return "1.5".to_owned();
        }
        if let Some(named) = self.pick(ty) {
            return named.name;
        }
        match ty {
            Ty::Number => "2.5",
            Ty::Whole => "3",
            Ty::Truth => "true",
            Ty::List => "[1.0, 2.0]",
            Ty::Rows => "[[1.0, 2.0]]",
            Ty::Step | Ty::Reading => "?",
            Ty::Error => "none",
        }
        .to_owned()
    }

    /// Whether a wire gives this operand: a name or a field, but not of a named constant.
    fn wired(&self, operand: &str) -> bool {
        let name = operand.split('.').next().unwrap_or_default();
        self.visible(|named| named.how != How::Constant).iter().any(|named| named.name == name)
    }

    /// An array written in place (`[x, a]`), and whether a wire gives one of its elements.
    fn array(&mut self) -> (String, bool) {
        let count = if self.rng.chance(70) { 2 } else { 3 };
        let mut elements: Vec<String> = Vec::new();
        for _ in 0..count {
            let element = if self.rng.chance(12) { "1.5".to_owned() } else { self.operand(Ty::Number) };
            elements.push(element);
        }
        if !elements.iter().any(|element| self.wired(element)) {
            let known = self.visible(|named| named.ty == Ty::Number && named.how != How::Constant);
            if let Some(named) = self.choose(known) {
                elements[count - 1] = named.name;
            }
        }
        let wired: Vec<bool> = elements.iter().map(|element| self.wired(element)).collect();
        for (rank, shape) in [(1, "array-2nd"), (2, "array-3rd")] {
            if wired.get(rank) == Some(&true) {
                self.shapes.insert(shape);
            }
        }
        (format!("[{}]", elements.join(", ")), wired.contains(&true))
    }

    /// An array: written in place often, which is then the shape `place`, or a name.
    fn list(&mut self, place: &'static str) -> String {
        if !self.rng.chance(65)
            && let Some(named) = self.pick(Ty::List)
        {
            return named.name;
        }
        let (text, wired) = self.array();
        if wired {
            self.shapes.insert(place);
        }
        text
    }

    /// What a terminal of a frame reads: `array` is its shape when it reads an array written there, `line` when it reads a second name.
    fn given(&mut self, ty: Ty, array: &'static str, line: &'static str) -> String {
        let text = if ty == Ty::List { self.list(array) } else { self.operand(ty) };
        if self.visible(|named| named.how == How::Line).iter().any(|named| named.name == text) {
            self.shapes.insert(line);
        }
        text
    }

    /// The range of a `for`: each bound a value often, when a whole number is seen.
    fn range(&mut self) -> String {
        let start = if self.rng.chance(60) { self.pick(Ty::Whole) } else { None };
        let end = if self.rng.chance(75) { self.pick(Ty::Whole) } else { None };
        for (bound, shape) in [(&start, "range-start"), (&end, "range-end")] {
            if bound.is_some() {
                self.shapes.insert(shape);
            }
        }
        let text = |bound: Option<Named>, constant: &str| bound.map_or_else(|| constant.to_owned(), |named| named.name);
        format!("{}..{}", text(start, "0"), text(end, "5"))
    }

    fn after(&mut self) -> String {
        if !self.part.orders || !self.rng.chance(25) {
            return String::new();
        }
        let mut count = if self.rng.chance(35) { 2 + self.rng.below(2) } else { 1 };
        let mut names: Vec<String> = Vec::new();
        // The labels of this body and of those around it (R-17).
        let mut labels: Vec<String> = self.frames.iter().flat_map(|frame| frame.labels.iter().cloned()).collect();
        if !labels.is_empty() && self.rng.chance(50) {
            names.push(labels.swap_remove(self.rng.below(labels.len())));
            self.shapes.insert("after-label");
            count -= 1;
        }
        for _ in 0..count {
            let known = self.visible(|named| named.how != How::Constant && !names.contains(&named.name));
            let Some(named) = self.choose(known) else { break };
            if named.how == How::Line {
                self.shapes.insert("after-by-line");
            }
            names.push(named.name);
        }
        if names.is_empty() {
            return String::new();
        }
        self.shapes.insert(if names.len() > 1 { "after-several" } else { "after-one" });
        // `fmt` drops the parentheses around one name.
        format!(", after: ({})", names.join(", "))
    }

    /// The label of the line about to be written, whose own reads are chosen: often none.
    fn label(&mut self) -> String {
        if !self.part.labels || !self.rng.chance(30) {
            return String::new();
        }
        self.labelled += 1;
        let label = format!("#l{}", self.labelled);
        self.frames.last_mut().unwrap().labels.push(label.clone());
        format!("{label}: ")
    }

    /// Whether the body being written may bind this name.
    fn free(&self, name: &str) -> bool {
        let Some(frame) = self.frames.last() else { return false };
        let output = (!self.part.twice || self.frames.len() == 1) && self.outputs.iter().any(|(output, _)| output == name);
        let twice = !self.part.twice && self.used.contains(name);
        !output && !twice && !frame.read.contains(name) && !frame.bound.iter().any(|named| named.name == name)
    }

    fn bind(&mut self, name: &str, ty: Ty, how: How) {
        let (_, around) = self.frames.split_last().unwrap();
        if around.iter().any(|frame| frame.bound.iter().any(|named| named.name == name)) {
            self.shapes.insert(match how {
                How::Line => "line-hides",
                How::Constant | How::Node | How::Input => "node-hides",
                How::Carry => "carry-hides",
                How::Clause => "clause-hides",
                How::Pattern => "pattern-hides",
            });
        }
        let first = self.used.insert(name.to_owned());
        assert!(first || self.part.twice, "`{name}` is bound twice in a program of `{}`", self.part.name);
        self.frames.last_mut().unwrap().bound.push(Named { name: name.to_owned(), ty, how });
    }

    /// A name for a value of the body being written, bound: often one that a body around binds, or an output of the function.
    fn give(&mut self, ty: Ty, how: How) -> String {
        if self.frames.len() == 1
            && self.rng.chance(25)
            && let Some(at) = self.pending.iter().position(|(_, wanted)| *wanted == ty)
        {
            let (name, _) = self.pending.remove(at);
            if how == How::Line {
                self.shapes.insert("line-gives-output");
            }
            // The name of an input and an output reads the input.
            if !self.frames[0].bound.iter().any(|named| named.name == name) {
                self.bind(&name, ty, how);
            }
            return name;
        }
        let mut offered: Vec<String> = if self.part.twice && self.frames.len() > 1 && self.rng.chance(45) {
            self.visible(|_| true).into_iter().map(|named| named.name).collect()
        } else {
            POOL.iter().map(|name| (*name).to_owned()).collect()
        };
        offered.retain(|name| self.free(name));
        let name = if offered.is_empty() {
            self.fresh += 1;
            format!("t{}", self.fresh)
        } else {
            offered.swap_remove(self.rng.below(offered.len()))
        };
        self.bind(&name, ty, how);
        name
    }

    /// Up to `count` lines in the body being written, `depth` structures deep.
    fn lines(&mut self, out: &mut String, depth: usize, count: usize) {
        for _ in 0..count {
            if self.left == 0 {
                return;
            }
            self.left -= 1;
            let nest = depth < 3 && self.left > 0;
            // The function starts with values, then a structure comes often.
            match self.rng.below(100) {
                0..=23 => self.second_name(out),
                24..=29 => self.second_name_of_a_field(out),
                30..=32 => {
                    let name = self.give(Ty::Number, How::Constant);
                    self.shapes.insert("constant");
                    out.push_str(&format!("{name} = 4.5\n"));
                }
                33..=36 => self.truth(out),
                37..=39 => {
                    let (low, high) = (self.operand(Ty::Number), self.operand(Ty::Number));
                    let name = self.give(Ty::Step, How::Node);
                    out.push_str(&format!("{name} = Step {{ low: {low}, high: {high} }}\n"));
                }
                40..=41 => {
                    let err = self.operand(Ty::Error);
                    let name = self.give(Ty::Error, How::Node);
                    out.push_str(&format!("{name} = time.wait(1 ms, err: {err})\n"));
                }
                42..=46 => self.whole(out),
                47..=52 => self.array_node(out),
                53..=67 if nest => self.choice(out, depth),
                68..=80 if nest => self.looping(out, depth, true),
                81..=86 if nest => self.looping(out, depth, false),
                _ => self.number(out),
            }
        }
    }

    /// `n = v`.
    fn second_name(&mut self, out: &mut String) {
        let known = self.visible(|_| true);
        let Some(value) = self.choose(known) else { return };
        // A name given to a named constant is the same constant (spec 5.1).
        let how = if value.how == How::Constant { How::Constant } else { How::Line };
        self.said_second(value.how == How::Line);
        if !self.frames.last().is_some_and(|frame| frame.bound.iter().any(|named| named.name == value.name)) {
            self.shapes.insert("line-reads-outside");
        }
        let name = self.give(value.ty, how);
        out.push_str(&format!("{name} = {}\n", value.name));
    }

    fn said_second(&mut self, chain: bool) {
        self.shapes.insert(if self.frames.len() > 1 { "line-in-structure" } else { "line-in-function" });
        if chain {
            self.shapes.insert("line-chain");
        }
    }

    /// `n = s.low`, or a node when no struct is seen.
    fn second_name_of_a_field(&mut self, out: &mut String) {
        let Some(path) = self.field() else { return self.number(out) };
        self.said_second(false);
        self.shapes.insert("line-of-field");
        let name = self.give(Ty::Number, How::Line);
        out.push_str(&format!("{name} = {path}\n"));
    }

    /// A node that gives a number: its right side.
    fn sum(&mut self) -> String {
        let call = match self.rng.below(8) {
            0 => format!("core.abs({}", self.operand(Ty::Number)),
            1 => format!("core.neg({}", self.operand(Ty::Number)),
            2 => format!("core.mul({}, {}", self.operand(Ty::Number), self.operand(Ty::Number)),
            3 => format!("core.max({}, {}", self.operand(Ty::Number), self.operand(Ty::Number)),
            4 | 5 => format!("array.sum({}", self.list("array-in-node")),
            _ => format!("core.add({}, {}", self.operand(Ty::Number), self.operand(Ty::Number)),
        };
        format!("{call}{})", self.after())
    }

    /// A node that gives a whole number, which a range can take.
    fn whole(&mut self, out: &mut String) {
        let first = if self.rng.chance(60) { self.pick(Ty::Whole) } else { None };
        let call = match first {
            Some(first) if self.rng.chance(40) => format!("core.abs({}", first.name),
            Some(first) => format!("core.add({}, {}", first.name, self.operand(Ty::Whole)),
            None => format!("array.len({}", self.list("array-in-node")),
        };
        let after = self.after();
        let name = self.give(Ty::Whole, How::Node);
        let label = self.label();
        out.push_str(&format!("{label}{name} = {call}{after})\n"));
    }

    /// A node that gives an array: one written on its own line, or a call that takes one.
    fn array_node(&mut self, out: &mut String) {
        if self.rng.chance(40) {
            let (text, wired) = self.array();
            // An array of constants is a named constant (spec 5.1).
            let how = if wired { How::Node } else { How::Constant };
            self.shapes.insert(if wired { "array-in-line" } else { "constant" });
            let name = self.give(Ty::List, how);
            out.push_str(&format!("{name} = {text}\n"));
            return;
        }
        let list = self.list("array-in-node");
        let (call, more) = match self.rng.below(3) {
            0 => (format!("array.push({list}, {}", self.operand(Ty::Number)), ""),
            1 => (format!("array.concat({list}, {}", self.list("array-in-node")), ""),
            _ => (format!("array.slice({list}, {}, {}", self.operand(Ty::Whole), self.operand(Ty::Whole)), ", _"),
        };
        let after = self.after();
        let name = self.give(Ty::List, How::Node);
        let label = self.label();
        out.push_str(&format!("{label}{name}{more} = {call}{after})\n"));
    }

    fn number(&mut self, out: &mut String) {
        let node = self.sum();
        let name = self.give(Ty::Number, How::Node);
        let label = self.label();
        out.push_str(&format!("{label}{name} = {node}\n"));
    }

    fn truth(&mut self, out: &mut String) {
        let node = if self.rng.chance(30) {
            format!("core.not({}", self.operand(Ty::Truth))
        } else {
            format!("core.lt({}, {}", self.operand(Ty::Number), self.operand(Ty::Number))
        };
        let after = self.after();
        let name = self.give(Ty::Truth, How::Node);
        let label = self.label();
        out.push_str(&format!("{label}{name} = {node}{after})\n"));
    }

    fn enter(&mut self, depth: usize) {
        self.frames.push(Frame::default());
        match depth {
            0 => {}
            1 => {
                self.shapes.insert("deep-2");
            }
            _ => {
                self.shapes.insert("deep-3");
            }
        }
    }

    fn choice(&mut self, out: &mut String, depth: usize) {
        let reading = if self.rng.chance(50) { self.pick(Ty::Reading) } else { None };
        self.shapes.insert(if reading.is_some() { "match-pattern" } else { "match-bool" });
        let selector = match &reading {
            Some(reading) => reading.name.clone(),
            None => self.operand(Ty::Truth),
        };
        let mut gives = vec![if self.rng.chance(20) { Ty::List } else { Ty::Number }];
        if self.rng.chance(35) {
            gives.push([Ty::Number, Ty::Truth, Ty::List, Ty::Error][self.rng.below(4)]);
        }
        let mut arms = String::new();
        for rank in 0..2 {
            self.enter(depth);
            let pattern = match (&reading, rank) {
                (Some(_), 0) => format!("Reading.Value({})", self.give(Ty::Number, How::Pattern)),
                (Some(_), _) => "Reading.Over".to_owned(),
                (None, 0) => "true".to_owned(),
                (None, _) => "false".to_owned(),
            };
            let mut body = String::new();
            let count = self.rng.below(4);
            self.lines(&mut body, depth + 1, count);
            let yields: Vec<String> = gives.iter().map(|ty| self.given(*ty, "array-in-yield", "line-in-yield")).collect();
            arms.push_str(&format!("{pattern} => {{\n{body}yield ({})\n}}\n", yields.join(", ")));
            self.frames.pop();
        }
        let targets: Vec<String> = gives.iter().map(|ty| self.give(*ty, How::Node)).collect();
        let label = self.label();
        out.push_str(&format!("{label}{} = match {selector} {{\n{arms}}}\n", targets.join(", ")));
    }

    /// A `for` (`each`) or a `loop`.
    fn looping(&mut self, out: &mut String, depth: usize, each: bool) {
        self.shapes.insert(if each { "for" } else { "loop" });
        // What the clauses read, outside the loop.
        let mut clauses: Vec<(String, Ty)> = Vec::new();
        if each {
            let rows = if self.rng.chance(15) { self.pick(Ty::Rows) } else { None };
            clauses.push(match rows {
                Some(rows) => (rows.name, Ty::List),
                None if self.rng.chance(40) => (self.list("array-in-for"), Ty::Number),
                None => (self.range(), Ty::Whole),
            });
            if self.rng.chance(20) {
                clauses.push((self.range(), Ty::Whole));
            }
        }
        let mut carries: Vec<(String, Ty)> = Vec::new();
        for _ in 0..[0, 1, 1, 1, 2][self.rng.below(5)] {
            let ty = match self.rng.below(10) {
                0 | 1 => Ty::Error,
                2 => Ty::Truth,
                3 => Ty::List,
                _ => Ty::Number,
            };
            let initial = self.given(ty, "array-in-carry", "line-in-carry");
            if initial.contains('.') && initial.starts_with(|first: char| first.is_ascii_alphabetic()) {
                self.shapes.insert("carry-from-field");
            }
            self.shapes.insert("carry");
            carries.push((initial, ty));
        }
        self.enter(depth);
        let mut heads: Vec<String> = Vec::new();
        for (operand, ty) in &clauses {
            let name = self.give(*ty, How::Clause);
            heads.push(format!("{name} in {operand}"));
        }
        let mut carried: Vec<(String, Ty)> = Vec::new();
        for (initial, ty) in &carries {
            // `carry k = k`, or a name of its own.
            let own = self.rng.chance(50) && !initial.contains('.') && initial.starts_with(|first: char| first.is_ascii_alphabetic());
            let name = if own && !["none", "true"].contains(&initial.as_str()) && self.free(initial) {
                self.shapes.insert("carry-own-name");
                self.bind(initial, *ty, How::Carry);
                initial.clone()
            } else {
                self.give(*ty, How::Carry)
            };
            let typed = if *ty == Ty::Number && self.rng.chance(12) {
                self.shapes.insert("carry-typed");
                ": f64"
            } else {
                ""
            };
            heads.push(format!("carry {name}{typed} = {initial}"));
            carried.push((name, *ty));
        }
        let mut body = String::new();
        let count = 1 + self.rng.below(3);
        self.lines(&mut body, depth + 1, count);
        for (name, ty) in &carried {
            let value = if *ty == Ty::Number && self.rng.chance(35) { self.sum() } else { self.given(*ty, "array-in-next", "line-in-next") };
            body.push_str(&format!("next {name} = {value}\n"));
        }
        let mut gives: Vec<Ty> = carried.iter().map(|(_, ty)| *ty).collect();
        let more = if gives.is_empty() { 1 + self.rng.below(2) } else { self.rng.below(2) };
        for _ in 0..more {
            let last = self.rng.chance(55);
            let ty = if self.rng.chance(35) { Ty::List } else { Ty::Number };
            let (word, array, line) =
                if last { ("last", "array-in-last", "line-in-last") } else { ("collect", "array-in-collect", "line-in-collect") };
            let value = self.given(ty, array, line);
            self.shapes.insert(word);
            body.push_str(&format!("{word} {value}\n"));
            gives.push(match (last, ty) {
                (true, ty) => ty,
                (false, Ty::List) => Ty::Rows,
                (false, _) => Ty::List,
            });
        }
        if !each || self.rng.chance(15) {
            let until = self.operand(Ty::Truth);
            body.push_str(&format!("until {until}\n"));
        }
        self.frames.pop();
        let targets: Vec<String> = gives.iter().map(|ty| self.give(*ty, How::Node)).collect();
        let word = if each { "for" } else { "loop" };
        let label = self.label();
        out.push_str(&format!("{label}{} = {word} {} {{\n{body}}}\n", targets.join(", "), heads.join(", ")));
    }
}

fn type_text(ty: Ty) -> &'static str {
    match ty {
        Ty::Number => "f64",
        Ty::Whole => "i32",
        Ty::Truth => "bool",
        Ty::List => "[f64]",
        Ty::Rows => "[[f64]]",
        Ty::Step => "Step",
        Ty::Reading => "Reading",
        Ty::Error => "error",
    }
}

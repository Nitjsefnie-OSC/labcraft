//! The programs of the probe: whole texts of a function `main`, drawn from a fixed seed. A body reads only what it can read, so that
//! most of them are valid; a name is often a second name of a value, or one that a frame around binds already (R-3).

use std::collections::{BTreeSet, HashSet};

/// The types that the programs name, in files of their own.
pub(super) const TYPES: [(&str, &str); 2] = [
    ("Step.lct", "labcraft 1\n\ntype Step = struct { low: f64, high: f64 }\n"),
    ("Reading.lct", "labcraft 1\n\ntype Reading = enum { Value(f64), Over }\n"),
];

/// What a program can hold, each counted.
pub(super) const SHAPES: [&str; 27] = [
    "match on a bool",
    "match with a pattern",
    "for",
    "loop",
    "carry",
    "carry of its own name (carry k = k)",
    "carry from a field",
    "carry with its type",
    "last",
    "collect",
    "nested 2 deep",
    "nested 3 deep",
    "second name in the function",
    "second name in a structure",
    "chain of second names",
    "second name of a field",
    "second name read in a structure inside",
    "field read through a second name",
    "field read as an operand",
    "named constant",
    "a line hides an outer name",
    "a node hides an outer name",
    "a carry hides an outer name",
    "a clause hides an outer name",
    "a pattern hides an outer name",
    "a line gives an output (R-2)",
    "after:",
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
    List,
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

/// A body: the names it binds, and those it reads from around, which it cannot bind any more.
#[derive(Default)]
struct Frame {
    bound: Vec<Named>,
    read: HashSet<String>,
}

struct Writer {
    rng: Rng,
    /// No `after:`, and no name bound twice in the program.
    plain: bool,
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
    shapes: BTreeSet<&'static str>,
}

/// The program `index`, not in its canonical form, and what it holds. `plain`: without `after:` nor a name bound twice, so that neither
/// an order wire nor a hidden name (R-3) explains what is said of it.
pub(super) fn program(index: u64, plain: bool) -> (String, BTreeSet<&'static str>) {
    let rng = Rng(0x0953_u64.wrapping_add(index.wrapping_mul(0xD134_2543_DE82_EF95)));
    let mut writer = Writer {
        rng,
        plain,
        used: HashSet::new(),
        frames: vec![Frame::default()],
        outputs: Vec::new(),
        pending: Vec::new(),
        left: 13,
        fresh: 0,
        shapes: BTreeSet::new(),
    };
    let text = writer.function();
    (text, writer.shapes)
}

impl Writer {
    fn function(&mut self) -> String {
        let first = if self.rng.chance(60) { "x" } else { "k" };
        let mut inputs = vec![(first, Ty::Number)];
        let mut others =
            vec![("on", Ty::Truth), ("on", Ty::Truth), ("xs", Ty::List), ("s", Ty::Step), ("r", Ty::Reading), ("err", Ty::Error), ("q", Ty::Number)];
        for _ in 0..self.rng.below(3) {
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
        // The default programs never change: plain is asked before each draw, which it leaves out.
        if !self.plain && inputs.contains(&("err", Ty::Error)) && self.rng.chance(75) {
            outputs.push(("err", Ty::Error));
        } else if !self.plain && self.rng.chance(15) {
            outputs.push((first, Ty::Number));
        } else if self.rng.chance(40) {
            outputs.push(if self.rng.chance(50) { ("z", Ty::Number) } else { ("z", Ty::Truth) });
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
                let value = self.operand(ty);
                self.shapes.insert("a line gives an output (R-2)");
                body.push_str(&format!("{name} = {value}\n"));
            }
        }
        let written = |list: &[(&str, Ty)]| list.iter().map(|(name, ty)| format!("{name}: {}", type_text(*ty))).collect::<Vec<_>>().join(", ");
        let time = if body.contains("time.") { "use time\n" } else { "" };
        format!("labcraft 1\n\nuse core\n{time}\nfn main({}) -> ({}) {{\n{body}}}\n", written(&inputs), written(&outputs))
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
            self.shapes.insert("second name read in a structure inside");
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
            self.shapes.insert("field read through a second name");
        }
        Some(format!("{}.{}", step.name, if self.rng.chance(50) { "low" } else { "high" }))
    }

    fn operand(&mut self, ty: Ty) -> String {
        if ty == Ty::Number && self.rng.chance(20) {
            if let Some(path) = self.field() {
                self.shapes.insert("field read as an operand");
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
            Ty::Step | Ty::Reading => "?",
            Ty::Error => "none",
        }
        .to_owned()
    }

    fn after(&mut self) -> String {
        if self.plain || !self.rng.chance(15) {
            return String::new();
        }
        let known = self.visible(|named| named.how != How::Constant);
        let Some(named) = self.choose(known) else { return String::new() };
        self.shapes.insert("after:");
        format!(", after: {}", named.name)
    }

    /// Whether the body being written may bind this name.
    fn free(&self, name: &str) -> bool {
        let Some(frame) = self.frames.last() else { return false };
        let output = (self.plain || self.frames.len() == 1) && self.outputs.iter().any(|(output, _)| output == name);
        let twice = self.plain && self.used.contains(name);
        !output && !twice && !frame.read.contains(name) && !frame.bound.iter().any(|named| named.name == name)
    }

    fn bind(&mut self, name: &str, ty: Ty, how: How) {
        let (_, around) = self.frames.split_last().unwrap();
        if around.iter().any(|frame| frame.bound.iter().any(|named| named.name == name)) {
            self.shapes.insert(match how {
                How::Line => "a line hides an outer name",
                How::Constant | How::Node | How::Input => "a node hides an outer name",
                How::Carry => "a carry hides an outer name",
                How::Clause => "a clause hides an outer name",
                How::Pattern => "a pattern hides an outer name",
            });
        }
        let first = self.used.insert(name.to_owned());
        assert!(first || !self.plain, "`{name}` is bound twice in a plain program");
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
                self.shapes.insert("a line gives an output (R-2)");
            }
            // The name of an input and an output reads the input.
            if !self.frames[0].bound.iter().any(|named| named.name == name) {
                self.bind(&name, ty, how);
            }
            return name;
        }
        let mut offered: Vec<String> = if !self.plain && self.frames.len() > 1 && self.rng.chance(45) {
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
                0..=25 => self.second_name(out),
                26..=31 => self.second_name_of_a_field(out),
                32..=34 => {
                    let name = self.give(Ty::Number, How::Constant);
                    self.shapes.insert("named constant");
                    out.push_str(&format!("{name} = 4.5\n"));
                }
                35..=39 => self.truth(out),
                40..=43 => {
                    let (low, high) = (self.operand(Ty::Number), self.operand(Ty::Number));
                    let name = self.give(Ty::Step, How::Node);
                    out.push_str(&format!("{name} = Step {{ low: {low}, high: {high} }}\n"));
                }
                44..=46 => {
                    let err = self.operand(Ty::Error);
                    let name = self.give(Ty::Error, How::Node);
                    out.push_str(&format!("{name} = time.wait(1 ms, err: {err})\n"));
                }
                47..=66 if nest => self.choice(out, depth),
                67..=76 if nest => self.looping(out, depth, true),
                77..=84 if nest => self.looping(out, depth, false),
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
        let name = self.give(value.ty, how);
        out.push_str(&format!("{name} = {}\n", value.name));
    }

    fn said_second(&mut self, chain: bool) {
        self.shapes.insert(if self.frames.len() > 1 { "second name in a structure" } else { "second name in the function" });
        if chain {
            self.shapes.insert("chain of second names");
        }
    }

    /// `n = s.low`, or a node when no struct is seen.
    fn second_name_of_a_field(&mut self, out: &mut String) {
        let Some(path) = self.field() else { return self.number(out) };
        self.said_second(false);
        self.shapes.insert("second name of a field");
        let name = self.give(Ty::Number, How::Line);
        out.push_str(&format!("{name} = {path}\n"));
    }

    /// A node that gives a number: its right side.
    fn sum(&mut self) -> String {
        let a = self.operand(Ty::Number);
        let call = match self.rng.below(5) {
            0 => format!("core.abs({a}"),
            1 => format!("core.neg({a}"),
            2 => format!("core.mul({a}, {}", self.operand(Ty::Number)),
            3 => format!("core.max({a}, {}", self.operand(Ty::Number)),
            _ => format!("core.add({a}, {}", self.operand(Ty::Number)),
        };
        format!("{call}{})", self.after())
    }

    fn number(&mut self, out: &mut String) {
        let node = self.sum();
        let name = self.give(Ty::Number, How::Node);
        out.push_str(&format!("{name} = {node}\n"));
    }

    fn truth(&mut self, out: &mut String) {
        let node = if self.rng.chance(30) {
            format!("core.not({}", self.operand(Ty::Truth))
        } else {
            format!("core.lt({}, {}", self.operand(Ty::Number), self.operand(Ty::Number))
        };
        let after = self.after();
        let name = self.give(Ty::Truth, How::Node);
        out.push_str(&format!("{name} = {node}{after})\n"));
    }

    fn enter(&mut self, depth: usize) {
        self.frames.push(Frame::default());
        match depth {
            0 => {}
            1 => {
                self.shapes.insert("nested 2 deep");
            }
            _ => {
                self.shapes.insert("nested 3 deep");
            }
        }
    }

    fn choice(&mut self, out: &mut String, depth: usize) {
        let reading = if self.rng.chance(50) { self.pick(Ty::Reading) } else { None };
        self.shapes.insert(if reading.is_some() { "match with a pattern" } else { "match on a bool" });
        let selector = match &reading {
            Some(reading) => reading.name.clone(),
            None => self.operand(Ty::Truth),
        };
        let mut gives = vec![Ty::Number];
        if self.rng.chance(30) {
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
            let yields: Vec<String> = gives.iter().map(|ty| self.operand(*ty)).collect();
            arms.push_str(&format!("{pattern} => {{\n{body}yield ({})\n}}\n", yields.join(", ")));
            self.frames.pop();
        }
        let targets: Vec<String> = gives.iter().map(|ty| self.give(*ty, How::Node)).collect();
        out.push_str(&format!("{} = match {selector} {{\n{arms}}}\n", targets.join(", ")));
    }

    /// A `for` (`each`) or a `loop`.
    fn looping(&mut self, out: &mut String, depth: usize, each: bool) {
        self.shapes.insert(if each { "for" } else { "loop" });
        // What the clauses read, outside the loop.
        let mut clauses: Vec<(String, Ty)> = Vec::new();
        if each {
            let list = if self.rng.chance(80) { self.pick(Ty::List) } else { None };
            clauses.push(list.map_or_else(|| ("0..3".to_owned(), Ty::Whole), |list| (list.name, Ty::Number)));
            if self.rng.chance(20) {
                clauses.push(("0..5".to_owned(), Ty::Whole));
            }
        }
        let mut carries: Vec<(String, Ty)> = Vec::new();
        for _ in 0..[0, 1, 1, 1, 2][self.rng.below(5)] {
            let ty = match self.rng.below(10) {
                0 | 1 => Ty::Error,
                2 => Ty::Truth,
                _ => Ty::Number,
            };
            let initial = self.operand(ty);
            if initial.contains('.') && !initial.starts_with(|first: char| first.is_ascii_digit()) {
                self.shapes.insert("carry from a field");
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
                self.shapes.insert("carry of its own name (carry k = k)");
                self.bind(initial, *ty, How::Carry);
                initial.clone()
            } else {
                self.give(*ty, How::Carry)
            };
            let typed = if *ty == Ty::Number && self.rng.chance(12) {
                self.shapes.insert("carry with its type");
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
            let value = if *ty == Ty::Number && self.rng.chance(35) { self.sum() } else { self.operand(*ty) };
            body.push_str(&format!("next {name} = {value}\n"));
        }
        let mut gives: Vec<Ty> = carried.iter().map(|(_, ty)| *ty).collect();
        let more = if gives.is_empty() { 1 + self.rng.below(2) } else { self.rng.below(2) };
        for _ in 0..more {
            let last = self.rng.chance(55);
            let value = self.operand(Ty::Number);
            self.shapes.insert(if last { "last" } else { "collect" });
            body.push_str(&format!("{} {value}\n", if last { "last" } else { "collect" }));
            gives.push(if last { Ty::Number } else { Ty::List });
        }
        if !each || self.rng.chance(15) {
            let until = self.operand(Ty::Truth);
            body.push_str(&format!("until {until}\n"));
        }
        self.frames.pop();
        let targets: Vec<String> = gives.iter().map(|ty| self.give(*ty, How::Node)).collect();
        let word = if each { "for" } else { "loop" };
        out.push_str(&format!("{} = {word} {} {{\n{body}}}\n", targets.join(", "), heads.join(", ")));
    }
}

fn type_text(ty: Ty) -> &'static str {
    match ty {
        Ty::Number => "f64",
        Ty::Whole => "i32",
        Ty::Truth => "bool",
        Ty::List => "[f64]",
        Ty::Step => "Step",
        Ty::Reading => "Reading",
        Ty::Error => "error",
    }
}

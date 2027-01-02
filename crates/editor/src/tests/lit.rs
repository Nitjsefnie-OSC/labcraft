//! What a click would take lights up (#938). What is expected is read from notation 2.5, not from the program: one thing at a
//! time, the one that a click there takes; nothing where the click selects nothing, with a button down or during a gesture;
//! what a menu acts on while it is open; a ring that keeps a least size; the tooltip of a terminal at once, the others after
//! the delay. What is lit is read back from what the canvas paints, and compared with what a click then selects.

use std::collections::BTreeSet;

use super::branch_click::{TWO, alone, trunk_of};
use super::*;

const NONE: egui::Modifiers = egui::Modifiers::NONE;

/// A value of two readers, constants, a loop with a carry, a value from outside, an open wire.
const LOOP: &str = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    a = core.add(k, 1.5)\n    s, y = for x in xs, carry s = a {\n        t = core.mul(x, k)\n        next s = core.add(s, t)\n        last t\n    }\n}\n\nlayout {\n    wire a -> ? at (200, 300)\n}\n";

/// An enlarged array, with its `+`; one whose lines scroll.
const ENLARGED: &str = "labcraft 1\n\nfn main() -> (y: [f64], z: [f64]) {\n    k = [1.0, 2.0, 3.0]\n    y = k\n    m = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]\n    z = m\n}\n\nlayout {\n    node k at (40, 32) size (80, 64)\n    node m at (40, 160) size (80, 64)\n}\n";

/// A `match` in tabs.
const TABS: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, n: i64) -> (y: f64) {\n    y = match n {\n        0 => yield x\n        _ => {\n            b = core.mul(x, 2.0)\n            yield b\n        }\n    }\n}\n";

/// The fields that the wires read, each with its pill.
const STEP: &str = "labcraft 1\n\ntype Step = struct {\n    name: string,\n    low: f64[V],\n    high: f64[V],\n}\n";
const FIELDS: &str = "labcraft 1\n\nuse core\n\nfn main(step: Step, volts: f64[V]) -> (under: bool, over: bool) {\n    under = core.lt(volts, step.low)\n    over = core.gt(volts, step.high)\n}\n";

fn tabbed() -> ViewState {
    ViewState { tabs: true, ..ViewState::default() }
}

fn with_fields() -> Arc<Drawing> {
    drawing_of(&[("main.lcf", FIELDS), ("Step.lct", STEP)], &ViewState { fields: true, ..ViewState::default() })
}

/// What a frame lights, in units.
#[derive(Clone, Debug, Default, PartialEq)]
struct Seen {
    /// The rings: their centre and their radius on the screen.
    rings: Vec<(Pos2, f32)>,
    boxes: Vec<Rect>,
    lines: Vec<Vec<Pos2>>,
}

impl Seen {
    fn things(&self) -> usize {
        self.rings.len() + usize::from(!self.boxes.is_empty()) + usize::from(!self.lines.is_empty())
    }
}

/// A canvas on a drawing, at a zoom, and a clock.
struct Look {
    ctx: egui::Context,
    canvas: Canvas,
    drawn: Arc<Drawing>,
    shown: Shown,
    zoom: f32,
    now: f64,
}

impl Look {
    fn new(drawn: &Arc<Drawing>, zoom: f32) -> Look {
        let (ctx, canvas) = canvas_of(drawn);
        let shown = Shown { gesture_hints: true, right_click_menu: true, ..Shown::default() };
        let mut look = Look { ctx, canvas, drawn: drawn.clone(), shown, zoom, now: 0.0 };
        look.again(zoom);
        look
    }

    /// Another canvas on the same drawing, nothing selected in it, long after the last one.
    fn again(&mut self, zoom: f32) {
        self.now += 10.0;
        self.zoom = zoom;
        self.canvas = Canvas::new();
        self.canvas.set_drawing(self.drawn.clone(), false);
        self.canvas.set_viewport(zoom, Vec2::ZERO);
        self.shown.selection = Selection::default();
        self.frame(Vec::new());
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> (Vec<ClippedShape>, Vec<Intent>) {
        self.now += 0.05;
        let (shapes, _, intents) = frame_shown(&self.ctx, &mut self.canvas, self.now, events, &self.shown);
        (shapes, intents)
    }

    fn screen(&self, unit: Pos2) -> Pos2 {
        self.canvas.rect.min + unit.to_vec2() * self.zoom
    }

    /// What is lit with the pointer at `at`, in units.
    fn over(&mut self, at: Pos2, held: egui::Modifiers) -> Seen {
        let to = self.screen(at);
        let shapes = self.frame(vec![egui::Event::ModifiersChanged(held), egui::Event::PointerMoved(to)]).0;
        self.seen(&shapes)
    }

    fn button(&mut self, at: Pos2, button: egui::PointerButton, pressed: bool) -> (Seen, Vec<Intent>) {
        let pos = self.screen(at);
        let (shapes, intents) =
            self.frame(vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button, pressed, modifiers: NONE }]);
        (self.seen(&shapes), intents)
    }

    /// A click at `at`, the host then showing what it asks for.
    fn click(&mut self, at: Pos2, held: egui::Modifiers) -> Vec<Intent> {
        self.now += 1.0;
        let to = self.screen(at);
        let intents = click_with(&self.ctx, &mut self.canvas, to, self.now, held, &self.shown).1;
        self.now += 0.2;
        for intent in &intents {
            if let Intent::Select(selection) = intent {
                self.shown.selection = selection.clone();
            }
        }
        intents
    }

    /// The marks in `select.stroke` as thin as notation 2.5 lights them: 1.5 on the screen at least, 3 units along a wire. A
    /// selection is 2 wide at 100 %, and the halo of a wire is pale.
    fn seen(&self, shapes: &[ClippedShape]) -> Seen {
        let color = Theme::Light.color("select.stroke");
        let units = |at: Pos2| ((at - self.canvas.rect.min) / self.zoom).to_pos2();
        let thin = |stroke: &egui::Stroke, width: f32| stroke.color == color && (stroke.width - width.max(1.5)).abs() < 0.01;
        let mut seen = Seen::default();
        for ClippedShape { shape, .. } in shapes {
            match shape {
                Painted::Circle(circle) if thin(&circle.stroke, self.zoom) => seen.rings.push((units(circle.center), circle.radius)),
                Painted::Rect(rect) if thin(&rect.stroke, self.zoom) => {
                    seen.boxes.push(Rect::from_min_max(units(rect.rect.min), units(rect.rect.max)));
                }
                Painted::Path(path) if !path.closed => {
                    let egui::epaint::ColorMode::Solid(found) = path.stroke.color else { continue };
                    if thin(&egui::Stroke::new(path.stroke.width, found), 3.0 * self.zoom) {
                        seen.lines.push(path.points.iter().map(|&at| units(at)).collect());
                    }
                }
                _ => {}
            }
        }
        seen
    }

    /// Why `seen`, lit at `at` before a click there, is not what that click selected; none when it is.
    fn wrong(&self, seen: &Seen, at: Pos2) -> Option<String> {
        let near = |a: Pos2, b: Pos2| a.distance(b) < 0.1;
        let ring = |ports: &[&labcraft_diagram::Port]| matches!(seen.rings.as_slice(), [(centre, _)] if seen.things() == 1 && ports.iter().any(|port| near(wiring::centre(port), *centre)));
        if let Some(port) = self.canvas.port_focus.or(self.canvas.notch_focus) {
            let port = &self.drawn.ports[port];
            // Its box, with the pointer on it, else its ring.
            let held = port.constant.map(fields::units);
            let on_its_box = seen.things() == 1
                && seen.boxes.len() == 1
                && held.is_some_and(|area| near(seen.boxes[0].min, area.min) && area.expand(4.0).contains(at));
            return (!on_its_box && !ring(&[port])).then(|| format!("the terminal `{}`", port.name));
        }
        // A square, an outline 2 around its 12.
        if let Some(square) = self.canvas.square_focus {
            let area = self.drawn.ports[square].square.map(fields::units).unwrap().expand(2.0);
            let same = seen.things() == 1 && matches!(seen.boxes.as_slice(), [found] if near(found.min, area.min) && near(found.max, area.max));
            return (!same).then(|| format!("the square of `{}`", self.drawn.ports[square].caption));
        }
        if let Some(open) = &self.canvas.open_focus {
            return self.wrong_wire(seen, open.group, None);
        }
        let empty = Default::default();
        let found = self.canvas.asked_found.as_ref().unwrap_or(&empty);
        if let Some(&group) = found.groups.first() {
            if found.groups.len() > 1 {
                return Some(format!("{} wires at once", found.groups.len()));
            }
            return self.wrong_wire(seen, group, found.branches.get(&group));
        }
        if let Some(&placed) = found.nodes.first() {
            let expected: Vec<Rect> = labcraft_diagram::selected_node(&self.drawn, placed).iter().map(extent).collect();
            let same = seen.things() == 1
                && seen.boxes.len() == expected.len()
                && seen.boxes.iter().zip(&expected).all(|(a, b)| near(a.min, b.min) && near(a.max, b.max));
            return (!same).then(|| format!("the node `{}`", self.drawn.placed[placed].name));
        }
        if let Some(terminal) = self.shown.selection.terminals.first() {
            let of_the_function: Vec<_> = self.drawn.ports.iter().filter(|port| signature::frame_terminal(port).as_ref() == Some(terminal)).collect();
            // The square of an input or an output, or the box of the default outside when the pointer is there; inside, the terminal, or the
            // square for its name, which a drag slides; the mark of an element.
            let outline =
                |area: Rect| seen.things() == 1 && matches!(seen.boxes.as_slice(), [found] if near(found.min, area.min) && near(found.max, area.max));
            let lit = of_the_function.iter().any(|port| {
                let Some(square) = port.square.map(fields::units) else { return ring(&[port]) };
                match port.constant.map(fields::units) {
                    // With Shift or Ctrl, which add the input to the selection, its square.
                    Some(area) if at.x < square.left() => outline(area) || outline(square.expand(2.0)),
                    _ if square.contains(at) => outline(square.expand(2.0)),
                    _ => ring(&[port]) || outline(square.expand(2.0)),
                }
            });
            return (!lit).then(|| format!("the terminal of the function `{terminal}`"));
        }
        (seen.things() > 0).then(|| "nothing".to_owned())
    }

    /// The lines lit reach the readers selected of `group`, all of them without `branch`, and no other.
    fn wrong_wire(&self, seen: &Seen, group: usize, branch: Option<&BTreeSet<usize>>) -> Option<String> {
        let wire = self.drawn.groups[group].wire.as_ref().unwrap();
        let reached = |end: Pos2| seen.lines.iter().any(|line| line.iter().any(|at| at.distance(end) < 0.1));
        let ends = |wanted: bool| {
            let readers = wire.readers.iter().enumerate().filter(move |(index, _)| branch.is_none_or(|branch| branch.contains(index)) == wanted);
            readers.map(|(_, (_, points))| units_of(*points.last().unwrap())).collect::<Vec<_>>()
        };
        let right = seen.things() == 1 && ends(true).into_iter().all(reached) && !ends(false).into_iter().any(reached);
        (!right).then(|| format!("the wire of `{}`, {branch:?}", wire.value))
    }
}

/// Every point of a grid over several drawings, at five zooms, with Shift up and down: what is lit is what a click there then
/// selects, one thing or nothing, and the hint of the status bar never says that a click selects where nothing is lit.
#[test]
fn what_is_lit_is_what_a_click_selects() {
    let drawings = [
        ("a loop", drawing(LOOP, &ViewState::default())),
        ("two readers", drawing(TWO, &ViewState::default())),
        ("enlarged arrays", drawing(ENLARGED, &ViewState::default())),
        ("tabs", drawing(TABS, &tabbed())),
        ("fields", with_fields()),
    ];
    let (mut wrong, mut kinds) = (Vec::new(), BTreeSet::new());
    let mut points = 0;
    for (what, drawn) in &drawings {
        let mut look = Look::new(drawn, 1.0);
        let (x, y, width, height) = drawn.bodies[0].frame;
        let steps = |from: i64, length: i64, step: usize| (from / 100 - 20..(from + length) / 100 + 20).step_by(step);
        for (zoom, held, across, down) in [
            (1.0, NONE, 13, 7),
            (1.0, egui::Modifiers::SHIFT, 29, 17),
            (0.75, NONE, 23, 13),
            (0.74, NONE, 19, 11),
            (0.55, NONE, 29, 7),
            (0.5, egui::Modifiers::COMMAND, 37, 23),
            (0.5, NONE, 31, 11),
            (0.25, NONE, 37, 13),
        ] {
            for x in steps(x, width, across) {
                for y in steps(y, height, down) {
                    let at = Pos2::new(x as f32, y as f32);
                    look.again(zoom);
                    let seen = look.over(at, held);
                    let hint = look.canvas.hint().unwrap_or_default().to_owned();
                    look.click(at, held);
                    points += 1;
                    if let Some(selected) = look.wrong(&seen, at) {
                        wrong.push(format!("{what}, {at:?} at {zoom}, {held:?}: the click selects {selected}, lit {seen:?}"));
                    }
                    if hint.contains("click: select") && seen.things() == 0 {
                        wrong.push(format!("{what}, {at:?} at {zoom}, {held:?}: \"{hint}\", nothing lit"));
                    }
                    kinds.insert((seen.rings.len(), seen.boxes.len().min(1), seen.lines.len().min(1)));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {points} points:\n{}", wrong.len(), wrong[..wrong.len().min(60)].join("\n"));
    assert_eq!(kinds.len(), 4, "a terminal, a node, a constant or a square, a wire, nothing: {kinds:?}");
}

/// Whether the lines lit reach the terminal `name`.
fn reaches(drawn: &Drawing, seen: &Seen, name: &str) -> bool {
    let end = port_of(drawn, name, true);
    seen.lines.iter().flatten().any(|at| at.distance(end) < 0.1)
}

/// An input and an output of the function: on the square, its outline and "slide along its edge", no wire; on the terminal inside, its ring and
/// "wire"; on the name, the square, which a drag of the name slides.
#[test]
fn the_square_of_the_function_and_its_terminal_light_apart() {
    let drawn = drawing(LOOP, &ViewState::default());
    for zoom in [1.0, 0.5, 0.4] {
        let mut look = Look::new(&drawn, zoom);
        for (caption, is_output) in [("k", false), ("y", true)] {
            let found = |port: &&labcraft_diagram::Port| port.frame && port.placed.is_none() && port.caption == caption && port.input == is_output;
            let port = drawn.ports.iter().find(found).expect("the terminal");
            let (centre, square) = (wiring::centre(port), fields::units(port.square.expect("its square")));
            // Alt changes nothing on the square, which slides all the same.
            for (at, held, slides) in [(square.center(), NONE, true), (square.center(), egui::Modifiers::ALT, true), (centre, NONE, false)] {
                look.again(zoom);
                let seen = look.over(at, held);
                let hint = look.canvas.hint().unwrap_or_default().to_owned();
                let what = format!("{caption} at {zoom}, {at:?}: \"{hint}\", {seen:?}");
                assert_eq!(hint.starts_with("drag: slide along its edge"), slides, "{what}");
                assert_eq!(hint.starts_with("drag: wire"), !slides, "{what}");
                assert!(!hint.contains("start a wire") || !slides, "{what}");
                assert_eq!((seen.things(), seen.boxes.len(), seen.rings.len()), if slides { (1, 1, 0) } else { (1, 0, 1) }, "{what}");
            }
        }
    }
}

/// A branch lights alone; once it is selected alone, the next click takes the whole value, and the whole value lights.
#[test]
fn a_branch_selected_alone_lights_the_whole_value() {
    let drawn = drawing(TWO, &ViewState::default());
    let mut look = Look::new(&drawn, 1.0);
    let at = alone(&drawn, "v.x");
    let seen = look.over(at, NONE);
    assert!(reaches(&drawn, &seen, "v.x") && !reaches(&drawn, &seen, "a.a"), "{seen:?}");
    look.click(at, NONE);
    let seen = look.over(at, NONE);
    assert!(reaches(&drawn, &seen, "v.x") && reaches(&drawn, &seen, "a.a"), "{seen:?}");
    look.click(at, NONE);
    let seen = look.over(at, NONE);
    assert!(reaches(&drawn, &seen, "v.x") && !reaches(&drawn, &seen, "a.a"), "the branch again: {seen:?}");
}

/// With Alt held, a click on a wire starts a branch there: the wire lights, though the terminal beside goes first without Alt.
#[test]
fn alt_lights_the_wire_that_the_branch_leaves() {
    let drawn = drawing(TWO, &ViewState::default());
    let mut look = Look::new(&drawn, 1.0);
    let end = port_of(&drawn, "v.x", true);
    let at = end - Vec2::new(5.0, 0.0);
    assert_eq!(look.over(at, NONE).rings.len(), 1);
    let seen = look.over(at, egui::Modifiers::ALT);
    assert!(seen.rings.is_empty() && reaches(&drawn, &seen, "v.x"), "{seen:?}");
    look.click(at, egui::Modifiers::ALT);
    assert!(look.canvas.wiring.as_ref().is_some_and(|wiring| wiring.branch.is_some()), "the click starts a branch");
}

/// While a menu is open, what it acts on stays lit, wherever the pointer goes; closed, what is under the pointer is.
#[test]
fn the_target_of_a_menu_stays_lit() {
    let drawn = drawing(TWO, &ViewState::default());
    let constant = drawn.ports.iter().find(|port| port.name == "a.b").and_then(|port| port.constant).map(fields::units).unwrap();
    let targets = [
        ("a terminal", port_of(&drawn, "a.a", true)),
        ("a constant", constant.center()),
        ("a node", centre_of(&drawn, "a")),
        ("a branch", alone(&drawn, "v.x")),
    ];
    for (what, at) in targets {
        let mut look = Look::new(&drawn, 1.0);
        let before = look.over(at, NONE);
        assert_eq!(before.things(), 1, "{what}: {before:?}");
        look.button(at, egui::PointerButton::Secondary, true);
        look.button(at, egui::PointerButton::Secondary, false);
        for to in targets.iter().map(|(_, to)| *to).chain([Pos2::new(600.0, 400.0)]) {
            assert_eq!(look.over(to, NONE), before, "{what}, the pointer at {to:?}");
            assert!(look.canvas.menu.is_some(), "{what}: the menu is open");
        }
        look.frame(vec![key(egui::Key::Escape, NONE)]);
        look.frame(Vec::new());
        assert_eq!(look.over(Pos2::new(600.0, 400.0), NONE), Seen::default(), "{what}, the menu closed");
    }
}

/// With a button down, and during a gesture, nothing is lit; a wire under way neither.
#[test]
fn nothing_is_lit_during_a_gesture() {
    let drawn = drawing(TWO, &ViewState::default());
    let node = centre_of(&drawn, "a");
    let mut look = Look::new(&drawn, 1.0);
    assert_eq!(look.over(node, NONE).things(), 1);
    assert_eq!(look.button(node, egui::PointerButton::Primary, true).0.things(), 0, "the button down");
    for step in 1..5 {
        assert_eq!(look.over(node + Vec2::splat(12.0 * step as f32), NONE).things(), 0, "the node dragged, step {step}");
    }
    let mut look = Look::new(&drawn, 1.0);
    look.shown.click_terminal = ClickTerminal::Wire;
    look.click(port_of(&drawn, "a", false), NONE);
    assert!(look.canvas.wiring_by_clicks());
    assert!(look.over(node, NONE).boxes.is_empty(), "a node under a wire under way");
}

/// A click on a tab, on the `+` after the tabs, on the pill of a field or on the `+` of an enlarged array selects nothing.
#[test]
fn what_a_click_works_without_selecting_is_not_lit() {
    let drawn = drawing(TABS, &tabbed());
    let mut look = Look::new(&drawn, 1.0);
    let arms = arms_shown(&drawn, &Shown::default());
    let tab_of = |tab: &labcraft_diagram::Tab| drawn.tab_shown(&arms, tab);
    let plus = parts::plus_tabs(&drawn, &|_| Vec2::ZERO, &tab_of).first().expect("the `+`").1.center();
    let (x, y, width, height) = drawn.tabs.last().map(|tab| (tab.x, tab.y, tab.width, tab.height)).unwrap();
    for (what, at) in [("the `+` after the tabs", plus), ("a tab", units_of((x + width / 2, y + height / 2)))] {
        assert_eq!(look.over(at, NONE), Seen::default(), "{what}");
        assert!(!look.canvas.hint().unwrap_or_default().contains("click: select"), "{what}: {:?}", look.canvas.hint());
    }
    let enlarged = drawing(ENLARGED, &ViewState::default());
    let plus =
        enlarged.placed.iter().find(|placed| placed.name == "k").and_then(|placed| placed.array.as_ref()).map(|array| fields::units(array.plus));
    assert_eq!(Look::new(&enlarged, 1.0).over(plus.unwrap().center(), NONE), Seen::default(), "the `+` of an array");
    let fields_shown = with_fields();
    let pill = fields_shown.ports.iter().flat_map(|port| &port.pills).next().map(|pill| fields::units(pill.area)).expect("a pill").center();
    assert_eq!(Look::new(&fields_shown, 1.0).over(pill, NONE), Seen::default(), "the pill of a field");
}

/// The ring of a terminal is 6 in radius, and at least 5 points on the screen, 10 across, at 25 %, where the terminal
/// is taken from just outside its node (2.6).
#[test]
fn the_ring_of_a_terminal_keeps_a_least_size() {
    let drawn = drawing(TWO, &ViewState::default());
    let at = port_of(&drawn, "a.a", true) - Vec2::new(1.0, 0.0);
    for (zoom, radius) in [(2.0, 12.0), (1.0, 6.0), (0.5, 5.0), (0.25, 5.0)] {
        let seen = Look::new(&drawn, zoom).over(at, NONE);
        assert!(matches!(seen.rings.as_slice(), [(_, found)] if (found - radius).abs() < 0.01), "{zoom}: {seen:?}");
    }
}

/// The texts of the tooltip, `after` seconds of rest at `at`: what a frame paints that the one before the pointer came did not.
fn told(look: &mut Look, at: Pos2, after: f64) -> Vec<String> {
    let before: BTreeSet<String> = texts(&look.frame(Vec::new()).0).into_iter().collect();
    look.over(at, NONE);
    look.now += after;
    look.frame(Vec::new());
    texts(&look.frame(Vec::new()).0).into_iter().filter(|text| !before.contains(text)).collect()
}

/// The tooltip of a terminal comes at once, and that of a node or of a wire after the usual delay, though the one of a
/// terminal has just shown. It says what is lit: over the box of a constant its terminal, at 25 % too.
#[test]
fn the_tooltip_of_a_terminal_comes_at_once_and_the_others_wait() {
    let drawn = drawing(TWO, &ViewState::default());
    let (terminal, node) = (port_of(&drawn, "a.a", true), centre_of(&drawn, "a"));
    let mut look = Look::new(&drawn, 1.0);
    look.now += 2.0;
    let at_once = told(&mut look, terminal, 0.0);
    assert!(at_once.iter().any(|text| text.contains("f64")), "the terminal at once: {at_once:?}");
    let seen = told(&mut look, node, 0.0);
    assert!(seen.is_empty(), "the node waits: {seen:?}");
    look.over(node, NONE);
    look.now += 1.0;
    look.frame(Vec::new());
    assert!(texts(&look.frame(Vec::new()).0).iter().any(|text| text.contains("core.mul")), "then it is told");
    let constant = drawn.ports.iter().find(|port| port.name == "a.b").and_then(|port| port.constant).map(fields::units).unwrap();
    for zoom in [1.0, 0.25] {
        let mut look = Look::new(&drawn, zoom);
        look.now += 2.0;
        let said = told(&mut look, constant.center(), 0.0);
        assert!(said.iter().all(|text| !text.contains("raw")) && said.iter().any(|text| text == "b: f64"), "{zoom}: never its neighbour, {said:?}");
        let seen = look.over(constant.center(), NONE);
        assert_eq!(seen.boxes.len(), 1, "{zoom}: the constant is lit, {seen:?}");
    }
}

/// Two arms in tabs share their place: the tooltip of a terminal is never that of an arm hidden there.
#[test]
fn the_tooltip_of_a_terminal_is_of_the_arm_shown() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64, n: i64) -> (y: f64) {\n    y = match n {\n        0 => {\n            b = core.neg(x)\n            yield b\n        }\n        _ => {\n            c = core.neg(n)\n            yield 0.0\n        }\n    }\n}\n";
    let drawn = drawing(text, &tabbed());
    let of = |name: &str| drawn.ports.iter().position(|port| port.name == name && port.input).unwrap();
    let (b, c) = (of("b.x"), of("c.x"));
    assert_eq!(wiring::centre(&drawn.ports[b]), wiring::centre(&drawn.ports[c]), "at one place");
    for (port, expected) in [(b, "x: f64"), (c, "x: i64")] {
        let shown = drawn.ports[port].within;
        let told = crate::lit::terminal_hint(&drawn, &Clicked::Terminal(port), &|within| within.is_none() || within == shown);
        assert_eq!(told.as_deref(), Some(expected));
    }
}

/// A terminal that no command names still tells what it is, though a click there takes the node or the wire under it.
#[test]
fn a_terminal_that_a_click_does_not_take_keeps_its_tooltip() {
    let drawn = drawing(LOOP, &ViewState::default());
    let named = |at: Pos2| drawn.real_ports().iter().any(|port| !port.name.is_empty() && wiring::centre(port).distance(at) < 12.0);
    let unnamed: Vec<_> = drawn.hints.iter().filter(|hint| hint.selects.is_none() && !named(select::hint_rect(hint).center())).collect();
    assert!(!unnamed.is_empty(), "the loop has one");
    for hint in unnamed {
        let mut look = Look::new(&drawn, 1.0);
        look.now += 2.0;
        let said = told(&mut look, select::hint_rect(hint).center(), 1.0);
        assert!(said.contains(&hint.text), "{:?}: {said:?}", hint.text);
    }
}

/// At a zoom where the reach of a fixed terminal covers its pin, the pin still says where the place comes from.
#[test]
fn the_pin_of_a_terminal_keeps_its_tooltip() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.neg(x)\n}\n\nlayout {\n    input x at 120\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let pin = (0..drawn.ports.len()).find_map(|port| pins::terminal_area(&drawn, port)).expect("a pin").center();
    for zoom in [1.0, 0.5] {
        let mut look = Look::new(&drawn, zoom);
        look.shown.mark_fixed = true;
        look.now += 2.0;
        let said = told(&mut look, pin, 1.0);
        assert!(said.iter().any(|text| text.starts_with("Position fixed")), "{zoom}: {said:?}");
    }
}

/// With Alt held, a tab that the reach of a wire covers at a small zoom still goes first: the click shows its arm.
#[test]
fn alt_lights_no_wire_under_a_tab() {
    let drawn = drawing(TABS, &tabbed());
    let mut near = 0;
    for tab in drawn.tabs.iter().filter(|tab| tab.kind == labcraft_diagram::TabKind::Tab) {
        let at = units_of((tab.x + tab.width / 2, tab.y + tab.height / 2));
        let mut look = Look::new(&drawn, 0.1);
        look.frame(Vec::new());
        near += usize::from(look.drawn.groups.iter().filter_map(|group| group.wire.as_ref()).any(|wire| {
            let mut points = wire.readers.iter().flat_map(|(_, points)| points.windows(2));
            points.any(|pair| select::near_segment(at, pair[0], pair[1], wire_reach(0.1)))
        }));
        assert_eq!(look.over(at, egui::Modifiers::ALT), Seen::default(), "the tab at {at:?}");
    }
    assert!(near > 0, "a wire is within reach of a tab");
}

/// During a run, a node and a wire light as before it, and the selector of the iterations does not.
#[test]
fn a_run_lights_the_same() {
    let drawn = drawing(COUNT, &ViewState::default());
    let wire = drawn.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| !wire.readers.is_empty()).unwrap();
    let points = [trunk_of(wire), centre_of(&drawn, &drawn.placed.iter().find(|placed| placed.holds.is_empty()).unwrap().name)];
    let mut look = Look::new(&drawn, 1.0);
    let before = points.map(|at| look.over(at, NONE));
    assert!(before.iter().all(|seen| seen.things() == 1), "{before:?}");
    let (overlay, trace) = run_of_count(&drawn);
    let selector = middle(overlay.selectors.first().unwrap().number);
    look.canvas.set_values(Some(overlay), Some((trace, labcraft_diagram::Choice::default())));
    look.frame(Vec::new());
    assert_eq!(points.map(|at| look.over(at, NONE)), before);
    assert_eq!(look.over(selector, NONE), Seen::default(), "the selector");
}

/// The outline of a node lit is on that of its selection, corners included, so that the two are one on a node selected.
#[test]
fn the_outline_of_a_node_lit_is_that_of_its_selection() {
    let drawn = drawing(TWO, &ViewState::default());
    let placed = drawn.placed.iter().position(|placed| placed.name == "a").unwrap();
    let selected = labcraft_diagram::selected_node(&drawn, placed);
    let [labcraft_diagram::Shape::Rect { x, y, width, height, radius, .. }] = selected.as_slice() else { panic!("one rectangle") };
    let color = Theme::Light.color("select.stroke");
    for zoom in [1.0, 2.0] {
        let mut look = Look::new(&drawn, zoom);
        look.click(centre_of(&drawn, "a"), NONE);
        let to = look.screen(centre_of(&drawn, "a"));
        let shapes = look.frame(vec![egui::Event::PointerMoved(to)]).0;
        let lit = shapes
            .iter()
            .find_map(|clipped| if let Painted::Rect(rect) = &clipped.shape { Some(rect).filter(|rect| rect.stroke.color == color) } else { None });
        let lit = lit.expect("lit");
        let at_zoom = |length: &i64| *length as f32 / 100.0 * zoom;
        assert_eq!(lit.corner_radius, egui::CornerRadius::from(at_zoom(radius)), "{zoom}");
        assert!((lit.rect.width() - at_zoom(width)).abs() < 0.01 && (lit.rect.height() - at_zoom(height)).abs() < 0.01, "{zoom}: {:?}", lit.rect);
        assert!(lit.rect.min.distance(look.screen(units_of((*x, *y)))) < 0.01, "{zoom}: {:?}", lit.rect);
    }
}

/// A panel whose `halt` the diagram names by two `ui.get`, an argument and an arm of an `events`, the input `limit` by its terminal, and
/// `lamp` by nothing.
const PANEL: &str = "labcraft 1\n\nuse ui\n\nfn main(limit: f64) -> (y: f64) {\n    a = ui.get(halt)\n    b = ui.get(halt)\n    \
                     put = ui.set(count, limit)\n    reads = wait_for(stop: halt)\n    heard = events {\n        halt(v) => yield v\n        \
                     timeout 1 s => yield false\n    }\n    y = limit\n}\n\npanel {\n    control halt: button\n    control limit: numeric\n    \
                     indicator count: numeric\n    indicator lamp: led\n}\n";
const WAITS: &str =
    "labcraft 1\n\nuse ui\n\nfn wait_for(stop: element bool, n: i32 = 1) -> (reads: i32) {\n    pressed = ui.get(stop)\n    reads = n\n}\n";

/// The drawing of `text` with the elements of its panel, as the window gives it while the view `Panel` shows beside.
fn with_its_panel(text: &str, view: &ViewState) -> Arc<Drawing> {
    let files = [("main.lcf", text), ("wait_for.lcf", WAITS)];
    let (checked, names) = checked_of(&files);
    let main = checked.files.iter().position(|file| file.shown == "main.lcf").unwrap();
    let mut drawn = Drawing::clone(&drawing_of(&files, view));
    drawn.panel = Some(labcraft_diagram::panel::own_panel(&checked, main, &names, false));
    Arc::new(drawn)
}

/// What the elements selected on the panel light, with the pointer nowhere, sorted.
fn of_elements(look: &mut Look, elements: &[&str]) -> Vec<Rect> {
    look.shown.elements = elements.iter().map(|name| (*name).to_owned()).collect();
    let shapes = look.frame(Vec::new()).0;
    let seen = look.seen(&shapes);
    assert_eq!((seen.rings.as_slice(), seen.lines.as_slice()), (&[][..], &[][..]), "{elements:?}");
    sorted(seen.boxes)
}

fn sorted(mut areas: Vec<Rect>) -> Vec<Rect> {
    areas.sort_by(|a, b| (a.min.x, a.min.y).partial_cmp(&(b.min.x, b.min.y)).unwrap());
    areas
}

fn same(found: &[Rect], expected: Vec<Rect>) -> bool {
    let near = |a: Pos2, b: Pos2| a.distance(b) < 0.1;
    found.len() == expected.len() && found.iter().zip(&sorted(expected)).all(|(a, b)| near(a.min, b.min) && near(a.max, b.max))
}

fn outline_of(drawn: &Drawing, node: &str) -> Vec<Rect> {
    let placed = drawn.placed.iter().position(|placed| placed.name == node).unwrap();
    labcraft_diagram::selected_node(drawn, placed).iter().map(extent).collect()
}

/// Notation 3.1: an element selected on the panel lights each place that names it, and no other: the nodes, the tag of the argument, the
/// arm; the terminal of the input that it shows. Nothing is selected by it. With no zoom for a tag, its node lights.
#[test]
fn an_element_selected_on_the_panel_lights_what_names_it() {
    let drawn = with_its_panel(PANEL, &ViewState::default());
    let tag = drawn.ports.iter().find(|port| port.name == "reads.stop").and_then(|port| port.tag).map(fields::units).unwrap();
    let arm = drawn.bodies.iter().position(|body| body.arm == "halt(v)").and_then(|body| select::body_rect(&drawn, body)).unwrap();
    let square = drawn.ports.iter().find(|port| signature::frame_terminal(port).as_deref() == Some("input limit")).and_then(|port| port.square);
    let square = fields::units(square.unwrap()).expand(2.0);
    let nodes = [outline_of(&drawn, "a"), outline_of(&drawn, "b")].concat();
    let mut look = Look::new(&drawn, 1.0);
    for (elements, expected) in [
        (&["halt"][..], [nodes.clone(), vec![tag, arm]].concat()),
        (&["limit"], vec![square]),
        (&["count"], outline_of(&drawn, "put")),
        (&["count", "limit"], [outline_of(&drawn, "put"), vec![square]].concat()),
        (&["lamp"], Vec::new()),
        (&[], Vec::new()),
    ] {
        let found = of_elements(&mut look, elements);
        assert!(same(&found, expected.clone()), "{elements:?}: {found:?}, not {expected:?}");
    }
    look.again(0.25);
    let found = of_elements(&mut look, &["halt"]);
    let expected = [nodes, outline_of(&drawn, "reads"), vec![arm]].concat();
    assert!(same(&found, expected.clone()), "at 25 %: {found:?}, not {expected:?}");
    assert_eq!(look.shown.selection, Selection::default());
}

/// A node in an arm that does not show lights nothing; in tabs, an arm of an `events` lights by its tab.
#[test]
fn what_does_not_show_lights_nothing_and_an_arm_lights_by_its_tab() {
    let text = "labcraft 1\n\nuse ui\n\nfn main(n: i64) -> (y: f64) {\n    y = match n {\n        0 => yield 1.0\n        _ => {\n            \
                s = ui.get(level)\n            yield s\n        }\n    }\n}\n\npanel {\n    control level: numeric(default: 1.0)\n}\n";
    let drawn = with_its_panel(text, &tabbed());
    let mut look = Look::new(&drawn, 1.0);
    for (arm, expected) in [(0, Vec::new()), (1, outline_of(&drawn, "s"))] {
        look.shown.arms = [("y".to_owned(), arm)].into_iter().collect();
        look.frame(Vec::new());
        let found = of_elements(&mut look, &["level"]);
        assert!(same(&found, expected.clone()), "arm {arm}: {found:?}, not {expected:?}");
    }

    let drawn = with_its_panel(PANEL, &tabbed());
    let tab = drawn.tabs.iter().find(|tab| tab.caption.starts_with("halt")).unwrap();
    let tab = Rect::from_min_size(units_of((tab.x, tab.y)), Vec2::new(tab.width as f32, tab.height as f32) / 100.0);
    let mut look = Look::new(&drawn, 1.0);
    for arm in [0, 1] {
        look.shown.arms = [("heard".to_owned(), arm)].into_iter().collect();
        look.frame(Vec::new());
        let found = of_elements(&mut look, &["halt"]);
        assert!(found.iter().any(|area| same(&[*area], vec![tab])), "arm {arm}: no {tab:?} in {found:?}");
    }
}

/// One node with one error, `a`, one with many, `b`, two names that are not known in one call, `c`, a wire in error, `w`, a field that is
/// not known, `f`, a named constant that is not known, `k`, and a node without error, `d`.
const AT_FAULT: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, flag: bool) -> (y: f64) {\n    a = core.add(x)\n    b = core.add(p, q, r, other: s)\n    c = core.mul(middle, high)\n    w = core.mul(x, flag)\n    f = core.neg(x.low)\n    k = nowhere\n    d = core.neg(x)\n    y = core.sub(d, x)\n}\n";

/// The drawing with its marks, and the messages that `check` has on the lines that `of` takes, in the order of the report.
fn at_fault(text: &str, view: &ViewState, of: impl Fn(&str) -> bool) -> (Arc<Drawing>, Vec<String>) {
    let (checked, _) = checked_of(&[("main.lcf", text)]);
    let line = |diagnostic: &labcraft_types::Diagnostic| diagnostic.span.and_then(|span| text.lines().nth(span.start.line as usize - 1));
    let on = |diagnostic: &&labcraft_types::Diagnostic| line(diagnostic).is_some_and(|line| of(line.trim_start()));
    let messages = checked.report.diagnostics().iter().filter(on).map(|diagnostic| diagnostic.message.clone()).collect();
    (super::discs::marked(text, view), messages)
}

/// The tooltip at `at`, whole, long after the pointer came.
fn says(drawn: &Arc<Drawing>, at: Pos2, zoom: f32) -> Vec<String> {
    let mut look = Look::new(drawn, zoom);
    look.now += 2.0;
    told(&mut look, at, 1.0)
}

/// Where the disc of a node is, or of the first tab that has one.
fn disc_on(drawn: &Drawing, node: Option<&str>) -> Pos2 {
    let on = |disc: &labcraft_diagram::Disc| match (disc.on, node) {
        (labcraft_diagram::DiscOn::Node { placed, .. }, Some(name)) => drawn.placed[placed].name == name,
        (labcraft_diagram::DiscOn::Tab(_), None) => true,
        _ => false,
    };
    drawn.discs(None).into_iter().find(on).map(|disc| units_of((disc.x, disc.y))).expect("a disc")
}

/// diagram-editing.md 2.5: the disc of a node says each of its errors, three at most and how many others there are, after the delay of the
/// others; a node without one keeps its own tooltip.
#[test]
fn the_disc_of_a_node_says_its_errors() {
    for (node, least, most) in [("a", 1, 1), ("b", 4, 20)] {
        let (drawn, messages) = at_fault(AT_FAULT, &ViewState::default(), |line| line.starts_with(&format!("{node} =")));
        assert!((least..=most).contains(&messages.len()), "{node}: {messages:?}");
        let mut expected = messages.iter().take(3).cloned().collect::<Vec<_>>().join("\n");
        if messages.len() > 3 {
            expected.push_str(&format!("\n{} more in Problems", messages.len() - 3));
        }
        let at = disc_on(&drawn, Some(node));
        for zoom in [1.0, 0.25] {
            assert_eq!(says(&drawn, at, zoom), [expected.clone()], "{node}, {zoom}");
        }
        let mut look = Look::new(&drawn, 1.0);
        look.now += 2.0;
        assert_eq!(told(&mut look, at, 0.0), [""; 0], "{node}: it waits");
    }
    let (drawn, _) = at_fault(AT_FAULT, &ViewState::default(), |_| false);
    assert_eq!(says(&drawn, centre_of(&drawn, "d"), 1.0), ["core.neg"], "no error");
    assert_eq!(says(&drawn, centre_of(&drawn, "a"), 1.0), ["core.add"], "beside the disc");
}

/// The disc of a tab says the errors in its arm, at any depth and that of its `yield`; that of the title of a selector, those of the arms
/// that it does not show.
#[test]
fn the_disc_of_a_tab_says_the_errors_it_leads_to() {
    let arms = |count: usize, faulty: &[usize]| {
        let arm = |rank: usize| {
            let pattern = if rank + 1 == count { "_".to_owned() } else { rank.to_string() };
            let (second, given) = if faulty.contains(&rank) { (format!("lost{rank}"), format!("gone{rank}")) } else { ("1.0".into(), "z".into()) };
            format!(
                "        {pattern} => {{\n            z = for i in 0..3 {{\n                t = core.add(x, {second})\n                last t\n            }}\n            yield {given}\n        }}\n"
            )
        };
        let arms: String = (0..count).map(arm).collect();
        format!("labcraft 1\n\nuse core\n\nfn main(x: f64, n: i32) -> (y: f64) {{\n    y = match n {{\n{arms}    }}\n}}\n")
    };
    // Two errors in one arm; then, by the title that shows the first of 40 arms, one error of each of two arms and one left out.
    for (count, faulty, lines) in [(3, vec![1], 2), (40, vec![2, 5], 4)] {
        let text = arms(count, &faulty);
        let (drawn, messages) = at_fault(&text, &tabbed(), |_| true);
        assert_eq!(messages.len(), lines, "{messages:?}");
        let selector = drawn.tabs.iter().any(|tab| tab.kind == labcraft_diagram::TabKind::Name);
        assert_eq!(selector, count == 40, "{count} arms");
        let said = says(&drawn, disc_on(&drawn, None), 1.0);
        let [said] = said.as_slice() else { panic!("{said:?}") };
        let mut expected: Vec<&str> = messages.iter().take(3).map(String::as_str).collect();
        expected.extend((lines > 3).then_some("1 more in Problems"));
        assert_eq!(said.lines().collect::<Vec<_>>(), expected, "{count} arms");
    }
}

/// A wire in error says it before its name and its type; another wire says those alone.
#[test]
fn a_wire_in_error_says_it_first() {
    let (drawn, messages) = at_fault(AT_FAULT, &ViewState::default(), |line| line.starts_with("w ="));
    let [message] = messages.as_slice() else { panic!("{messages:?}") };
    let middle = |points: &[(i64, i64)]| {
        let longest = points.windows(2).max_by_key(|ends| (ends[0].0 - ends[1].0).abs() + (ends[0].1 - ends[1].1).abs()).expect("a wire");
        units_of(((longest[0].0 + longest[1].0) / 2, (longest[0].1 + longest[1].1) / 2))
    };
    let line = |shapes: &[labcraft_diagram::Shape]| {
        shapes.iter().find_map(|shape| if let labcraft_diagram::Shape::Wire { points, .. } = shape { Some(middle(points)) } else { None })
    };
    let marked = drawn.marks.iter().find_map(|mark| line(&mark.shapes)).expect("the one wire that a mark draws again");
    assert_eq!(says(&drawn, marked, 1.0), [format!("{message}\nflag: bool")]);
    let sound = drawn.groups.iter().find(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "d")).expect("the wire of `d`");
    assert_eq!(says(&drawn, line(&sound.shapes).expect("a wire"), 1.0), ["d: f64"]);
}

/// The pill of a name that is not known says that, each its own, in place of a type.
#[test]
fn the_pill_of_an_unknown_name_says_it() {
    let view = ViewState { fields: true, ..ViewState::default() };
    let of = |node: &'static str| move |line: &str| line.starts_with(node);
    let (drawn, messages) = at_fault(AT_FAULT, &view, of("c ="));
    let pill = |name: &str| drawn.ports.iter().find(|port| port.name == name).and_then(|port| port.constant).map(fields::units).expect(name).center();
    assert_eq!(messages.len(), 2, "{messages:?}");
    for (port, message) in ["c.a", "c.b"].into_iter().zip(&messages) {
        assert_eq!(says(&drawn, pill(port), 1.0), std::slice::from_ref(message), "{port}");
    }
    let (_, messages) = at_fault(AT_FAULT, &view, of("k ="));
    let constant = drawn.placed.iter().find(|node| node.name == "k").and_then(|node| node.constant).map(fields::units).expect("`k`").center();
    assert_eq!(says(&drawn, constant, 1.0), messages, "a named constant");
    let (_, messages) = at_fault(AT_FAULT, &view, of("f ="));
    let field = drawn.ports.iter().find(|port| port.name == "f.x").and_then(|port| port.pills.first()).map(|pill| fields::units(pill.area));
    assert_eq!(says(&drawn, field.expect("the pill of a field").center(), 1.0), messages, "a field");
}

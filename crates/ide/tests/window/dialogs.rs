//! The keys of the window while a dialog is open in it (ide.md 2, "Dialogs"): they run no command, but those that open the
//! command palette over the dialog and the one that aborts the run; the dialog keeps its own keys. A list open behind a dialog
//! takes no key either. Each text expected is written by hand from the command that the key runs (commands.md 6.7, 9.6).

use labcraft_ide::agents::{Asks, Question};
use labcraft_ide::areas::Area;

use super::*;

/// [`MAIN`] once [`edited`] wrote the constant of `y`.
const EDITED: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 2.0)\n}\n";

/// `main` with one step to undo, and the keyboard on its canvas.
fn edited() -> Harness<'static, State> {
    let mut harness = harness(fake());
    let set = json!({ "file": "main.lcf", "to": "y.b", "value": "2.0", "replace": true });
    harness.state().host.session.borrow_mut().execute("input.set_constant", &set).unwrap();
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    assert!(untouched(&harness), "the edit is written, and its tab is open");
    harness
}

/// The edit of [`edited`] is there still, and so is the tab.
fn untouched(harness: &Harness<'_, State>) -> bool {
    text_of(harness, "/p/main.lcf") == EDITED && harness.state().host.snapshot().view.opened == ["main"]
}

/// Ctrl and `key`, with the two modifiers that a real Ctrl gives off macOS.
fn ctrl(harness: &mut Harness<'_, State>, key: Key) {
    harness.key_press_modifiers(Modifiers::CTRL | Modifiers::COMMAND, key);
    steps(harness, 4);
}

pub(super) fn says(harness: &Harness<'_, State>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

fn settings(harness: &mut Harness<'_, State>) {
    harness.get_by_label("Settings…").click();
}

pub(super) fn question(harness: &mut Harness<'_, State>) {
    let question = Question {
        id: 1,
        client: "Claude Code".to_owned(),
        signed: "Claude Code".to_owned(),
        project: "/p".to_owned(),
        asks: Asks::Command { label: "Start Run".to_owned(), effects: vec![labcraft_engine::registry::Effect::Run] },
        seconds_left: 58,
    };
    harness.state_mut().ide.set_agent_questions(vec![question]);
}

fn consent(harness: &mut Harness<'_, State>) {
    use labcraft_engine::consent::{Asked, Reaches};
    let reaches = Reaches::Endpoint { endpoint: "tcp:10.0.0.5:5025".to_owned(), given: "10.0.0.5:5025".to_owned() };
    let question = Asked { id: 1, run: "r1".to_owned(), client: "claude".to_owned(), project: Some(PathBuf::from("/p")), reaches, seconds_left: 58 };
    harness.state_mut().ide.set_consent_questions(vec![question]);
}

fn connect(harness: &mut Harness<'_, State>) {
    harness.state_mut().ide.set_connects_agents(true);
    harness.state_mut().ide.ask("ide.connect_agent");
}

fn updates(harness: &mut Harness<'_, State>) {
    harness.state_mut().ide.set_checks_updates(true);
    harness.state_mut().ide.ask("ide.check_updates");
}

fn planned(harness: &mut Harness<'_, State>) {
    harness.query_by_label_contains("Workspace Debug: planned, M5").expect("the button of the workspace Debug").click();
}

/// A dialog: its name in the messages, what opens it, what only it shows, and the button that closes it, else Escape.
type Dialog = (&'static str, fn(&mut Harness<'_, State>), &'static str, Option<&'static str>);

const DIALOGS: [Dialog; 6] = [
    ("Settings", settings, "Block fill", None),
    ("the question of an agent", question, "Claude Code asks: Start Run", Some("Refuse")),
    ("the question of consent", consent, "claude wants to reach real hardware", Some("Refuse")),
    ("Connect an AI agent", connect, "The MCP clients of this computer get the server", Some("Close")),
    ("the update dialog", updates, "Checking…", Some("Close")),
    ("the card of a planned entry", planned, "See M5 on the web", Some("Close")),
];

/// Ctrl+Z and Ctrl+W behind each dialog leave the text and the tab of the function; once the dialog is closed, both work.
#[test]
fn the_keys_of_the_window_run_no_command_behind_a_dialog() {
    let mut reached = Vec::new();
    for (dialog, open, shows, close) in DIALOGS {
        let mut harness = edited();
        assert!(!says(&harness, shows), "{dialog}: not open yet");
        open(&mut harness);
        steps(&mut harness, 4);
        assert!(says(&harness, shows), "{dialog}: open");
        ctrl(&mut harness, Key::Z);
        ctrl(&mut harness, Key::W);
        if !untouched(&harness) {
            // The other dialogs still say whether they stop the keys.
            reached.push(dialog);
            continue;
        }
        assert!(says(&harness, shows), "{dialog}: still open");
        match close {
            Some(button) => harness.get_by_label(button).click(),
            None => harness.key_press(Key::Escape),
        }
        steps(&mut harness, 4);
        assert!(!says(&harness, shows), "{dialog}: closed");
        ctrl(&mut harness, Key::Z);
        assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN, "{dialog}: Ctrl+Z once it is closed");
        ctrl(&mut harness, Key::W);
        let opened = harness.state().host.snapshot().view.opened.clone();
        assert!(opened.is_empty(), "{dialog}: Ctrl+W once it is closed: {opened:?}");
    }
    assert!(reached.is_empty(), "the keys acted on the window behind {reached:?}");
}

/// The search of `Settings` takes the keys that the window leaves: Ctrl+Z undoes what is typed in it, and Ctrl+W deletes its
/// last word, as in every text field of egui.
#[test]
fn the_search_of_the_settings_gets_the_keys_that_the_window_leaves() {
    let mut harness = edited();
    settings(&mut harness);
    steps(&mut harness, 4);
    for (key, name) in [(Key::Z, "Ctrl+Z"), (Key::W, "Ctrl+W")] {
        let field = harness.query_all_by_role(egui::accesskit::Role::TextInput).last().unwrap();
        field.focus();
        field.type_text("wire");
        steps(&mut harness, 4);
        assert!(field_holds(&harness, "wire"), "{name}: the search is typed");
        ctrl(&mut harness, key);
        assert!(untouched(&harness), "{name} leaves the text and the tab of the function");
        assert!(!field_holds(&harness, "wire"), "{name} acts in the search");
    }
}

/// F1 opens the command palette over a dialog, and the keys of the window work with the palette in front: Ctrl+B, which no
/// text field takes, folds the left area.
#[test]
fn the_palette_opens_over_a_dialog_and_leaves_the_keys_to_the_window() {
    let mut harness = edited();
    settings(&mut harness);
    steps(&mut harness, 4);
    harness.key_press(Key::F1);
    steps(&mut harness, 3);
    assert!(palette_open(&harness) && says(&harness, "Block fill"), "the palette, over the dialog");
    assert!(folded(&harness).is_empty());
    ctrl(&mut harness, Key::B);
    assert_eq!(folded(&harness), [Area::Left]);
    assert!(palette_open(&harness));
}

/// Shift+F5 (`Abort`) ends a run while the question of an agent is in front, and F5 (`Run`) starts no run. The test presses F5
/// behind the question once the run has ended: during a run, the window refuses a second run, whether a question is open or not.
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn shift_f5_aborts_a_run_behind_a_question() {
    let running = |harness: &Harness<'_, State>| {
        harness.state().host.session.borrow_mut().execute("run.status", &json!({})).is_ok_and(|status| status["status"] == "running")
    };
    let mut harness = harness(fake_on(&[("/p/live.lcf", LIVE)], Arc::new(Real(std::time::Instant::now()))));
    let host = &harness.state().host;
    host.send("view.show_function", json!({ "function": "live" })).take().unwrap().unwrap();
    host.send("view.set_view", json!({ "function": "live", "view": "panel" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness.key_press(Key::F5);
    for _ in 0..300 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut harness, 1);
        if running(&harness) {
            break;
        }
    }
    question(&mut harness);
    steps(&mut harness, 4);
    assert!(says(&harness, "Claude Code asks: Start Run"), "the question is open");
    assert!(running(&harness), "the run goes on behind the question");
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F5);
    assert_eq!(ended(&mut harness).as_deref(), Some("aborted"), "Shift+F5 behind the question");
    // The window reads the end of the run in these frames, and could start another run after them.
    steps(&mut harness, 4);
    assert!(says(&harness, "Claude Code asks: Start Run"), "the question is still open");
    harness.key_press(Key::F5);
    steps(&mut harness, 4);
    assert_eq!(sent(&harness, "run.start"), 1, "F5 behind the question starts no run");
    // Once the question is closed, the same key starts a run: only the question stopped F5.
    harness.state_mut().ide.set_agent_questions(Vec::new());
    steps(&mut harness, 3);
    harness.key_press(Key::F5);
    steps(&mut harness, 4);
    assert_eq!(sent(&harness, "run.start"), 2, "F5 once the question is closed");
    assert!(running(&harness), "the second run goes on");
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F5);
    assert_eq!(ended(&mut harness).as_deref(), Some("aborted"), "Shift+F5 once the question is closed");
}

/// A question comes up over a wire by clicks: in the next frame the canvas has the keyboard still, and Backspace and Delete
/// touch neither the bend nor the wire (notation 2.7).
#[test]
fn a_question_over_a_wire_by_clicks_keeps_the_wire_and_its_bend() {
    let wiring = |harness: &mut Harness<'_, State>| harness.state_mut().ide.shown_canvas("main").unwrap().0.wiring_by_clicks();
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (from, _) = canvas_element(&harness, "output result of a, f64");
    let (input, _) = canvas_element(&harness, "input b of y, f64, constant 1.0");
    start_wire_at(&mut harness, from);
    click_at(&mut harness, from + egui::vec2(40.0, 120.0), Modifiers::NONE);
    assert!(wiring(&mut harness), "a wire under way, with a bend");
    question(&mut harness);
    steps(&mut harness, 1);
    for key in [Key::Backspace, Key::Delete] {
        for pressed in [true, false] {
            let event = egui::Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: Modifiers::NONE };
            harness.input_mut().events.push(event);
        }
    }
    steps(&mut harness, 1);
    assert!(says(&harness, "Claude Code asks: Start Run"));
    assert!(wiring(&mut harness), "Delete does not give the wire up");
    // The question goes, and the wire ends on its input.
    harness.state_mut().ide.set_agent_questions(Vec::new());
    steps(&mut harness, 3);
    harness.input_mut().events.push(egui::Event::PointerMoved(input));
    steps(&mut harness, 2);
    click_at(&mut harness, input, Modifiers::NONE);
    steps(&mut harness, 4);
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("    y = core.add(a, a)\n"), "{text}");
    assert!(text.contains(" via ("), "Backspace does not take the bend away: {text}");
}

/// The form of a type reads its keys itself: Delete behind a dialog removes no field (ide.md 3).
#[test]
fn delete_behind_a_dialog_removes_no_field_of_a_type() {
    let step = "labcraft 1\n\ntype Step = struct { low: f64, high: f64 }\n";
    let mut harness = harness(fake_with(&[("/p/Step.lct", step)]));
    harness.state().host.session.borrow_mut().execute("view.show_file", &json!({ "file": "Step.lct" })).unwrap();
    steps(&mut harness, 8);
    // Its grip selects the line of the field.
    harness.get_by_label("Move low").click();
    steps(&mut harness, 3);
    question(&mut harness);
    steps(&mut harness, 4);
    assert!(says(&harness, "Claude Code asks: Start Run"));
    harness.key_press(Key::Delete);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/Step.lct"), step);
    harness.state_mut().ide.set_agent_questions(Vec::new());
    steps(&mut harness, 3);
    harness.key_press(Key::Delete);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/Step.lct"), "labcraft 1\n\ntype Step = struct { high: f64 }\n", "once it is closed");
}

/// A paste asked by a menu waits for the text of the clipboard: a question that comes up meanwhile does not stop it.
#[test]
fn a_paste_asked_before_a_question_goes_on() {
    let mut harness = edited();
    harness.state_mut().ide.ask("ide.paste");
    steps(&mut harness, 1);
    question(&mut harness);
    steps(&mut harness, 1);
    harness.input_mut().events.push(egui::Event::Paste("labcraft 1\n\nfn clipboard() -> () {\n    limit = 2.5\n}\n".to_owned()));
    steps(&mut harness, 4);
    assert!(says(&harness, "Claude Code asks: Start Run"));
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("\n    limit = 2.5\n"), "{text}");
}

/// The question that [`question`] asks, as the dialog says it.
pub(super) const ASKED: &str = "Claude Code asks: Start Run";

/// A press of each of `keys` in turn, with its release, and the frames that follow.
fn press(harness: &mut Harness<'_, State>, keys: &[Key]) {
    for &key in keys {
        harness.key_press(key);
        steps(harness, 3);
    }
}

pub(super) fn typed(harness: &mut Harness<'_, State>, text: &str) {
    harness.input_mut().events.push(egui::Event::Text(text.to_owned()));
    steps(harness, 2);
}

/// Closes the question of [`question`], as the app does once an agent waits no more.
fn close_question(harness: &mut Harness<'_, State>) {
    harness.state_mut().ide.set_agent_questions(Vec::new());
    steps(harness, 3);
}

/// Whether a row is named `text`, or a field holds `text`.
fn shows(harness: &Harness<'_, State>, text: &'static str) -> bool {
    let row =
        harness.query_all_by(move |node| node.role() == egui::accesskit::Role::Button && node.label().is_some_and(|label| label == text)).next();
    row.is_some() || field_holds(harness, text)
}

/// The text of a file, or one expected, without its `layout`.
fn body_of(text: &str) -> &str {
    text.split("\nlayout {").next().unwrap_or_default()
}

/// A window on the function `main` of these files.
fn window(files: &[(&str, &str)]) -> Harness<'static, State> {
    let mut harness = harness(fake_with(files));
    steps(&mut harness, 4);
    harness
}

/// The terminal `name` on the screen, an input or an output, from the box of `node`: the name of the node, and what the canvas calls
/// the node.
fn port_at(harness: &Harness<'_, State>, node: (&str, &str), (name, input): (&str, bool)) -> egui::Pos2 {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let port = drawing.ports.iter().find(|port| port.name == name && port.input == input).unwrap();
    screen_of(harness, node.0, node.1)(egui::pos2(port.x as f32, port.y as f32) / 100.0)
}

/// Quick insertion on the node `a` of [`MAIN`], `core.abs` the row chosen: of the calls that start with `core.a`, `core.abs` is
/// the first that takes a number, in the order of the alphabet, and `core.add` the next.
fn quick_insertion() -> Harness<'static, State> {
    let mut harness = window(&[]);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    press(&mut harness, &[Key::Space]);
    typed(&mut harness, "core.a");
    harness
}

/// [`MAIN`] once Enter inserted `core.abs` from [`quick_insertion`].
fn inserted() -> String {
    MAIN.replace("    y = core.add(a, 1.0)\n", "    abs = core.abs(a)\n    y = core.add(a, 1.0)\n")
}

const UNIT: &str = "labcraft 1\n\nuse core\n\nfn main(raw: f64) -> (y: f64[m]) {\n    v = core.with_unit(raw, [V])\n    y = v\n}\n";

/// The units of `v`: `m`, the first of the table of spec 3.3, is chosen, then `kg`.
fn units() -> Harness<'static, State> {
    let mut harness = window(&[("/p/main.lcf", UNIT)]);
    let (on_v, _) = canvas_element(&harness, "v, core.with_unit");
    constants::double_click(&mut harness, on_v);
    harness
}

/// The arms of [`arms::BENCH`]: `gain(x)` is chosen, then `stop`.
fn arms_offered() -> Harness<'static, State> {
    let mut harness = arms::on(arms::BENCH, Prefs::default());
    arms::click_plus(&mut harness);
    harness
}

/// The fields of `step` for the input `b` of `under`: `.voltage` is chosen, then `.low` and `.high`.
fn fields_of_a_value() -> Harness<'static, State> {
    let mut harness = window(&[("/p/main.lcf", fields::MAIN), ("/p/Step.lct", fields::STEP)]);
    let under = ("under", "under, core.lt");
    let (from, to) = (port_at(&harness, under, ("step", false)), port_at(&harness, under, ("under.b", true)));
    start_wire_at(&mut harness, from);
    harness.input_mut().events.push(egui::Event::PointerMoved(to));
    steps(&mut harness, 2);
    click_at(&mut harness, to, Modifiers::NONE);
    steps(&mut harness, 2);
    harness
}

/// [`fields::MAIN`] once Enter wired `.voltage`. Neither of its two lines reads the other, so the command writes the lines by name
/// (spec 5.2): `over`, then `under`.
fn wired() -> String {
    fields::MAIN.replace(
        "    under = core.lt(volts, ?)\n    over = core.gt(volts, step.low)\n",
        "    over = core.gt(volts, step.low)\n    under = core.lt(volts, step.voltage)\n",
    )
}

/// Three values that a `match` takes, in the order of the signature.
const CHOICES: &str =
    "labcraft 1\n\nuse core\n\nfn main(x: f64, ok: bool, on: bool, n: i32) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0)\n}\n";

/// [`MAIN`] with a panel of three buttons, which an `events` can wait on.
fn buttons() -> String {
    format!("{MAIN}\npanel {{\n    control go: button\n    control halt: button\n    control stop: button\n}}\n")
}

/// `text` with the node `a` in a structure of this head, whose first arm is `arm`; `others` holds its other arms.
fn surrounded(text: &str, head: &str, arm: &str, others: &str) -> String {
    let structure =
        format!("    a = {head} {{\n        {arm} => {{\n            a2 = core.mul(x, 2.0)\n            yield a2\n        }}\n{others}    }}\n");
    text.replace("    a = core.mul(x, 2.0)\n", &structure)
}

/// Opens the list of `command`, a "Surround with", on the node `a`.
fn surround(harness: &mut Harness<'_, State>, command: &str) {
    harness.state().host.send("view.select", json!({ "function": "main", "nodes": ["a"] })).take().unwrap().unwrap();
    steps(harness, 3);
    harness.state_mut().ide.ask(command);
    steps(harness, 3);
}

/// A window on `text`, the list that [`surround`] opens in it.
fn surrounds(text: &str, command: &str) -> Harness<'static, State> {
    let mut harness = window(&[("/p/main.lcf", text)]);
    surround(&mut harness, command);
    harness
}

/// [`CHOICES`] once Enter chose `ok`, the first of the values.
fn matched() -> String {
    surrounded(CHOICES, "match ok", "true", "        false => yield ?\n")
}

fn values_of_a_match() -> Harness<'static, State> {
    surrounds(CHOICES, "ide.surround_match")
}

/// The sources of a new `events`, `go` chosen with Down: one Enter puts `go` in the field, the next makes the `events`.
fn sources_with_a_row() -> Harness<'static, State> {
    let mut harness = surrounds(&buttons(), "ide.surround_events");
    press(&mut harness, &[Key::ArrowDown]);
    harness
}

/// The sources of a new `events`, the field holding a source that no row names: Enter makes the `events`.
fn sources_with_a_text() -> Harness<'static, State> {
    let mut harness = surrounds(&buttons(), "ide.surround_events");
    typed(&mut harness, "timeout 2 s");
    harness
}

const NAMES: &str = "labcraft 1\n\nfn main(x: bool) -> (n: i32) {\n    r = wait_for(halt)\n    n = r\n}\n\npanel {\n    control halt: button\n    control pause: button\n    indicator lamp: led\n}\n";
const WAIT_FOR: &str = "labcraft 1\n\nuse ui\n\nfn wait_for(stop: element bool) -> (n: i32) {\n    halt = ui.get(stop)\n    n = 0\n}\n";

/// The elements that `stop` of `r` can name: the list opens on `halt`, the one named, and Down chooses `pause`, before `lamp`.
fn elements() -> Harness<'static, State> {
    let mut harness = window(&[("/p/main.lcf", NAMES), ("/p/wait_for.lcf", WAIT_FOR)]);
    let stop = port_at(&harness, ("r", "r, wait_for"), ("r.stop", true));
    constants::double_click(&mut harness, stop);
    press(&mut harness, &[Key::ArrowDown]);
    harness
}

/// A list open over the window.
struct List {
    /// Its name in the messages.
    name: &'static str,
    /// The window with the list open, a row chosen or a text typed.
    open: fn() -> Harness<'static, State>,
    /// What only the list shows: a row, or the text typed.
    shows: &'static str,
    file: &'static str,
    /// The text of `file` that Enter writes, and how many presses of Enter write it.
    written: String,
    enters: usize,
}

/// The lists that take Enter, the arrows and Escape out of the input. Of the rows of a list, only the row chosen writes `written`;
/// in "the sources, a text typed", no row is chosen, and the text typed writes `written`. The list under the field of an arm on the
/// canvas closes with its field behind a question: `enter_behind_a_question_puts_no_source_in_the_field_of_an_arm` tests that list.
fn lists() -> Vec<List> {
    let list = |name: &'static str, open: fn() -> Harness<'static, State>, shows: &'static str, written: String| List {
        name,
        open,
        shows,
        file: "/p/main.lcf",
        written,
        enters: 1,
    };
    vec![
        list("quick insertion", quick_insertion, "core.abs", inserted()),
        list("the units", units, "kg", UNIT.replace("[V]", "[m]")),
        List { file: arms::path(), ..list("the arms", arms_offered, "timeout 1 s", arms::with_arm("gain(x) => yield ?")) },
        list("the fields of a value", fields_of_a_value, ".voltage", wired()),
        list("the values of a constant", constants::plus_of_flags, "true", constants::flags().replace("[true, false]", "[true, false, false]")),
        list("the values of a structure", values_of_a_match, "ok: bool", matched()),
        List { enters: 2, ..list("the sources, a row chosen", sources_with_a_row, "go", surrounded(&buttons(), "events", "go", "")) },
        list("the sources, a text typed", sources_with_a_text, "timeout 2 s", surrounded(&buttons(), "events", "timeout 2 s", "")),
        list("the elements", elements, "pause  button, bool", NAMES.replace("wait_for(halt)", "wait_for(pause)")),
    ]
}

/// Presses the keys of `list` behind a question that came `frames` frames before, then Enter once the question is closed.
/// What went wrong, or the control that failed, which says nothing of the keys.
fn keys_behind_a_question(list: &List, frames: usize) -> Result<Vec<String>, &'static str> {
    // The file, and the text of each field: a source chosen goes in the field first.
    let held = |harness: &Harness<'_, State>| {
        let fields: Vec<Option<String>> = harness.query_all_by_role(egui::accesskit::Role::TextInput).map(|node| node.value()).collect();
        (text_of(harness, list.file), fields)
    };
    let mut harness = (list.open)();
    if !shows(&harness, list.shows) {
        return Err("the list did not open");
    }
    question(&mut harness);
    steps(&mut harness, frames);
    let before = held(&harness);
    press(&mut harness, &[Key::Enter]);
    // The question is looked for after Enter: egui draws a new area unseen in its first frame, to measure the area.
    if !says(&harness, ASKED) {
        return Err("the question did not show");
    }
    let mut wrong = Vec::new();
    let after = held(&harness);
    if after != before {
        wrong.push(format!("Enter behind the question made {before:?} into {after:?}"));
    }
    // One row down in all, a change of row in a list of two rows too.
    press(&mut harness, &[Key::ArrowDown, Key::ArrowDown, Key::ArrowUp, Key::Escape]);
    if !shows(&harness, list.shows) {
        wrong.push("Escape behind the question closed the list".to_owned());
    }
    if !says(&harness, ASKED) {
        wrong.push("the question is gone".to_owned());
    }
    close_question(&mut harness);
    press(&mut harness, &vec![Key::Enter; list.enters]);
    let text = text_of(&harness, list.file);
    if body_of(&text) != body_of(&list.written) {
        wrong.push(format!("Enter once the question is closed: expected {:?}, the file holds {text:?}", list.written));
    }
    Ok(wrong)
}

/// Behind a question, in the frame after the question comes and three frames later, no list takes Enter, the arrows or Escape;
/// once the question is closed, Enter writes the row that was chosen before (ide.md 2, "Dialogs").
#[test]
fn a_list_behind_a_question_takes_no_key() {
    let (mut controls, mut wrong) = (Vec::new(), Vec::new());
    for list in lists() {
        for frames in [1, 4] {
            let case = format!("{}, {frames} after", list.name);
            // A case that stops leaves the others to run.
            match std::panic::catch_unwind(|| keys_behind_a_question(&list, frames)) {
                Ok(Ok(found)) => wrong.extend(found.into_iter().map(|found| format!("{case}: {found}"))),
                Ok(Err(control)) => controls.push(format!("{case}: {control}")),
                Err(_) => controls.push(format!("{case}: stopped, by the panic above")),
            }
        }
    }
    let (controls, wrong) = (controls.join("\n"), wrong.join("\n"));
    assert!(controls.is_empty(), "A CONTROL FAILED, which says nothing of the keys:\n{controls}\nThe other cases:\n{wrong}");
    assert!(wrong.is_empty(), "a list took its keys behind the question:\n{wrong}");
}

/// A list that a command opens while a question is up stands in front of the question, since egui puts a new area on top: Enter
/// is the list's, and the question stays open.
#[test]
fn a_list_opened_in_front_of_a_question_takes_its_keys() {
    let mut harness = window(&[("/p/main.lcf", CHOICES)]);
    question(&mut harness);
    steps(&mut harness, 4);
    assert!(says(&harness, ASKED), "the question is open before the list");
    surround(&mut harness, "ide.surround_match");
    assert!(shows(&harness, "ok: bool"), "the list is open");
    press(&mut harness, &[Key::Enter]);
    assert_eq!(body_of(&text_of(&harness, "/p/main.lcf")), matched());
    assert!(says(&harness, ASKED), "the question is still open");
}

/// Left and Right go along the buttons of the structures of quick insertion at rest: behind a question, `match`, the first
/// button, stays the one chosen.
#[test]
fn left_and_right_behind_a_question_leave_the_structure_chosen() {
    for frames in [1, 4] {
        let mut harness = window(&[]);
        let (on_a, _) = canvas_element(&harness, "a, core.mul");
        click_at(&mut harness, on_a + egui::vec2(40.0, 200.0), Modifiers::NONE);
        press(&mut harness, &[Key::Space]);
        assert!(shows(&harness, "match"), "{frames} after: quick insertion is open");
        question(&mut harness);
        steps(&mut harness, frames);
        press(&mut harness, &[Key::ArrowRight, Key::ArrowRight, Key::ArrowLeft]);
        assert!(says(&harness, ASKED), "{frames} after: the question is open");
        close_question(&mut harness);
        press(&mut harness, &[Key::Enter]);
        let tool = ["match", "handle", "for", "loop", "events"].into_iter().find(|word| says(&harness, &format!("{word}: click the first corner")));
        assert_eq!(tool, Some("match"), "{frames} after: the structure that Enter takes once the question is closed");
    }
}

/// The field of the source of an arm, on the canvas, closes by itself behind a question: the field loses the keyboard in the frame
/// after the question comes, and is then entered with the text that the field holds, here the text that the field opened with, which
/// writes nothing. Enter in that same frame does not put the row chosen in the field, whose new text would be written.
#[test]
fn enter_behind_a_question_puts_no_source_in_the_field_of_an_arm() {
    let before = arms::with_arm("stop => yield 0.0");
    for asked in [false, true] {
        let mut harness = arms::on(&before, Prefs::default());
        let (tab, _) = arms::tabs(&harness);
        constants::double_click(&mut harness, tab);
        assert!(field_holds(&harness, "stop"), "the field is open on its source");
        press(&mut harness, &[Key::ArrowDown]);
        if asked {
            question(&mut harness);
            steps(&mut harness, 1);
        }
        press(&mut harness, &[Key::Enter]);
        if asked {
            assert!(says(&harness, ASKED), "the question is open");
        } else {
            assert!(field_holds(&harness, "gain"), "with no question, Enter puts the row chosen in the field");
        }
        assert_eq!(text_of(&harness, arms::path()), before, "a question in front: {asked}");
    }
}

/// `Settings`, opened over a list by its command, gets Escape: the dialog closes, and the list stays open with its row.
#[test]
fn escape_closes_the_settings_in_front_of_a_list_and_not_the_list() {
    let mut harness = quick_insertion();
    harness.state_mut().ide.ask("ide.settings");
    steps(&mut harness, 4);
    assert!(says(&harness, "Block fill") && shows(&harness, "core.abs"), "Settings, over the list");
    press(&mut harness, &[Key::Escape]);
    assert_eq!((says(&harness, "Block fill"), shows(&harness, "core.abs")), (false, true), "whether Settings is open, and the list");
    press(&mut harness, &[Key::Enter]);
    assert_eq!(body_of(&text_of(&harness, "/p/main.lcf")), inserted());
}

/// The command palette, opened over a list by F1, gets the arrows and Enter. Down chooses the second row of the palette, the
/// shortest that gives `view.toggle_area` its area, `left`, and Enter runs that row; the first row would ask for the area.
#[test]
fn the_palette_in_front_of_a_list_gets_its_keys() {
    let mut harness = quick_insertion();
    press(&mut harness, &[Key::F1]);
    assert!(palette_open(&harness) && shows(&harness, "core.abs"), "the palette, over the list");
    palette_field(&harness).type_text("view.toggle_area");
    steps(&mut harness, 2);
    assert!(folded(&harness).is_empty());
    press(&mut harness, &[Key::ArrowDown, Key::Enter]);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN, "the list writes nothing");
    assert_eq!(folded(&harness), [Area::Left]);
    assert!(!palette_open(&harness) && shows(&harness, "core.abs"), "the palette closed, and the list is open");
    press(&mut harness, &[Key::Enter]);
    assert_eq!(body_of(&text_of(&harness, "/p/main.lcf")), inserted());
}

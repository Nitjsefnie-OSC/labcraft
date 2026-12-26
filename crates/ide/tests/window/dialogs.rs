//! The keys of the window while a dialog is open in it (ide.md 2, "Dialogs"): they run no command, but those that open the
//! command palette over the dialog and the one that aborts the run; the dialog keeps its own keys. Each text expected is
//! written by hand from the command that the key runs (commands.md 6.7).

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

fn says(harness: &Harness<'_, State>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

fn settings(harness: &mut Harness<'_, State>) {
    harness.get_by_label("Settings…").click();
}

fn question(harness: &mut Harness<'_, State>) {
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

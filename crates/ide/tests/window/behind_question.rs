//! The question of an agent comes up by itself while something is typed or chosen and not entered (ide.md 2, "Dialogs"): the
//! question writes nothing, and neither does Enter behind it, nor the click that answers it. A `CONTROL` that fails says
//! nothing of the question; a `DEFECT` is what the question wrote. Each text expected is the text of the file before the
//! question, written by hand.

use super::dialogs::{ASKED, question, says, typed};
use super::*;
use egui::accesskit::Role;

const STEP: &str = "labcraft 1\n\ntype Step = struct { low: f64, high: f64 }\n";

/// The files that a test reads, each with its text; none for a file that is not there.
type Files<'a> = &'a [(&'a str, Option<&'a str>)];

fn assert_files(harness: &Harness<'_, State>, files: Files<'_>, why: &str) {
    for (path, text) in files {
        assert_eq!(file(harness, path).as_deref(), *text, "{why} ({path})");
    }
}

/// A field, of any kind, holds `text`.
fn holds(harness: &Harness<'_, State>, text: &str) -> bool {
    let roles = [Role::TextInput, Role::MultilineTextInput, Role::SpinButton];
    roles.into_iter().any(|role| harness.query_all_by_role(role).any(|node| node.value().as_deref() == Some(text)))
}

/// The question comes, once the answers under way have come, and stays five frames with no key pressed.
fn question_comes(harness: &mut Harness<'_, State>, files: Files<'_>) {
    steps(harness, 4);
    assert_files(harness, files, "CONTROL: nothing is written before the question");
    question(harness);
    steps(harness, 5);
    assert!(says(harness, ASKED), "CONTROL: the question is open");
}

/// A field holds `text`, not entered, when the question comes: `files` stay as they are.
fn assert_not_written(mut harness: Harness<'static, State>, text: &str, files: Files<'_>) {
    assert!(holds(&harness, text), "CONTROL: the field holds `{text}`");
    question_comes(&mut harness, files);
    assert_files(&harness, files, "DEFECT: the question wrote what was typed, with no key pressed");
}

/// A click on a button of the question, one that is not over `list`, what is open behind the question.
fn answer(harness: &mut Harness<'_, State>, list: egui::Rect) {
    let centre = |label: &'static str| harness.query_all_by_label(label).next().map(|node| node.rect().center());
    let at = ["Refuse", "Allow"].into_iter().filter_map(centre).find(|at| !list.contains(*at));
    let at = at.expect("CONTROL: a button of the question is clear of what is open behind it");
    click_at(harness, at, Modifiers::NONE);
    assert!(!says(harness, ASKED), "CONTROL: the question is answered");
}

/// The view `Type` of [`STEP`].
fn type_shown() -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[("/p/Step.lct", STEP)]));
    harness.state().host.session.borrow_mut().execute("view.show_file", &json!({ "file": "Step.lct" })).unwrap();
    steps(&mut harness, 8);
    harness
}

/// The field "Documentation" of the function, in the `Inspector`.
#[test]
fn a_text_of_the_inspector_is_not_written() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let field = harness.query_all_by_role(Role::MultilineTextInput).next().expect("CONTROL: the field of the documentation").rect();
    click_at(&mut harness, field.center(), Modifiers::NONE);
    typed(&mut harness, "Doubles.");
    assert_not_written(harness, "Doubles.", &[("/p/main.lcf", Some(MAIN))]);
}

/// The field "Width" of an element of the panel, in the `Inspector`: a `numeric` is 144 wide (spec 11.5).
#[test]
fn an_integer_of_the_inspector_is_not_written() {
    let mut harness = panel_shown();
    let x = element_rect(&harness, "x");
    click(&mut harness, x.center());
    let field = harness.query_all_by_role(Role::TextInput).find(|node| node.value().as_deref() == Some("144"));
    let field = field.expect("CONTROL: the field of the width").rect();
    click(&mut harness, field.center());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    steps(&mut harness, 1);
    typed(&mut harness, "160");
    assert_not_written(harness, "160", &[("/p/panelled.lcf", Some(PANELLED))]);
}

#[test]
fn the_documentation_of_a_type_is_not_written() {
    let mut harness = type_shown();
    harness.get_by_label("Documentation of Step").click();
    steps(&mut harness, 2);
    typed(&mut harness, "A step.");
    assert_not_written(harness, "A step.", &[("/p/Step.lct", Some(STEP))]);
}

#[test]
fn the_name_of_a_member_of_a_type_is_not_written() {
    let mut harness = type_shown();
    harness.get_by_label("Name of low").click();
    steps(&mut harness, 3);
    // The field opens with its name selected.
    typed(&mut harness, "least");
    assert_not_written(harness, "least", &[("/p/Step.lct", Some(STEP))]);
}

#[test]
fn a_function_is_not_renamed_in_project() {
    let mut harness = harness(fake());
    harness.state_mut().ide.ask("function.rename");
    steps(&mut harness, 3);
    // The cursor is after the name it opens with, `main`.
    typed(&mut harness, "2");
    assert_not_written(harness, "main2", &[("/p/main.lcf", Some(MAIN)), ("/p/main2.lcf", None)]);
}

#[test]
fn a_new_function_is_not_made_in_project() {
    let mut harness = harness(fake());
    let root = harness.get_by_label("p").rect();
    click_with(&mut harness, root.center(), egui::PointerButton::Secondary, Modifiers::NONE);
    let item = harness.get_by_label("New function…").rect().center();
    click_at(&mut harness, item, Modifiers::NONE);
    typed(&mut harness, "fresh");
    assert_not_written(harness, "fresh", &[("/p/fresh.lcf", None)]);
}

#[test]
fn an_element_of_the_panel_is_not_renamed() {
    let mut harness = naming_x();
    typed(&mut harness, "volts");
    assert_not_written(harness, "volts", &[("/p/panelled.lcf", Some(PANELLED))]);
}

/// The control `gain` of the view `Panel` of a tab, while a run of [`LIVE`] goes on. The operator window, a window of the system
/// of its own, has its own keyboard.
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn a_value_typed_in_a_control_does_not_go_to_the_run() {
    let stop = "    control stop: button\n";
    let text = LIVE.replace(stop, &format!("    control gain: numeric(default: 1.0)\n{stop}"));
    let mut harness = harness(fake_on(&[("/p/live.lcf", &text)], Arc::new(Real(std::time::Instant::now()))));
    let host = &harness.state().host;
    host.send("view.show_function", json!({ "function": "live" })).take().unwrap().unwrap();
    host.send("view.set_view", json!({ "function": "live", "view": "panel" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness.key_press(Key::F5);
    let mut counts = false;
    for _ in 0..300 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut harness, 1);
        counts = spoken(&harness, "count").is_some_and(|count| count != "0.0");
        if counts {
            break;
        }
    }
    assert!(counts, "CONTROL: the panel shows the values of the run");
    type_into(&mut harness, "gain", "5");
    assert_eq!(spoken(&harness, "gain").as_deref(), Some("5"), "CONTROL: the field holds what is typed");
    steps(&mut harness, 4);
    assert_eq!(set_elements(&harness), Vec::<String>::new(), "CONTROL: nothing goes to the run before the question");
    question(&mut harness);
    steps(&mut harness, 5);
    assert!(says(&harness, ASKED), "CONTROL: the question is open");
    let status = harness.state().host.session.borrow_mut().execute("run.status", &json!({})).unwrap();
    assert_eq!(status["status"], "running", "CONTROL: the run goes on behind the question");
    assert_eq!(set_elements(&harness), Vec::<String>::new(), "DEFECT: the question sent the value typed to the run, with no key pressed");
}

/// The field "Top" of the view `Block`, which [`SET`] writes as 5 places.
#[test]
fn the_size_of_a_block_is_not_written() {
    let mut harness = block_harness();
    let field = harness.query_all_by_role(Role::SpinButton).find(|node| node.value().as_deref() == Some("5 places"));
    let field = field.expect("CONTROL: the field of the top side").rect();
    // A click opens the field with its number selected.
    click_at(&mut harness, field.center(), Modifiers::NONE);
    typed(&mut harness, "7");
    assert_not_written(harness, "7", &[("/p/psu/set.lcf", Some(SET))]);
}

/// Enter behind the question, the command palette open under it on a command that would write `2.0` for `1.0`.
#[test]
fn enter_behind_a_question_runs_no_row_of_the_palette() {
    let mut harness = harness(fake());
    let files: Files<'_> = &[("/p/main.lcf", Some(MAIN))];
    harness.key_press(Key::F1);
    steps(&mut harness, 3);
    let command = "input.set_constant {\"file\": \"main.lcf\", \"to\": \"y.b\", \"value\": \"2.0\", \"replace\": true}";
    typed(&mut harness, command);
    assert!(holds(&harness, command) && says(&harness, "valid: Enter runs it"), "CONTROL: the palette is open on the command");
    question_comes(&mut harness, files);
    assert_files(&harness, files, "CONTROL: nothing is written before Enter");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert!(says(&harness, ASKED), "CONTROL: the question is open after Enter");
    assert_files(&harness, files, "DEFECT: Enter behind the question ran the row of the palette");
}

/// The list of types that an insertion waits for: a click elsewhere, with no question, inserts the node without its type
/// (notation 2.6).
#[test]
fn the_answer_to_a_question_inserts_no_node_that_waits_for_its_type() {
    let mut harness = harness(fake());
    let files: Files<'_> = &[("/p/main.lcf", Some(MAIN))];
    steps(&mut harness, 4);
    locked::quick(&mut harness, "notifier.new");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    typed(&mut harness, "f64");
    let title = harness.query_all_by_label_contains("The type of notifier.new").next().expect("CONTROL: the list of types is open").rect();
    assert!(holds(&harness, "f64"), "CONTROL: the field of the list holds what is typed");
    question_comes(&mut harness, files);
    assert_files(&harness, files, "CONTROL: nothing is written before the click");
    // The list is 260 wide, and its rows at most 280 high under its title and its field: more than it takes.
    let list = egui::Rect::from_min_size(title.min - egui::vec2(20.0, 20.0), egui::vec2(320.0, 420.0));
    answer(&mut harness, list);
    assert_files(&harness, files, "DEFECT: the click that answers the question inserted the node");
}

/// The picker of "Colour" in the view `Block`, open on the colour of the mask, `#B45309`, whose red is typed as 10, `0A`.
#[test]
fn the_answer_to_a_question_writes_no_colour() {
    let mut harness = block_harness();
    let files: Files<'_> = &[("/p/psu/set.lcf", Some(SET))];
    // The swatch, 36 wide, is just before the text of its colour.
    let swatch = harness.query_by_label_contains("#B45309").expect("CONTROL: the colour of the mask").rect().left_center() - egui::vec2(24.0, 0.0);
    click_at(&mut harness, swatch, Modifiers::NONE);
    assert!(harness.query_by_label("Done").is_some(), "CONTROL: the picker is open");
    let red = with_role(&harness, "R", Role::SpinButton).expect("CONTROL: the red of the picker").rect();
    click_at(&mut harness, red.center(), Modifiers::NONE);
    typed(&mut harness, "10");
    assert!(holds(&harness, "10") && says(&harness, "#0A"), "CONTROL: the picker shows the colour changed");
    question_comes(&mut harness, files);
    assert!(harness.query_by_label("Done").is_some(), "CONTROL: the picker is open behind the question");
    assert_files(&harness, files, "CONTROL: nothing is written before the click");
    let left = harness.get_by_label("Done").rect().left().min(red.left()).min(swatch.x);
    answer(&mut harness, egui::Rect::everything_right_of(left - 40.0));
    assert_files(&harness, files, "DEFECT: the click that answers the question wrote the colour");
}

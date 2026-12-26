//! A list open over the canvas while the question of an agent comes up over it: Enter chooses nothing in the list, and the
//! file keeps the text that it had before Enter.

use labcraft_ide::agents::{Asks, Question};

use super::*;

fn says(harness: &Harness<'_, State>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

fn typed(harness: &mut Harness<'_, State>, text: &str) {
    harness.input_mut().events.push(egui::Event::Text(text.to_owned()));
    steps(harness, 2);
}

/// Quick insertion on `a`, `core.abs` the line chosen.
fn quick_insertion(harness: &mut Harness<'_, State>) {
    let (on_a, _) = canvas_element(harness, "a, core.mul");
    click_at(harness, on_a, Modifiers::NONE);
    harness.key_press(Key::Space);
    steps(harness, 3);
    typed(harness, "abs");
}

/// The list of the units of a `core.with_unit` just inserted, `V` the line chosen.
fn units(harness: &mut Harness<'_, State>) {
    let (on_a, _) = canvas_element(harness, "a, core.mul");
    click_at(harness, on_a + egui::vec2(40.0, 200.0), Modifiers::NONE);
    harness.key_press(Key::Space);
    steps(harness, 3);
    type_then_enter(harness, "with_unit");
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 10);
    typed(harness, "V");
}

/// A list: its name in the messages, what opens it, and what only it shows.
type List = (&'static str, fn(&mut Harness<'_, State>), &'static str);

const LISTS: [List; 2] = [("quick insertion", quick_insertion, "core.abs"), ("the list of the units", units, "The unit of")];

/// What a case saw.
#[derive(Default)]
struct Seen {
    /// The list was open before the question came.
    opened: bool,
    /// The question was over it.
    asked: bool,
    /// The text of the file before Enter, and after.
    before: String,
    after: String,
}

/// Opens a list, lets a question come up over it for `frames` frames, then presses Enter.
fn enter_behind(open: fn(&mut Harness<'_, State>), shows: &str, frames: usize) -> Seen {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    open(&mut harness);
    let opened = says(&harness, shows);
    let question = Question {
        id: 1,
        client: "Claude Code".to_owned(),
        signed: "Claude Code".to_owned(),
        project: "/p".to_owned(),
        asks: Asks::Connect,
        seconds_left: 58,
    };
    harness.state_mut().ide.set_agent_questions(vec![question]);
    steps(&mut harness, frames);
    let before = text_of(&harness, "/p/main.lcf");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    // Looked for after Enter: egui draws a new area unseen in its first frame, to measure it.
    let asked = says(&harness, "Claude Code wants to connect");
    Seen { opened, asked, before, after: text_of(&harness, "/p/main.lcf") }
}

/// Enter in the frame after the question comes, when the list has the keyboard still, and three frames later.
#[test]
fn enter_behind_a_question_chooses_nothing_in_a_list() {
    let mut cases = Vec::new();
    for (list, open, shows) in LISTS {
        for frames in [1, 4] {
            // A case that stops counts as one whose list did not open, and the others still run.
            let seen = std::panic::catch_unwind(|| enter_behind(open, shows, frames)).unwrap_or_default();
            cases.push((format!("{list}, {frames} after"), seen));
        }
    }
    let mut said: Vec<String> = cases
        .iter()
        .map(|(case, seen)| {
            format!("{case}: the list opened: {}, the question showed: {}, the file changed: {}", seen.opened, seen.asked, seen.before != seen.after)
        })
        .collect();
    let wrote = cases.iter().find(|(_, seen)| seen.before != seen.after);
    said.extend(wrote.map(|(case, seen)| format!("first, {case}: expected {:?}, the file holds {:?}", seen.before, seen.after)));
    let said = said.join("\n");
    assert!(cases.iter().all(|(_, seen)| seen.opened && seen.asked), "A CONTROL FAILED, which says nothing of Enter:\n{said}");
    assert!(wrote.is_none(), "Enter wrote from a list behind the question:\n{said}");
}

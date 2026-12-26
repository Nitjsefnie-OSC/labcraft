//! A text field of the panel behind a dialog (ide.md 2, "Dialogs"): the rule of `kit_shell::behind`, which `panel` does not
//! depend on (architecture 13.1). A dialog that takes the keyboard from the field ends no edit: the field keeps its text, and
//! has the keyboard again once the dialog is closed, its cursor and its selection as they were. A widget in front that takes
//! the keyboard ends the edit: the search of the command palette at once, that of a list opened in front of the dialog once the
//! dialog is closed.

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Direction, Id, Layout, Rect, Response, TextEdit, Ui, UiBuilder};

/// Whether no dialog, nor the command palette, is in front of what `ui` draws, which egui tells from the frame after the
/// dialog comes.
pub(crate) fn in_front(ui: &Ui) -> bool {
    ui.memory(|memory| memory.allows_interaction(ui.layer_id()))
}

/// Whether a widget over what `ui` draws has the keyboard once a dialog is closed, as the search of a list opened in front of the
/// dialog: the field that the dialog shut out leaves it there, and its edit ends.
fn taken(ui: &Ui) -> bool {
    let taker = ui.memory(|memory| memory.focused()).and_then(|id| ui.ctx().read_response(id));
    taker.is_some_and(|taker| taker.layer_id != ui.layer_id())
}

/// What a text edit keeps while a dialog is in front of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Behind {
    /// A dialog took the keyboard: the edit goes on without it.
    shut_out: bool,
    /// The cursor and the selection when the field last had the keyboard: egui drops the selection of a text edit that has
    /// no keyboard.
    range: Option<CCursorRange>,
}

impl Behind {
    /// Whether the edit of the field `id` goes on without the keyboard: the field had it until the frame in which a dialog in
    /// front took it. The search of the command palette takes the keyboard in the frame where the palette opens, before the
    /// palette is in front: the field has lost it by then.
    pub(crate) fn shut_out(&mut self, ui: &Ui, id: Id) -> bool {
        self.shut_out |= !in_front(ui) && ui.memory(|memory| memory.had_focus_last_frame(id) && !memory.has_focus(id));
        self.shut_out
    }

    /// Selects all of `text` in the field `id`, for the next time it is shown.
    pub(crate) fn select_all(&mut self, ui: &Ui, id: Id, text: &str) {
        self.select(ui, id, CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count())));
    }

    fn select(&mut self, ui: &Ui, id: Id, range: CCursorRange) {
        self.range = Some(range);
        let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
        state.cursor.set_char_range(self.range);
        state.store(ui.ctx(), id);
    }

    /// Puts `edit` at `at`, as `Ui::put` does: its response, and whether its edit ends, since it lost the keyboard, and not to
    /// a dialog, or since a widget over it has the keyboard once the dialog is closed.
    pub(crate) fn put(&mut self, ui: &mut Ui, at: Rect, edit: TextEdit<'_>) -> (Response, bool) {
        let keys = edit.get_event_filter();
        let place = UiBuilder::new().max_rect(at).layout(Layout::centered_and_justified(Direction::TopDown));
        let output = ui.scope_builder(place, |ui| edit.show(ui)).inner;
        let field = output.response.response;
        self.range = output.cursor_range.or(self.range);
        if self.shut_out(ui, field.id) && in_front(ui) {
            self.shut_out = false;
            if taken(ui) {
                return (field, true);
            }
            if let Some(range) = self.range {
                self.select(ui, field.id, range);
            }
            // With its keys at once: an arrow or Escape pressed on the next frame is the field's.
            ui.memory_mut(|memory| memory.request_focus_with_filter(field.id, keys));
        }
        let left = field.lost_focus() && !self.shut_out;
        (field, left)
    }
}

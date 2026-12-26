//! A text field behind a dialog (ide.md 2, "Dialogs"). A dialog can come up by itself, and egui takes the keyboard from every
//! field behind it: that ends no edit. The field keeps its text, and has the keyboard again once the dialog is closed, its
//! cursor and its selection as they were. A widget in front that takes the keyboard, as the search of the command palette
//! does, ends the edit as a click elsewhere does.

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::{TextEditOutput, TextEditState};

/// The keys that a text edit keeps while it has the keyboard, kept from the frame that gives it back: an arrow pressed on the
/// next frame does not move the keyboard to another widget.
const KEYS: egui::EventFilter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, tab: false, escape: false };

/// Whether no dialog, nor the command palette, is in front of what `ui` draws, which egui tells from the frame after the
/// dialog comes.
pub(crate) fn in_front(ui: &egui::Ui) -> bool {
    ui.memory(|memory| memory.allows_interaction(ui.layer_id()))
}

/// Whether the field `id`, just drawn in `ui`, had the keyboard until this frame, in which a dialog in front of it took it. The
/// search of the command palette takes the keyboard in the frame where the palette opens, before the palette is in front:
/// the field has lost it by then.
pub fn shut_out(ui: &egui::Ui, id: egui::Id) -> bool {
    !in_front(ui) && ui.memory(|memory| memory.had_focus_last_frame(id) && !memory.has_focus(id))
}

/// Gives the keyboard back to the field `id`, for the next time it is drawn.
pub fn give_back(ui: &egui::Ui, id: egui::Id) {
    ui.memory_mut(|memory| memory.request_focus_with_filter(id, KEYS));
}

/// What a text edit keeps while a dialog is in front of it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Behind {
    shut_out: bool,
    /// The cursor and the selection when the field last had the keyboard: egui drops the selection of a text edit that has
    /// no keyboard.
    range: Option<CCursorRange>,
}

impl Behind {
    /// Whether a dialog shut the field out: its edit goes on without the keyboard.
    pub fn is_shut_out(&self) -> bool {
        self.shut_out
    }

    /// Selects all of `text` in the field `id`, for the next time it is drawn.
    pub fn select_all(&mut self, ui: &egui::Ui, id: egui::Id, text: &str) {
        self.select(ui, id, CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count())));
    }

    fn select(&mut self, ui: &egui::Ui, id: egui::Id, range: CCursorRange) {
        self.range = Some(range);
        let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
        state.cursor.set_char_range(self.range);
        state.store(ui.ctx(), id);
    }

    /// Follows the text edit just drawn in `ui`, `output` what it gave. Whether its edit ends: it lost the keyboard, and not
    /// to a dialog.
    pub fn follow(&mut self, ui: &egui::Ui, output: &TextEditOutput) -> bool {
        let field = &output.response.response;
        self.range = output.cursor_range.or(self.range);
        self.shut_out |= shut_out(ui, field.id);
        if self.shut_out && in_front(ui) {
            self.shut_out = false;
            if let Some(range) = self.range {
                self.select(ui, field.id, range);
            }
            give_back(ui, field.id);
        }
        field.lost_focus() && !self.shut_out
    }
}

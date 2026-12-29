//! A dialog: the edges of its controls, and its room and that of its last row: it stays in its window, which may be as narrow
//! as a column (ide.md 9).

use crate::theme::Tokens;

/// The room kept between a dialog and the edges of its window, its margins included.
const AROUND: f32 = 32.0;

/// The width of a dialog that is `most` wide where the window has the room.
pub fn width(ctx: &egui::Context, most: f32) -> f32 {
    most.min(ctx.content_rect().width() - AROUND).max(0.0)
}

/// Shows `modal` with what `add` puts in it, its controls with [`edges`].
pub fn show<T>(ctx: &egui::Context, modal: egui::Modal, add: impl FnOnce(&mut egui::Ui) -> T) -> egui::ModalResponse<T> {
    modal.show(ctx, |ui| {
        edges(ui);
        add(ui)
    })
}

/// The controls drawn next in `ui`, which has the ground of a dialog, get an edge that is seen on it ([`Tokens::edge`]).
pub fn edges(ui: &mut egui::Ui) {
    let edge = Tokens::of(ui.ctx()).edge;
    let widgets = &mut ui.visuals_mut().widgets;
    for state in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.open] {
        state.bg_stroke.color = edge;
    }
}

/// Under this width, what a dialog has side by side goes one under the other.
const NARROW: f32 = 400.0;

/// Whether the dialog that `ui` draws is in a window as narrow as a column.
pub fn is_narrow(ui: &egui::Ui) -> bool {
    ui.available_width() < NARROW
}

/// A side of the last row of a dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Start,
    End,
}

/// The last row of a dialog: `add` puts the buttons of each side, those of the end with the main one first, which is the last
/// of the row. In a narrow window each has a line, the main one first.
pub fn buttons(ui: &mut egui::Ui, mut add: impl FnMut(&mut egui::Ui, Side)) {
    if is_narrow(ui) {
        ui.vertical(|ui| {
            add(ui, Side::End);
            add(ui, Side::Start);
        });
        return;
    }
    ui.horizontal(|ui| {
        add(ui, Side::Start);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| add(ui, Side::End));
    });
}

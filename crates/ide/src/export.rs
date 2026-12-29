//! The dialog `Export the diagram` (ide.md 2): the format and the theme of the picture, and whether it shows every arm and the values of
//! the last run. The app then asks where the file goes, and the session writes it.

use egui::RichText;
use kit_shell::dialog::{Side, buttons, width};
use labcraft_engine::view::export::{Export, Format, PNG_SCALE};
use serde_json::Value;

/// What the last export asked for, and the next one starts with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Last {
    pub format: Format,
    pub dark: bool,
}

/// The dialog, open on a function or not.
#[derive(Debug, Default)]
pub struct Dialog {
    function: Option<String>,
    /// The canvas shows the values of a run over the function.
    has_values: bool,
    values: bool,
    every_arm: bool,
}

impl Dialog {
    pub fn open(&mut self, function: &str, has_values: bool) {
        *self = Dialog { function: Some(function.to_owned()), has_values, values: has_values, every_arm: true };
    }

    /// Shows the dialog while it is open: the function to export, and how, once the user asks. `last`: the format and the theme, kept for
    /// the next one.
    pub fn show(&mut self, ctx: &egui::Context, last: &mut Last) -> Option<(String, Export)> {
        let function = self.function.clone()?;
        let (mut asked, mut close) = (false, false);
        let modal = kit_shell::dialog::show(ctx, egui::Modal::new(egui::Id::unique("ide-export")), |ui| {
            ui.set_width(width(ctx, 420.0));
            ui.label(RichText::new("Export the diagram").strong().size(16.0));
            ui.label(RichText::new(format!("The whole of `{function}`.")).weak());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Format");
                ui.radio_value(&mut last.format, Format::Png, "PNG");
                ui.radio_value(&mut last.format, Format::Svg, "SVG");
            });
            ui.horizontal(|ui| {
                ui.label("Theme");
                ui.radio_value(&mut last.dark, false, "Light");
                ui.radio_value(&mut last.dark, true, "Dark");
            });
            ui.checkbox(&mut self.every_arm, "Every arm").on_hover_text("Without it, each structure has its tabs and the arm that the canvas shows");
            ui.add_enabled(self.has_values, egui::Checkbox::new(&mut self.values, "Values of the last run"))
                .on_disabled_hover_text("The diagram shows no values of a run now");
            ui.add_space(6.0);
            buttons(ui, |ui, side| match side {
                Side::Start => close = ui.button("Cancel").clicked(),
                Side::End => asked = ui.button("Export…").clicked(),
            });
        });
        if asked || close || modal.should_close() {
            self.function = None;
        }
        asked.then_some((function, Export { format: last.format, dark: last.dark, values: self.values, tabs: !self.every_arm }))
    }
}

/// What the status bar says of a picture written: where it is, and the scale of one that would be too large at two pixels for a unit.
pub fn said(result: &Value) -> Option<String> {
    let path = result.get("written")?.as_str()?;
    Some(match result.get("scale").and_then(Value::as_f64) {
        Some(scale) if scale < PNG_SCALE => {
            format!("Exported to `{path}`, at {scale:.2} pixels for a unit instead of {PNG_SCALE}: the diagram is too large for more")
        }
        _ => format!("Exported to `{path}`"),
    })
}

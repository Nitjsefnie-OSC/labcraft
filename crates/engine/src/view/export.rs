//! `diagram.export` (`docs/commands.md`, 6.5): the picture of a function as the window draws it, with the settings of the
//! reader, in a file of its own. The whole function, every arm of its structures drawn or the arms that the window shows, in one
//! theme.

use std::collections::HashMap;
use std::io::Read as _;
use std::path::Path;

use labcraft_diagram::{Choice, DiagramLimits, SCHEMA, ViewState, style, svg_of_values};
use labcraft_types::Report;
use serde_json::{Value, json};

use crate::drawings;
use crate::error::CommandError;
use crate::files::{refuse_case_twin, unwritable};
use crate::params::Params;
use crate::paths::{self, Wanted};
use crate::session::Session;

/// The form of the file of a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    Png,
    Svg,
}

impl Format {
    /// The extension of its files, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Svg => "svg",
        }
    }
}

/// The pixels for a unit of a PNG, but one that would be too large.
pub const PNG_SCALE: f64 = 2.0;

/// A PNG drawn, with its pixels for a unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Png {
    pub bytes: Vec<u8>,
    pub scale: f64,
}

/// Draws a PNG from an SVG with its colours as values. The PNG holds a text chunk, [`SCHEMA_KEY`] with the schema of the SVG.
pub type ToPng = fn(&str) -> Result<Png, String>;

/// What names the schema of a picture: an attribute of an SVG, the keyword of a text chunk of a PNG.
pub const SCHEMA_KEY: &str = "data-schema";

/// How a picture is drawn: its format, its theme, the values of the run that the window shows, and its arms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Export {
    pub format: Format,
    pub dark: bool,
    pub values: bool,
    /// The structures in tabs, each with the arm that the window shows, not every arm.
    pub tabs: bool,
}

/// `diagram.export`: into a file of the project.
pub(crate) fn command(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let (path, shown, exists) = paths::in_project(session.workspace(), session.root(), params.text("path")?, "path", Wanted::Picture)?;
    if exists {
        // No step of the history gives back a file replaced.
        if !is_an_export(session, &path) {
            return Err(CommandError::of(
                "path.exists",
                "path",
                format!("`{shown}` exists already, and is no diagram of LabCraft: choose another name"),
            ));
        }
    } else {
        refuse_case_twin(session, &path, &shown, "path", None)?;
    }
    let format = if path.extension().is_some_and(|extension| extension == "png") { Format::Png } else { Format::Svg };
    let export =
        Export { format, dark: params.str("theme") == Some("dark"), values: params.bool("values"), tabs: params.str("arms") == Some("tabs") };
    let function = params.text("function")?.to_owned();
    export_at(session, &function, &path, &shown, export)
}

/// Whether the file at `path` starts as the picture of a diagram does, with its schema.
fn is_an_export(session: &Session, path: &Path) -> bool {
    const START: u64 = 1024;
    let mut start = Vec::new();
    let read = session.workspace().open(path, 0).and_then(|file| file.take(START).read_to_end(&mut start));
    let start = String::from_utf8_lossy(&start);
    read.is_ok() && [format!("{SCHEMA_KEY}=\"{SCHEMA}\""), format!("{SCHEMA_KEY}\0{SCHEMA}")].iter().any(|schema| start.contains(schema))
}

/// The picture of `function` in the file at `path`, whole or not at all: one that the save dialog of the window chose
/// anywhere on the disk, which a command cannot name (commands.md 2).
pub(crate) fn export_at(session: &mut Session, function: &str, path: &Path, shown: &str, export: Export) -> Result<Value, CommandError> {
    super::read_again_if_stale(session);
    super::open_library_of(session, &super::Opened::Function(function.to_owned()));
    let svg = svg_of(session, function, export)?;
    let (bytes, scale) = match export.format {
        Format::Svg => (svg.into_bytes(), None),
        Format::Png => {
            let to_png = session.to_png.ok_or_else(|| CommandError::of("params.invalid", "path", "this viewer draws no PNG: give a `.svg`"))?;
            let png = to_png(&svg).map_err(|why| CommandError::of("file.unwritable", "path", format!("`{shown}` cannot be drawn: {why}")))?;
            (png.bytes, Some(png.scale))
        }
    };
    let write = || {
        if let Some(folder) = path.parent() {
            session.workspace().create_folders(folder)?;
        }
        session.workspace().write(path, &bytes)
    };
    write().map_err(|error| unwritable("path", shown, &error))?;
    Ok(match scale {
        Some(scale) => json!({ "written": shown, "scale": scale }),
        None => json!({ "written": shown }),
    })
}

fn svg_of(session: &Session, name: &str, export: Export) -> Result<String, CommandError> {
    let view = &session.view;
    super::known(view, name)?;
    let file = super::file_of(view, name);
    let not_drawn = |why: &str| CommandError::of("params.invalid", "function", format!("`{name}` has no drawing to export: {why}"));
    let loaded = view.loaded_of(&file).ok_or_else(|| not_drawn("its file is not read"))?;
    let function = loaded.functions.iter().find(|function| function.shown == file).ok_or_else(|| not_drawn("its file is not read"))?;
    let (seen, values) = view.state_of(&file);
    let window = view.which_shows(name).and_then(|which| view.window(&which));
    // The state of an export, with what the settings change of it; in tabs, a structure that the reader unfolded stays unfolded.
    let state = ViewState {
        standard_everywhere: seen.standard_everywhere,
        standard: seen.standard,
        appearance: seen.appearance,
        tabs: export.tabs,
        unfolded: seen.unfolded,
        ..ViewState::default()
    };
    style::scope(&values, || {
        let files = drawings::files_of(loaded.checked.as_ref());
        let mut added = Report::new(usize::MAX);
        let keeping = loaded.report.keeping_from_drawing(&function.shown);
        let limits = DiagramLimits::default();
        let (drawing, _, codes) =
            drawings::drawing_apart(function, loaded.checked.as_ref(), &files, &loaded.names, &state, &limits, keeping, &mut added);
        if drawing.is_none() {
            let codes: Vec<&str> = codes.iter().map(|code| code.as_str()).collect();
            return Err(not_drawn(&format!("it does not draw now ({})", codes.join(", "))));
        }
        let mut report = loaded.report.clone();
        report.merge(added);
        let picture = drawings::picture(function, drawing, &report);
        let overlay = if export.values {
            let Some((trace, judged)) = window.and_then(|window| window.traced.kept.as_ref()) else {
                return Err(CommandError::of("params.invalid", "values", format!("no window shows the values of a run of `{name}`")));
            };
            let choice = Choice { iterations: view.views.get(&file).map(|of| of.iterations.clone()).unwrap_or_default() };
            Some(labcraft_diagram::values_in_picture(&picture, trace, judged, &choice))
        } else {
            None
        };
        // Those picked and those that the run took; those picked, for a function that no window shows.
        let arms = window.map(|window| &window.shown.arms).or_else(|| view.views.get(&file).map(|of| &of.arms));
        Ok(svg_of_values(&picture, overlay.as_ref(), arms.unwrap_or(&HashMap::new()), export.dark))
    })
}

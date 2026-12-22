//! No command writes a body whose lines wait for one another when the text before had none (spec 5.2). Such a body has no
//! canonical order, so `run` cannot order it either, and `check` says nothing when only a unit or a category closes the
//! cycle. A command that refuses a wire looks for a cycle through that wire; here the text that the command would write is
//! asked, whatever closed the cycle.

use labcraft_format::{canonical_orders, read};
use labcraft_graph::Decl;
use labcraft_types::{Interner, Limits};

use crate::{EditError, Edited, Files, scope};

/// `wire.cycle` when a text of `edited` has a body in a cycle and that file had none before, a new file included. It is about
/// what the command writes, so it names no parameter. A text that was in a cycle already is still edited, to be repaired.
pub(crate) fn refuse(files: &Files, edited: Edited, limits: &Limits) -> Result<Edited, EditError> {
    for (path, text) in &edited.texts {
        let Some(line) = waiting(text, limits) else { continue };
        if files.get(path).is_some_and(|before| waiting(before, limits).is_some()) {
            continue;
        }
        return Err(EditError::new(
            "wire.cycle",
            format!(
                "{line} would wait for itself, through other lines: a line waits for each name it reads, that of a unit or a category too (spec 5.2)"
            ),
        ));
    }
    Ok(edited)
}

/// The first line of a cycle of the function that `text` holds, as a message names it. None when there is no cycle, no
/// function, or a text that does not read, which is not to be said here.
fn waiting(text: &str, limits: &Limits) -> Option<String> {
    let mut names = Interner::new();
    let file = read(text.as_bytes(), &mut names, limits).file?;
    let Decl::Function(function) = &file.decl else { return None };
    let line = canonical_orders(&function.body, &function.signature, &names).cycle(&function.body)?;
    let label = || line.label.map(|label| format!("`#{}`", crate::cut(names.resolve(label.name))));
    Some(scope::line_name(line).map(|name| format!("`{}`", crate::cut(names.resolve(name)))).or_else(label).unwrap_or_else(|| "a line".to_owned()))
}

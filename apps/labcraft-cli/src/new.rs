//! `labcraft-cli new` (`docs/cli.md`, section 11): a folder with the `main.lcf` that `New project` of the IDE writes, and
//! never over a program that is there.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write as _};
use std::path::Path;
use std::process::ExitCode;

use labcraft_engine::{CommandError, NEW_MAIN};
use labcraft_types::printed::push_line;
use serde::Serialize;
use serde_json::Value;

use crate::args::NewOptions;
use crate::disk::Disk;
use crate::output;
use crate::walk::io_text;

/// The document of `--json`.
#[derive(Serialize)]
struct Document {
    schema: &'static str,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
}

/// A folder that is wrong usage: a file, as for `check`, and one that is no project, as for `mcp` (`docs/mcp.md`, 1).
pub fn refuse_a_wrong_folder(options: &NewOptions) -> Result<(), String> {
    let folder = &options.folder;
    if folder.as_os_str().is_empty() {
        return Err("`new` takes a folder, and its name is empty".to_owned());
    }
    if fs::metadata(folder).is_ok_and(|metadata| !metadata.is_dir()) {
        return Err(format!("`{}` is a file, and `new` takes a folder", folder.display()));
    }
    match crate::mcp::too_wide_folder(folder) {
        Some(why) => Err(format!("`{}` {why}: a project has a folder of its own", folder.display())),
        None => Ok(()),
    }
}

pub fn run(options: &NewOptions) -> ExitCode {
    let made = make(&options.folder);
    let code = if made.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    if options.json {
        let schema = "labcraft-new/1";
        output::write_json(&match made {
            Ok(file) => Document { schema, status: "ok", file: Some(file), error: None },
            Err(error) => Document { schema, status: "error", file: None, error: error.to_json().get_mut("error").map(Value::take) },
        });
    } else {
        output::write_text(&text(&options.folder, &made));
    }
    code
}

/// Makes the project, and says where its `main.lcf` is as a report shows a path. After an error nothing was written.
fn make(folder: &Path) -> Result<String, CommandError> {
    let (name, text) = NEW_MAIN;
    let path = folder.join(name);
    let holds = |name: &str| CommandError::of("path.exists", "folder", format!("{} holds {name} already: nothing was written", folder.display()));
    let invalid = |path: &Path, error: &io::Error| {
        CommandError::of("path.invalid", "folder", format!("{}: {}: nothing was written", path.display(), io_text(error)))
    };
    if let Some(program) = program_in(folder).map_err(|error| invalid(folder, &error))? {
        return Err(holds(&program));
    }
    fs::create_dir_all(folder).map_err(|error| invalid(folder, &error))?;
    // It fails when the file is there, whoever wrote it since the folder was read.
    let mut file = fs::File::create_new(&path).map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => holds(name),
        _ => invalid(&path, &error),
    })?;
    let written = file.write_all(text.as_bytes());
    drop(file);
    if let Err(error) = written {
        let _ = fs::remove_file(&path);
        return Err(invalid(&path, &error));
    }
    let current = std::env::current_dir().and_then(fs::canonicalize).ok();
    Ok(labcraft_engine::walk::shown_of(&Disk, &path, fs::canonicalize(&path).ok().as_deref(), current.as_deref()))
}

/// The first program directly in the folder, by name: with one, it is a project or a library already.
fn program_in(folder: &Path) -> io::Result<Option<String>> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        entries => entries?,
    };
    let mut first: Option<String> = None;
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let is_program = matches!(Path::new(&name).extension().and_then(OsStr::to_str), Some("lcf" | "lct"));
        if is_program && !entry.file_type()?.is_dir() {
            let name = name.to_string_lossy().into_owned();
            first = Some(first.map_or(name.clone(), |first| first.min(name)));
        }
    }
    Ok(first)
}

fn text(folder: &Path, made: &Result<String, CommandError>) -> String {
    let mut out = String::new();
    match made {
        Ok(file) => {
            let folder = argument(&folder.to_string_lossy());
            push_line(&mut out, &format!("created {file}"));
            out.push('\n');
            push_line(&mut out, &format!("Check it: labcraft-cli check {folder}"));
            push_line(&mut out, &format!("Open it:  labcraft {folder}"));
        }
        Err(error) => push_line(&mut out, &format!("error[{}]: {}", error.code, error.message)),
    }
    out
}

/// A folder as an argument to paste in a shell: between quotes when it holds more than letters, digits and what is in most paths.
fn argument(folder: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | ':') || (cfg!(windows) && c == '\\');
    let quoted = if folder.chars().all(plain) {
        folder.to_owned()
    } else if cfg!(windows) {
        format!("\"{folder}\"")
    } else {
        format!("'{}'", folder.replace('\'', r"'\''"))
    };
    if folder.starts_with('-') { format!("-- {quoted}") } else { quoted }
}

#[cfg(test)]
mod tests {
    use super::argument;

    #[test]
    fn a_folder_is_quoted_when_a_shell_would_split_it() {
        assert_eq!(argument("bench/gauge_2.1"), "bench/gauge_2.1");
        assert_eq!(argument("banc-d-été"), "banc-d-été");
        assert_eq!(argument("-odd"), "-- -odd");
        assert_eq!(argument("my gauge"), if cfg!(windows) { "\"my gauge\"" } else { "'my gauge'" });
        #[cfg(unix)]
        assert_eq!(argument("banc d'essai"), r"'banc d'\''essai'");
    }
}

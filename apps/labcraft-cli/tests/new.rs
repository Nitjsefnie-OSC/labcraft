//! `labcraft-cli new` as a user runs it (`docs/cli.md`, section 11).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// What `New project` of the IDE writes (`docs/ide.md`, section 10), in canonical form (spec 5.2).
const MAIN: &str = "labcraft 1\n\nfn main() -> () {}\n";

/// A folder of its own for a test, removed at its end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("new-{name}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    fn file(self, relative: &str, text: &str) -> Self {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
        self
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_labcraft-cli"));
        command.current_dir(&self.0).args(args);
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().expect("the program starts")
    }

    /// Every file and folder under it, a file with its text.
    fn all(&self) -> BTreeMap<PathBuf, Option<String>> {
        fn add(folder: &Path, all: &mut BTreeMap<PathBuf, Option<String>>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    all.insert(path.clone(), None);
                    add(&path, all);
                } else {
                    all.insert(path.clone(), Some(fs::read_to_string(&path).unwrap()));
                }
            }
        }
        let mut all = BTreeMap::new();
        add(&self.0, &mut all);
        all
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

/// The blocks of section 11 of `docs/cli.md`.
fn blocks(language: &str) -> Vec<String> {
    let document = include_str!("../../../docs/cli.md").replace("\r\n", "\n");
    let section = document.split("\n## 11. ").nth(1).unwrap().split("\n## ").next().unwrap().to_owned();
    let begin = format!("```{language}\n");
    section.split(&begin).skip(1).map(|rest| rest.split("```").next().unwrap().to_owned()).collect()
}

#[test]
fn a_new_folder_gets_a_project_that_checks_and_is_canonical() {
    let at = Folder::new("folder");
    let output = at.run(&["new", "gauge"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(output.stderr.is_empty());
    let expected = BTreeMap::from([(at.0.join("gauge"), None), (at.0.join("gauge/main.lcf"), Some(MAIN.to_owned()))]);
    assert_eq!(at.all(), expected);
    assert_eq!(at.run(&["check", "--deny-warnings", "gauge"]).status.code(), Some(0));
    assert_eq!(at.run(&["fmt", "--check", "gauge"]).status.code(), Some(0));
}

#[test]
fn the_outputs_are_those_of_the_documentation() {
    let at = Folder::new("documentation");
    let texts = blocks("text");
    let documents: Vec<Value> = blocks("json").iter().map(|text| serde_json::from_str(text).unwrap()).collect();
    let [_, made, refused] = texts.as_slice() else { panic!("{texts:?}") };
    let [made_json, refused_json] = documents.as_slice() else { panic!("{documents:?}") };
    let json = |code: i32| -> Value {
        let output = at.run(&["new", "--json", "gauge"]);
        assert_eq!(output.status.code(), Some(code), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    };
    assert_eq!(&stdout(&at.run(&["new", "gauge"])), made);
    assert_eq!(&stdout(&at.run(&["new", "gauge"])), refused);
    assert_eq!(&json(1), refused_json);
    fs::remove_dir_all(at.0.join("gauge")).unwrap();
    assert_eq!(&json(0), made_json);
}

#[test]
fn a_folder_with_no_program_directly_in_it_keeps_what_it_holds() {
    for (name, held) in [("empty", None), ("readme", Some("README.md")), ("library-below", Some("libs/dmm/open.lcf"))] {
        let mut at = Folder::new(name);
        if let Some(held) = held {
            at = at.file(held, "kept\n");
        }
        let mut expected = at.all();
        expected.insert(at.0.join("main.lcf"), Some(MAIN.to_owned()));
        let output = at.run(&["new", "."]);
        assert_eq!(output.status.code(), Some(0), "{name}: {output:?}");
        assert!(stdout(&output).starts_with("created main.lcf\n"), "{name}: {output:?}");
        assert_eq!(at.all(), expected, "{name}");
    }
}

#[test]
fn a_folder_with_a_program_is_refused_and_nothing_is_written() {
    for (name, held) in [("main", "gauge/main.lcf"), ("function", "gauge/read.lcf"), ("type", "gauge/Range.lct")] {
        let at = Folder::new(name).file(held, "kept\n");
        let before = at.all();
        let output = at.run(&["new", "gauge"]);
        assert_eq!(output.status.code(), Some(1), "{name}: {output:?}");
        let program = held.strip_prefix("gauge/").unwrap();
        assert_eq!(stdout(&output), format!("error[path.exists]: gauge holds {program} already: nothing was written\n"));
        assert_eq!(at.all(), before, "{name}");
    }
}

#[test]
fn a_folder_that_cannot_be_made_is_refused_and_nothing_is_written() {
    let at = Folder::new("under-a-file").file("notes", "kept\n");
    let before = at.all();
    let output = at.run(&["new", "--json", "notes/gauge"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let document: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!((document["status"].as_str(), document["error"]["code"].as_str()), (Some("error"), Some("path.invalid")), "{document}");
    assert_eq!(at.all(), before);
}

#[test]
fn wrong_usage_writes_nothing() {
    let at = Folder::new("usage").file("notes", "kept\n").file("home/bench/README.md", "kept\n");
    let before = at.all();
    let refused = |args: &[&str], why: &str| {
        let output = at.command(args).env("HOME", at.0.join("home/bench")).env("USERPROFILE", at.0.join("home/bench")).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(why), "{args:?}: {output:?}");
        assert_eq!(at.all(), before, "{args:?}");
    };
    refused(&["new"], "no path given");
    refused(&["new", "gauge", "other"], "`new` takes one folder");
    refused(&["new", "--force", "gauge"], "unknown option `--force`");
    refused(&["new", "notes"], "`notes` is a file");
    refused(&["new", "home/bench"], "is the home folder");
    refused(&["new", "home"], "holds the home folder");
    refused(&["new", if cfg!(windows) { "C:\\" } else { "/" }], "is the root of a drive");
}

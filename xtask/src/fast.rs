//! `cargo xtask fast`: the lint and the tests of the crates that a branch changes, to run once before a push
//! (`docs/architecture.md`, section 7).

use std::path::Path;

use serde_json::Value;

use crate::{USAGE, ask, cargo_of, changed_files, lint, lint_documents, metadata, nextest_installed, root, run_on};

/// The parts of `ci` that `fast` leaves out.
const NOT_RUN: &str = "the tests of the crates that depend on those that changed, `stack`, `bounds` and `wasm`";

/// A crate of the workspace.
#[derive(Debug)]
struct Package {
    name: String,
    /// Its folder from the root, with `/`, as git writes the path of a file.
    folder: String,
    /// Whether cargo runs its doctests; asked of crates that have none alone, `cargo test --doc` fails.
    doctests: bool,
}

/// What a branch asks of `fast`.
struct Plan<'a> {
    crates: Vec<&'a Package>,
    /// The files that are code and that no crate owns.
    unowned: Vec<&'a str>,
}

/// `fast`, and with `--list` what it would do, without doing it.
pub fn run(flags: &[String]) -> Result<(), String> {
    let list = match flags {
        [] => false,
        [one] if one == "--list" => true,
        _ => return Err(format!("fast takes nothing, or `--list`, not `{}`\n\n{USAGE}", flags.join(" "))),
    };
    // A file that moves to another crate changes both.
    let files = changed_files(&["--no-renames"]).map_err(|why| format!("fast: {why}"))?;
    println!("fast: {} file(s) changed against origin/main and uncommitted", files.len());
    files.iter().for_each(|file| println!("  {file}"));
    // The script takes no file for the question of what the last commit changes.
    let (said, code) = if files.is_empty() { (String::new(), Ok(true)) } else { ask(&root().join(".github/scripts/code-changed.sh"), &files) };
    match code {
        Ok(false) => {
            println!("fast: the branch changes only prose: the lint of the documents alone, as `ci --changed` runs it");
            if list {
                println!("$ cargo xtask ci --changed");
                return Ok(());
            }
            return lint_documents();
        }
        Ok(true) => {}
        Err(why) => println!("fast: {why}: every file counts as code"),
    }
    let packages = packages(&metadata(false)?)?;
    let prose: Vec<&str> = said.lines().filter_map(|line| line.strip_prefix("prose: ")).collect();
    let plan = plan(&files, &prose, &packages);
    let names: Vec<&str> = plan.crates.iter().map(|package| package.name.as_str()).collect();
    println!("fast: {} crate(s) changed: {}", names.len(), if names.is_empty() { "no test to run".to_owned() } else { names.join(", ") });
    let commands = commands(&plan.crates, nextest_installed());
    if list {
        println!("$ cargo xtask lint");
        commands.iter().for_each(|(_, args)| println!("$ cargo {}", shown(args)));
    }
    let failed = if list { Vec::new() } else { failures(&commands) };
    if !plan.unowned.is_empty() {
        println!("fast: no crate owns these files, which GitHub tests:");
        plan.unowned.iter().for_each(|file| println!("  {file}"));
    }
    println!("fast: not run, GitHub runs them: {NOT_RUN}");
    if failed.is_empty() { Ok(()) } else { Err(format!("fast: {} part(s) failed\n{}", failed.len(), failed.join("\n"))) }
}

/// Runs the lint, then each command, all to the end, and says which failed.
fn failures(commands: &[(&str, Vec<&str>)]) -> Vec<String> {
    let mut failed: Vec<String> = lint().err().map(|error| format!("the lint: {error}")).into_iter().collect();
    if commands.is_empty() {
        return failed;
    }
    let cargo = cargo_of("fast");
    failed.extend(commands.iter().filter_map(|(what, args)| run_on(cargo(), args).err().map(|error| format!("{what}: {error}"))));
    failed
}

/// The crates of the workspace, from `cargo metadata`.
fn packages(metadata: &Value) -> Result<Vec<Package>, String> {
    let root = metadata["workspace_root"].as_str().ok_or("metadata: no workspace_root")?;
    let mut found = Vec::new();
    for package in metadata["packages"].as_array().ok_or("metadata: no packages")? {
        let name = package["name"].as_str().ok_or("metadata: a package without a name")?.to_owned();
        let manifest = package["manifest_path"].as_str().ok_or("metadata: a package without a manifest")?;
        let folder = Path::new(manifest).parent().and_then(|folder| folder.strip_prefix(root).ok());
        let folder = folder.ok_or_else(|| format!("metadata: {manifest} is not under {root}"))?;
        let folder: Vec<_> = folder.iter().map(|part| part.to_string_lossy()).collect();
        let doctests = package["targets"].as_array().into_iter().flatten().any(|target| target["doctest"] == true);
        found.push(Package { name, folder: folder.join("/"), doctests });
    }
    Ok(found)
}

/// The crate in whose folder `file` is.
fn owner<'a>(file: &str, packages: &'a [Package]) -> Option<&'a Package> {
    let holds = |package: &&Package| file.strip_prefix(package.folder.as_str()).is_some_and(|rest| rest.starts_with('/'));
    packages.iter().filter(holds).max_by_key(|package| package.folder.len())
}

fn plan<'a>(files: &'a [String], prose: &[&str], packages: &'a [Package]) -> Plan<'a> {
    let owners: Vec<(&str, Option<&Package>)> = files.iter().map(|file| (file.as_str(), owner(file, packages))).collect();
    let changed = |package: &&Package| owners.iter().any(|(_, owner)| owner.is_some_and(|owner| owner.name == package.name));
    let unowned = owners.iter().filter(|(file, owner)| owner.is_none() && !prose.contains(file));
    Plan { crates: packages.iter().filter(changed).collect(), unowned: unowned.map(|(file, _)| *file).collect() }
}

/// The commands of the tests of `crates`, all of them in each: those of `cargo xtask test`, for these crates alone.
fn commands<'a>(crates: &[&'a Package], nextest: bool) -> Vec<(&'static str, Vec<&'a str>)> {
    let command = |start: &[&'static str], crates: &[&'a Package], end: &[&'static str]| -> Vec<&'a str> {
        let named = crates.iter().flat_map(|package| ["-p", package.name.as_str()]);
        start.iter().copied().chain(named).chain(end.iter().copied()).collect()
    };
    let mut commands = Vec::new();
    if crates.is_empty() {
        return commands;
    }
    if !nextest {
        commands.push(("the tests", command(&["test", "--locked", "--no-fail-fast"], crates, &[])));
        return commands;
    }
    for (what, filter) in crate::NEXTEST_RUNS {
        // Most crates have no test in the group `clock`, which nextest takes for a mistake.
        let start = ["nextest", "run", "--locked", "--no-fail-fast", "--no-tests=pass"];
        commands.push((what, command(&start, crates, &["-E", filter])));
    }
    let documented: Vec<&Package> = crates.iter().copied().filter(|package| package.doctests).collect();
    if !documented.is_empty() {
        commands.push(("the doctests", command(&["test", "--locked", "--no-fail-fast"], &documented, &["--doc"])));
    }
    commands
}

/// `args` as a shell takes them.
fn shown(args: &[&str]) -> String {
    let shown: Vec<String> = args.iter().map(|arg| if arg.contains([' ', '(']) { format!("'{arg}'") } else { (*arg).to_owned() }).collect();
    shown.join(" ")
}

#[cfg(test)]
mod tests {
    use super::{Package, commands, packages, plan, run, shown};

    /// The crates that the folders of the repository give.
    fn workspace() -> Vec<Package> {
        packages(&crate::metadata(false).expect("cargo metadata runs")).expect("the metadata is read")
    }

    fn files(files: &[&str]) -> Vec<String> {
        files.iter().map(|file| (*file).to_owned()).collect()
    }

    #[test]
    fn a_changed_file_names_the_crate_that_owns_it() {
        let workspace = workspace();
        for (changed, crates, unowned) in [
            (vec!["crates/check/src/lib.rs"], vec!["labcraft-check"], vec![]),
            (vec!["crates/ide/src/lib.rs", "kit/kit-shell/src/theme.rs"], vec!["kit-shell", "labcraft-ide"], vec![]),
            (vec!["crates/ide/tests/window.rs"], vec!["labcraft-ide"], vec![]),
            (vec!["examples/projectile.lcf"], vec![], vec!["examples/projectile.lcf"]),
            // One crate, its name once, beside files of no crate; a document is prose, which nobody has to test.
            (
                vec!["xtask/src/fast.rs", "xtask/Cargo.toml", "Cargo.lock", "docs/architecture.md", "libs/scpi/query_f64.lcf"],
                vec!["xtask"],
                vec!["Cargo.lock", "libs/scpi/query_f64.lcf"],
            ),
            // A crate inside `examples`, and folders whose names only start like that of a crate.
            (vec!["examples/results_log/src/lib.rs"], vec!["labcraft-results-log"], vec![]),
            (vec!["apps/labcraft-cli/tests/run.rs"], vec!["labcraft-cli"], vec![]),
            (vec!["xtask-notes/a.rs", "crates/a.rs"], vec![], vec!["xtask-notes/a.rs", "crates/a.rs"]),
        ] {
            let changed = files(&changed);
            let plan = plan(&changed, &["docs/architecture.md"], &workspace);
            let mut names: Vec<&str> = plan.crates.iter().map(|package| package.name.as_str()).collect();
            names.sort_unstable();
            assert_eq!((names, plan.unowned), (crates, unowned), "{changed:?}");
        }
    }

    /// Every crate in one command, the group `clock` last, then the doctests, of the crates that have a library alone.
    #[test]
    fn the_tests_of_every_crate_are_in_one_command() {
        let package = |name: &str, doctests| Package { name: name.to_owned(), folder: name.to_owned(), doctests };
        let (a, tool) = (package("a", true), package("tool", false));
        let lines = |crates: &[&Package], nextest| -> Vec<String> { commands(crates, nextest).iter().map(|(_, args)| shown(args)).collect() };
        assert_eq!(lines(&[&a, &tool], false), ["test --locked --no-fail-fast -p a -p tool"]);
        let run = "nextest run --locked --no-fail-fast --no-tests=pass";
        let expected = [
            format!("{run} -p a -p tool -E 'not group(clock)'"),
            format!("{run} -p a -p tool -E 'group(clock)'"),
            "test --locked --no-fail-fast -p a --doc".to_owned(),
        ];
        assert_eq!(lines(&[&a, &tool], true), expected);
        assert_eq!(lines(&[&tool], true).len(), 2, "no doctest to run");
        assert_eq!(lines(&[], true), Vec::<String>::new());
        let without: Vec<String> = workspace().into_iter().filter(|package| !package.doctests).map(|package| package.name).collect();
        assert!(without.contains(&"xtask".to_owned()), "xtask has no library: {without:?}");
        assert!(!without.contains(&"labcraft-check".to_owned()), "labcraft-check has one: {without:?}");
    }

    #[test]
    fn fast_refuses_an_argument_it_does_not_know() {
        for flags in [&["--nope"][..], &["--list", "extra"], &["crates/check"]] {
            assert!(run(&files(flags)).is_err(), "`fast {}` is refused", flags.join(" "));
        }
    }
}

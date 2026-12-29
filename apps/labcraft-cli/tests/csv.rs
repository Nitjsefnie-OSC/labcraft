//! `csv` through the programs (`libs/csv/README.md`): the line of a row, a file appended to and a file read, with
//! `labcraft-cli run`. Expected values are worked out by hand from RFC 4180 and that page; none is the output of the program
//! under test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::PathBuf;
use std::process::Command;

use serde_json::{Value, json};

/// A folder of its own for a test, outside the repository.
struct Scratch(PathBuf);

const PROGRAMS: [(&str, &str); 5] = [
    (
        "line_of.lcf",
        "labcraft 1\n\nuse csv\n\n/// The line of `values`.\nfn line_of(values: [string], separator: string = \",\") -> (line: string) {\n    line = csv.row(values, separator)\n}\n",
    ),
    (
        "rows_of.lcf",
        "labcraft 1\n\nuse csv\n\n/// The rows of `path`.\nfn rows_of(path: string, separator: string = \",\") -> (rows: [[string]], err: error) {\n    rows, err = csv.read(path, separator)\n}\n",
    ),
    (
        "count_of.lcf",
        "labcraft 1\n\nuse array\nuse csv\n\n/// The number of rows of `path`, and its row at `index`.\nfn count_of(path: string, index: i32) -> (count: i32, row: [string], err: error) {\n    rows, e1 = csv.read(path)\n    count = array.len(rows)\n    row, err = array.get(rows, index, err: e1)\n}\n",
    ),
    (
        "log_all.lcf",
        "labcraft 1\n\nuse csv\n\n/// Appends each of `rows` to `path`.\nfn log_all(path: string, rows: [[string]], separator: string = \",\") -> (err: error) {\n    err = for row in rows, carry e = none {\n        next e = csv.append_row(path, row, separator, err: e)\n    }\n}\n",
    ),
    (
        "after_an_error.lcf",
        "labcraft 1\n\nuse csv\nuse errors\n\n/// Appends to `path` and reads it with an error on `err`.\nfn after_an_error(path: string) -> (rows: [[string]], append: error, err: error) {\n    failed = errors.make(bench.stopped, message: \"stopped\")\n    append = csv.append_row(path, [\"a\"], err: failed)\n    rows, err = csv.read(path, err: failed)\n}\n",
    ),
];

impl Scratch {
    fn new(name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!("labcraft-csv-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        let scratch = Scratch(path.canonicalize().unwrap());
        for (file, text) in PROGRAMS {
            std::fs::write(scratch.0.join(file), text).unwrap();
        }
        scratch
    }

    /// The report of a run of `function` with these arguments.
    fn run(&self, function: &str, args: &Value) -> Value {
        std::fs::write(self.0.join("args.json"), args.to_string()).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_labcraft-cli"))
            .current_dir(&self.0)
            .args(["run", "--json", "--no-trace", "--args", "args.json", ".", function])
            .output()
            .expect("the program starts");
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stdout)))
    }

    /// The rows of a file of this text, and the category and the message of the error.
    fn read(&self, text: &str, separator: &str) -> (Value, Value, Value) {
        std::fs::write(self.0.join("in.csv"), text).unwrap();
        let report = self.run("rows_of", &json!({ "path": "in.csv", "separator": separator }));
        let error = output(&report, "err");
        (output(&report, "rows"), error["category"].clone(), error["message"].clone())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The value of the output `name` of a report.
fn output(report: &Value, name: &str) -> Value {
    let outputs = report["outputs"].as_array().unwrap_or_else(|| panic!("no outputs: {report}"));
    outputs.iter().find(|output| output["name"] == name).unwrap_or_else(|| panic!("no `{name}`: {report}"))["value"].clone()
}

/// RFC 4180, 2.5 to 2.7: a value with the separator, a quote or an end of line stands between quotes, its quotes doubled.
#[test]
fn a_row_quotes_what_would_break_its_line() {
    let scratch = Scratch::new("row");
    for (values, separator, line) in [
        (json!(["U1", "3.300", "pass"]), ",", "U1,3.300,pass"),
        (json!(["a,b", "c"]), ",", "\"a,b\",c"),
        (json!(["a,b", "c;d"]), ";", "a,b;\"c;d\""),
        (json!(["say \"hi\"", "\""]), ",", "\"say \"\"hi\"\"\",\"\"\"\""),
        (json!(["a\nb", "c\rd", " e "]), ",", "\"a\nb\",\"c\rd\", e "),
        (json!(["", "", ""]), ",", ",,"),
        // An empty line is no value; one empty value is not that.
        (json!([]), ",", ""),
        (json!([""]), ",", "\"\""),
    ] {
        let report = scratch.run("line_of", &json!({ "values": values, "separator": separator }));
        assert_eq!(output(&report, "line"), json!(line), "{values}");
    }
}

#[test]
fn read_takes_the_quotes_off_and_keeps_what_is_between_them() {
    let scratch = Scratch::new("read");
    for (text, separator, rows) in [
        ("point,volts\nU1,3.300\nU2,5.010\n", ",", json!([["point", "volts"], ["U1", "3.300"], ["U2", "5.010"]])),
        // Both ends of line, the last one or none, and rows of different lengths.
        ("a,b\r\nc\r\n", ",", json!([["a", "b"], ["c"]])),
        ("a,b\r\nc\nd,", ",", json!([["a", "b"], ["c"], ["d", ""]])),
        ("\"a,b\",c\n", ",", json!([["a,b", "c"]])),
        ("\"a;b\";\"c\"\n", ";", json!([["a;b", "c"]])),
        // Ends of line between quotes are of the value, as they are written.
        ("\"a\r\nb\",\"c\nd\"\r\ne,f\r\n", ",", json!([["a\r\nb", "c\nd"], ["e", "f"]])),
        // `""` between quotes is one quote; alone it is an empty value.
        ("\"say \"\"hi\"\"\",\"\"\"\",\"\",x\n", ",", json!([["say \"hi\"", "\"", "", "x"]])),
        ("\"\"\"\"\"\"\n\"\"\n", ",", json!([["\"\""], [""]])),
        // An empty line is an empty row; an empty file has none.
        ("a\n\nb\n", ",", json!([["a"], [], ["b"]])),
        ("\n", ",", json!([[]])),
        ("", ",", json!([])),
        // A byte order mark is no part of the first value (`file.read_text`).
        ("\u{feff}\"é\",°C\n", ",", json!([["é", "°C"]])),
    ] {
        assert_eq!(scratch.read(text, separator), (rows, Value::Null, Value::Null), "{text:?}");
    }
}

/// A file whose quotes say nothing certain gives no rows, never some that are wrong.
#[test]
fn quotes_that_break_the_rules_are_an_error_and_no_rows() {
    let scratch = Scratch::new("quotes");
    for (text, message) in [
        ("a,\"b\nc,d\n", "a quote is not closed"),
        ("a,b\nc\"d\n", "a quote is not closed"),
        ("a,b\nc,\"d\"e\n", "row 2: text beside the quotes of a value"),
        ("a \"b\",c\n", "row 1: text beside the quotes of a value"),
        ("\"a\nb\",c\n\"d\" ,e\n\"f\"g\n", "row 2: text beside the quotes of a value"),
    ] {
        assert_eq!(scratch.read(text, ","), (json!([]), json!("csv.invalid_quote"), json!(message)), "{text:?}");
    }
}

#[test]
fn rows_appended_read_back_as_they_were() {
    let scratch = Scratch::new("append");
    for (path, separator) in [("comma.csv", ","), ("semicolon.csv", ";"), ("tab.csv", "\t")] {
        let rows = json!([["name", "note"], ["a,b;c\td", "say \"hi\""], [], [""], ["two\nlines", "\r", ""]]);
        let report = scratch.run("log_all", &json!({ "path": path, "rows": rows, "separator": separator }));
        assert_eq!(output(&report, "err"), Value::Null, "{report}");
        let report = scratch.run("rows_of", &json!({ "path": path, "separator": separator }));
        assert_eq!((output(&report, "err"), output(&report, "rows")), (Value::Null, rows), "{path}");
    }
    let written = std::fs::read_to_string(scratch.0.join("comma.csv")).unwrap();
    assert_eq!(written, "name,note\n\"a,b;c\td\",\"say \"\"hi\"\"\"\n\n\"\"\n\"two\nlines\",\"\r\",\n");
}

#[test]
fn an_error_passes_on_and_touches_no_file() {
    let scratch = Scratch::new("errors");
    let report = scratch.run("after_an_error", &json!({ "path": "none.csv" }));
    for name in ["append", "err"] {
        assert_eq!(output(&report, name)["category"], "bench.stopped", "{report}");
    }
    assert_eq!(output(&report, "rows"), json!([]));
    assert!(!scratch.0.join("none.csv").exists());
    let report = scratch.run("rows_of", &json!({ "path": "none.csv" }));
    assert_eq!((output(&report, "err")["category"].clone(), output(&report, "rows")), (json!("file.not_found"), json!([])));
}

/// 20,000 lines of three values, one of them quoted in every tenth line, within the limits of a run.
#[test]
fn a_long_log_is_read_within_the_limits_of_a_run() {
    let scratch = Scratch::new("long");
    let line = |i: usize| if i % 10 == 0 { format!("{i},\"a, \"\"b\"\"\",1.5\n") } else { format!("{i},ab,1.5\n") };
    std::fs::write(scratch.0.join("long.csv"), (0..20_000).map(line).collect::<String>()).unwrap();
    let report = scratch.run("count_of", &json!({ "path": "long.csv", "index": 19_990 }));
    assert_eq!((report["status"].clone(), output(&report, "count")), (json!("ok"), json!(20_000)), "{report}");
    assert_eq!(output(&report, "row"), json!(["19990", "a, \"b\"", "1.5"]));
}

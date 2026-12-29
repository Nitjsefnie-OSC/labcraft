//! `csv` through the programs (`libs/csv/README.md`): a file started, appended to and read, the line of a row, and the
//! examples of that page, with `labcraft-cli run`. Expected values are worked out by hand from RFC 4180 and that page; none
//! is the output of the program under test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::PathBuf;
use std::process::Command;

use serde_json::{Value, json};

/// A folder of its own for a test, outside the repository.
struct Scratch(PathBuf);

const PROGRAMS: [(&str, &str); 6] = [
    (
        "line_of.lcf",
        r#"labcraft 1

use csv

/// The line of `values`.
fn line_of(values: [string], separator: string = ",") -> (line: string) {
    line = csv.row(values, separator)
}
"#,
    ),
    (
        "rows_of.lcf",
        r#"labcraft 1

use csv

/// The header and the rows of `path`.
fn rows_of(path: string, separator: string = ",") -> (header: [string], rows: [[string]], err: error) {
    header, rows, err = csv.read(path, separator)
}
"#,
    ),
    (
        "count_of.lcf",
        r#"labcraft 1

use array
use csv

/// The number of rows of `path`, and its row at `index`.
fn count_of(path: string, index: i32) -> (count: i32, row: [string], err: error) {
    _, rows, e1 = csv.read(path)
    count = array.len(rows)
    row, err = array.get(rows, index, err: e1)
}
"#,
    ),
    (
        "start_file.lcf",
        r#"labcraft 1

use csv

/// Starts `path` with `header`.
fn start_file(path: string, header: [string], separator: string = ",") -> (err: error) {
    err = csv.start(path, header, separator)
}
"#,
    ),
    (
        "log_all.lcf",
        r#"labcraft 1

use csv

/// Starts `path` with `header`, then appends each of `rows` to it.
fn log_all(path: string, header: [string], rows: [[string]], separator: string = ",") -> (err: error) {
    e1 = csv.start(path, header, separator)
    err = for row in rows, carry e = e1 {
        next e = csv.append_row(path, row, separator, err: e)
    }
}
"#,
    ),
    (
        "after_an_error.lcf",
        r#"labcraft 1

use csv
use errors

/// Starts `path`, appends to it and reads it, each with an error on `err`.
fn after_an_error(path: string) -> (header: [string], rows: [[string]], start: error, append: error, err: error) {
    failed = errors.make(bench.stopped, message: "stopped")
    start = csv.start(path, ["a"], err: failed)
    append = csv.append_row(path, ["a"], err: failed)
    header, rows, err = csv.read(path, err: failed)
}
"#,
    ),
];

/// The page of the library, whose examples are programs of their own here.
const PAGE: &str = include_str!("../../../libs/csv/README.md");

/// The UTF-8 mark.
const MARK: &str = "\u{feff}";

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

    /// The header and the rows of a file of this text, and the category and the message of the error.
    fn read(&self, text: &str, separator: &str) -> (Value, Value, Value) {
        std::fs::write(self.0.join("in.csv"), text).unwrap();
        let report = self.run("rows_of", &json!({ "path": "in.csv", "separator": separator }));
        let error = output(&report, "err");
        let read = json!([output(&report, "header"), output(&report, "rows")]);
        (read, error["category"].clone(), error["message"].clone())
    }

    /// Starts `log.csv` with `header`: the category and the message of the error, and the bytes of the file after.
    fn start(&self, header: &Value, separator: &str) -> (Value, Value, Vec<u8>) {
        let report = self.run("start_file", &json!({ "path": "log.csv", "header": header, "separator": separator }));
        let error = output(&report, "err");
        (error["category"].clone(), error["message"].clone(), std::fs::read(self.0.join("log.csv")).unwrap())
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
    for (text, separator, header, rows) in [
        ("point,volts\nU1,3.300\nU2,5.010\n", ",", json!(["point", "volts"]), json!([["U1", "3.300"], ["U2", "5.010"]])),
        // Both ends of line, the last one or none, and rows of different lengths.
        ("a,b\r\nc\r\n", ",", json!(["a", "b"]), json!([["c"]])),
        ("a,b\r\nc\nd,", ",", json!(["a", "b"]), json!([["c"], ["d", ""]])),
        ("a,b", ",", json!(["a", "b"]), json!([])),
        ("\"a,b\",c\n", ",", json!(["a,b", "c"]), json!([])),
        ("\"a;b\";\"c\"\n", ";", json!(["a;b", "c"]), json!([])),
        // Ends of line between quotes are of the value, as they are written.
        ("\"a\r\nb\",\"c\nd\"\r\ne,f\r\n", ",", json!(["a\r\nb", "c\nd"]), json!([["e", "f"]])),
        // `""` between quotes is one quote; alone it is an empty value.
        ("x\n\"say \"\"hi\"\"\",\"\"\"\",\"\",x\n", ",", json!(["x"]), json!([["say \"hi\"", "\"", "", "x"]])),
        ("\"\"\"\"\"\"\n\"\"\n", ",", json!(["\"\""]), json!([[""]])),
        // Spaces are of the value.
        (" a , b\n", ",", json!([" a ", " b"]), json!([])),
        // An empty line is an empty row, the header too; an empty file has none.
        ("a\n\nb\n", ",", json!(["a"]), json!([[], ["b"]])),
        ("\n", ",", json!([]), json!([])),
        ("\n\n", ",", json!([]), json!([[]])),
        ("", ",", json!([]), json!([])),
        // The mark is no part of the first value.
        ("\u{feff}\"é\",°C\n1,2\n", ",", json!(["é", "°C"]), json!([["1", "2"]])),
        ("\u{feff}", ",", json!([]), json!([])),
    ] {
        assert_eq!(scratch.read(text, separator), (json!([header, rows]), Value::Null, Value::Null), "{text:?}");
    }
}

/// A file whose quotes say nothing certain gives no rows, never some that are wrong. The header is row 1.
#[test]
fn quotes_that_break_the_rules_are_an_error_and_no_rows() {
    let scratch = Scratch::new("quotes");
    for (text, message) in [
        ("a,\"b\nc,d\n", "a quote is not closed"),
        ("a,b\nc\"d\n", "a quote is not closed"),
        ("a,b\nc,\"d\"e\n", "row 2: text beside the quotes of a value"),
        ("a \"b\",c\n", "row 1: text beside the quotes of a value"),
        ("a\"b\"\n", "row 1: text beside the quotes of a value"),
        ("\"a\nb\",c\n\"d\" ,e\n\"f\"g\n", "row 2: text beside the quotes of a value"),
    ] {
        let expected = (json!([[], []]), json!("csv.invalid_quote"), json!(message));
        assert_eq!(scratch.read(text, ","), expected, "{text:?}");
    }
}

#[test]
fn start_writes_the_mark_and_the_header_in_a_file_that_holds_nothing() {
    let scratch = Scratch::new("start");
    for (header, separator, line) in [
        (json!(["point", "voltage [V]"]), ",", "point,voltage [V]"),
        (json!(["a,b", "c;d", "°C"]), ",", "\"a,b\",c;d,°C"),
        (json!(["a,b", "c;d", "°C"]), ";", "a,b;\"c;d\";°C"),
        (json!([""]), ",", "\"\""),
        (json!([]), ",", ""),
    ] {
        let expected = (Value::Null, Value::Null, format!("{MARK}{line}\n").into_bytes());
        let _ = std::fs::remove_file(scratch.0.join("log.csv"));
        assert_eq!(scratch.start(&header, separator), expected, "no file: {header}");
        // Started again, it holds its header already.
        assert_eq!(scratch.start(&header, separator), expected, "again: {header}");
        std::fs::write(scratch.0.join("log.csv"), "").unwrap();
        assert_eq!(scratch.start(&header, separator), expected, "an empty file: {header}");
    }
}

/// With and without the mark, both ends of line, with and without rows after.
#[test]
fn start_leaves_a_file_that_has_this_header() {
    let scratch = Scratch::new("same");
    // The second header is longer than the 1,000 bytes that `start` looks at for a short one.
    for (header, line) in [
        (json!(["a, b", "say \"hi\"", "two\nlines", "°C"]), "\"a, b\",\"say \"\"hi\"\"\",\"two\nlines\",°C".to_owned()),
        (json!(["é".repeat(1_500), "b"]), format!("{},b", "é".repeat(1_500))),
    ] {
        for text in ["", MARK].map(|mark| ["\n", "\r\n", "\n1,2\n", "\r\n1,2\r\n"].map(|rest| format!("{mark}{line}{rest}"))).concat() {
            std::fs::write(scratch.0.join("log.csv"), &text).unwrap();
            assert_eq!(scratch.start(&header, ","), (Value::Null, Value::Null, text.into_bytes()));
        }
    }
}

/// The message gives the two headers, and the file is the same, byte for byte.
#[test]
fn start_refuses_a_file_that_holds_something_else() {
    let scratch = Scratch::new("other");
    let long = "é".repeat(2_000);
    let cut = "é".repeat(499);
    let header = json!(["a", "b"]);
    for (text, message) in [
        ("x,y\n1,2\n".to_owned(), "the header of the file is `x,y`, not `a,b`".to_owned()),
        (format!("{MARK}x,y\r\n1,2\r\n"), "the header of the file is `x,y`, not `a,b`".to_owned()),
        // The same names in another order, or quoted in another way.
        ("b,a\n".to_owned(), "the header of the file is `b,a`, not `a,b`".to_owned()),
        ("\"a\",\"b\"\n".to_owned(), "the header of the file is `\"a\",\"b\"`, not `a,b`".to_owned()),
        // This header is only the start of that of the file, or the other way round.
        ("a,bc\n".to_owned(), "the header of the file is `a,bc`, not `a,b`".to_owned()),
        ("a\n".to_owned(), "the header of the file is `a`, not `a,b`".to_owned()),
        // A row appended to a line with no end would go on that line.
        ("a,b".to_owned(), "the header of the file, `a,b`, has no end of line".to_owned()),
        // An end of line between quotes does not end the header.
        ("\"x\ny\",z\n1,2\n".to_owned(), "the header of the file is `\"x\ny\",z`, not `a,b`".to_owned()),
        ("\n1,2\n".to_owned(), "the header of the file is ``, not `a,b`".to_owned()),
        (MARK.to_owned(), "the header of the file is ``, not `a,b`".to_owned()),
        // A header without end is cut between two characters: `x` and 499 times two bytes, then the first of the next one.
        (format!("x{long}"), format!("the header of the file is `x{cut}`, not `a,b`")),
    ] {
        std::fs::write(scratch.0.join("log.csv"), &text).unwrap();
        let expected = (json!("csv.other_header"), json!(message), text.clone().into_bytes());
        assert_eq!(scratch.start(&header, ","), expected, "{text:?}");
    }
    // `é` as Windows-1252 writes it.
    let bytes = b"\xe9,b\n".to_vec();
    std::fs::write(scratch.0.join("log.csv"), &bytes).unwrap();
    let message = "the header of the file is not UTF-8 text, so it is not `a,b`";
    assert_eq!(scratch.start(&header, ","), (json!("csv.other_header"), json!(message), bytes));
    // A name that holds the separator is not two names.
    std::fs::write(scratch.0.join("log.csv"), "a,b\n").unwrap();
    let message = "the header of the file is `a,b`, not `\"a,b\"`";
    assert_eq!(scratch.start(&json!(["a,b"]), ",").1, json!(message));
}

#[test]
fn a_log_reads_back_as_it_was_written() {
    let scratch = Scratch::new("append");
    let header = json!(["name", "note, or remark"]);
    let rows = json!([["a,b;c\td", "say \"hi\""], [], [""], ["two\nlines", "\r\n", ""], [" é ", "", "°C"], ["\"\"", "\"", "\r"]]);
    for (path, separator) in [("comma.csv", ","), ("semicolon.csv", ";"), ("tab.csv", "\t")] {
        let args = json!({ "path": path, "header": header, "rows": rows, "separator": separator });
        let report = scratch.run("log_all", &args);
        assert_eq!(output(&report, "err"), Value::Null, "{report}");
        let report = scratch.run("rows_of", &json!({ "path": path, "separator": separator }));
        let read = (output(&report, "err"), output(&report, "header"), output(&report, "rows"));
        assert_eq!(read, (Value::Null, header.clone(), rows.clone()), "{path}");
    }
}

/// A program run twice: one header, and the rows of both runs after it.
#[test]
fn a_program_run_twice_goes_on_in_its_file() {
    let scratch = Scratch::new("twice");
    let rows = json!([["U1", "3.300"], ["U2, spare", "5.010"], ["U3", "\"off\""]]);
    let args = json!({ "path": "log.csv", "header": ["point", "voltage [V]"], "rows": rows });
    for _ in 0..2 {
        let report = scratch.run("log_all", &args);
        assert_eq!(output(&report, "err"), Value::Null, "{report}");
    }
    let run = "U1,3.300\n\"U2, spare\",5.010\nU3,\"\"\"off\"\"\"\n";
    let written = std::fs::read_to_string(scratch.0.join("log.csv")).unwrap();
    assert_eq!(written, format!("{MARK}point,voltage [V]\n{run}{run}"));
}

#[test]
fn an_error_passes_on_and_touches_no_file() {
    let scratch = Scratch::new("errors");
    for path in ["none.csv", "there.csv"] {
        std::fs::write(scratch.0.join("there.csv"), "x\n").unwrap();
        let report = scratch.run("after_an_error", &json!({ "path": path }));
        for name in ["start", "append", "err"] {
            assert_eq!(output(&report, name)["category"], "bench.stopped", "{path}: {report}");
        }
        assert_eq!((output(&report, "header"), output(&report, "rows")), (json!([]), json!([])));
    }
    assert!(!scratch.0.join("none.csv").exists());
    assert_eq!(std::fs::read_to_string(scratch.0.join("there.csv")).unwrap(), "x\n");
    let report = scratch.run("rows_of", &json!({ "path": "none.csv" }));
    let read = (output(&report, "err")["category"].clone(), output(&report, "header"), output(&report, "rows"));
    assert_eq!(read, (json!("file.not_found"), json!([]), json!([])));
    // The errors of `file` come as they are.
    let report = scratch.run("start_file", &json!({ "path": "no_folder/log.csv", "header": ["a"] }));
    assert_eq!(output(&report, "err")["category"], "file.not_found", "{report}");
}

/// The two programs of the page, as they are written there.
#[test]
fn the_examples_of_the_page_do_what_it_says() {
    let scratch = Scratch::new("page");
    let programs: Vec<&str> =
        PAGE.split("```text\n").skip(1).filter_map(|part| part.split("```").next()).filter(|text| text.starts_with("labcraft 1")).collect();
    let [log, start] = programs[..] else { panic!("two programs: {programs:?}") };
    std::fs::write(scratch.0.join("log_measures.lcf"), log).unwrap();
    std::fs::write(scratch.0.join("start_log.lcf"), start).unwrap();
    // The columns of an older version of the program.
    std::fs::write(scratch.0.join("old.csv"), "operator,voltage [V]\n").unwrap();
    let header = json!(["operator", "temperature [°C]", "voltage [V]"]);
    for (path, used) in [("new.csv", "new.csv"), ("old.csv", "other.csv")] {
        let report = scratch.run("start_log", &json!({ "path": path, "other": "other.csv", "header": header }));
        assert_eq!((output(&report, "used"), output(&report, "err")), (json!(used), Value::Null), "{report}");
        let args = json!({ "path": used, "operator": "Ada", "temperatures": ["21.54 °C", "-5 °C"], "voltages": ["3.3 V", "5010.4 mV"] });
        let report = scratch.run("log_measures", &args);
        assert_eq!(output(&report, "err"), Value::Null, "{report}");
        let written = std::fs::read_to_string(scratch.0.join(used)).unwrap();
        assert_eq!(written, format!("{MARK}operator,temperature [°C],voltage [V]\nAda,21.5,3.300\nAda,-5.0,5.010\n"));
    }
    assert_eq!(std::fs::read_to_string(scratch.0.join("old.csv")).unwrap(), "operator,voltage [V]\n");
}

/// 20,000 lines of three values, one of them quoted in every tenth line, within the limits of a run.
#[test]
fn a_long_log_is_read_within_the_limits_of_a_run() {
    let scratch = Scratch::new("long");
    let line = |i: usize| if i.is_multiple_of(10) { format!("{i},\"a, \"\"b\"\"\",1.5\n") } else { format!("{i},ab,1.5\n") };
    let rows = (0..20_000).map(line).collect::<String>();
    std::fs::write(scratch.0.join("long.csv"), format!("number,name,value\n{rows}")).unwrap();
    let report = scratch.run("count_of", &json!({ "path": "long.csv", "index": 19_990 }));
    assert_eq!((report["status"].clone(), output(&report, "count")), (json!("ok"), json!(20_000)), "{report}");
    assert_eq!(output(&report, "row"), json!(["19990", "a, \"b\"", "1.5"]));
}

# `csv`: rows of texts in a CSV file

`csv` writes a log of measures with columns, a header and quoting, and reads such a file back. It is written in LabCraft
over [`file`](../file/README.md) and `string`, so it reaches files as `file` does ([io.md 5](../../docs/io.md)).

## Functions

```text
fn csv.row(values: [string], separator: string = ",") -> (line: string)
fn csv.append_row(path: string, values: [string], separator: string = ",", err: error = none) -> (err: error)
fn csv.read(path: string, separator: string = ",", err: error = none) -> (rows: [[string]], err: error)
```

- **`row`** gives the values as one line, with no end of line. The quoting is that of RFC 4180: a value that holds the
  separator, a `"`, a `\n` or a `\r` stands between quotes, each `"` of it doubled; the others are written as they are.
  No value gives an empty line, and one empty value gives `""`, so that `read` tells them apart.
- **`append_row`** adds that line and a `\n` at the end of the file with `file.append_text`: all of it or nothing, and
  the file is created if it does not exist. The end of line is `\n`, not the `\r\n` of RFC 4180: `read` takes both.
- **`read`** gives a row for each line, the header included. A line ends with `\n` or `\r\n`, and nothing follows the end
  of the last one. The rows can differ in length, and an empty line is an empty row. Spaces around a value are part of it.

Every value is a text: write a number with `string.format`, and read it back with `string.to_f64`.

```text
labcraft 1

use csv
use string

/// Logs one measure as a line of `path`: the point and the voltage, with 3 decimals.
fn log_measure(path: string, point: string, volts: f64, err: error = none) -> (err: error) {
    text = string.format("{volts:.3}", volts: volts)
    err = csv.append_row(path, [point, text], err: err)
}
```

The **separator** is a comma unless `separator` says another, such as `";"` or a tab. It must not hold a `"`, a `\n` or a
`\r`, which have a meaning of their own; an empty one stops the run with the fault of `string.split` (`LC8008`).

## Errors

- `csv.invalid_quote`, from `read`: a quote that is never closed, or text beside the quotes of a value, as in `a"b"`. The
  message of the second gives the number of its row, counted from 1. `read` never guesses at such a file: it gives no rows.
- The errors of `file.append_text` and `file.read_text`, as they are: `file.not_found`, `file.denied`,
  `io.invalid_text`…

An error received on `err` passes on, and no file is touched.

A run holds a file read whole in its memory. A deterministic run is also bounded in nodes (1,000,000 by default,
[cli.md 6.2](../../docs/cli.md)), and `read` runs more of them for a line with quotes than for one without.

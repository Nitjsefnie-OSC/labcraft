# `csv`: rows of texts in a CSV file

`csv` writes a log of measures with columns, a header and quoting, in a file that opens well in a spreadsheet, and reads
such a file back. It is written in LabCraft over [`file`](../file/README.md), `string` and `bytes`, so it reaches files as
`file` does ([io.md 5](../../docs/io.md)).

## Functions

```text
fn csv.start(path: string, header: [string], separator: string = ",", err: error = none) -> (err: error)
fn csv.append_row(path: string, values: [string], separator: string = ",", err: error = none) -> (err: error)
fn csv.read(path: string, separator: string = ",", err: error = none) -> (header: [string], rows: [[string]], err: error)
fn csv.row(values: [string], separator: string = ",") -> (line: string)
```

- **`start`** makes a file ready for its rows, once, at the start of a program.
  - A file that does not exist, or is empty, gets the UTF-8 mark (the bytes `EF BB BF`), the header as `row` gives it and
    a `\n`: all of it or nothing.
  - A file that starts with that same header, then `\n` or `\r\n`, with or without the mark, stays as it is.
  - Any other file is the error `csv.other_header`, and stays as it is too. The message gives the two headers, that of the
    file up to its first 1,000 bytes or so. The text is compared, so the same names quoted in another way are another
    header.
- **`append_row`** adds the values at the end of the file as one line, ended with `\n`: all of it or nothing. It writes no
  header and no mark, and does not read the file. A file that does not exist is created.
- **`read`** gives the first row as `header`, and the others as `rows`. A line ends with `\n` or `\r\n`, and nothing
  follows the end of the last one. The rows can differ in length, an empty line is an empty row, and spaces are part of a
  value. An empty file gives an empty header and no rows, and so does any error.
- **`row`** gives the values as one line, with no end of line. The quoting is that of RFC 4180: a value that holds the
  separator, a `"`, a `\n` or a `\r` stands between quotes, each `"` of it doubled; the others are written as they are.
  No value gives an empty line, and one empty value gives `""`, so that `read` tells them apart.

The **separator** is a comma unless `separator` says another, such as `";"` or a tab. It must not hold a `"`, a `\n` or a
`\r`, which have a meaning of their own; an empty one stops the run with the fault of `string.split` (`LC8008`).

## A log, whole

`start` once, then `append_row` in the loop. Every value is a text: a number is written with `string.format`, and read
back with `string.to_f64`. The unit goes in the header and the cells hold numbers alone, which a spreadsheet can plot. An
operator or a serial number is a column, never a line of comment.

```text
labcraft 1

use core
use csv
use string

/// Logs a row for each measure at the end of `path`, after those of the runs before.
fn log_measures(
    path: string,
    operator: string,
    temperatures: [f64[°C]],
    voltages: [f64[V]],
    err: error = none,
) -> (err: error) {
    e1 = csv.start(path, ["operator", "temperature [°C]", "voltage [V]"], err: err)
    err = for temperature in temperatures, voltage in voltages, carry e = e1 {
        t = core.unitless(temperature, [°C])
        v = core.unitless(voltage, [V])
        t_text = string.format("{t:.1}", t: t)
        v_text = string.format("{v:.3}", v: v)
        next e = csv.append_row(path, [operator, t_text, v_text], err: e)
    }
}
```

## Another header

A program whose columns changed finds the file of the version before: `start` says so with `csv.other_header` and changes
nothing, and the program decides. This one goes on in another file:

```text
labcraft 1

use csv

/// Starts the log in `path`, or in `other` when the file at `path` has another header, and gives the one to append to.
fn start_log(path: string, other: string, header: [string], err: error = none) -> (used: string, err: error) {
    e1 = csv.start(path, header, err: err)
    used, err = handle e1 {
        ok => yield (path, none)
        csv.other_header => {
            e2 = csv.start(other, header)
            yield (other, e2)
        }
        _(failed) => yield (path, failed)
    }
}
```

## In a spreadsheet

**Excel splits a line at the separator of the settings of Windows**, which is `,` in English and `;` in French: give
`separator: ";"` to each function for a file made for an Excel in French. LabCraft writes numbers with a point, which such
an Excel may not read as numbers.

- The UTF-8 mark is what makes Excel read `°C` as it is, and not as `Â°C`: only `start` writes it.
- Excel takes a text such as `=1+2` or `-A1` for a formula, and shows `00123` as `123`. `csv` writes them as they are: it
  changes no value.

## Errors

- `csv.other_header`, from `start`: the file holds something else than this header.
- `csv.invalid_quote`, from `read`: a quote that is never closed, or text beside the quotes of a value, as in `a"b"`. The
  message of the second gives the number of its row, the header being row 1. `read` never guesses at such a file.
- The errors of `file`, as they are: `file.not_found`, `file.denied`, `io.invalid_text`…

An error received on `err` passes on, and no file is touched.

## Large files

A run holds a file read whole in its memory, and `start` reads the file too, though it looks at its first bytes alone. A
deterministic run is also bounded in nodes ([cli.md 6.2](../../docs/cli.md)), which the `read` of about 20,000 rows with
quotes reaches: `--max-nodes` raises the limit.

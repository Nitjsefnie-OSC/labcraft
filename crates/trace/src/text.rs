//! A `string` and `bytes` as the panel `Run` writes them (`docs/cli.md`, 6.7).

use std::fmt::Write as _;

/// A text between its quotes, as the language writes a literal: with its escapes, `\"`, `\\`, `\n`, `\t` and `\r` (14.1); a
/// control character, which no file holds (section 2), as `\u{1b}`, so that a log stays readable and cannot drive a terminal
/// (decision of the owner, 2026-11-09: the language does not read that form back yet); every other character as it is.
pub fn quoted(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\t' => quoted.push_str("\\t"),
            '\r' => quoted.push_str("\\r"),
            control if control.is_control() => {
                let _ = write!(quoted, "\\u{{{:x}}}", u32::from(control));
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

/// The bytes in lowercase hexadecimal, two digits a byte: `0a ff` is `0aff`.
pub fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

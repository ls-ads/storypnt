//! A whole story as one plain text file: the format `storypnt dump` writes
//! and `storypnt load` reads. (FILE-009) Pure.
//!
//! This module knows only the text: records, and the values in them. Which
//! records a story becomes, and what each holds, is `store::dump`.
//!
//! The text is a list of records. A record begins with a line at the left
//! margin: a word saying what it is, then more words, the first of them
//! usually an id. Under that line come the record's values, one to a line
//! and indented: `key: value`. A line whose first mark is `#` is a note for
//! a person, and blank lines are passed over.
//!
//! Each value is written so that it reads back exactly as it was:
//! - a whole number as itself: `position: 3`;
//! - one line of text as itself, when it has no space at either end and
//!   could not be taken for a number, a quotation or a fence:
//!   `name: Mira Castellan`;
//! - text of more than one line between two fences of tildes, the text
//!   itself at the margin and untouched, so it reads and diffs as prose.
//!   The fence is longer than any line of tildes in the text:
//!
//!   ```text
//!     backstory: ~~~
//!   She was born above the chandler's.
//!
//!   She left at sixteen.
//!   ~~~
//!   ```
//! - any other text in double quotes, with JSON's escapes: `hint: "  "`.
//!
//! A line that ends in a carriage return before its newline is read as if
//! the return were not there, so a file that git has given Windows line
//! endings reads back the same. Text holding a carriage return of its own
//! is always quoted, so none is lost that way.

use std::fmt::Write as _;

/// What a value holds: the two kinds of value a story keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    Number(i64),
    Text(String),
}

/// One record: the words of its first line, and its values in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// The line the record starts on, counted from 1, for messages.
    pub line: usize,
    pub words: Vec<String>,
    pub values: Vec<Entry>,
}

/// One value of a record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The line the value is on, counted from 1, for messages.
    pub line: usize,
    pub key: String,
    pub value: Cell,
}

/// Text being written, a record at a time.
#[derive(Default)]
pub struct Writer {
    text: String,
}

impl Writer {
    pub fn new() -> Writer {
        Writer::default()
    }

    /// A note for a person, passed over when the text is read. Notes and
    /// records are each set apart by a blank line.
    pub fn note(&mut self, note: &str) {
        if !self.text.is_empty() {
            self.text.push('\n');
        }
        for line in note.lines() {
            let _ = writeln!(self.text, "# {line}");
        }
    }

    /// Start a record. Its words are ids, keys and numbers: none holds a
    /// space.
    pub fn record(&mut self, words: &[&str]) {
        debug_assert!(
            words
                .iter()
                .all(|word| !word.is_empty() && !word.contains(char::is_whitespace))
        );
        if !self.text.is_empty() {
            self.text.push('\n');
        }
        let _ = writeln!(self.text, "{}", words.join(" "));
    }

    /// One value of the record last started.
    pub fn value(&mut self, key: &str, value: &Cell) {
        let _ = match value {
            Cell::Number(number) => writeln!(self.text, "  {key}: {number}"),
            Cell::Text(text) if fits_fences(text) => {
                let fence = fence_for(text);
                writeln!(self.text, "  {key}: {fence}\n{text}\n{fence}")
            }
            Cell::Text(text) if is_plain(text) => writeln!(self.text, "  {key}: {text}"),
            Cell::Text(text) => {
                let quoted = serde_json::Value::String(text.clone()).to_string();
                writeln!(self.text, "  {key}: {quoted}")
            }
        };
    }

    pub fn finish(self) -> String {
        self.text
    }
}

/// Text that can be written as it stands on one line: read back, the line
/// gives exactly this and nothing else.
fn is_plain(text: &str) -> bool {
    !text.is_empty()
        && text.trim() == text
        && !text.chars().any(char::is_control)
        && !text.starts_with('"')
        && !is_fence(text)
        && text.parse::<i64>().is_err()
}

/// Text of several lines that can stand between fences untouched. Other
/// control characters than the line's end and a tab would not survive an
/// editor, so text holding one is quoted instead.
fn fits_fences(text: &str) -> bool {
    text.contains('\n') && !text.chars().any(|c| c.is_control() && c != '\n' && c != '\t')
}

/// A fence longer than any line of tildes in `text`, so no line of the text
/// can close it.
fn fence_for(text: &str) -> String {
    let longest = text
        .split('\n')
        .filter(|line| is_fence(line))
        .map(str::len)
        .max()
        .unwrap_or(0);
    "~".repeat(longest.max(2) + 1)
}

fn is_fence(text: &str) -> bool {
    text.len() >= 3 && text.chars().all(|c| c == '~')
}

/// Whether `head`, the start of a file, begins a story written out as
/// text: notes and blank lines, then the record `format N` that every one
/// starts with. Enough to tell such a file from any other a person keeps.
pub fn begins_a_dump(head: &str) -> bool {
    let head = head.strip_prefix('\u{feff}').unwrap_or(head);
    head.lines()
        .map(|line| line.trim_end_matches('\r'))
        .find(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .and_then(|line| line.strip_prefix("format "))
        .is_some_and(|number| !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()))
}

/// Read text written by `Writer`, or by a person who kept to the same
/// rules, into its records. The first thing that cannot be read is named
/// with its line.
pub fn read(text: &str) -> Result<Vec<Record>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .zip(1..);
    let mut records: Vec<Record> = Vec::new();
    while let Some((line, number)) = lines.next() {
        let content = line.trim_start();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        if content.len() == line.len() {
            records.push(Record {
                line: number,
                words: line.split_whitespace().map(String::from).collect(),
                values: Vec::new(),
            });
            continue;
        }
        let Some(record) = records.last_mut() else {
            return Err(format!("line {number}: a value comes before any record"));
        };
        let Some((key, rest)) = content.split_once(':') else {
            return Err(format!("line {number}: a value is written key: value"));
        };
        let key = key.trim().to_string();
        let rest = rest.trim();
        let value = if is_fence(rest) {
            let mut kept = Vec::new();
            loop {
                match lines.next() {
                    Some((inner, _)) if inner == rest => break,
                    Some((inner, _)) => kept.push(inner),
                    None => return Err(format!("line {number}: the text of {key} has no closing {rest}")),
                }
            }
            Cell::Text(kept.join("\n"))
        } else if rest.starts_with('"') {
            let text = serde_json::from_str::<String>(rest)
                .map_err(|_| format!("line {number}: {key} has a quotation that does not end where the line does"))?;
            Cell::Text(text)
        } else if let Ok(whole) = rest.parse::<i64>() {
            Cell::Number(whole)
        } else if rest.is_empty() {
            return Err(format!(
                "line {number}: {key} has no value (empty text is written \"\")"
            ));
        } else {
            Cell::Text(rest.to_string())
        };
        record.values.push(Entry {
            line: number,
            key,
            value,
        });
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Cell {
        Cell::Text(value.to_string())
    }

    /// Write one record holding `value` and read it back.
    fn round_trip(value: Cell) -> (String, Cell) {
        let mut out = Writer::new();
        out.record(&["object", "0a1b"]);
        out.value("want", &value);
        let written = out.finish();
        let records = read(&written).unwrap();
        assert_eq!(records.len(), 1, "{written}");
        assert_eq!(records[0].values.len(), 1, "{written}");
        (written, records[0].values[0].value.clone())
    }

    #[test]
    fn plain_values_are_written_as_they_are() {
        let (written, back) = round_trip(text("Mira Castellan: to keep the light"));
        assert_eq!(written, "object 0a1b\n  want: Mira Castellan: to keep the light\n");
        assert_eq!(back, text("Mira Castellan: to keep the light"));
        let (written, back) = round_trip(Cell::Number(-12));
        assert_eq!(written, "object 0a1b\n  want: -12\n");
        assert_eq!(back, Cell::Number(-12));
    }

    #[test]
    fn text_that_could_be_taken_for_something_else_is_quoted() {
        for value in [
            "",
            " padded ",
            "42",
            "+7",
            "007",
            "\"quoted\"",
            "~~~",
            "tab\there",
            "a\rb",
            "line\r\nend",
        ] {
            let (written, back) = round_trip(text(value));
            assert_eq!(back, text(value), "{written}");
            assert!(written.contains(": \""), "{value:?} should be quoted: {written}");
        }
    }

    #[test]
    fn text_of_several_lines_stands_between_fences_untouched() {
        let prose = "She was born above the chandler's.\n\n  She left at sixteen.  \n# not a note\n";
        let (written, back) = round_trip(text(prose));
        assert_eq!(back, text(prose));
        assert_eq!(
            written,
            "object 0a1b\n  want: ~~~\nShe was born above the chandler's.\n\n  She left at sixteen.  \n# not a note\n\n~~~\n"
        );
        // A line of tildes in the text gets a longer fence.
        let (written, back) = round_trip(text("one\n~~~\n~~~~\ntwo"));
        assert_eq!(back, text("one\n~~~\n~~~~\ntwo"));
        assert!(written.contains("want: ~~~~~\n"), "{written}");
    }

    #[test]
    fn windows_line_endings_and_a_byte_order_mark_read_the_same() {
        let mut out = Writer::new();
        out.note("written by a test");
        out.record(&["object", "0a1b", "character"]);
        out.value("name", &text("Mira"));
        out.value("backstory", &text("First.\n\nSecond."));
        out.value("hint", &text("a\rb"));
        let written = out.finish();
        let windows = format!("\u{feff}{}", written.replace('\n', "\r\n"));
        assert_eq!(read(&windows).unwrap(), read(&written).unwrap());
        let records = read(&written).unwrap();
        assert_eq!(records[0].words, ["object", "0a1b", "character"]);
        assert_eq!(records[0].line, 3, "a blank line follows the note");
        let values: Vec<(&str, &Cell)> = records[0]
            .values
            .iter()
            .map(|entry| (entry.key.as_str(), &entry.value))
            .collect();
        assert_eq!(
            values,
            [
                ("name", &text("Mira")),
                ("backstory", &text("First.\n\nSecond.")),
                ("hint", &text("a\rb"))
            ]
        );
    }

    #[test]
    fn what_cannot_be_read_is_named_with_its_line() {
        let fails = |text: &str| read(text).unwrap_err();
        assert_eq!(fails("  name: Mira"), "line 1: a value comes before any record");
        assert_eq!(fails("object 1\n  name Mira"), "line 2: a value is written key: value");
        assert_eq!(
            fails("object 1\n  name:"),
            "line 2: name has no value (empty text is written \"\")"
        );
        assert_eq!(
            fails("object 1\n  name: ~~~\nMira"),
            "line 2: the text of name has no closing ~~~"
        );
        assert_eq!(
            fails("object 1\n\n  name: \"Mira"),
            "line 3: name has a quotation that does not end where the line does"
        );
    }

    #[test]
    fn a_dump_is_known_by_the_format_record_it_starts_with() {
        assert!(begins_a_dump("# A note\n# and more\n\nformat 2\n\nstory 0a\n"));
        assert!(begins_a_dump("\u{feff}format 12\r\n"));
        assert!(!begins_a_dump("# A note\nformatted by hand\n"));
        assert!(!begins_a_dump("format two\n"));
        assert!(!begins_a_dump(""));
    }
}

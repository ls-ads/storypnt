//! The shapes a story is made of, as the rest of the program sees them.
//!
//! A kind and its fields are data in the story file, not Rust types: a
//! character and a kind the author invented travel through the same structs,
//! so one sheet and one set of tools serve both.

use std::fmt;

/// A row's id. Ids are random text, never counters, so that two copies of
/// one story which have both changed can still be told apart row by row.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Id(pub String);

impl Id {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A kind of thing a story holds: character, place.
#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    pub id: Id,
    /// The name the program uses, which never changes: `character`.
    pub key: String,
    /// The name shown for one of them: `character`.
    pub label: String,
    /// The name shown for the group: `Characters`.
    pub plural: String,
}

/// One object as it appears in a list: enough to show it and find it again.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: Id,
    pub name: String,
}

/// One attribute that every object of a kind has.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub id: Id,
    pub key: String,
    pub label: String,
    /// One line saying what the field means, shown while the cursor is on it.
    pub hint: String,
    /// The field that names the object in lists. Each kind has exactly one.
    pub is_name: bool,
    pub shape: Shape,
}

/// What a field holds, and so how it is shown and changed.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// One line of text.
    Line,
    /// A number on a scale, with words for each stretch of it.
    Dial(Dial),
    /// One of a fixed list.
    Choice(Vec<Choice>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dial {
    pub low: i64,
    pub high: i64,
    pub step: i64,
    pub bands: Vec<Band>,
}

/// A stretch of a dial and the words that describe it. The words are what a
/// reader of the story's data is given, so a number never travels bare.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    pub low: i64,
    pub high: i64,
    pub words: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub id: Id,
    pub label: String,
}

/// What a field of one object holds. A choice holds the id of its option, so
/// renaming an option renames it everywhere.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Number(i64),
}

/// One line of a sheet: a field and what this object holds for it.
/// `None` means the author has not said: it is not the same as zero or "".
#[derive(Clone, Debug, PartialEq)]
pub struct SheetRow {
    pub field: Field,
    pub value: Option<Value>,
}

/// Everything about one object, in the order its kind lists the fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub object: Id,
    pub kind: Kind,
    pub name: String,
    pub rows: Vec<SheetRow>,
}

impl Dial {
    /// The words for the band `value` falls in, or nothing if no band covers it.
    pub fn words(&self, value: i64) -> &str {
        self.bands
            .iter()
            .find(|band| band.low <= value && value <= band.high)
            .map_or("", |band| band.words.as_str())
    }

    /// Where the dial lands after moving `steps` steps (negative is down).
    /// An unset dial is taken to sit at the bottom of its range, so turning
    /// one up three times from nothing gives `low + 3`. The result never
    /// leaves the range.
    pub fn stepped(&self, from: Option<i64>, steps: i64) -> i64 {
        let start = from.unwrap_or(self.low);
        start
            .saturating_add(steps.saturating_mul(self.step))
            .clamp(self.low, self.high)
    }

    /// How much of the scale `value` covers, from 0.0 to 1.0, for drawing a bar.
    pub fn fraction(&self, value: i64) -> f64 {
        if self.high <= self.low {
            return 0.0;
        }
        let covered = (value.clamp(self.low, self.high) - self.low) as f64;
        covered / (self.high - self.low) as f64
    }
}

impl SheetRow {
    /// The value as one line of text, the way a person would type it:
    /// a line as itself, a dial as its number, a choice as its label.
    pub fn text(&self) -> String {
        match (&self.field.shape, &self.value) {
            (_, None) => String::new(),
            (Shape::Choice(options), Some(Value::Text(id))) => options
                .iter()
                .find(|option| option.id.0 == *id)
                .map_or(String::new(), |option| option.label.clone()),
            (_, Some(Value::Text(text))) => text.clone(),
            (_, Some(Value::Number(number))) => number.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dial() -> Dial {
        Dial {
            low: 0,
            high: 10,
            step: 1,
            bands: vec![
                Band {
                    low: 0,
                    high: 3,
                    words: "low".into(),
                },
                Band {
                    low: 4,
                    high: 10,
                    words: "high".into(),
                },
            ],
        }
    }

    #[test]
    fn a_dial_gives_the_words_of_the_band_a_value_is_in() {
        assert_eq!(dial().words(0), "low");
        assert_eq!(dial().words(3), "low");
        assert_eq!(dial().words(4), "high");
        assert_eq!(dial().words(11), "");
    }

    #[test]
    fn stepping_stays_in_range_and_an_unset_dial_counts_from_the_bottom() {
        assert_eq!(dial().stepped(Some(3), 2), 5);
        assert_eq!(dial().stepped(Some(9), 5), 10);
        assert_eq!(dial().stepped(Some(1), -5), 0);
        assert_eq!(dial().stepped(None, 7), 7);
        assert_eq!(dial().stepped(None, -1), 0);
        assert_eq!(dial().stepped(Some(5), i64::MAX), 10);
    }

    #[test]
    fn a_dial_reports_how_full_its_bar_is() {
        assert_eq!(dial().fraction(0), 0.0);
        assert_eq!(dial().fraction(5), 0.5);
        assert_eq!(dial().fraction(10), 1.0);
        let flat = Dial {
            low: 3,
            high: 3,
            step: 1,
            bands: vec![],
        };
        assert_eq!(flat.fraction(3), 0.0);
    }
}

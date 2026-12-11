//! The shapes a story is made of, as the rest of the program sees them.
//!
//! A kind and its fields are data in the story file, not Rust types: a
//! character and a kind the author invented travel through the same structs,
//! so one sheet and one set of tools serve both.

use std::fmt;

/// A row's id. Ids are random text, never counters, so that two copies of
/// one story which have both changed can still be told apart row by row.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Id(pub String);

impl Id {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn new(text: impl Into<String>) -> Id {
        Id(text.into())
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
    pub built_in: bool,
    /// Starts folded in the World list: kinds mostly edited from elsewhere.
    pub folded: bool,
    /// The story holds exactly one, made with it: the story's own sheet,
    /// and its publishing details.
    pub single: bool,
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
    /// The field that names the object in lists. Each kind has at most one.
    pub is_name: bool,
    pub shape: Shape,
    /// Held once in each direction, A to B and B to A. (D-034)
    pub each_way: bool,
    /// For a content dial, which one: `sex`, `violence`, … (D-035)
    pub content: Option<String>,
    /// A content dial's ceiling rather than its level.
    pub ceiling: bool,
    /// Kept by storypnt and not shown on a sheet: an order.
    pub hidden: bool,
    pub built_in: bool,
    /// What a new object starts with, if anything.
    pub start: Option<Value>,
}

/// What a field holds, and so how it is shown and changed.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// One line of text.
    Line,
    /// Long text, which the author writes in their own editor.
    Prose,
    /// A number on a scale, with words for each stretch of it.
    Dial(Dial),
    /// A whole number with no scale: a word target.
    Number,
    /// One of a fixed list.
    Choice(Vec<Choice>),
    /// Several short labels.
    Tags,
    /// One other object, of the kind named (any kind if none).
    Ref(Option<Id>),
    /// Several other objects, in order.
    Refs(Option<Id>),
    /// Yes or no.
    Flag,
    /// A point in story time, in the author's words.
    When,
    /// One field of the object this object's `target` names: what an impact
    /// changes. (D-030)
    Field,
    /// A place in an order storypnt keeps. Never shown.
    Order,
}

/// The types a field can have, by the word the story file uses.
pub const SHAPE_WORDS: &[&str] = &[
    "line", "prose", "dial", "number", "choice", "tags", "ref", "refs", "flag", "when",
];

impl Shape {
    /// The word used for this type in the story file and in definitions.
    pub fn word(&self) -> &'static str {
        match self {
            Shape::Line => "line",
            Shape::Prose => "prose",
            Shape::Dial(_) => "dial",
            Shape::Number => "number",
            Shape::Choice(_) => "choice",
            Shape::Tags => "tags",
            Shape::Ref(_) => "ref",
            Shape::Refs(_) => "refs",
            Shape::Flag => "flag",
            Shape::When => "when",
            Shape::Field => "field",
            Shape::Order => "order",
        }
    }

    /// Whether the value is a number rather than text.
    pub fn holds_number(&self) -> bool {
        matches!(self, Shape::Dial(_) | Shape::Number | Shape::Flag | Shape::Order)
    }

    /// The kind a reference points at, if this is a reference.
    pub fn target(&self) -> Option<&Id> {
        match self {
            Shape::Ref(target) | Shape::Refs(target) => target.as_ref(),
            _ => None,
        }
    }

    pub fn is_reference(&self) -> bool {
        matches!(self, Shape::Ref(_) | Shape::Refs(_))
    }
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

/// Which of a field's values: the only one, or one direction of a field held
/// each way. (D-034)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Side {
    #[default]
    Both,
    /// From the relationship's first person to its second.
    AB,
    /// From the second to the first.
    BA,
}

impl Side {
    pub fn as_str(self) -> &'static str {
        match self {
            Side::Both => "",
            Side::AB => "ab",
            Side::BA => "ba",
        }
    }

    pub fn parse(text: &str) -> Side {
        match text {
            "ab" => Side::AB,
            "ba" => Side::BA,
            _ => Side::Both,
        }
    }
}

/// What a field of one object holds. A choice holds the id of its option, so
/// renaming an option renames it everywhere.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    Text(String),
    Number(i64),
}

impl Value {
    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Text(text) => Some(text),
            Value::Number(_) => None,
        }
    }

    pub fn number(&self) -> Option<i64> {
        match self {
            Value::Number(number) => Some(*number),
            Value::Text(_) => None,
        }
    }
}

/// One line of a sheet: a field and what this object holds for it. A field
/// held each way gives two rows, one per side.
/// `None` means the author has not said: it is not the same as zero or "".
#[derive(Clone, Debug, PartialEq)]
pub struct SheetRow {
    pub field: Field,
    pub side: Side,
    pub value: Option<Value>,
    /// The value as text for a reader: an option's label, a reference's name.
    pub shown: String,
    /// Held static on a dynamic object. (D-034)
    pub held: bool,
    /// For a sheet shown at a point in the story: the event that last moved
    /// this value, if one did. (WORLD-009)
    pub moved_by: Option<String>,
}

/// Everything about one object, in the order its kind lists the fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub object: Id,
    pub kind: Kind,
    pub name: String,
    pub rows: Vec<SheetRow>,
    pub locked: bool,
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
    /// An unset dial is taken to sit at 0, or at the end of its range
    /// nearest 0: turning a 0-to-10 dial up three times from nothing gives
    /// 3, and turning an impact's −5-to-+5 amount down twice gives −2, not
    /// the bottom of its range. The result never leaves the range.
    pub fn stepped(&self, from: Option<i64>, steps: i64) -> i64 {
        let start = from.unwrap_or_else(|| 0.max(self.low).min(self.high));
        // `max` then `min` rather than `clamp`, which panics when the ends
        // are the wrong way round. The story file's own checks forbid that;
        // this is for a file that got round them.
        start
            .saturating_add(steps.saturating_mul(self.step))
            .max(self.low)
            .min(self.high)
    }

    /// How much of the scale `value` covers, from 0.0 to 1.0, for drawing a bar.
    pub fn fraction(&self, value: i64) -> f64 {
        if self.high <= self.low {
            return 0.0;
        }
        // In i128, where no range an i64 can hold overflows.
        let span = i128::from(self.high) - i128::from(self.low);
        let covered = i128::from(value.clamp(self.low, self.high)) - i128::from(self.low);
        covered as f64 / span as f64
    }
}

/// Shown for a choice whose option is no longer among the field's choices.
pub const NOT_A_CHOICE: &str = "(not one of the choices)";

/// Tags as stored: labels trimmed, empty ones and repeats dropped, joined
/// with ", ". A label cannot hold a comma, since the comma divides them.
pub fn tidy_tags(text: &str) -> String {
    let mut labels: Vec<String> = Vec::new();
    for label in text.split(',') {
        let label: String = label.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let label = label.trim();
        if !label.is_empty() && !labels.iter().any(|held| held.eq_ignore_ascii_case(label)) {
            labels.push(label.to_string());
        }
    }
    labels.join(", ")
}

/// The ids a refs value holds, in order.
pub fn ref_ids(text: &str) -> Vec<Id> {
    text.split_whitespace().map(|id| Id(id.to_string())).collect()
}

/// Whether agents are kept from what a field holds: the contact block on
/// the publishing sheet, the author's own name, address and phone for a
/// manuscript's first page. No model needs them, so none is shown them,
/// nor found by them in a search, nor told them when it asks to change
/// them. (OUT-003, OUT-005)
pub fn kept_from_agents(kind_key: &str, field_key: &str) -> bool {
    kind_key == "publishing" && field_key == "contact"
}

/// A refs value from ids, in order.
pub fn join_ids(ids: &[Id]) -> String {
    ids.iter().map(Id::as_str).collect::<Vec<_>>().join(" ")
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
    fn stepping_stays_in_range_and_an_unset_dial_counts_from_nothing() {
        assert_eq!(dial().stepped(Some(3), 2), 5);
        assert_eq!(dial().stepped(Some(9), 5), 10);
        assert_eq!(dial().stepped(Some(1), -5), 0);
        assert_eq!(dial().stepped(None, 7), 7);
        assert_eq!(dial().stepped(None, -1), 0);
        assert_eq!(dial().stepped(Some(5), i64::MAX), 10);
        // A dial either side of 0 starts from 0; one above it from its bottom.
        let amount = Dial {
            low: -5,
            high: 5,
            step: 1,
            bands: vec![],
        };
        assert_eq!(amount.stepped(None, -2), -2);
        assert_eq!(amount.stepped(None, 1), 1);
        let above = Dial {
            low: 3,
            high: 9,
            step: 1,
            bands: vec![],
        };
        assert_eq!(above.stepped(None, 1), 4);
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

    #[test]
    fn no_range_a_dial_can_hold_makes_it_panic() {
        let widest = Dial {
            low: i64::MIN,
            high: i64::MAX,
            step: 1,
            bands: vec![],
        };
        assert_eq!(widest.fraction(i64::MIN), 0.0);
        assert_eq!(widest.fraction(0), 0.5);
        assert_eq!(widest.fraction(i64::MAX), 1.0);
        assert_eq!(widest.stepped(Some(i64::MAX), i64::MAX), i64::MAX);
        assert_eq!(widest.stepped(Some(i64::MIN), -1), i64::MIN);

        // Ends the wrong way round, as only a file edited by hand could hold.
        let backwards = Dial {
            low: 10,
            high: 0,
            step: 1,
            bands: vec![],
        };
        assert_eq!(backwards.fraction(5), 0.0);
        assert_eq!(backwards.stepped(Some(5), 1), 0);
    }

    #[test]
    fn tags_are_trimmed_and_kept_once_each() {
        assert_eq!(tidy_tags(" lovers,rivals , ,Lovers, a\nb "), "lovers, rivals, a b");
        assert_eq!(tidy_tags(""), "");
    }

    #[test]
    fn references_are_ids_separated_by_spaces() {
        let ids = ref_ids(" a1  b2 ");
        assert_eq!(ids, vec![Id::new("a1"), Id::new("b2")]);
        assert_eq!(join_ids(&ids), "a1 b2");
    }
}

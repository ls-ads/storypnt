//! The kinds a new story starts with.
//!
//! These are written into the story file as ordinary rows when it is made.
//! After that the file is the only place they live, so a story keeps the
//! fields it was made with even when a later storypnt ships different ones.

use rusqlite::params;

use super::Store;
use super::schema::NEW_ID;

/// A kind as it is first written into a new story.
pub struct KindSeed {
    pub key: &'static str,
    pub label: &'static str,
    pub plural: &'static str,
    pub fields: &'static [FieldSeed],
}

pub struct FieldSeed {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub shape: ShapeSeed,
}

pub enum ShapeSeed {
    /// The line that names the object in lists. One per kind, and first.
    Name,
    Line,
    /// A 0–10 dial; each band is (low, high, words).
    Dial(&'static [(i64, i64, &'static str)]),
    Choice(&'static [&'static str]),
}

/// Every built-in dial runs 0 to 10 in steps of 1: one scale to learn.
pub const DIAL_LOW: i64 = 0;
pub const DIAL_HIGH: i64 = 10;
pub const DIAL_STEP: i64 = 1;

const fn line(key: &'static str, label: &'static str, hint: &'static str) -> FieldSeed {
    FieldSeed {
        key,
        label,
        hint,
        shape: ShapeSeed::Line,
    }
}

const fn dial(
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    bands: &'static [(i64, i64, &'static str)],
) -> FieldSeed {
    FieldSeed {
        key,
        label,
        hint,
        shape: ShapeSeed::Dial(bands),
    }
}

pub const KINDS: &[KindSeed] = &[
    KindSeed {
        key: "character",
        label: "character",
        plural: "Characters",
        fields: &[
            FieldSeed {
                key: "name",
                label: "name",
                hint: "what the story calls them",
                shape: ShapeSeed::Name,
            },
            FieldSeed {
                key: "role",
                label: "role",
                hint: "their part in the story",
                shape: ShapeSeed::Choice(&[
                    "protagonist",
                    "antagonist",
                    "love interest",
                    "mentor",
                    "ally",
                    "rival",
                    "foil",
                    "minor",
                ]),
            },
            line("pronouns", "pronouns", "she, he, they, or their own"),
            line("age", "age", "a number, or a phrase such as late forties"),
            line(
                "voice",
                "voice",
                "how they talk: rhythm, pet words, what they never say",
            ),
            line("want", "want", "what they are after, and would say so"),
            line("need", "need", "what they must learn or accept to be whole"),
            line("misbelief", "misbelief", "the wrong idea they live by"),
            line("wound", "wound", "what happened that still hurts"),
            line("fear", "fear", "what they would do almost anything to avoid"),
            FieldSeed {
                key: "arc",
                label: "arc",
                hint: "where they end up, set against where they start",
                shape: ShapeSeed::Choice(&[
                    "changes for the better",
                    "holds firm",
                    "is disillusioned",
                    "falls",
                    "is corrupted",
                ]),
            },
            dial(
                "agency",
                "agency",
                "how far they drive events rather than ride them",
                &[
                    (0, 1, "swept along by events"),
                    (2, 3, "reacts more than acts"),
                    (4, 6, "acts when pushed"),
                    (7, 8, "makes things happen"),
                    (9, 10, "forces every outcome"),
                ],
            ),
            dial(
                "warmth",
                "warmth",
                "how open and kind they are with people",
                &[
                    (0, 1, "cold, shuts people out"),
                    (2, 3, "wary, lets few in"),
                    (4, 6, "friendly enough"),
                    (7, 8, "open and kind"),
                    (9, 10, "warm to everyone"),
                ],
            ),
            dial(
                "competence",
                "competence",
                "how good they are at what they do",
                &[
                    (0, 1, "out of their depth"),
                    (2, 3, "gets by, with mistakes"),
                    (4, 6, "capable"),
                    (7, 8, "very good at this"),
                    (9, 10, "the best there is"),
                ],
            ),
            dial(
                "volatility",
                "volatility",
                "how easily their temper or nerve gives way",
                &[
                    (0, 1, "almost never rattled"),
                    (2, 3, "steady, slow to anger"),
                    (4, 6, "can be pushed too far"),
                    (7, 8, "quick to flare"),
                    (9, 10, "blows up at little"),
                ],
            ),
            dial(
                "honesty",
                "honesty",
                "how much of the truth they tell",
                &[
                    (0, 1, "lies as a habit"),
                    (2, 3, "bends the truth"),
                    (4, 6, "honest when it is easy"),
                    (7, 8, "truthful, even at cost"),
                    (9, 10, "cannot tell a lie"),
                ],
            ),
            dial(
                "humour",
                "humour",
                "how much they joke, and how readily",
                &[
                    (0, 1, "never jokes"),
                    (2, 3, "dry, and seldom"),
                    (4, 6, "laughs easily enough"),
                    (7, 8, "quick with a joke"),
                    (9, 10, "jokes about everything"),
                ],
            ),
        ],
    },
    KindSeed {
        key: "place",
        label: "place",
        plural: "Places",
        fields: &[
            FieldSeed {
                key: "name",
                label: "name",
                hint: "what the story calls it",
                shape: ShapeSeed::Name,
            },
            line("sort", "sort", "city, ship, kitchen, forest: what sort of place"),
            line("mood", "mood", "what it feels like to be here"),
            line("sights", "sights", "what the eye goes to first"),
            line("sounds", "sounds", "what can be heard"),
            line("smells", "smells", "what hangs in the air"),
            dial(
                "danger",
                "danger",
                "how likely the place is to hurt someone",
                &[
                    (0, 1, "safe"),
                    (2, 3, "safe if you stay alert"),
                    (4, 6, "risky for the careless"),
                    (7, 8, "dangerous"),
                    (9, 10, "deadly to stay in"),
                ],
            ),
            dial(
                "comfort",
                "comfort",
                "how easy it is to rest here",
                &[
                    (0, 1, "miserable"),
                    (2, 3, "bare and hard"),
                    (4, 6, "liveable"),
                    (7, 8, "comfortable"),
                    (9, 10, "hard to leave"),
                ],
            ),
            dial(
                "strangeness",
                "strangeness",
                "how far the place is from the ordinary",
                &[
                    (0, 1, "entirely ordinary"),
                    (2, 3, "a little off"),
                    (4, 6, "unfamiliar"),
                    (7, 8, "uncanny"),
                    (9, 10, "has rules of its own"),
                ],
            ),
        ],
    },
];

impl Store {
    /// Write the built-in kinds into a new, empty story file.
    pub(super) fn seed_built_in_kinds(&self) -> Result<(), String> {
        for (position, kind) in KINDS.iter().enumerate() {
            let kind_id = self.new_id()?;
            self.run(
                "INSERT INTO kind (id, key, label, plural, position, built_in) VALUES (?1, ?2, ?3, ?4, ?5, 1)",
                params![kind_id, kind.key, kind.label, kind.plural, position as i64],
            )?;
            for (position, field) in kind.fields.iter().enumerate() {
                self.seed_field(&kind_id, position, field)?;
            }
        }
        Ok(())
    }

    /// Write one field of a built-in kind, with its bands or its choices.
    fn seed_field(&self, kind_id: &str, position: usize, field: &FieldSeed) -> Result<(), String> {
        let field_id = self.new_id()?;
        let (shape, is_name, range) = match field.shape {
            ShapeSeed::Name => ("line", true, None),
            ShapeSeed::Line => ("line", false, None),
            ShapeSeed::Dial(_) => ("dial", false, Some((DIAL_LOW, DIAL_HIGH, DIAL_STEP))),
            ShapeSeed::Choice(_) => ("choice", false, None),
        };
        self.run(
            "INSERT INTO field (id, kind_id, key, label, hint, type, is_name, position, built_in, low, high, step)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, ?9, ?10, ?11)",
            params![
                field_id,
                kind_id,
                field.key,
                field.label,
                field.hint,
                shape,
                is_name,
                position as i64,
                range.map(|(low, _, _)| low),
                range.map(|(_, high, _)| high),
                range.map(|(_, _, step)| step),
            ],
        )?;
        match field.shape {
            ShapeSeed::Dial(bands) => {
                for (low, high, words) in bands {
                    self.run(
                        "INSERT INTO band (field_id, low, high, words) VALUES (?1, ?2, ?3, ?4)",
                        params![field_id, low, high, words],
                    )?;
                }
            }
            ShapeSeed::Choice(labels) => {
                for (position, label) in labels.iter().enumerate() {
                    self.run(
                        &format!("INSERT INTO choice (id, field_id, label, position) VALUES ({NEW_ID}, ?1, ?2, ?3)"),
                        params![field_id, label, position as i64],
                    )?;
                }
            }
            ShapeSeed::Name | ShapeSeed::Line => {}
        }
        Ok(())
    }

    fn new_id(&self) -> Result<String, String> {
        let id = self.first(&format!("SELECT {NEW_ID}"), [], |row| row.get::<_, String>(0))?;
        id.ok_or_else(|| "the story file could not make an id".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_named_by_its_first_field_and_no_other() {
        for kind in KINDS {
            let names = kind
                .fields
                .iter()
                .filter(|field| matches!(field.shape, ShapeSeed::Name))
                .count();
            assert_eq!(names, 1, "{} needs exactly one name field", kind.key);
            assert!(matches!(kind.fields[0].shape, ShapeSeed::Name), "{}", kind.key);
        }
    }

    #[test]
    fn the_bands_of_every_dial_cover_its_whole_range_once() {
        for kind in KINDS {
            for field in kind.fields {
                let ShapeSeed::Dial(bands) = field.shape else { continue };
                let mut next = DIAL_LOW;
                for (low, high, words) in bands {
                    assert_eq!(*low, next, "{}.{} has a gap or overlap", kind.key, field.key);
                    assert!(high >= low && !words.is_empty());
                    next = high + 1;
                }
                assert_eq!(next, DIAL_HIGH + 1, "{}.{} stops short", kind.key, field.key);
            }
        }
    }

    /// A dial's line reads bar, number, words. On an 80-column screen that
    /// leaves the words 22 columns before they would have to be cut short.
    #[test]
    fn the_words_of_every_band_fit_beside_the_bar_on_a_narrow_screen() {
        for kind in KINDS {
            for field in kind.fields {
                let ShapeSeed::Dial(bands) = field.shape else { continue };
                for (_, _, words) in bands {
                    assert!(words.chars().count() <= 22, "{}.{}: {words}", kind.key, field.key);
                }
            }
        }
    }

    #[test]
    fn keys_are_unique_within_a_kind() {
        for kind in KINDS {
            let mut keys: Vec<&str> = kind.fields.iter().map(|field| field.key).collect();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), kind.fields.len(), "{}", kind.key);
        }
    }
}

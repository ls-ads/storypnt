//! The kinds a new story starts with.
//!
//! These are written into the story file as ordinary rows when it is made.
//! After that the file is the only place they live, so a story keeps the
//! fields it was made with even when a later storypnt ships different ones.
//! An upgrade from an older format adds what is missing and changes nothing
//! that is there.

use rusqlite::params;

use super::Store;
use super::rows::{now, to_sql};
use crate::model::{Id, Side, Value};

/// A kind as it is first written into a new story.
pub struct KindSeed {
    pub key: &'static str,
    pub label: &'static str,
    pub plural: &'static str,
    /// Starts folded in the World list.
    pub folded: bool,
    /// The story holds exactly one.
    pub single: bool,
    pub fields: &'static [FieldSeed],
    /// Sentence and paragraph length, after `fields`. (D-032)
    pub lengths: bool,
    /// Content levels, after those. (D-035)
    pub levels: bool,
    /// Content ceilings, after the levels.
    pub ceilings: bool,
    /// Fields that come last: notes, and the orders storypnt keeps.
    pub tail: &'static [FieldSeed],
}

pub struct FieldSeed {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub shape: ShapeSeed,
    pub each_way: bool,
    pub hidden: bool,
    /// The option a new object starts with, by its place in the list.
    pub start: Option<usize>,
}

pub enum ShapeSeed {
    /// The line that names the object in lists. At most one per kind, and first.
    Name,
    Line,
    Prose,
    Number,
    Tags,
    Flag,
    When,
    Order,
    /// The field of the object named by `target` that an impact changes.
    FieldOf,
    /// A dial: low, high, and bands of (low, high, words). Steps of one.
    Dial(i64, i64, &'static [(i64, i64, &'static str)]),
    Choice(&'static [&'static str]),
    /// A reference to an object of the kind with this key, or of any kind.
    Ref(Option<&'static str>),
    Refs(Option<&'static str>),
}

const fn seed(key: &'static str, label: &'static str, hint: &'static str, shape: ShapeSeed) -> FieldSeed {
    FieldSeed {
        key,
        label,
        hint,
        shape,
        each_way: false,
        hidden: false,
        start: None,
    }
}

const fn name(hint: &'static str) -> FieldSeed {
    seed("name", "name", hint, ShapeSeed::Name)
}

const fn line(key: &'static str, label: &'static str, hint: &'static str) -> FieldSeed {
    seed(key, label, hint, ShapeSeed::Line)
}

const fn prose(key: &'static str, label: &'static str, hint: &'static str) -> FieldSeed {
    seed(key, label, hint, ShapeSeed::Prose)
}

const fn dial(
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    bands: &'static [(i64, i64, &'static str)],
) -> FieldSeed {
    seed(key, label, hint, ShapeSeed::Dial(0, 10, bands))
}

const fn each_way(field: FieldSeed) -> FieldSeed {
    FieldSeed {
        each_way: true,
        ..field
    }
}

const fn hidden(field: FieldSeed) -> FieldSeed {
    FieldSeed { hidden: true, ..field }
}

const fn starting(field: FieldSeed, option: usize) -> FieldSeed {
    FieldSeed {
        start: Some(option),
        ..field
    }
}

const fn reference(key: &'static str, label: &'static str, hint: &'static str, kind: &'static str) -> FieldSeed {
    seed(key, label, hint, ShapeSeed::Ref(Some(kind)))
}

const fn references(key: &'static str, label: &'static str, hint: &'static str, kind: &'static str) -> FieldSeed {
    seed(key, label, hint, ShapeSeed::Refs(Some(kind)))
}

const fn notes(hint: &'static str) -> FieldSeed {
    prose("notes", "notes", hint)
}

const fn order(key: &'static str, label: &'static str) -> FieldSeed {
    hidden(seed(key, label, "kept by storypnt", ShapeSeed::Order))
}

const OVER_TIME: &[&str] = &["static", "dynamic"];

/// A stretch of a dial: from, to, and the words for it.
pub type BandSeed = (i64, i64, &'static str);

/// A content dial: key, label, what it covers, and its stretches.
pub type ContentDial = (&'static str, &'static str, &'static str, &'static [BandSeed]);

/// The four built-in content dials. (D-035)
pub const CONTENT: &[ContentDial] = &[
    (
        "sex",
        "sex",
        "sexual content: the most a scene may show, if it has any",
        &[
            (0, 0, "none"),
            (1, 1, "kissing"),
            (2, 2, "closed door"),
            (3, 3, "on page, not explicit"),
            (4, 4, "explicit"),
            (5, 5, "very explicit"),
        ],
    ),
    (
        "violence",
        "violence",
        "violence: the most a scene may show of it",
        &[
            (0, 0, "none"),
            (1, 1, "off the page"),
            (2, 2, "on page, not graphic"),
            (3, 3, "graphic"),
            (4, 4, "very graphic"),
        ],
    ),
    (
        "language",
        "language",
        "strong language: the most the prose may use",
        &[(0, 0, "none"), (1, 1, "mild"), (2, 2, "moderate"), (3, 3, "strong")],
    ),
    (
        "politics",
        "politics",
        "real-world politics: how much the prose may take up",
        &[
            (0, 0, "none"),
            (1, 1, "in the background"),
            (2, 2, "a theme"),
            (3, 3, "at the centre"),
        ],
    ),
];

/// Sentence and paragraph length (D-032): key, label, hint.
pub const LENGTHS: &[(&str, &str, &str)] = &[
    ("sentence", "sentence", "typical sentence length, in words"),
    (
        "sentence_spread",
        "sentence spread",
        "how far sentences stray from the typical length, in words",
    ),
    ("paragraph", "paragraph", "typical paragraph length, in sentences"),
    (
        "paragraph_spread",
        "paragraph spread",
        "how far paragraphs stray from the typical length, in sentences",
    ),
];

const PACE: &[(i64, i64, &str)] = &[
    (0, 1, "unhurried, lingering"),
    (2, 3, "measured"),
    (4, 6, "steady"),
    (7, 8, "brisk"),
    (9, 10, "breakneck"),
];

const TENSION: &[(i64, i64, &str)] = &[
    (0, 1, "at rest"),
    (2, 3, "uneasy"),
    (4, 6, "taut"),
    (7, 8, "gripping"),
    (9, 10, "unbearable"),
];

pub const KINDS: &[KindSeed] = &[
    KindSeed {
        key: "story",
        label: "story",
        plural: "Story",
        folded: false,
        single: true,
        fields: &[
            seed("name", "title", "the book's title", ShapeSeed::Name),
            line("logline", "logline", "the book in one sentence"),
            prose("premise", "premise", "what the book is about, at any length"),
            line("genre", "genre", "romance, thriller, literary, fantasy…"),
            line(
                "audience",
                "audience",
                "who it is for: adult, young adult, middle grade…",
            ),
            seed(
                "pov",
                "point of view",
                "whose eyes the book is seen through, and how closely",
                ShapeSeed::Choice(&[
                    "first person",
                    "close third",
                    "distant third",
                    "omniscient",
                    "second person",
                    "several",
                ]),
            ),
            seed(
                "tense",
                "tense",
                "the tense of the telling",
                ShapeSeed::Choice(&["past", "present"]),
            ),
            seed(
                "words",
                "words",
                "the length of the whole book, in words",
                ShapeSeed::Number,
            ),
            // Not `language`: that key is the content level for strong language.
            line(
                "spelling",
                "spelling",
                "the language and its spelling: English (UK), English (US)…",
            ),
            seed("themes", "themes", "what the book keeps returning to", ShapeSeed::Tags),
            dial("pace", "pace", "how quickly the telling moves", PACE),
            dial(
                "interiority",
                "interiority",
                "how much of the characters' thought is on the page",
                &[
                    (0, 1, "action only"),
                    (2, 3, "a little thought"),
                    (4, 6, "thought and action"),
                    (7, 8, "much inner life"),
                    (9, 10, "lives in their heads"),
                ],
            ),
            dial(
                "dialogue",
                "dialogue",
                "how much of the prose is talk",
                &[
                    (0, 1, "almost none"),
                    (2, 3, "sparing"),
                    (4, 6, "a fair share"),
                    (7, 8, "talk-heavy"),
                    (9, 10, "mostly talk"),
                ],
            ),
            dial(
                "description",
                "description",
                "how much the prose describes",
                &[
                    (0, 1, "bare"),
                    (2, 3, "spare"),
                    (4, 6, "enough to see by"),
                    (7, 8, "rich"),
                    (9, 10, "lavish"),
                ],
            ),
            dial(
                "humour",
                "humour",
                "how funny the book is",
                &[
                    (0, 1, "never funny"),
                    (2, 3, "the odd dry line"),
                    (4, 6, "light touches"),
                    (7, 8, "often funny"),
                    (9, 10, "a comedy"),
                ],
            ),
            dial(
                "darkness",
                "darkness",
                "how bleak the book gets",
                &[
                    (0, 1, "sunny"),
                    (2, 3, "mostly light"),
                    (4, 6, "light and shade"),
                    (7, 8, "dark"),
                    (9, 10, "bleak"),
                ],
            ),
            dial(
                "formality",
                "formality",
                "how formal the prose is",
                &[
                    (0, 1, "chatty, slangy"),
                    (2, 3, "relaxed"),
                    (4, 6, "plain"),
                    (7, 8, "formal"),
                    (9, 10, "elevated"),
                ],
            ),
        ],
        lengths: true,
        levels: true,
        ceilings: true,
        tail: &[
            seed(
                "banned",
                "banned",
                "words and phrases the prose must never use",
                ShapeSeed::Tags,
            ),
            notes("notes to the model: anything else it should know"),
        ],
    },
    KindSeed {
        key: "character",
        label: "character",
        plural: "Characters",
        folded: false,
        single: false,
        fields: &[
            name("what the story calls them"),
            seed("aliases", "aliases", "other names they go by", ShapeSeed::Tags),
            seed(
                "role",
                "role",
                "their part in the story",
                ShapeSeed::Choice(&[
                    "protagonist",
                    "antagonist",
                    "love interest",
                    "mentor",
                    "ally",
                    "rival",
                    "foil",
                    "minor",
                ]),
            ),
            line("pronouns", "pronouns", "she, he, they, or their own"),
            line("age", "age", "a number, or a phrase such as late forties"),
            seed(
                "adult",
                "adult",
                "recorded as an adult: needed when the age is not a number",
                ShapeSeed::Flag,
            ),
            line("appearance", "appearance", "what the eye notices first"),
            line(
                "voice",
                "voice",
                "how they talk: rhythm, pet words, what they never say",
            ),
            prose("backstory", "backstory", "where they come from"),
            line("want", "want", "what they are after, and would say so"),
            line("need", "need", "what they must learn or accept to be whole"),
            line("misbelief", "misbelief", "the wrong idea they live by"),
            line("wound", "wound", "what happened that still hurts"),
            line("fear", "fear", "what they would do almost anything to avoid"),
            line("strengths", "strengths", "what they are good at, or good for"),
            line("flaws", "flaws", "what trips them up"),
            seed(
                "arc",
                "arc",
                "where they end up, set against where they start",
                ShapeSeed::Choice(&[
                    "changes for the better",
                    "holds firm",
                    "is disillusioned",
                    "falls",
                    "is corrupted",
                ]),
            ),
            starting(
                seed(
                    "over_time",
                    "over time",
                    "static: no event changes them; dynamic: events can",
                    ShapeSeed::Choice(OVER_TIME),
                ),
                0,
            ),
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
            // Whether they live, as an event's impact leaves it: the checks
            // flag a character who is dead and yet in a scene. (D-040)
            starting(
                seed(
                    "alive",
                    "alive",
                    "yes; an impact on the event of their death makes it no",
                    ShapeSeed::Choice(&["yes", "no"]),
                ),
                0,
            ),
        ],
        lengths: false,
        levels: true,
        ceilings: false,
        tail: &[notes("anything else about them")],
    },
    KindSeed {
        key: "relationship",
        label: "relationship",
        plural: "Relationships",
        folded: false,
        single: false,
        fields: &[
            name("what the story calls them, if not by their two names"),
            reference("a", "first", "one of the two characters", "character"),
            reference("b", "second", "the other", "character"),
            seed(
                "kinds",
                "kind",
                "lovers, rivals, kin, old friends, teacher and pupil…",
                ShapeSeed::Tags,
            ),
            starting(
                seed(
                    "over_time",
                    "over time",
                    "static: no event changes it; dynamic: events can",
                    ShapeSeed::Choice(OVER_TIME),
                ),
                0,
            ),
            seed("since", "since", "when it began, in story time", ShapeSeed::When),
            prose("history", "history", "how they came to be what they are"),
            each_way(dial(
                "trust",
                "trust",
                "how far one relies on the other",
                &[
                    (0, 1, "none at all"),
                    (2, 3, "wary"),
                    (4, 6, "some"),
                    (7, 8, "a great deal"),
                    (9, 10, "complete"),
                ],
            )),
            each_way(dial(
                "affection",
                "affection",
                "how much one cares for the other",
                &[
                    (0, 1, "cold"),
                    (2, 3, "cool"),
                    (4, 6, "fond"),
                    (7, 8, "warm"),
                    (9, 10, "devoted"),
                ],
            )),
            each_way(dial(
                "respect",
                "respect",
                "how highly one thinks of the other",
                &[
                    (0, 1, "contempt"),
                    (2, 3, "little"),
                    (4, 6, "some"),
                    (7, 8, "a great deal"),
                    (9, 10, "awe"),
                ],
            )),
            each_way(dial(
                "attraction",
                "attraction",
                "how much one is drawn to the other",
                &[
                    (0, 1, "none"),
                    (2, 3, "a flicker"),
                    (4, 6, "drawn"),
                    (7, 8, "strongly drawn"),
                    (9, 10, "consumed"),
                ],
            )),
            dial(
                "tension",
                "tension",
                "how near the surface trouble is between them",
                &[
                    (0, 1, "at ease"),
                    (2, 3, "a little friction"),
                    (4, 6, "near the surface"),
                    (7, 8, "strained"),
                    (9, 10, "at breaking point"),
                ],
            ),
            seed(
                "power",
                "power",
                "where the power lies: below 0 with the first, above with the second",
                ShapeSeed::Dial(
                    -5,
                    5,
                    &[
                        (-5, -4, "all with the first"),
                        (-3, -2, "the first leads"),
                        (-1, 1, "evenly held"),
                        (2, 3, "the second leads"),
                        (4, 5, "all with the second"),
                    ],
                ),
            ),
        ],
        lengths: false,
        levels: true,
        ceilings: false,
        tail: &[],
    },
    KindSeed {
        key: "place",
        label: "place",
        plural: "Places",
        folded: false,
        single: false,
        fields: &[
            name("what the story calls it"),
            reference("part_of", "part of", "the larger place it is in", "place"),
            line("sort", "sort", "city, ship, kitchen, forest: what sort of place"),
            prose("description", "description", "what it is like, at length"),
            line("mood", "mood", "what it feels like to be here"),
            line("sights", "sights", "what the eye goes to first"),
            line("sounds", "sounds", "what can be heard"),
            line("smells", "smells", "what hangs in the air"),
            line("rules", "rules", "rules and hazards: what holds here and nowhere else"),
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
        lengths: false,
        levels: false,
        ceilings: false,
        tail: &[],
    },
    KindSeed {
        key: "group",
        label: "group",
        plural: "Groups",
        folded: false,
        single: false,
        fields: &[
            name("what the story calls it"),
            line("sort", "sort", "family, guild, crew, army, church…"),
            line("aims", "aims", "what it wants"),
            references("members", "members", "who belongs to it", "character"),
            line("resources", "resources", "what it has to work with"),
            line("reputation", "reputation", "what people say of it"),
            dial(
                "power",
                "power",
                "how much it can make happen",
                &[
                    (0, 1, "powerless"),
                    (2, 3, "small"),
                    (4, 6, "a force"),
                    (7, 8, "powerful"),
                    (9, 10, "rules its world"),
                ],
            ),
        ],
        lengths: false,
        levels: false,
        ceilings: false,
        tail: &[notes("anything else about it")],
    },
    KindSeed {
        key: "item",
        label: "item",
        plural: "Items",
        folded: false,
        single: false,
        fields: &[
            name("what the story calls it"),
            line("what", "what", "what it is"),
            seed(
                "holder",
                "held by",
                "who has it, or where it is, at the start",
                ShapeSeed::Ref(None),
            ),
            line("powers", "can do", "what it can do"),
        ],
        lengths: false,
        levels: false,
        ceilings: false,
        tail: &[notes("anything else about it")],
    },
    KindSeed {
        key: "lore",
        label: "lore",
        plural: "Lore",
        folded: false,
        single: false,
        fields: &[
            name("the law, custom or piece of history, in a line"),
            line("sort", "sort", "magic, custom, history, law, science…"),
            prose("details", "details", "the whole of it"),
        ],
        lengths: false,
        levels: false,
        ceilings: false,
        tail: &[],
    },
    KindSeed {
        key: "scenario",
        label: "scenario",
        plural: "Scenarios",
        folded: false,
        single: false,
        fields: &[
            name("the situation, in a line"),
            references("who", "who", "who is caught in it", "character"),
            reference("where", "where", "where it happens", "place"),
            line("pressure", "pressure", "what pushes on them"),
            line("stakes", "stakes", "what they stand to win or lose"),
            dial(
                "balance",
                "balance",
                "how evenly matched the sides are",
                &[
                    (0, 1, "a rout"),
                    (2, 3, "lopsided"),
                    (4, 6, "uneven"),
                    (7, 8, "close"),
                    (9, 10, "dead even"),
                ],
            ),
            dial(
                "directness",
                "directness",
                "how openly the sides clash",
                &[
                    (0, 1, "unspoken"),
                    (2, 3, "veiled"),
                    (4, 6, "open at times"),
                    (7, 8, "open"),
                    (9, 10, "head on"),
                ],
            ),
            line("resolution", "resolution", "how it could end"),
        ],
        lengths: false,
        levels: false,
        ceilings: false,
        tail: &[notes("anything else about it")],
    },
    KindSeed {
        key: "arc",
        label: "arc",
        plural: "Arcs",
        folded: false,
        single: false,
        fields: &[
            name("what the story calls it"),
            seed(
                "sort",
                "kind",
                "what sort of throughline it is",
                ShapeSeed::Choice(&["main plot", "subplot", "character", "relationship", "mystery", "theme"]),
            ),
            seed(
                "about",
                "about",
                "whose arc it is: a character, a relationship, a group",
                ShapeSeed::Ref(None),
            ),
            line("summary", "summary", "where it starts and where it ends"),
            dial(
                "weight",
                "weight",
                "how much of the book it takes up",
                &[
                    (0, 1, "a thread"),
                    (2, 3, "minor"),
                    (4, 6, "a strand"),
                    (7, 8, "major"),
                    (9, 10, "the spine"),
                ],
            ),
        ],
        lengths: false,
        levels: true,
        ceilings: false,
        tail: &[notes("anything else about it")],
    },
    KindSeed {
        key: "event",
        label: "event",
        plural: "Events",
        folded: false,
        single: false,
        fields: &[
            seed("name", "summary", "what happens, in a line", ShapeSeed::Name),
            reference("chapter", "chapter", "the chapter that tells it", "chapter"),
            seed(
                "when",
                "when",
                "when it happens, by the story's calendar or in a few words",
                ShapeSeed::When,
            ),
            reference("where", "where", "where it happens", "place"),
            references("who", "who", "the characters in it", "character"),
            references("groups", "groups", "the groups in it", "group"),
            references("arcs", "arcs", "the arcs it belongs to", "arc"),
            references("caused_by", "caused by", "earlier events that led to it", "event"),
            starting(
                seed(
                    "scope",
                    "scope",
                    "plot: the cast's doing; world: what happens to them",
                    ShapeSeed::Choice(&["plot", "world"]),
                ),
                0,
            ),
            starting(
                seed(
                    "shown",
                    "shown",
                    "how the book tells it",
                    ShapeSeed::Choice(&["on the page", "reported", "implied", "backstory"]),
                ),
                0,
            ),
            dial(
                "magnitude",
                "magnitude",
                "how big it is in this story's world",
                &[
                    (0, 1, "a ripple"),
                    (2, 3, "small"),
                    (4, 6, "notable"),
                    (7, 8, "major"),
                    (9, 10, "world-changing"),
                ],
            ),
            dial(
                "tension",
                "tension",
                "how much the reader should be on edge here",
                TENSION,
            ),
        ],
        lengths: false,
        levels: true,
        ceilings: false,
        tail: &[
            notes("anything else whoever drafts it should know"),
            order("telling", "telling order"),
            order("time", "story time"),
        ],
    },
    KindSeed {
        key: "impact",
        label: "impact",
        plural: "Impacts",
        folded: true,
        single: false,
        fields: &[
            reference("event", "event", "the event that has this effect", "event"),
            seed(
                "target",
                "on",
                "who or what it changes: a character, arc, relationship, group, place",
                ShapeSeed::Ref(None),
            ),
            seed(
                "amount",
                "amount",
                "how much better (+) or worse (−) off it leaves them",
                ShapeSeed::Dial(
                    -5,
                    5,
                    &[
                        (-5, -4, "ruinous"),
                        (-3, -2, "a heavy blow"),
                        (-1, -1, "a setback"),
                        (0, 0, "no change"),
                        (1, 1, "a lift"),
                        (2, 3, "a real gain"),
                        (4, 5, "a triumph"),
                    ],
                ),
            ),
            line("what", "what", "what changes, in a few words"),
            seed(
                "field",
                "field",
                "the field it changes, if it changes one",
                ShapeSeed::FieldOf,
            ),
            seed(
                "direction",
                "direction",
                "for a field held each way: which way it changes",
                ShapeSeed::Choice(&["both ways", "first to second", "second to first"]),
            ),
            line("change", "to", "+2 or −1 moves a dial; anything else is the new value"),
        ],
        lengths: false,
        levels: false,
        ceilings: false,
        tail: &[],
    },
    KindSeed {
        key: "fact",
        label: "fact",
        plural: "Facts",
        folded: false,
        single: false,
        fields: &[
            seed("name", "statement", "what is so, in a line", ShapeSeed::Name),
            starting(
                seed(
                    "truth",
                    "truth",
                    "false: believed by some, but not so",
                    ShapeSeed::Choice(&["true", "false"]),
                ),
                0,
            ),
            seed("about", "about", "who or what it concerns", ShapeSeed::Refs(None)),
        ],
        lengths: false,
        levels: false,
        ceilings: false,
        tail: &[notes("anything else about it")],
    },
    KindSeed {
        key: "knowledge",
        label: "knowledge",
        plural: "Knowledge",
        folded: true,
        single: false,
        fields: &[
            reference("fact", "fact", "what is known", "fact"),
            reference("holder", "who", "the character who knows it", "character"),
            seed(
                "reader",
                "the reader",
                "the reader knows it, not a character",
                ShapeSeed::Flag,
            ),
            reference(
                "since",
                "since",
                "the event from which it is known (empty: from the start)",
                "event",
            ),
            seed(
                "how",
                "how",
                "how it came to be known",
                ShapeSeed::Choice(&["saw it", "was told", "worked it out", "believes it wrongly"]),
            ),
        ],
        lengths: false,
        levels: false,
        ceilings: false,
        tail: &[],
    },
    KindSeed {
        key: "technique",
        label: "technique",
        plural: "Techniques",
        folded: false,
        single: false,
        fields: &[
            name("what the story calls it"),
            seed(
                "sort",
                "kind",
                "the effect wanted",
                ShapeSeed::Choice(&[
                    "dramatic irony",
                    "mystery",
                    "foreshadowing",
                    "red herring",
                    "flashback",
                    "unreliable narrator",
                    "cliffhanger",
                    "ticking clock",
                    "motif",
                    "reversal",
                    "callback",
                    "parallel",
                ]),
            ),
            seed(
                "about",
                "about",
                "the facts, events, people or things it works on",
                ShapeSeed::Refs(None),
            ),
            reference("starts", "starts", "where it starts in the telling: a setup", "event"),
            reference("turns", "turns", "where it turns, if it does: a trigger", "event"),
            reference("ends", "ends", "where it ends: a payoff, a reveal", "event"),
            dial(
                "intensity",
                "intensity",
                "how strongly the reader should feel it",
                &[
                    (0, 1, "a whisper"),
                    (2, 3, "light"),
                    (4, 6, "clear"),
                    (7, 8, "strong"),
                    (9, 10, "overwhelming"),
                ],
            ),
            dial(
                "subtlety",
                "subtlety",
                "how far it is hidden from the reader",
                &[
                    (0, 1, "spelled out"),
                    (2, 3, "plain"),
                    (4, 6, "deft"),
                    (7, 8, "subtle"),
                    (9, 10, "nearly hidden"),
                ],
            ),
        ],
        lengths: false,
        levels: false,
        ceilings: false,
        tail: &[notes("how it should play")],
    },
    KindSeed {
        key: "part",
        label: "part",
        plural: "Parts",
        folded: false,
        single: false,
        fields: &[
            seed("name", "title", "the part's title", ShapeSeed::Name),
            line("summary", "summary", "what happens in it, in a line"),
            seed("words", "words", "its length in words", ShapeSeed::Number),
        ],
        lengths: false,
        levels: true,
        ceilings: true,
        tail: &[notes("notes to the model for this part"), order("order", "order")],
    },
    KindSeed {
        key: "chapter",
        label: "chapter",
        plural: "Chapters",
        folded: false,
        single: false,
        fields: &[
            seed("name", "title", "the chapter's title", ShapeSeed::Name),
            reference("part", "part", "the part it is in", "part"),
            line("summary", "summary", "what happens in it, in a line"),
            seed("words", "words", "its length in words", ShapeSeed::Number),
        ],
        lengths: true,
        levels: true,
        ceilings: true,
        tail: &[notes("notes to the model for this chapter"), order("order", "order")],
    },
    KindSeed {
        key: "scene",
        label: "scene",
        plural: "Scenes",
        folded: false,
        single: false,
        fields: &[
            seed(
                "name",
                "title",
                "its title, if not the summary of its first event",
                ShapeSeed::Name,
            ),
            references("tells", "tells", "the events it tells, in order", "event"),
            reference("pov", "point of view", "whose eyes it is seen through", "character"),
            reference(
                "place",
                "place",
                "where it is set, if not where its events are",
                "place",
            ),
            line("daytime", "time of day", "dawn, noon, the small hours…"),
            line("weather", "weather", "what the sky is doing"),
            line("goal", "goal", "what the point-of-view character wants here"),
            line("conflict", "conflict", "what stands in the way"),
            line("outcome", "outcome", "how it ends for them"),
            seed("words", "words", "its length in words", ShapeSeed::Number),
            dial("pace", "pace", "how quickly it moves", PACE),
            dial("tension", "tension", "how much the reader should be on edge", TENSION),
            seed("final", "final", "the author is done with it", ShapeSeed::Flag),
        ],
        lengths: true,
        levels: true,
        ceilings: false,
        tail: &[
            // Which model drafts the scene, where the author has chosen one;
            // otherwise the run's, or one chosen for its content levels in
            // providers.ini. (GEN-016)
            line(
                "model",
                "model",
                "the model that drafts it, by its name in providers.ini",
            ),
            notes("notes to the model for this scene"),
            hidden(line("current", "current version", "kept by storypnt")),
        ],
    },
    KindSeed {
        key: "topic",
        label: "topic",
        plural: "Topics",
        folded: true,
        single: false,
        fields: &[
            name("what some readers would want to be warned about"),
            line("covers", "covers", "what it takes in"),
        ],
        lengths: false,
        levels: false,
        ceilings: false,
        tail: &[],
    },
    KindSeed {
        key: "content_note",
        label: "content note",
        plural: "Content notes",
        folded: true,
        single: false,
        fields: &[
            reference(
                "topic",
                "topic",
                "what some readers would want to be warned about",
                "topic",
            ),
            seed("on", "on", "the event or scene it is in", ShapeSeed::Ref(None)),
            seed(
                "shown",
                "shown",
                "how it is shown",
                ShapeSeed::Choice(&["in detail", "on the page", "only mentioned"]),
            ),
        ],
        lengths: false,
        levels: false,
        ceilings: false,
        tail: &[],
    },
    // What a book carries when it goes out, kept apart from the story's own
    // sheet: no brief or model is ever sent it, and the author's address
    // is in it. (OUT-005)
    KindSeed {
        key: "publishing",
        label: "publishing",
        plural: "Publishing",
        folded: true,
        single: true,
        fields: &[
            seed(
                "name",
                "author",
                "the name the book is published under: yours, or a pen name",
                ShapeSeed::Name,
            ),
            line("subtitle", "subtitle", "a line beneath the title, if there is one"),
            prose(
                "contributors",
                "contributors",
                "anyone else credited, a line each, with what they did: Ana Ruiz, translator",
            ),
            line("series", "series", "the series the book belongs to, if any"),
            seed(
                "series_number",
                "number in series",
                "its place in the series",
                ShapeSeed::Number,
            ),
            prose("description", "description", "the words a store shows beside the book"),
            line(
                "publisher",
                "publisher",
                "who publishes it: you, your imprint, or a press",
            ),
            line("isbn_ebook", "ebook ISBN", "the ebook's own ISBN, if it has one"),
            line("isbn_print", "print ISBN", "the printed book's ISBN, if it has one"),
            seed(
                "categories",
                "categories",
                "where stores shelve it: BISAC or Thema codes, or plain words",
                ShapeSeed::Tags,
            ),
            seed(
                "keywords",
                "keywords",
                "words a reader might search a store for",
                ShapeSeed::Tags,
            ),
            line("rights", "rights", "the copyright line: © 2027 Ana Ruiz"),
            prose(
                "ai_use",
                "use of AI",
                "what models wrote or changed, in your words, for stores and readers",
            ),
            prose("dedication", "dedication", "for the page after the title"),
            prose(
                "acknowledgements",
                "acknowledgements",
                "thanks, at the back of the book",
            ),
            prose("about", "about the author", "a few lines about you, at the back"),
            seed(
                "content_notes",
                "content notes",
                "whether an ebook lists the book's content notes for its readers, and where",
                ShapeSeed::Choice(&["at the front", "at the back", "not at all"]),
            ),
            prose(
                "contact",
                "contact",
                "for a manuscript's first page: your legal name, address, phone and email",
            ),
        ],
        lengths: false,
        levels: false,
        ceilings: false,
        tail: &[],
    },
];

/// The topics a new story offers for content notes. (D-035)
pub const TOPICS: &[&str] = &[
    "death of a parent",
    "death of a child",
    "suicide",
    "self-harm",
    "sexual assault",
    "abuse",
    "death of an animal",
    "pregnancy loss",
    "addiction",
    "torture",
    "bigotry",
];

/// A field as the seeder writes it: the seed's own settings, or one made
/// from the content and length tables.
struct Planned {
    key: String,
    label: String,
    hint: String,
    shape: &'static str,
    is_name: bool,
    range: Option<(i64, i64)>,
    bands: &'static [(i64, i64, &'static str)],
    options: &'static [&'static str],
    target: Option<&'static str>,
    each_way: bool,
    content: Option<&'static str>,
    ceiling: bool,
    hidden: bool,
    start: Option<usize>,
}

fn planned(seed: &FieldSeed) -> Planned {
    let mut plan = Planned {
        key: seed.key.to_string(),
        label: seed.label.to_string(),
        hint: seed.hint.to_string(),
        shape: "line",
        is_name: false,
        range: None,
        bands: &[],
        options: &[],
        target: None,
        each_way: seed.each_way,
        content: None,
        ceiling: false,
        hidden: seed.hidden,
        start: seed.start,
    };
    match seed.shape {
        ShapeSeed::Name => plan.is_name = true,
        ShapeSeed::Line => {}
        ShapeSeed::Prose => plan.shape = "prose",
        ShapeSeed::Number => plan.shape = "number",
        ShapeSeed::Tags => plan.shape = "tags",
        ShapeSeed::Flag => plan.shape = "flag",
        ShapeSeed::When => plan.shape = "when",
        ShapeSeed::Order => plan.shape = "order",
        ShapeSeed::FieldOf => plan.shape = "field",
        ShapeSeed::Dial(low, high, bands) => {
            plan.shape = "dial";
            plan.range = Some((low, high));
            plan.bands = bands;
        }
        ShapeSeed::Choice(options) => {
            plan.shape = "choice";
            plan.options = options;
        }
        ShapeSeed::Ref(target) => {
            plan.shape = "ref";
            plan.target = target;
        }
        ShapeSeed::Refs(target) => {
            plan.shape = "refs";
            plan.target = target;
        }
    }
    plan
}

/// Every field of a kind, in sheet order, as the seeder writes them.
fn plan(kind: &KindSeed) -> Vec<Planned> {
    let mut fields: Vec<Planned> = kind.fields.iter().map(planned).collect();
    if kind.lengths {
        for &(key, label, hint) in LENGTHS {
            fields.push(planned(&seed(key, label, hint, ShapeSeed::Number)));
        }
    }
    for &(key, label, hint, bands) in CONTENT {
        let high = bands.last().map_or(0, |band| band.1);
        if kind.levels {
            let mut level = planned(&seed(key, label, hint, ShapeSeed::Dial(0, high, bands)));
            level.content = Some(key);
            fields.push(level);
        }
        if kind.ceilings {
            let mut ceiling = planned(&seed(key, label, hint, ShapeSeed::Dial(0, high, bands)));
            ceiling.key = format!("{key}_ceiling");
            ceiling.label = format!("{label} ceiling");
            ceiling.hint = format!("the most anything under it may reach: {hint}");
            ceiling.content = Some(key);
            ceiling.ceiling = true;
            fields.push(ceiling);
        }
    }
    fields.extend(kind.tail.iter().map(planned));
    fields
}

impl Store {
    /// A kind of the author's own that took a key a later format gives a
    /// built-in kind (a kind labelled Publishing, before format 4 had one)
    /// is given the next free key, as `define` would have given it then,
    /// so the seed does not take it for its own. Taken away or not, it
    /// stays the author's, with its objects. (FILE-003)
    fn move_aside_own_kind(&self, key: &str) -> Result<(), String> {
        let own = self.first("SELECT id FROM kind WHERE key = ?1 AND built_in = 0", [key], |row| {
            row.get::<_, String>(0)
        })?;
        let Some(own) = own else { return Ok(()) };
        let mut n = 2;
        loop {
            let free = format!("{key}_{n}");
            let taken = self
                .first("SELECT 1 FROM kind WHERE key = ?1", [free.as_str()], |row| {
                    row.get::<_, i64>(0)
                })?
                .is_some();
            if !taken {
                return self
                    .run("UPDATE kind SET key = ?2 WHERE id = ?1", params![own, free])
                    .map(|_| ());
            }
            n += 1;
        }
    }

    /// Write the built-in kinds into a story file, adding what is missing:
    /// everything, for a new file; for an upgraded one, the kinds and fields
    /// its format did not have. A kind or field already there keeps its id
    /// and its settings, and takes the place the seed gives it. The story's
    /// own object is made, called `title`, if there is none.
    pub(super) fn seed_built_in(&self, title: &str) -> Result<(), String> {
        let mut kinds = Vec::new();
        for (position, kind) in KINDS.iter().enumerate() {
            self.move_aside_own_kind(kind.key)?;
            let id = match self.kind_by_key(kind.key)? {
                Some(found) => {
                    self.run(
                        "UPDATE kind SET position = ?2, folded = ?3, single = ?4 WHERE id = ?1",
                        params![found.id.as_str(), position as i64, kind.folded, kind.single],
                    )?;
                    found.id
                }
                None => {
                    let id = Id(self.new_id()?);
                    self.run(
                        "INSERT INTO kind (id, key, label, plural, position, built_in, folded, single)
                         VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7)",
                        params![
                            id.as_str(),
                            kind.key,
                            kind.label,
                            kind.plural,
                            position as i64,
                            kind.folded,
                            kind.single
                        ],
                    )?;
                    if kind.key == "topic" {
                        self.seed_topics(&id)?;
                    }
                    id
                }
            };
            kinds.push((kind, id));
        }
        // References name their kind by id, so every kind is written first.
        for (kind, id) in &kinds {
            let planned = plan(kind);
            let count = planned.len() as i64;
            for (position, field) in planned.into_iter().enumerate() {
                self.seed_field(id, position as i64, &field)?;
            }
            // Fields that are not the seed's (the author's own) follow it,
            // in the order they had.
            self.run(
                "UPDATE field SET position = position + ?2 WHERE kind_id = ?1 AND built_in = 0",
                params![id.as_str(), count],
            )?;
        }
        // A kind the story holds one of has it from the start: the story's
        // own sheet, called `title`, and its publishing details.
        for (kind, id) in &kinds {
            if !kind.single {
                continue;
            }
            let has_one = self
                .first(
                    "SELECT 1 FROM object WHERE kind_id = ?1 AND deleted = 0",
                    [id.as_str()],
                    |_| Ok(()),
                )?
                .is_some();
            if has_one {
                continue;
            }
            let object = self.insert_object(id)?;
            if kind.key == "story" {
                let name = self
                    .first(
                        "SELECT id FROM field WHERE kind_id = ?1 AND is_name = 1",
                        [id.as_str()],
                        |row| row.get::<_, String>(0),
                    )?
                    .ok_or("the story kind has no title field")?;
                let title = if title.trim().is_empty() {
                    "Untitled"
                } else {
                    title.trim()
                };
                self.put_value(&object, &Id(name), Side::Both, Some(&Value::Text(title.to_string())))?;
            }
            self.start_values(&object, id)?;
        }
        Ok(())
    }

    /// Write one field of a built-in kind, with its bands or its options,
    /// unless the kind has it already; then give it its place.
    fn seed_field(&self, kind: &Id, position: i64, field: &Planned) -> Result<(), String> {
        let existing = self.first(
            "SELECT id FROM field WHERE kind_id = ?1 AND key = ?2",
            [kind.as_str(), field.key.as_str()],
            |row| row.get::<_, String>(0),
        )?;
        if let Some(existing) = existing {
            self.run(
                "UPDATE field SET position = ?2 WHERE id = ?1",
                params![existing, position],
            )?;
            return Ok(());
        }
        let id = self.new_id()?;
        let target = match field.target {
            Some(key) => Some(
                self.kind_by_key(key)?
                    .ok_or_else(|| format!("a built-in field points at a kind that is not there: {key}"))?
                    .id,
            ),
            None => None,
        };
        self.run(
            "INSERT INTO field (id, kind_id, key, label, hint, type, is_name, position, built_in,
                                low, high, step, target, each_way, content, ceiling, hidden)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![
                id,
                kind.as_str(),
                field.key,
                field.label,
                field.hint,
                field.shape,
                field.is_name,
                position,
                field.range.map(|(low, _)| low),
                field.range.map(|(_, high)| high),
                field.range.map(|_| 1),
                target.as_ref().map(Id::as_str),
                field.each_way,
                field.content,
                field.ceiling,
                field.hidden,
            ],
        )?;
        for (low, high, words) in field.bands {
            self.run(
                "INSERT INTO band (field_id, low, high, words) VALUES (?1, ?2, ?3, ?4)",
                params![id, low, high, words],
            )?;
        }
        let mut start = None;
        for (position, label) in field.options.iter().enumerate() {
            let option = self.new_id()?;
            self.run(
                "INSERT INTO choice (id, field_id, label, position) VALUES (?1, ?2, ?3, ?4)",
                params![option, id, label, position as i64],
            )?;
            if field.start == Some(position) {
                start = Some(Value::Text(option));
            }
        }
        if let Some(start) = start {
            self.run(
                "UPDATE field SET start = ?2 WHERE id = ?1",
                params![id, to_sql(Some(&start))],
            )?;
            // Objects already in the story (from an older format) start
            // there too, as a new one would.
            self.run(
                "INSERT OR IGNORE INTO value (object_id, field_id, side, value)
                 SELECT object.id, ?2, '', ?3 FROM object WHERE object.kind_id = ?1",
                params![kind.as_str(), id, to_sql(Some(&start))],
            )?;
        }
        Ok(())
    }

    /// Give a new object the values its kind's fields start with. They are
    /// part of making it, not changes of their own.
    pub fn start_values(&self, object: &Id, kind: &Id) -> Result<(), String> {
        self.run(
            "INSERT OR IGNORE INTO value (object_id, field_id, side, value)
             SELECT ?1, id, '', start FROM field
             WHERE kind_id = ?2 AND deleted = 0 AND start IS NOT NULL",
            [object.as_str(), kind.as_str()],
        )?;
        Ok(())
    }

    fn seed_topics(&self, kind: &Id) -> Result<(), String> {
        // The topic kind's fields are written later, so its name field is
        // made here, ahead of them, for the names to have a place to go.
        let name = self.new_id()?;
        self.run(
            "INSERT INTO field (id, kind_id, key, label, hint, type, is_name, position, built_in)
             VALUES (?1, ?2, 'name', 'name', 'what some readers would want to be warned about', 'line', 1, 0, 1)",
            params![name, kind.as_str()],
        )?;
        for (position, topic) in TOPICS.iter().enumerate() {
            let object = self.new_id()?;
            self.run(
                "INSERT INTO object (id, kind_id, position, created) VALUES (?1, ?2, ?3, ?4)",
                params![object, kind.as_str(), position as i64 + 1, now()],
            )?;
            self.run(
                "INSERT INTO value (object_id, field_id, side, value) VALUES (?1, ?2, '', ?3)",
                params![object, name, topic],
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_named_by_its_first_field_if_it_has_a_name_at_all() {
        for kind in KINDS {
            let names: Vec<usize> = kind
                .fields
                .iter()
                .enumerate()
                .filter(|(_, field)| matches!(field.shape, ShapeSeed::Name))
                .map(|(index, _)| index)
                .collect();
            assert!(names.len() <= 1, "{} has two name fields", kind.key);
            if let Some(index) = names.first() {
                assert_eq!(*index, 0, "{}: the name comes first", kind.key);
            }
        }
    }

    #[test]
    fn the_bands_of_every_dial_cover_its_whole_range_once() {
        for kind in KINDS {
            for field in plan(kind) {
                let Some((low, high)) = field.range else { continue };
                let mut next = low;
                for (band_low, band_high, words) in field.bands {
                    assert_eq!(*band_low, next, "{}.{} has a gap or overlap", kind.key, field.key);
                    assert!(band_high >= band_low && !words.is_empty());
                    next = band_high + 1;
                }
                assert_eq!(next, high + 1, "{}.{} stops short", kind.key, field.key);
            }
        }
    }

    /// A dial's line reads bar, number, words. On an 80-column screen that
    /// leaves the words 22 columns before they would have to be cut short.
    #[test]
    fn the_words_of_every_band_fit_beside_the_bar_on_a_narrow_screen() {
        for kind in KINDS {
            for field in plan(kind) {
                for (_, _, words) in field.bands {
                    assert!(words.chars().count() <= 22, "{}.{}: {words}", kind.key, field.key);
                }
            }
        }
    }

    #[test]
    fn keys_are_unique_within_a_kind_and_kinds_are_unique() {
        for kind in KINDS {
            let mut keys: Vec<String> = plan(kind).into_iter().map(|field| field.key).collect();
            let count = keys.len();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), count, "{}", kind.key);
        }
        let mut kinds: Vec<&str> = KINDS.iter().map(|kind| kind.key).collect();
        kinds.sort_unstable();
        kinds.dedup();
        assert_eq!(kinds.len(), KINDS.len());
    }

    #[test]
    fn every_reference_points_at_a_built_in_kind() {
        for kind in KINDS {
            for field in plan(kind) {
                if let Some(target) = field.target {
                    assert!(
                        KINDS.iter().any(|other| other.key == target),
                        "{}.{} points at {target}",
                        kind.key,
                        field.key
                    );
                }
            }
        }
    }

    #[test]
    fn a_start_names_an_option_that_exists() {
        for kind in KINDS {
            for field in plan(kind) {
                if let Some(start) = field.start {
                    assert!(start < field.options.len(), "{}.{}", kind.key, field.key);
                }
            }
        }
    }

    /// The label column of a sheet is as wide as its longest label, so a
    /// long one costs every row its room.
    #[test]
    fn labels_are_short() {
        for kind in KINDS {
            for field in plan(kind) {
                assert!(field.label.chars().count() <= 16, "{}.{}", kind.key, field.key);
            }
        }
    }
}

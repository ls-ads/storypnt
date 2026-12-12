//! Beat templates: a few common shapes of a story, each a list of
//! placeholder events to start a plot from and then rename, move or cut.
//! A new story can start from one, and an arc can be given one, its beats
//! added as events of that arc. (FILE-008, PLOT-010) Pure.
//!
//! They are the old, shared shapes any book on craft describes, named
//! plainly; none is any one author's system.

/// One template: what it is called, a line on what it suits, and its
/// beats, each an event's summary and a note on what the beat does.
pub struct Template {
    pub name: &'static str,
    pub about: &'static str,
    pub beats: &'static [(&'static str, &'static str)],
}

pub const TEMPLATES: &[Template] = &[
    Template {
        name: "three-act",
        about: "set up, confront, resolve: the shape most novels share",
        beats: &[
            (
                "Opening image",
                "the world and the lead as they are before anything changes",
            ),
            ("Inciting incident", "what breaks the everyday and starts the story"),
            ("First turn", "the lead commits; there is no going back"),
            ("Rising trouble", "each try costs more, and the stakes climb"),
            (
                "Midpoint",
                "a reversal or revelation that changes what the story is about",
            ),
            ("Things fall apart", "the opposition closes in; plans fail"),
            ("Lowest point", "all seems lost"),
            ("Second turn", "a new understanding gives the lead a last way through"),
            ("Climax", "the final confrontation, won or lost on the lead's choice"),
            ("Resolution", "the new everyday, and what the change has cost"),
        ],
    },
    Template {
        name: "five-act",
        about: "the dramatic pyramid: exposition, rise, climax, fall, catastrophe or resolution",
        beats: &[
            ("Exposition", "who, where, and the tension already present"),
            ("Exciting force", "the act that sets the conflict going"),
            ("Rising action", "complications mount toward the turn"),
            ("Climax", "the turning point, at the middle of the story"),
            ("Falling action", "consequences unwind; a last moment of suspense"),
            ("Catastrophe or resolution", "the ending the turn has made inevitable"),
        ],
    },
    Template {
        name: "mystery",
        about: "a crime, an investigation, false leads, and the truth",
        beats: &[
            ("The crime", "what happened, seen or found"),
            (
                "The investigator takes it on",
                "why this person, and what they stand to lose",
            ),
            ("First clues", "what the scene and the witnesses give"),
            ("A false lead", "a suspect or theory that seems to fit"),
            (
                "A second crime or a threat",
                "the stakes rise; the culprit is still at work",
            ),
            ("The clue that changes everything", "what was missed, seen at last"),
            ("The confrontation", "the culprit faced, the truth laid out"),
            ("Aftermath", "what the truth leaves behind"),
        ],
    },
    Template {
        name: "romance",
        about: "two people meet, are kept apart, and choose each other or not",
        beats: &[
            ("Before", "each of them alone, and what they lack"),
            ("The meeting", "they meet, and it goes wrong or too well"),
            ("Drawn together", "a reason to keep meeting"),
            ("Growing close", "what each sees in the other"),
            ("The obstacle", "what keeps them apart, outside or within"),
            ("The break", "they part, and it seems for good"),
            ("The grand choice", "one of them risks everything"),
            ("Together, or not", "how it ends for them"),
        ],
    },
];

/// The template called `name`, in any case.
pub fn named(name: &str) -> Option<&'static Template> {
    TEMPLATES
        .iter()
        .find(|template| template.name.eq_ignore_ascii_case(name.trim()))
}

/// The templates' names, for a message that lists them.
pub fn names() -> String {
    TEMPLATES
        .iter()
        .map(|template| template.name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The answer when a template is not known, naming the ones there are.
pub fn unknown(name: &str) -> String {
    format!("there is no beat template called {name}: there are {}", names())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_has_beats_and_a_unique_name() {
        for template in TEMPLATES {
            assert!(template.beats.len() >= 5, "{}", template.name);
            assert_eq!(TEMPLATES.iter().filter(|other| other.name == template.name).count(), 1);
        }
        assert_eq!(named("Three-Act").map(|template| template.name), Some("three-act"));
        assert!(unknown("x").contains("three-act, five-act, mystery, romance"));
    }
}

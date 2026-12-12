//! Checks: what a draft, or the plan itself, gets wrong against the story,
//! found by plain rules. (CHECK-011, CHECK-002, CHECK-004, CHECK-008,
//! CHECK-009, TEXT-010)
//!
//! A check only reports. It never changes a word of prose or a value in
//! the story, and it never gives a draft a score: each finding is one thing
//! a careful reader would catch, said plainly, with the records it goes
//! against (CHECK-006). Pure: one story and its prose always give the same
//! findings in the same order, so the tests can pin them down (ENG-011).

mod accents;
mod alive;
mod draft;
mod markup;
mod measure;
mod state;
mod telling;
mod words;

pub use draft::{Drafts, LENGTH_TOLERANCE};
pub use measure::{Measure, measure, median};
pub use state::state;

use crate::compile::Book;
use crate::model::Id;
use crate::world::World;

/// One thing a check found.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub check: Check,
    /// The scene it is in, by its place in reading order, if it is in one.
    pub scene: Option<usize>,
    /// The records it goes against, the one to go to first.
    pub about: Vec<Id>,
    /// What was found, in plain words.
    pub text: String,
    /// Where in the draft it was found: its words as written, to go to.
    /// `None` for a finding about the plan, or the whole draft. (CHECK-004)
    pub place: Option<String>,
}

/// Which check found something. The plan's come first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Check {
    /// An author's scene with no event to tell. (CHECK-002)
    Untold,
    /// An event that happens before its cause.
    Cause,
    /// A technique set up and never paid off.
    Setup,
    /// A payoff that comes before its setup in the telling.
    Payoff,
    /// Dramatic irony spent before it begins: the character has learned
    /// the secret already.
    Irony,
    /// Dramatic irony that has not opened where it starts: the book has
    /// not told the reader the secret by then.
    Withheld,
    /// One character's view of another shifted by an event the first is
    /// absent from. (CHECK-009)
    Seeing,
    /// An arc that does not end on the page.
    Arc,
    /// A character in an event's `who` who is dead by then. (CHECK-011)
    Dead,
    /// A name found nowhere in the story. (CHECK-011)
    Name,
    /// A draft's length against its target.
    Length,
    /// How long a draft's sentences run against their target. (TEXT-010)
    Sentences,
    /// How long its paragraphs run against theirs.
    Paragraphs,
    /// A phrase the story bans.
    Banned,
    /// Strong language past the scene's level. (CHECK-008)
    Language,
    /// Narration in the other tense from the story's. (CHECK-011)
    Tense,
    /// Narration in another person than the story's point of view.
    Person,
    /// A scene seen through a character's eyes who is not named in it.
    Viewpoint,
    /// A character who speaks in a scene whose events do not have them.
    Speaker,
    /// A character who speaks in a scene though dead by then. (CHECK-011)
    DeadSpeaks,
    /// A phrase that comes again and again in one scene.
    Repeated,
    /// A mark the prose may not carry, such as Markdown's bold or a
    /// heading, which would reach the reader as bare characters.
    Markup,
    /// Not a rule: what a model said reading a draft in a run, kept by the
    /// run and listed beside the checks' own. `book` and `scene` never
    /// find it. (CHECK-008)
    Read,
}

impl Check {
    /// A few words for the sort of finding, as a list shows it.
    pub fn label(self) -> &'static str {
        match self {
            Check::Untold => "scene with no event",
            Check::Cause => "effect before cause",
            Check::Setup => "setup with no payoff",
            Check::Payoff => "payoff before setup",
            Check::Irony => "irony already spent",
            Check::Withheld => "irony kept from the reader",
            Check::Seeing => "changed while away",
            Check::Arc => "arc with no ending",
            Check::Dead => "dead but there",
            Check::Name => "name not in the story",
            Check::Length => "length",
            Check::Sentences => "sentences",
            Check::Paragraphs => "paragraphs",
            Check::Banned => "banned phrase",
            Check::Language => "strong language",
            Check::Tense => "tense",
            Check::Person => "person",
            Check::Viewpoint => "point of view",
            Check::Speaker => "speaker not in the scene",
            Check::DeadSpeaks => "dead but speaks",
            Check::Repeated => "repeated phrase",
            Check::Markup => "stray mark",
            Check::Read => "read by a model",
        }
    }

    /// Whether it checks the plan, rather than a draft.
    pub fn of_the_plan(self) -> bool {
        self < Check::Name
    }
}

/// Every finding about the book: the plan's, then each drafted scene's in
/// reading order. `prose` holds the current text of each scene, in the
/// book's reading order; a scene with none is not drafted yet.
pub fn book(world: &World, prose: &[Option<String>]) -> Vec<Finding> {
    let book = Book::new(world);
    let mut found = state(&book);
    let drafts = Drafts::new(&book);
    for (at, text) in prose.iter().enumerate() {
        if let Some(text) = text {
            found.extend(drafts.check(at, text));
        }
    }
    found
}

/// The findings for one scene: its draft's, if it has one, and the plan's
/// that fall in it or name what it tells.
pub fn scene(world: &World, at: usize, text: Option<&str>) -> Vec<Finding> {
    let book = Book::new(world);
    let Some(slot) = book.scenes().get(at) else {
        return Vec::new();
    };
    let ours = |id: &Id| slot.scene.as_ref() == Some(id) || slot.events.contains(id);
    let mut found: Vec<Finding> = state(&book)
        .into_iter()
        .filter(|finding| finding.scene == Some(at) || finding.about.iter().any(ours))
        .collect();
    if let Some(text) = text {
        found.extend(Drafts::new(&book).check(at, text));
    }
    found
}

/// What a model found reading a scene's current prose, as the run step
/// that read it keeps it. Its judgement, not a rule: shown with the
/// findings but apart from them, and never counted among them. (CHECK-008)
#[derive(Clone, Debug, PartialEq)]
pub struct ModelReading {
    /// The scene's place in the book.
    pub scene: usize,
    pub model: String,
    pub run: i64,
    /// A line to sum it up, then a line for each thing it found.
    pub note: String,
}

impl ModelReading {
    /// What it found, a finding to each line after its first, to list and
    /// go to beside the checks' own: a place against the records carries
    /// the words of the prose it quotes.
    pub fn findings(&self) -> Vec<Finding> {
        self.note
            .lines()
            .skip(1)
            .filter_map(|line| line.strip_prefix("- "))
            .map(|line| {
                let place = line
                    .strip_prefix("against the records: \"")
                    .or_else(|| line.strip_prefix("against the book: \""))
                    .and_then(|rest| rest.split_once("\": "))
                    .map(|(words, _)| words.trim_end_matches('…').to_string())
                    .filter(|words| !words.is_empty());
                Finding {
                    check: Check::Read,
                    scene: Some(self.scene),
                    about: Vec::new(),
                    text: format!("{line} ({} in run {})", self.model, self.run),
                    place,
                }
            })
            .collect()
    }
}

/// Models' readings as text for a person, a scene to a paragraph; nothing
/// when there are none.
pub fn readings_report(world: &World, readings: &[ModelReading]) -> String {
    if readings.is_empty() {
        return String::new();
    }
    let book = Book::new(world);
    let scenes = book.scenes();
    let mut text = String::from("Read by a model, apart from the checks:\n");
    for reading in readings {
        let name = scenes
            .get(reading.scene)
            .and_then(|slot| slot.id())
            .map_or("", |id| world.name(id));
        let mut lines = reading.note.lines();
        text.push_str(&format!(
            "\nScene {}, \"{name}\", by {} in run {}: {}\n",
            reading.scene + 1,
            reading.model,
            reading.run,
            lines.next().unwrap_or("")
        ));
        for line in lines {
            text.push_str(line);
            text.push('\n');
        }
    }
    text
}

/// The findings as text for a person: the plan's under one heading, then
/// each scene's under its own.
pub fn report(world: &World, findings: &[Finding]) -> String {
    if findings.is_empty() {
        return "Nothing found.\n".to_string();
    }
    let book = Book::new(world);
    let scenes = book.scenes();
    let mut text = String::new();
    let plan: Vec<&Finding> = findings.iter().filter(|finding| finding.check.of_the_plan()).collect();
    if !plan.is_empty() {
        text.push_str(&format!("The plan: {}\n", count(plan.len())));
        for finding in plan {
            text.push_str(&format!("- {}: {}\n", finding.check.label(), finding.text));
        }
    }
    let mut heading: Option<usize> = None;
    for finding in findings.iter().filter(|finding| !finding.check.of_the_plan()) {
        let Some(at) = finding.scene else { continue };
        if heading != Some(at) {
            heading = Some(at);
            let name = scenes
                .get(at)
                .and_then(|slot| slot.id())
                .map_or("", |id| world.name(id));
            let here = findings
                .iter()
                .filter(|other| other.scene == Some(at) && !other.check.of_the_plan())
                .count();
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&format!("Scene {}, \"{name}\": {}\n", at + 1, count(here)));
        }
        text.push_str(&format!("- {}: {}\n", finding.check.label(), finding.text));
    }
    text
}

fn count(n: usize) -> String {
    match n {
        1 => "1 finding".to_string(),
        n => format!("{n} findings"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_models_reading_lists_what_it_found_and_where() {
        let reading = ModelReading {
            scene: 2,
            model: "opus".to_string(),
            run: 4,
            note: "shows violence 4, sex 0: violence above the scene's limit; 1 place against the records\n\
                   - violence above the limit: the prose shows 4, and the limit is 2 (a blow), from the scene\n\
                   - against the records: \"Ada left the quay…\": Ada is at sea"
                .to_string(),
        };
        let found = reading.findings();
        assert_eq!(found.len(), 2);
        assert!(
            found
                .iter()
                .all(|finding| finding.check == Check::Read && finding.scene == Some(2))
        );
        assert_eq!(found[0].place, None);
        assert_eq!(found[1].place.as_deref(), Some("Ada left the quay"));
        assert!(
            found[1].text.ends_with("Ada is at sea (opus in run 4)"),
            "{}",
            found[1].text
        );
    }
}

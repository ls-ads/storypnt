//! `:checks`: every finding about the book in one list, and Enter goes to
//! it: a draft's into the scene's prose, at its words where it has them;
//! the plan's to the record it goes against. In the Draft view, Enter on a
//! scene's findings lists just those. (CHECK-004)
//!
//! What a model found reading a scene's current prose in a run is listed
//! after the checks' own, and goes to the scene the same way. (CHECK-008)

use super::command::scene_numbers;
use super::{App, Goal, View};
use crate::check::Finding;
use crate::compile::Book;
use crate::model::Id;
use crate::tui::draft::Shows;
use crate::tui::overlay::{Pick, Picker};

impl App {
    /// `:checks`: the plan's findings, then each drafted scene's, in the
    /// order the book tells them.
    pub(super) fn list_checks(&mut self) {
        let checked = match self.story.check() {
            Ok(checked) => checked,
            Err(error) => return self.message = Some((error, true)),
        };
        let drafted = format!("{} of {} scenes drafted", checked.drafted, checked.scenes);
        let read: Vec<Finding> = checked.readings.iter().flat_map(|reading| reading.findings()).collect();
        if checked.findings.is_empty() && read.is_empty() {
            return self.say(format!("the checks find nothing · {drafted}"));
        }
        let title = format!(
            "{}{} · {drafted} · Enter goes to one",
            counted(checked.findings.len()),
            from_models(read.len())
        );
        let mut findings = checked.findings;
        findings.extend(read);
        self.pick_finding(title, findings);
    }

    /// Enter on a scene's findings in the Draft view: just those.
    pub(super) fn list_scene_checks(&mut self) {
        let Some(target) = self.draft.scene().and_then(|scene| scene.slot.id().cloned()) else {
            return;
        };
        let mut findings = match self.story.check_scene(&target) {
            Ok(Some(findings)) => findings,
            Ok(None) => return self.say("this scene is not in the book"),
            Err(error) => return self.message = Some((error, true)),
        };
        let read: Vec<crate::check::Finding> = match self.story.model_reading(&target) {
            Ok(readings) => readings.iter().flat_map(|reading| reading.findings()).collect(),
            Err(error) => return self.message = Some((error, true)),
        };
        if findings.is_empty() && read.is_empty() {
            return self.say("the checks find nothing here");
        }
        let title = format!(
            "{}{} · Enter goes to one",
            counted(findings.len()),
            from_models(read.len())
        );
        findings.extend(read);
        self.pick_finding(title, findings);
    }

    fn pick_finding(&mut self, title: String, findings: Vec<Finding>) {
        let book = Book::new(&self.world);
        let numbers = scene_numbers(&self.world, book.scenes());
        let options = findings
            .iter()
            .enumerate()
            .map(|(at, finding)| {
                let what = format!("{}: {}", finding.check.label(), finding.text);
                // A scene's own findings under its number and name, as the
                // Draft view shows it; the plan's under the plan.
                let label = match finding.scene.filter(|_| !finding.check.of_the_plan()) {
                    Some(scene) => {
                        let number = numbers.get(scene).map_or("", String::as_str);
                        let name = book.scenes().get(scene).and_then(|slot| slot.id());
                        let name = name.map_or("", |id| self.world.name(id));
                        format!("{number} {name} · {what}")
                    }
                    None => format!("the plan · {what}"),
                };
                Pick::new(label, at.to_string())
            })
            .collect();
        // Each finding's scene, by its id: another program may change the
        // book while the list is open, and move the scene in it.
        let scenes = findings
            .iter()
            .map(|finding| {
                let slot = finding.scene.and_then(|at| book.scenes().get(at));
                slot.and_then(|slot| slot.id().cloned())
            })
            .collect();
        self.open_picker(Picker::one(title, options), Goal::Checked { findings, scenes });
    }

    /// Enter on a finding. A draft's opens its scene's prose, at the words
    /// it found where it names them, which `n` then goes on to; the plan's
    /// opens the first record it goes against, where it is put right. The
    /// finding stays on the message line, to read beside it.
    pub(super) fn go_to_finding(&mut self, finding: Finding, scene: Option<Id>) {
        let said = format!("{}: {}", finding.check.label(), finding.text);
        if finding.check.of_the_plan() {
            let Some(record) = finding.about.iter().find(|id| self.world.contains(id)).cloned() else {
                return self.say("that is no longer in the story: u may bring it back");
            };
            self.jump_to(record);
            return self.say(said);
        }
        self.show_view(View::Draft);
        if !scene.is_some_and(|scene| self.draft.select(&scene)) {
            return self.say("that scene is no longer in the book");
        }
        // The prose is where it was found, not the brief or the checks the
        // pane may have been showing.
        if self.draft.shows != Shows::Prose {
            self.draft.shows = Shows::Prose;
            self.draft.paged = None;
        }
        self.load_pager();
        self.draft.reading = true;
        if let Some(place) = finding.place {
            // The pane sets prose out a word at a time, one space between,
            // whatever spaces the draft has.
            let place = place.split_whitespace().collect::<Vec<_>>().join(" ");
            self.draft.pager.seek(&place);
            self.search = Some((place, true));
        }
        self.say(said);
    }
}

fn counted(findings: usize) -> String {
    match findings {
        1 => "1 finding".to_string(),
        n => format!("{n} findings"),
    }
}

/// What models' readings add to a list's count, kept apart: a model's
/// reading is its judgement, not a rule.
fn from_models(read: usize) -> String {
    match read {
        0 => String::new(),
        n => format!(" and {n} from a model's reading"),
    }
}

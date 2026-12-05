//! The `:` line: the few things done by name rather than by a key.

use std::collections::BTreeMap;

use super::{App, Goal, View};
use crate::model::Id;
use crate::plot;
use crate::tools::DefinitionTarget;
use crate::tui::overlay::{Overlay, Pick, Picker};
use crate::tui::text;
use crate::world::{World, thousands};

/// Every command, for the message that answers one not known.
const COMMANDS: &str = ":version :versions :compare :draft :drafts :branches :kind :define :knows :content \
                        :files :export :direct :world :plot :draft-view :review :q";

impl App {
    pub(super) fn run_command(&mut self, typed: &str) {
        let typed = typed.trim();
        let (name, rest) = typed.split_once(char::is_whitespace).unwrap_or((typed, ""));
        let rest = rest.trim();
        match name {
            "" => {}
            "q" | "quit" | "q!" | "wq" | "x" => self.quit = true,
            "w" | "write" => self.say("every change is already saved as it is made"),
            "help" | "h" => self.show_help(),
            "world" | "1" => self.show_view(View::World),
            "plot" | "2" => self.show_view(View::Plot),
            "draft-view" | "3" => self.show_view(View::Draft),
            "review" | "5" => self.show_view(View::Review),
            "direct" => self.set_direct(rest),
            "files" => self.files(rest),
            "export" => self.export(rest),
            "kind" => {
                if rest.is_empty() {
                    self.open_prompt("new kind (one of it, e.g. ship): ", "", Goal::NewKind);
                } else {
                    self.add_kind(rest);
                }
            }
            "define" => self.define_here(rest),
            "version" => {
                let made = self.story.make_state_version(rest);
                match self.changed(made) {
                    Some(Some(number)) => self.say(format!("made state {number}: :versions lists them")),
                    Some(None) => self.say("no new state version: nothing changed since the last one"),
                    None => {}
                }
            }
            "versions" => self.list_state_versions(),
            "compare" => self.compare(rest),
            "draft" => {
                let made = self.story.make_draft(rest);
                if let Some(number) = self.changed(made) {
                    self.say(format!("made draft {number}: :drafts lists them"));
                }
            }
            "drafts" => self.list_drafts(),
            "branches" => self.list_branches(),
            "knows" => self.show_knowing(),
            "content" => self.list_content(),
            other => self.message = Some((format!("not a command: {other} · the commands are {COMMANDS}"), true)),
        }
    }

    /// `:define`: the definition of what the cursor is on, in the editor;
    /// `:define KIND` for a kind by its name.
    fn define_here(&mut self, named: &str) {
        if !named.is_empty() {
            let wanted = named.to_lowercase();
            let found = self.world.kinds().iter().find(|kind| {
                kind.label.to_lowercase() == wanted || kind.plural.to_lowercase() == wanted || kind.key == wanted
            });
            match found {
                Some(kind) => {
                    let target = DefinitionTarget::Kind(kind.id.clone());
                    self.edit_definition_of(target);
                }
                None => self.message = Some((format!("there is no kind called {named}"), true)),
            }
            return;
        }
        if self.view != View::World {
            self.say(":define works in World: on a kind, or on a field of a sheet (or :define KIND)");
            return;
        }
        let target = match self.world_view.focus {
            super::Focus::Tree => self
                .world_view
                .tree
                .kind()
                .map(|kind| DefinitionTarget::Kind(kind.id.clone())),
            super::Focus::Sheet => self
                .world_view
                .sheet
                .row()
                .map(|row| DefinitionTarget::Field(row.field.id.clone())),
        };
        if let Some(target) = target {
            self.edit_definition_of(target);
        }
    }

    fn list_state_versions(&mut self) {
        let versions = match self.story.state_versions() {
            Ok(versions) => versions,
            Err(error) => return self.message = Some((error, true)),
        };
        if versions.is_empty() {
            self.say("no state versions yet: :version makes one");
            return;
        }
        let options = versions
            .iter()
            .rev()
            .map(|version| {
                let label = if version.label.is_empty() {
                    format!("state {}", version.number)
                } else {
                    format!("state {} · {}", version.number, version.label)
                };
                Pick::new(label, version.number.to_string())
            })
            .collect();
        let picker = Picker::one("state versions · Enter goes back to one", options);
        self.open_picker(picker, Goal::StateVersion);
    }

    /// `:compare 2`, or `:compare 2 3`: what differs between two state
    /// versions, or between one and now.
    fn compare(&mut self, rest: &str) {
        let numbers: Vec<i64> = rest.split_whitespace().filter_map(|word| word.parse().ok()).collect();
        let (from, to) = match numbers.as_slice() {
            [from] => (*from, None),
            [from, to] => (*from, Some(*to)),
            _ => {
                self.say(":compare 2 shows what changed since state 2; :compare 2 3 between two");
                return;
            }
        };
        let found = match self.story.compare_states(from, to) {
            Ok(found) => found,
            Err(error) => return self.message = Some((error, true)),
        };
        let to_name = to.map_or_else(|| "now".to_string(), |to| format!("state {to}"));
        let mut lines = Vec::new();
        if found.is_empty() {
            lines.push("nothing differs".to_string());
        }
        for difference in found {
            let what = if difference.field.is_empty() {
                difference.object.clone()
            } else {
                format!("{} · {}", difference.object, difference.field)
            };
            lines.push(format!("{what}: {} → {}", difference.before, difference.after));
        }
        self.overlay = Some(Overlay::from_lines(format!("state {from} against {to_name}"), lines));
    }

    fn list_drafts(&mut self) {
        let drafts = match self.story.drafts() {
            Ok(drafts) => drafts,
            Err(error) => return self.message = Some((error, true)),
        };
        if drafts.is_empty() {
            self.say("no drafts of the book yet: :draft makes one");
            return;
        }
        let options = drafts
            .iter()
            .rev()
            .map(|draft| {
                let label = if draft.label.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", draft.label)
                };
                Pick::new(
                    format!("draft {}{label} · {} words", draft.number, thousands(draft.words)),
                    draft.number.to_string(),
                )
            })
            .collect();
        self.open_picker(
            Picker::one("drafts of the book · Enter goes back to one", options),
            Goal::BookDraft,
        );
    }

    fn list_branches(&mut self) {
        let branches = match self.story.branches() {
            Ok(branches) => branches,
            Err(error) => return self.message = Some((error, true)),
        };
        if branches.is_empty() {
            self.say("no changes yet, so no branches");
            return;
        }
        let options = branches
            .iter()
            .map(|branch| {
                let end = text::clean(&branch.end.label, 60);
                // Every change of the branch the story is on is its own, so
                // only the others are counted.
                let label = match branch.own {
                    _ if branch.current => format!("{end} · here"),
                    1 => format!("{end} · 1 change of its own"),
                    count => format!("{end} · {count} changes of its own"),
                };
                Pick::new(label, branch.end.seq.to_string())
            })
            .collect();
        self.open_picker(
            Picker::one("where each branch ends · Enter goes there", options),
            Goal::Branch,
        );
    }

    /// `:knows`: for the event under the cursor, each character's knowledge
    /// beside the reader's, and where the two differ. (KNOW-002)
    fn show_knowing(&mut self) {
        let world = self.world.clone();
        let event = match self.view {
            View::Plot => self.plot.event().cloned(),
            View::Draft => self.draft.scene().and_then(|scene| scene.slot.events.first().cloned()),
            View::Review => None,
            View::World => self
                .world_view
                .sheet
                .sheet()
                .and_then(|sheet| match sheet.kind.key.as_str() {
                    "event" => Some(sheet.object.clone()),
                    "scene" => world.references(&sheet.object, "tells").first().cloned(),
                    _ => None,
                }),
        };
        let Some(event) = event else {
            self.say(":knows needs an event or a scene under the cursor");
            return;
        };
        let told = plot::telling(&world);
        let knowing = plot::knowing(&world, &event, &told);
        let lines = knowing_lines(&world, &knowing);
        self.overlay = Some(Overlay::from_lines(
            format!("who knows what at {}", world.name(&event)),
            lines,
        ));
    }

    /// `:content`: the book's content notes, topic by topic: the most each
    /// is shown, and in which chapters. (D-035)
    fn list_content(&mut self) {
        let world = self.world.clone();
        let mut topics: BTreeMap<String, (usize, Vec<Id>)> = BTreeMap::new();
        let strength = |shown: Option<&str>| match shown {
            Some("in detail") => 3,
            Some("on the page") => 2,
            Some("only mentioned") => 1,
            _ => 0,
        };
        for note in world.objects_of_key("content_note") {
            let Some(topic) = world.reference(&note.id, "topic") else {
                continue;
            };
            let shown = strength(world.choice(&note.id, "shown"));
            let chapter = world.reference(&note.id, "on").and_then(|on| chapter_of(&world, &on));
            let entry = topics.entry(world.name(&topic).to_string()).or_insert((0, Vec::new()));
            entry.0 = entry.0.max(shown);
            if let Some(chapter) = chapter
                && !entry.1.contains(&chapter)
            {
                entry.1.push(chapter);
            }
        }
        if topics.is_empty() {
            self.say("no content notes yet: add them in World, under Content notes");
            return;
        }
        let rank: std::collections::HashMap<Id, usize> = plot::chapters(&world)
            .into_iter()
            .enumerate()
            .map(|(at, id)| (id, at + 1))
            .collect();
        let options = topics
            .into_iter()
            .map(|(topic, (shown, mut chapters))| {
                let most = match shown {
                    3 => "in detail",
                    2 => "on the page",
                    1 => "only mentioned",
                    _ => "not said how",
                };
                // In the order of the book, whatever order they were tagged.
                chapters.sort_by_key(|id| rank.get(id).copied().unwrap_or(usize::MAX));
                let numbers: Vec<String> = chapters
                    .iter()
                    .filter_map(|id| rank.get(id))
                    .map(usize::to_string)
                    .collect();
                let place = if numbers.is_empty() {
                    String::new()
                } else {
                    format!(" · chapters {}", numbers.join(", "))
                };
                let label = format!("{topic} · {most}{place}");
                match chapters.first() {
                    Some(chapter) => Pick::new(label, chapter.0.clone()),
                    None => Pick::none(label),
                }
            })
            .collect();
        self.open_picker(
            Picker::one("content notes · Enter goes to the chapter", options),
            Goal::Chapter,
        );
    }
}

/// The chapter an event or scene is in, or the chapter itself.
fn chapter_of(world: &World, object: &Id) -> Option<Id> {
    if world.is_kind(object, "chapter") {
        return Some(object.clone());
    }
    if world.is_kind(object, "scene") {
        let first = world.references(object, "tells").into_iter().next()?;
        return world.reference(&first, "chapter");
    }
    world.reference(object, "chapter")
}

/// `:knows` as lines to read.
fn knowing_lines(world: &World, knowing: &plot::Knowing) -> Vec<String> {
    let names = |facts: &[Id]| -> String {
        if facts.is_empty() {
            "nothing recorded".to_string()
        } else {
            facts
                .iter()
                .map(|fact| world.name(fact).to_string())
                .collect::<Vec<_>>()
                .join(" · ")
        }
    };
    let mut lines = Vec::new();
    if knowing.characters.is_empty() {
        lines.push("no one is named in this event: its who field".to_string());
    }
    for person in &knowing.characters {
        let name = world.name(&person.id);
        lines.push(format!("{name} knows: {}", names(&person.knows)));
        if !person.believes.is_empty() {
            lines.push(format!("{name} believes wrongly: {}", names(&person.believes)));
        }
    }
    lines.push(format!("the reader knows: {}", names(&knowing.reader)));
    let mut gaps = Vec::new();
    for person in &knowing.characters {
        let name = world.name(&person.id);
        let unknown: Vec<Id> = knowing
            .reader
            .iter()
            .filter(|fact| !person.knows.contains(fact))
            .cloned()
            .collect();
        if !unknown.is_empty() {
            gaps.push(format!("the reader knows, {name} does not: {}", names(&unknown)));
        }
        let hidden: Vec<Id> = person
            .knows
            .iter()
            .filter(|fact| !knowing.reader.contains(fact))
            .cloned()
            .collect();
        if !hidden.is_empty() {
            gaps.push(format!("{name} knows, the reader does not: {}", names(&hidden)));
        }
    }
    lines.push(String::new());
    if gaps.is_empty() {
        lines.push("no gaps: everyone here knows what the reader knows".to_string());
    } else {
        lines.push("gaps:".to_string());
        lines.extend(gaps.into_iter().map(|gap| format!("  {gap}")));
    }
    lines
}

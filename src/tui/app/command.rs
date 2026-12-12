//! The `:` line: the few things done by name rather than by a key.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use super::{App, Goal, Request, View};
use crate::compile;
use crate::model::Id;
use crate::plot;
use crate::tools::{DefinitionTarget, Difference, DraftsCompared, SceneLine, Story};
use crate::tui::overlay::{Overlay, Pick, Picker};
use crate::tui::text;
use crate::world::{World, thousands};

/// Every command, for the message that answers one not known.
const COMMANDS: &str = ":find :state :states :compare :draft :drafts :branches :kind :define :beats :knows \
                        :content :stale :checks :authorship :files :export :run :talk :direct :world :plot :draft-view :runs :review :help :q :q!";

impl App {
    pub(super) fn run_command(&mut self, typed: &str) {
        let typed = typed.trim();
        let (name, rest) = typed.split_once(char::is_whitespace).unwrap_or((typed, ""));
        let rest = rest.trim();
        match name {
            "" => {}
            "q" | "quit" | "wq" | "x" => self.ask_to_quit(),
            // Quits even while a run is at work: the run stops as it would
            // on Ctrl-c, and what it finished is kept.
            "q!" => self.quit = true,
            "w" | "write" => self.say("every change is already saved as it is made"),
            "help" | "h" => self.show_help(),
            "world" | "1" => self.show_view(View::World),
            "plot" | "2" => self.show_view(View::Plot),
            "draft-view" | "3" => self.show_view(View::Draft),
            "runs" | "4" => self.show_view(View::Run),
            "review" | "5" => self.show_view(View::Review),
            "run" => self.run_named(rest),
            "talk" => self.talk_named(rest),
            "direct" => self.set_direct(rest),
            "find" => self.find(rest),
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
            "beats" => self.add_beats(rest),
            // A state is the whole story at a number; a version is one
            // scene's prose. The old words are refused. (CLI-014)
            "version" => self.say(":version is now :state"),
            "versions" => self.say(":versions is now :states"),
            "state" => {
                let made = self.story.make_state_version(rest);
                match self.changed(made) {
                    Some(Some(number)) => self.say(format!("made state {number}: :states lists them")),
                    Some(None) => self.say("no new state: nothing changed since the last one"),
                    None => {}
                }
            }
            "states" => self.list_state_versions(),
            "history" => self.show_history(),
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
            "stale" => self.list_stale(),
            "checks" => self.list_checks(),
            "authorship" => self.show_authorship(rest),
            other => self.message = Some((format!("not a command: {other} · the commands are {COMMANDS}"), true)),
        }
    }

    /// `:authorship`: who wrote the book as it stands, scene by scene, and
    /// every version of each; `:authorship scene` the scene under the cursor
    /// in Draft, and `:authorship scene NAME` the one called that.
    /// (SAFE-009)
    fn show_authorship(&mut self, rest: &str) {
        let words: Vec<String> = rest.split_whitespace().map(str::to_string).collect();
        let reading = match words.first().map(String::as_str) {
            None => Reading::Book(self.title.clone()),
            Some("scene") => {
                let target = if words.len() == 1 {
                    match self.view {
                        View::Draft => self.draft.scene().and_then(|scene| scene.slot.id().cloned()),
                        _ => None,
                    }
                } else {
                    // Found as a run finds a scene, so a name means the same
                    // to both.
                    match crate::harness::scope_named(&self.world, &words) {
                        Ok(crate::harness::Scope::Scene(target)) => Some(target),
                        Ok(_) => None,
                        Err(error) => return self.message = Some((error, true)),
                    }
                };
                let Some(target) = target else {
                    self.say("put the cursor on a scene in Draft, or say :authorship scene NAME");
                    return;
                };
                Reading::Scene(target)
            }
            Some(_) => {
                self.say(":authorship for the book, or :authorship scene [NAME] for one scene");
                return;
            }
        };
        self.read_aside(reading);
    }

    /// Work out a report that reads the whole book on a thread of its own,
    /// so the view goes on answering keys; it opens when it comes back.
    /// Without the story's path, it is worked out here. (PERF-002)
    fn read_aside(&mut self, reading: Reading) {
        match self.story_path.clone() {
            Some(path) => {
                self.requests.push_back(Request::Read(ReadWork { path, reading }));
                self.say("reading the book…");
            }
            None => {
                let shown = reading.shown(&mut self.story);
                self.read_over(shown);
            }
        }
    }

    /// A report worked out aside has come back: open it, or say why not.
    pub fn read_over(&mut self, shown: Result<Shown, String>) {
        match shown {
            Ok(Shown::Report(title, lines)) => {
                self.message = None;
                self.overlay = Some(Overlay::from_lines(title, lines));
            }
            Ok(Shown::Said(said)) => self.say(said),
            Err(error) => self.message = Some((error, true)),
        }
    }
}

/// A report that reads the whole book: which scenes are stale, or who
/// wrote the book or one scene.
pub enum Reading {
    Stale,
    Book(String),
    Scene(Id),
}

/// What a report comes to: lines to open under a title, or a line to say.
pub enum Shown {
    Report(String, Vec<String>),
    Said(String),
}

/// A report to work out from the story at `path`, away from the loop.
pub struct ReadWork {
    pub path: PathBuf,
    reading: Reading,
}

impl ReadWork {
    /// Through a connection of its own that only reads, let go without the
    /// close that the view would take for another program's change.
    pub fn work(&self) -> Result<Shown, String> {
        self.reading.shown(&mut Story::open(&self.path)?)
    }
}

impl Reading {
    fn shown(&self, story: &mut Story) -> Result<Shown, String> {
        match self {
            Reading::Stale => {
                let scenes = story.scene_lines()?;
                let title = match scenes.iter().filter(|scene| !scene.stale.is_empty()).count() {
                    0 => {
                        let said = "no scene is stale: all the prose was written from the briefs as they read now";
                        return Ok(Shown::Said(said.to_string()));
                    }
                    1 => "1 stale scene · what its brief says now".to_string(),
                    count => {
                        format!("{count} stale scenes, in the order the book tells them · what their briefs say now")
                    }
                };
                let world = story.world()?;
                Ok(Shown::Report(title, stale_lines(&world, &scenes)))
            }
            Reading::Book(title) => {
                let book = story.authorship(title)?;
                let text = crate::authorship::report(&book);
                Ok(Shown::Report("who wrote the book".to_string(), lines_of(&text)))
            }
            Reading::Scene(target) => match story.scene_authorship(target)? {
                Some(scene) => {
                    let text = crate::authorship::scene_report(&scene);
                    Ok(Shown::Report("who wrote the scene".to_string(), lines_of(&text)))
                }
                None => Ok(Shown::Said("that scene is not in the book".to_string())),
            },
        }
    }
}

fn lines_of(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

impl App {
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

    /// `:history`: every change and move through the history, newest
    /// first, in the words the `history` tool and command use. (CLI-011)
    fn show_history(&mut self) {
        let timeline = match self.story.timeline() {
            Ok(timeline) => timeline,
            Err(error) => return self.message = Some((error, true)),
        };
        if timeline.entries.is_empty() {
            self.say("nothing has been changed yet");
            return;
        }
        let lines = timeline.entries.iter().map(|entry| timeline.line(entry)).collect();
        self.overlay = Some(Overlay::from_lines("history, newest first", lines));
    }

    fn list_state_versions(&mut self) {
        let versions = match self.story.state_versions() {
            Ok(versions) => versions,
            Err(error) => return self.message = Some((error, true)),
        };
        if versions.is_empty() {
            self.say("no states yet: :state makes one");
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
        let picker = Picker::one("states · Enter goes back to one", options);
        self.open_picker(picker, Goal::StateVersion);
    }

    /// `:compare 2`, or `:compare 2 3`: what differs between two state
    /// versions, or between one and now. `v2 v3` compares two versions of
    /// the scene under the cursor, and `d1 d2` two drafts of the book.
    fn compare(&mut self, rest: &str) {
        let words: Vec<&str> = rest.split_whitespace().collect();
        let marked = |mark: char| -> Option<Vec<i64>> {
            if words.is_empty() {
                return None;
            }
            words.iter().map(|word| word.strip_prefix(mark)?.parse().ok()).collect()
        };
        if let Some(numbers) = marked('v') {
            return self.compare_numbered(&numbers);
        }
        if let Some(numbers) = marked('d') {
            return self.compare_drafts(&numbers);
        }
        let numbers: Vec<i64> = words.iter().filter_map(|word| word.parse().ok()).collect();
        let (from, to) = match numbers.as_slice() {
            [from] if words.len() == 1 => (*from, None),
            [from, to] if words.len() == 2 => (*from, Some(*to)),
            _ => {
                self.say(":compare 2 [3] states · v2 [v3] a scene's versions · d1 [d2] drafts, against now if one");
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
        lines.extend(found.iter().map(difference_line));
        self.overlay = Some(Overlay::from_lines(format!("state {from} against {to_name}"), lines));
    }

    /// `:compare d1 d2`, or `:compare d1` against the book as it stands:
    /// which scenes hold another version, and what changed in the story
    /// between them. (TEXT-008)
    fn compare_drafts(&mut self, numbers: &[i64]) {
        let (from, to) = match numbers {
            [from] => (*from, None),
            [from, to] => (*from, Some(*to)),
            _ => {
                self.say(":compare d1 compares draft 1 with the book as it stands; :compare d1 d2 two drafts");
                return;
            }
        };
        let compared = match self.story.compare_drafts(from, to) {
            Ok(compared) => compared,
            Err(error) => return self.message = Some((error, true)),
        };
        let title = match to {
            Some(to) => format!("draft {from} against draft {to}"),
            None => format!("draft {from} against the book as it stands"),
        };
        let lines = drafts_lines(&self.world, &compared);
        self.overlay = Some(Overlay::from_lines(title, lines));
    }

    /// `c` in the list of drafts: the one under the cursor against the book
    /// as it stands.
    pub(super) fn compare_picked_draft(&mut self) {
        let Some((picker, _)) = self.picker.take() else { return };
        if let Some(number) = picker
            .picked()
            .and_then(|pick| pick.value.as_deref())
            .and_then(|value| value.parse().ok())
        {
            self.compare_drafts(&[number]);
        }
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
            Picker::one(
                "drafts of the book · Enter goes back to one · c compares it with now",
                options,
            ),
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
            View::Run => self
                .run
                .step()
                .and_then(|step| world.references(&Id::new(&step.scene), "tells").first().cloned()),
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

    /// `:stale`: every scene whose brief reads differently now from the
    /// one its prose was written from, in the order the book tells them,
    /// each with all that changed: what would be written again, and why.
    /// (GEN-013, TEXT-004)
    fn list_stale(&mut self) {
        self.read_aside(Reading::Stale);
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

/// The number the Draft view gives each scene, in reading order: 2.1 for
/// the first scene of chapter 2, a plain count for a scene in no chapter.
pub(super) fn scene_numbers<'a>(world: &World, slots: impl IntoIterator<Item = &'a plot::Slot>) -> Vec<String> {
    let chapters: HashMap<Id, usize> = plot::chapters(world)
        .into_iter()
        .enumerate()
        .map(|(at, id)| (id, at + 1))
        .collect();
    let mut counted: HashMap<Option<Id>, usize> = HashMap::new();
    slots
        .into_iter()
        .map(|slot| {
            let chapter = slot.chapter.clone().filter(|id| world.contains(id));
            let count = counted.entry(chapter.clone()).or_default();
            *count += 1;
            match chapter.as_ref().and_then(|id| chapters.get(id)) {
                Some(chapter) => format!("{chapter}.{count}"),
                None => count.to_string(),
            }
        })
        .collect()
}

/// One difference between two states as a line: `Mira · want: a → b`.
fn difference_line(difference: &Difference) -> String {
    let what = if difference.field.is_empty() {
        difference.object.clone()
    } else {
        format!("{} · {}", difference.object, difference.field)
    };
    format!("{what}: {} → {}", difference.before, difference.after)
}

/// `:compare d1 d2` as lines to read: the two drafts, the scenes that hold
/// another version, then what changed in the story between them.
fn drafts_lines(world: &World, compared: &DraftsCompared) -> Vec<String> {
    let draft = |number: i64, label: &str, words: i64| {
        let label = if label.is_empty() {
            String::new()
        } else {
            format!(" · {label}")
        };
        format!("draft {number}{label} · {} words", thousands(words))
    };
    let mut lines = vec![draft(compared.from.number, &compared.from.label, compared.words.0)];
    lines.push(match &compared.to {
        Some(to) => draft(to.number, &to.label, compared.words.1),
        None => format!("the book as it stands · {} words", thousands(compared.words.1)),
    });
    lines.push(String::new());

    let book = compile::Book::new(world);
    let numbers: HashMap<&Id, String> = book
        .scenes()
        .iter()
        .zip(scene_numbers(world, book.scenes()))
        .filter_map(|(slot, number)| Some((slot.scene.as_ref()?, number)))
        .collect();
    lines.push(match compared.scenes.len() {
        0 => "every scene holds the same version in both".to_string(),
        1 => "1 scene holds another version:".to_string(),
        count => format!("{count} scenes hold another version:"),
    });
    let version = |version: Option<&crate::tools::VersionRow>| match version {
        Some(version) => format!("v{} ({})", version.number, super::draft::written_by(version)),
        None => "no prose".to_string(),
    };
    for scene in &compared.scenes {
        let name = match numbers.get(&scene.scene) {
            Some(number) => format!("{number} {}", world.name(&scene.scene)),
            None if world.contains(&scene.scene) => format!("{}, no longer in the book", world.name(&scene.scene)),
            None => "a scene since deleted".to_string(),
        };
        lines.push(format!(
            "  {name}: {} → {}",
            version(scene.before.as_ref()),
            version(scene.after.as_ref())
        ));
    }
    lines.push(String::new());

    let state = |number: i64| format!("state {number}");
    let (from_state, to_state) = (
        compared.from.state_version,
        compared.to.as_ref().map(|to| to.state_version),
    );
    let to_named = to_state.map_or_else(|| "now".to_string(), state);
    match &compared.story {
        None => {
            let early = if from_state == 0 {
                compared.from.number
            } else {
                compared.to.as_ref().map_or(0, |to| to.number)
            };
            lines.push(format!(
                "what changed in the story between them is not known: draft {early} was made before any state version"
            ));
        }
        Some(found) if found.is_empty() => lines.push(match to_state {
            Some(_) => format!("the story is the same in both: {}", state(from_state)),
            None => format!("the story has not changed since {}", state(from_state)),
        }),
        Some(found) => {
            lines.push(format!("the story, {} → {to_named}:", state(from_state)));
            lines.extend(
                found
                    .iter()
                    .map(|difference| format!("  {}", difference_line(difference))),
            );
        }
    }
    lines
}

/// `:stale` as lines to read: each stale scene under the number the
/// Draft view gives it, then each section of its brief that reads
/// differently now, with what it said and what it says.
fn stale_lines(world: &World, scenes: &[SceneLine]) -> Vec<String> {
    let numbers = scene_numbers(world, scenes.iter().map(|scene| &scene.slot));
    let mut lines = Vec::new();
    for (scene, number) in scenes.iter().zip(numbers) {
        let Some(id) = scene.slot.id() else { continue };
        if scene.stale.is_empty() {
            continue;
        }
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push(format!("{number} {}", world.name(id)));
        for change in &scene.stale {
            lines.push(format!("  {}", change.heading.to_lowercase()));
            lines.extend(change.gone.iter().map(|line| format!("    was  {line}")));
            lines.extend(change.new.iter().map(|line| format!("    now  {line}")));
        }
    }
    lines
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

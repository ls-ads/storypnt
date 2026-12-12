//! The brief: what a writer is told for one scene, put together from the
//! story by plain code (GEN-002, D-016). Whoever drafts the scene, a model
//! storypnt calls or an agent the author runs, reads exactly this, and the
//! author can read it too.
//!
//! Pure and deterministic: one story always compiles to identical bytes.
//! So a version of a scene can keep the brief it was written from, and the
//! scene goes stale once the brief it would be given now differs (D-014).
//! What changes least comes first, which is what a vendor's prompt cache
//! keeps.
//!
//! Everything is optional (GEN-012): a section with nothing to say is left
//! out, and a story that holds only its title still gives a brief.
//!
//! People, places and things are told as they stand when the scene begins,
//! after every earlier event in story time has had its effect, not as they
//! were at the opening (GEN-003).

use std::collections::{HashMap, HashSet};

use crate::content;
use crate::model::{Field, Id, Shape, Side, Value};
use crate::plot::{self, Slot, Standing};
use crate::targets::{self, Level, Target, Targets};
use crate::world::World;

/// The highest sexual content level a scene may reach while anyone in it
/// might, on the story's own record, be under age: kissing. (SAFE-011)
const KISSING: i64 = 1;

/// How the line of a brief that says where the scene falls among the
/// book's scenes begins. The writer is told; staleness leaves it out.
const POSITION: &str = "where in the book: ";

/// How much of the scene before is quoted, so the new one can pick up
/// where it left off: its last words, up to this many.
const SEAM_WORDS: usize = 80;

/// The fields a brief says in a place of its own, so the general listing of
/// an object's fields leaves them out.
const SAID_ELSEWHERE: &[&str] = &[
    "sentence",
    "sentence_spread",
    "paragraph",
    "paragraph_spread",
    "over_time",
];

/// One scene's brief, in sections.
#[derive(Clone, Debug, PartialEq)]
pub struct Brief {
    pub sections: Vec<Section>,
}

/// A part of a brief under its own heading.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub heading: &'static str,
    pub lines: Vec<String>,
}

/// A section that reads differently now from a brief kept from before:
/// why a scene written from that brief is stale. (TEXT-004)
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub heading: &'static str,
    /// Lines the kept brief had in the section that it has no longer.
    pub gone: Vec<Line>,
    /// Lines the section has now that the kept brief did not.
    pub new: Vec<Line>,
}

/// One line of a section, with what it belongs to when it is set in under
/// a name: `warmth 3 (0–10): wary` under `Mira Castellan`.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub under: Option<String>,
    pub text: String,
}

impl Change {
    /// Whether it is a change to the events the scene tells: a scene whose
    /// events have changed is drafted again, not revised. (D-031)
    pub fn is_of_events(&self) -> bool {
        self.heading == HAPPENS
    }

    /// Whether it is only how the scene before ends: then only the
    /// opening needs to change. (D-031)
    pub fn is_of_the_scene_before(&self) -> bool {
        self.heading == BEFORE
    }

    /// The change in a few words, for a status line: the section, and the
    /// first line that is new (or gone, if none is new). A line changed in
    /// place is one new and one gone, and counts once.
    pub fn summary(&self) -> String {
        let heading = self.heading.to_lowercase();
        let (first, more) = match (self.new.first(), self.gone.first()) {
            (Some(line), _) => (line.to_string(), self.new.len().max(self.gone.len()) - 1),
            (None, Some(line)) => (format!("no longer {line}"), self.gone.len() - 1),
            (None, None) => return heading,
        };
        match more {
            0 => format!("{heading}: {first}"),
            more => format!("{heading}: {first} (and {more} more)"),
        }
    }
}

impl std::fmt::Display for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.under {
            // `It ended:` heads the lines it quotes: no second colon.
            Some(under) if under.ends_with(':') => write!(f, "{under} {}", self.text),
            Some(under) => write!(f, "{under}: {}", self.text),
            None => write!(f, "{}", self.text),
        }
    }
}

impl Brief {
    /// The whole brief, as the writer is given it.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for section in &self.sections {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str("# ");
            text.push_str(section.heading);
            text.push('\n');
            for line in &section.lines {
                text.push_str(line);
                text.push('\n');
            }
        }
        text
    }

    /// The brief in two parts: the sections every scene of the book shares,
    /// which come first, and the rest, the scene's own. Together they are
    /// `text`, byte for byte. The first part is what a vendor's prompt
    /// cache keeps from one scene to the next. (MODEL-008)
    pub fn parts(&self) -> (String, String) {
        let shared = self
            .sections
            .iter()
            .take_while(|section| SHARED.contains(&section.heading))
            .count();
        let stable = Brief {
            sections: self.sections[..shared].to_vec(),
        }
        .text();
        let text = self.text();
        let varying = text[stable.len()..].to_string();
        (stable, varying)
    }

    /// The same two parts as a model reading the scene's draft is given
    /// them: without the first section, which tells a writer how to write.
    /// (GEN-006, CHECK-008)
    pub fn parts_to_read(&self) -> (String, String) {
        Brief {
            sections: self
                .sections
                .iter()
                .filter(|section| section.heading != HOW)
                .cloned()
                .collect(),
        }
        .parts()
    }

    /// A short mark of the brief's text: two briefs with the same mark say
    /// the same thing. It tells when a scene has gone stale; it is not a
    /// lock against anyone. Where the scene falls among the book's scenes
    /// is left out, as `changes_since` leaves it out. (TEXT-004)
    pub fn fingerprint(&self) -> String {
        let text = self.text();
        let kept: Vec<&str> = text
            .split_inclusive('\n')
            .filter(|line| !line.starts_with(POSITION))
            .collect();
        fingerprint(&kept.concat())
    }

    /// The headings of the sections that read differently in `older`, a
    /// brief's text kept from before, in the order a brief has them.
    pub fn changed_since(&self, older: &str) -> Vec<&'static str> {
        self.changes_since(older).iter().map(|change| change.heading).collect()
    }

    /// How this brief differs from `older`, section by section, in the
    /// order a brief has them: the reasons a scene written from `older` is
    /// stale. A section that is new, or gone, counts as changed. Where the
    /// scene falls in the book does not count: a scene added or taken away
    /// elsewhere moves the count along and changes nothing it is built
    /// from. (D-031)
    pub fn changes_since(&self, older: &str) -> Vec<Change> {
        let before = sections_of(older);
        let counted = |line: &&str| !line.starts_with(POSITION);
        let mut changes = Vec::new();
        for heading in HEADINGS {
            let section = self.sections.iter().find(|section| section.heading == *heading);
            // A line can hold several, as a field of prose does: compared as
            // the text reads, line by line.
            let now: Vec<&str> = section
                .map(|section| {
                    section
                        .lines
                        .iter()
                        .flat_map(|line| line.lines())
                        .filter(counted)
                        .collect()
                })
                .unwrap_or_default();
            let was: Option<Vec<&str>> = before.get(heading).map(|text| text.lines().filter(counted).collect());
            if section.is_none() && was.is_none() {
                continue;
            }
            let was = was.unwrap_or_default();
            if section.is_some() && before.contains_key(heading) && now == was {
                continue;
            }
            changes.push(Change {
                heading,
                gone: only_in(&was, &now),
                new: only_in(&now, &was),
            });
        }
        changes
    }
}

/// A line that heads others, as a name: `- The letter is forged (untrue)`
/// and `Mira Castellan (the point of view)` lose their dash and their note.
fn bare_name(line: &str) -> String {
    let name = line.trim().trim_start_matches("- ");
    match name.rfind(" (") {
        Some(at) if name.ends_with(')') => name[..at].to_string(),
        _ => name.to_string(),
    }
}

/// The lines of `these` that `those` lacks, as often as it lacks them, each
/// with the name it is set in under.
fn only_in(these: &[&str], those: &[&str]) -> Vec<Line> {
    let mut left: HashMap<&str, usize> = HashMap::new();
    for line in those {
        *left.entry(line).or_default() += 1;
    }
    let mut under: Option<&str> = None;
    let mut found = Vec::new();
    for line in these {
        let set_in = line.starts_with(' ');
        if !set_in {
            under = Some(line);
        }
        match left.get_mut(line) {
            Some(count) if *count > 0 => *count -= 1,
            _ if line.trim().is_empty() => {}
            _ => found.push(Line {
                under: under.filter(|_| set_in).map(bare_name),
                text: line.trim().to_string(),
            }),
        }
    }
    found
}

/// A 64-bit FNV-1a hash of `text`, in hex. Small and stable across
/// platforms and releases, which is all a fingerprint needs.
pub fn fingerprint(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// A kept brief's text split back into its sections, by heading.
fn sections_of(text: &str) -> HashMap<&str, String> {
    let mut found: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut current: Option<&str> = None;
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("# ").filter(|heading| HEADINGS.contains(heading)) {
            current = Some(heading);
            found.entry(heading).or_default();
        } else if let Some(heading) = current {
            found.entry(heading).or_default().push(line);
        }
    }
    found
        .into_iter()
        .map(|(heading, mut lines)| {
            // Sections are kept apart by one blank line, which is not theirs.
            if lines.last() == Some(&"") {
                lines.pop();
            }
            (heading, lines.join("\n"))
        })
        .collect()
}

const HOW: &str = "HOW TO WRITE IT";

/// What a scene's writer is first told: the same for every scene of
/// every book. (AGENT-020: `task show draft_scene` gives it.)
pub const HOW_TO_WRITE: [&str; 5] = [
    "Write the prose of one scene of this book, and only the prose: no title, no heading, \
             nothing before or after it.",
    "The text may carry these marks and no others: *words* for emphasis; a line holding only \
             *** for a break inside the scene; > at the start of each line of a quoted block, such as \
             a letter or a sign; | at the start of each line of verse.",
    "What follows is guidance for you, and none of it is shown to the reader: the names and \
             numbers of settings never reach the page, and nor does anything the reader is not yet \
             to learn.",
    "Nobody knows a name before it has been given: people meeting for the first time do not \
             use each other's names.",
    "The world, the people, places and things below are there to draw on where the scene \
             needs them, and sparingly: they are not a list to work through, least of all in the \
             opening lines.",
];
const STORY: &str = "THE STORY";
const STYLE: &str = "STYLE";
const WORLD: &str = "THE WORLD";
const PEOPLE: &str = "PEOPLE IN THIS SCENE";
const BETWEEN: &str = "BETWEEN THEM";
const GROUPS: &str = "GROUPS";
const PLACES: &str = "PLACES";
const THINGS: &str = "THINGS";
const ARCS: &str = "ARCS";
const SCENE: &str = "THIS SCENE";
const MENTIONED: &str = "NAMED, BUT NOT IN THIS SCENE";

/// The sections that read the same in every scene's brief: how to write,
/// the story, its style and its world.
const SHARED: [&str; 4] = [HOW, STORY, STYLE, WORLD];
const HAPPENS: &str = "THE EVENTS, IN ORDER";
const KNOWS: &str = "WHO KNOWS WHAT";
const TECHNIQUES: &str = "TECHNIQUES AT WORK";
const CONTENT: &str = "LIMITS ON WHAT IS SHOWN";
const BEFORE: &str = "BEFORE THIS SCENE";

/// Every heading a brief can have, in the order they come.
const HEADINGS: &[&str] = &[
    HOW, STORY, STYLE, WORLD, SCENE, HAPPENS, CONTENT, KNOWS, TECHNIQUES, BEFORE, PEOPLE, BETWEEN, MENTIONED, GROUPS,
    PLACES, THINGS, ARCS,
];

/// How long sentences or paragraphs should run: a typical length and, if
/// the author gave one, how far most may stray from it. (D-032)
#[derive(Clone, Debug, PartialEq)]
pub struct Spread {
    pub typical: i64,
    pub spread: Option<i64>,
    /// The scene, chapter, part or story that sets it.
    pub set_on: Id,
}

/// A scene's targets for its sentences, in words, and its paragraphs, in
/// sentences.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProseTargets {
    pub sentence: Option<Spread>,
    pub paragraph: Option<Spread>,
}

/// The most a scene's prose may do on one content dial, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Limit {
    pub level: i64,
    /// The dial's words for the level.
    pub words: String,
    /// Where it comes from: "this scene", "the story", "the ceiling on …".
    pub from: String,
}

/// The book, read once, so each brief need not work it all out again.
pub struct Book<'a> {
    world: &'a World,
    telling: Vec<Id>,
    told_at: HashMap<Id, usize>,
    time: Vec<Id>,
    time_at: HashMap<Id, usize>,
    /// Where the book opens in story time: the earliest of the events it
    /// tells in order, leaving out flashbacks and flashes forward. People's
    /// sheets give them as they are here.
    opening: Option<usize>,
    scenes: Vec<Slot>,
    targets: Targets,
}

/// One scene, with what its brief keeps needing.
struct Scene<'b> {
    at: usize,
    slot: &'b Slot,
    /// The events it tells, in telling order.
    events: Vec<Id>,
    /// The point-of-view character first, then everyone its events name.
    people: Vec<Id>,
    pov: Option<Id>,
    /// The last event in story time before the scene's earliest: how things
    /// stand when it begins. `None` when nothing happens before it.
    after: Option<Id>,
    /// Where the scene's events fall in the telling, first and last.
    first_told: usize,
    last_told: usize,
    /// Set earlier in story time than the book opens, as a flashback to
    /// before it is.
    before_opening: bool,
}

impl<'a> Book<'a> {
    pub fn new(world: &'a World) -> Book<'a> {
        let telling = plot::telling(world);
        let time = plot::story_time(world, &telling);
        let scenes = plot::scenes(world, &telling);
        let targets = targets::targets(world, &scenes);
        let told_at = telling.iter().enumerate().map(|(at, id)| (id.clone(), at)).collect();
        let time_at: HashMap<Id, usize> = time.iter().enumerate().map(|(at, id)| (id.clone(), at)).collect();
        let out_of_time = plot::out_of_time(world, &telling);
        let opening = telling
            .iter()
            .filter(|event| !out_of_time.contains(*event))
            .filter_map(|event| time_at.get(event))
            .min()
            .copied();
        Book {
            world,
            telling,
            told_at,
            time,
            time_at,
            opening,
            scenes,
            targets,
        }
    }

    /// The book's scenes in reading order.
    pub fn scenes(&self) -> &[Slot] {
        &self.scenes
    }

    /// The story the book is read from.
    pub fn world(&self) -> &'a World {
        self.world
    }

    /// The word target of the scene at `at`: the author's, or its share of
    /// the target above it. (D-032)
    pub fn target(&self, at: usize) -> Option<Target> {
        self.targets.target(&Level::Scene(at))
    }

    /// How long the sentences and paragraphs of the scene at `at` should
    /// run: each from the nearest of the scene, its chapter, its part and
    /// the story that sets it. (D-032)
    pub fn prose_targets(&self, at: usize) -> ProseTargets {
        let mut objects: Vec<Id> = Vec::new();
        if let Some(slot) = self.scenes.get(at) {
            objects.extend(slot.scene.iter().cloned());
            if let Some(chapter) = slot.chapter.as_ref().filter(|chapter| self.world.contains(chapter)) {
                objects.push(chapter.clone());
                objects.extend(self.world.reference(chapter, "part"));
            }
        }
        objects.extend(self.world.story().map(|story| story.id.clone()));
        ProseTargets {
            sentence: spread(self.world, &objects, "sentence"),
            paragraph: spread(self.world, &objects, "paragraph"),
        }
    }

    /// How far the prose of the scene at `at` may go on the content dial
    /// `key` (`language`, `violence`, …), to measure a draft against: the
    /// scene's own level; failing that, the highest set on any of its
    /// events, their arcs, its people or their relationships; failing
    /// those, the closest set on its chapter, its part or the story. Each
    /// as it stands when the scene begins, after any event that moved it.
    /// Then kept under the lowest ceiling above the scene. `None` when
    /// nothing sets one. (D-035)
    pub fn content_limit(&self, at: usize, key: &str) -> Option<Limit> {
        let world = self.world;
        let scene = self.scene(at)?;
        let own = |object: &Id, from: String| {
            self.level_here(object, key, &scene)
                .map(|(level, field, _)| (level, field, from))
        };
        let mut found = scene
            .slot
            .scene
            .as_ref()
            .and_then(|object| own(object, "this scene".to_string()));
        if found.is_none() {
            let mut reaching: Vec<(Id, String)> = Vec::new();
            for event in &scene.events {
                reaching.push((event.clone(), format!("the event \"{}\"", world.name(event))));
                for arc in world.references(event, "arcs") {
                    let from = format!("the arc \"{}\"", world.name(&arc));
                    reaching.push((arc, from));
                }
            }
            for person in &scene.people {
                reaching.push((person.clone(), world.name(person).to_string()));
            }
            reaching.extend(self.relationships(&scene));
            // The first of the highest, so the same story always names the
            // same source.
            found = reaching
                .into_iter()
                .filter_map(|(object, from)| own(&object, from))
                .rev()
                .max_by_key(|(level, ..)| *level);
        }
        if found.is_none() {
            let chapter = scene.slot.chapter.as_ref().filter(|chapter| world.contains(chapter));
            let mut above: Vec<(Id, String)> = Vec::new();
            if let Some(chapter) = chapter {
                above.push((chapter.clone(), format!("the chapter \"{}\"", world.name(chapter))));
                if let Some(part) = world.reference(chapter, "part") {
                    let from = format!("the part \"{}\"", world.name(&part));
                    above.push((part, from));
                }
            }
            if let Some(story) = world.story() {
                above.push((story.id.clone(), "the story".to_string()));
            }
            found = above.into_iter().find_map(|(object, from)| own(&object, from));
        }
        let (mut level, field, mut from) = found?;
        let held = scene.slot.scene.clone().or_else(|| scene.events.first().cloned());
        if let Some((ceiling, by)) = held.and_then(|held| content::ceiling(world, &held, key))
            && ceiling < level
        {
            level = ceiling;
            from = format!("the ceiling on {by}");
        }
        let words = match &field.shape {
            Shape::Dial(dial) => dial.words(level).to_string(),
            _ => String::new(),
        };
        Some(Limit { level, words, from })
    }

    /// Where the scene known by `id` (its scene, or an event it tells) is
    /// among the book's scenes.
    pub fn position(&self, id: &Id) -> Option<usize> {
        self.scenes
            .iter()
            .position(|slot| slot.scene.as_ref() == Some(id) || slot.events.contains(id))
    }

    /// The brief for the scene at `at` in reading order. `before` is the
    /// prose of the scene before it, if it has any, so the new scene can
    /// take up where that one left off.
    pub fn brief(&self, at: usize, before: Option<&str>) -> Option<Brief> {
        self.brief_with(at, Before::Text(before))
    }

    /// The brief for an agent's model when the scene before goes only to
    /// one of the author's models: nothing of that scene is in it, only a
    /// line saying so. (13.12)
    pub fn brief_after_withheld(&self, at: usize) -> Option<Brief> {
        self.brief_with(at, Before::Withheld)
    }

    fn brief_with(&self, at: usize, before: Before<'_>) -> Option<Brief> {
        let scene = self.scene(at)?;
        let candidates = [
            (HOW, self.how_to_write()),
            (STORY, self.story()),
            (STYLE, self.style()),
            (WORLD, self.lore()),
            // After the part every scene shares, which comes first for the
            // vendor's cache (MODEL-008), the scene itself: what happens,
            // what may be shown, who knows what, and where the last one
            // left off. The cards of who and what is in it follow, to be
            // looked up as the prose needs them.
            (SCENE, self.this_scene(&scene)),
            (HAPPENS, self.happens(&scene)),
            (CONTENT, self.content(&scene)),
            (KNOWS, self.knows(&scene)),
            (TECHNIQUES, self.techniques(&scene)),
            (BEFORE, self.before(&scene, before)),
            (PEOPLE, self.people(&scene)),
            (BETWEEN, self.between(&scene)),
            (MENTIONED, self.mentioned(&scene)),
            (GROUPS, self.groups(&scene)),
            (PLACES, self.places(&scene)),
            (THINGS, self.things(&scene)),
            (ARCS, self.arcs(&scene)),
        ];
        let sections = candidates
            .into_iter()
            .filter(|(_, lines)| !lines.is_empty())
            .map(|(heading, lines)| Section { heading, lines })
            .collect();
        Some(Brief { sections })
    }

    fn scene(&self, at: usize) -> Option<Scene<'_>> {
        let world = self.world;
        let slot = self.scenes.get(at)?;
        let mut events: Vec<Id> = slot.events.iter().filter(|id| world.contains(id)).cloned().collect();
        events.sort_by_key(|event| self.told_at.get(event).copied().unwrap_or(usize::MAX));
        let pov = slot.scene.as_ref().and_then(|scene| world.reference(scene, "pov"));
        let mut people: Vec<Id> = pov.iter().cloned().collect();
        for event in &events {
            for person in world.references(event, "who") {
                if world.is_kind(&person, "character") && !people.contains(&person) {
                    people.push(person);
                }
            }
        }
        let earliest = events.iter().filter_map(|event| self.time_at.get(event)).min().copied();
        let after = earliest
            .and_then(|rank| rank.checked_sub(1))
            .map(|rank| self.time[rank].clone());
        let told: Vec<usize> = events
            .iter()
            .filter_map(|event| self.told_at.get(event).copied())
            .collect();
        let before_opening = matches!((earliest, self.opening), (Some(at), Some(opening)) if at < opening);
        Some(Scene {
            at,
            slot,
            first_told: told.iter().min().copied().unwrap_or(usize::MAX),
            last_told: told.iter().max().copied().unwrap_or(usize::MAX),
            events,
            people,
            pov,
            after,
            before_opening,
        })
    }

    // ---- how an object reads ----

    /// How `object` stands when the scene begins.
    fn standing(&self, object: &Id, scene: &Scene) -> HashMap<(Id, Side), Standing> {
        match &scene.after {
            Some(event) => plot::standing_ranked(self.world, object, event, &self.time_at),
            None => opening(self.world, object),
        }
    }

    /// An object's fields, one line each, indented under its name.
    fn fields(&self, object: &Id, standing: Option<&HashMap<(Id, Side), Standing>>, skip: &[&str]) -> Vec<String> {
        self.entries(object, standing, skip)
            .into_iter()
            .map(|entry| format!("  {}", entry.line))
            .collect()
    }

    /// An object's fields that hold something, in sheet order: a dial with
    /// its number and its words, a value an event has moved with the event
    /// that moved it. A choice left at the option every object starts
    /// with says nothing, so it is left out. `skip` names fields said
    /// elsewhere in the brief.
    fn entries(&self, object: &Id, standing: Option<&HashMap<(Id, Side), Standing>>, skip: &[&str]) -> Vec<Entry> {
        let world = self.world;
        let Some(found) = world.object(object) else {
            return Vec::new();
        };
        let kind_key = world.kind_of(object).map_or("", |kind| kind.key.as_str());
        let mut lines = Vec::new();
        for field in world.fields(&found.kind) {
            if field.is_name
                || field.hidden
                || field.content.is_some()
                || matches!(field.shape, Shape::Order)
                || SAID_ELSEWHERE.contains(&field.key.as_str())
                || skip.contains(&field.key.as_str())
            {
                continue;
            }
            let sides: &[Side] = if field.each_way {
                &[Side::AB, Side::BA]
            } else {
                &[Side::Both]
            };
            for side in sides {
                let (value, moved_by) = match standing.and_then(|standing| standing.get(&(field.id.clone(), *side))) {
                    Some(stands) => (stands.value.clone(), stands.moved_by.clone()),
                    None => (found.value(&field.id, *side).cloned(), None),
                };
                let Some(value) = value else { continue };
                if matches!(field.shape, Shape::Choice(_)) && field.start.as_ref() == Some(&value) {
                    continue;
                }
                let mut label = field.label.clone();
                if field.each_way {
                    label = format!("{label}, {}", world.direction(object, *side));
                }
                if let Some(note) = label_note(kind_key, &field.key) {
                    label = format!("{label} ({note})");
                }
                let Some(mut line) = self.value_line(field, &label, &value) else {
                    continue;
                };
                if let Some(event) = moved_by {
                    line.push_str(&format!(" (since \"{}\")", world.name(&event)));
                }
                lines.push(Entry {
                    dial: matches!(field.shape, Shape::Dial(_)),
                    line,
                });
            }
        }
        lines
    }

    /// One field's value as a line, or `None` if it says nothing.
    fn value_line(&self, field: &Field, label: &str, value: &Value) -> Option<String> {
        match (&field.shape, value) {
            (Shape::Dial(dial), Value::Number(n)) => {
                Some(format!("{label} {n} ({}–{}): {}", dial.low, dial.high, dial.words(*n)))
            }
            // A flag says something only when it is set.
            (Shape::Flag, Value::Number(n)) => (*n != 0).then(|| format!("{label}: yes")),
            (Shape::Prose, Value::Text(text)) => {
                let paragraphs: Vec<&str> = text.split("\n\n").map(str::trim).filter(|p| !p.is_empty()).collect();
                if paragraphs.is_empty() {
                    return None;
                }
                let joined = paragraphs
                    .iter()
                    .map(|paragraph| paragraph.split_whitespace().collect::<Vec<_>>().join(" "))
                    .collect::<Vec<_>>()
                    .join("\n    ");
                Some(format!("{label}:\n    {joined}"))
            }
            _ => {
                let shown = self.world.shown(field, value);
                let shown = shown.trim();
                (!shown.is_empty()).then(|| format!("{label}: {shown}"))
            }
        }
    }

    // ---- the parts that are the same for every scene ----

    fn how_to_write(&self) -> Vec<String> {
        HOW_TO_WRITE.iter().map(|line| line.to_string()).collect()
    }

    fn story(&self) -> Vec<String> {
        let world = self.world;
        let Some(story) = world.story() else {
            return Vec::new();
        };
        let mut lines = vec![format!("title: {}", world.name(&story.id))];
        // Dials, banned words and notes are style, said in their own section.
        let entries = self.entries(&story.id, None, &["banned", "notes", "words"]);
        lines.extend(entries.into_iter().filter(|entry| !entry.dial).map(|entry| entry.line));
        if let Some(words) = self.targets.target(&Level::Book) {
            lines.push(format!("length of the book: about {} words", thousands(words.words)));
        }
        lines
    }

    fn style(&self) -> Vec<String> {
        let world = self.world;
        let Some(story) = world.story() else {
            return Vec::new();
        };
        let mut lines: Vec<String> = self
            .entries(&story.id, None, &[])
            .into_iter()
            .filter(|entry| entry.dial)
            .map(|entry| entry.line)
            .collect();
        if !lines.is_empty() {
            lines.insert(
                0,
                "Each setting: its number on its scale, then what that means.".to_string(),
            );
        }
        lines.extend(lengths(world, std::slice::from_ref(&story.id)));
        if let Some(banned) = world.text(&story.id, "banned").filter(|text| !text.trim().is_empty()) {
            let phrases: Vec<String> = banned
                .split(',')
                .map(str::trim)
                .filter(|phrase| !phrase.is_empty())
                .map(|phrase| format!("\"{phrase}\""))
                .collect();
            if !phrases.is_empty() {
                lines.push(format!("never use: {}", phrases.join("; ")));
            }
        }
        if let Some(notes) = self.notes(&story.id) {
            lines.push(format!("from the author: {notes}"));
        }
        lines
    }

    /// Lore applies everywhere, so all of it is given, in the stable part.
    fn lore(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for lore in self.world.objects_of_key("lore") {
            lines.push(self.world.name(&lore.id).to_string());
            lines.extend(self.fields(&lore.id, None, &[]));
        }
        lines
    }

    // ---- who and what is in the scene ----

    fn people(&self, scene: &Scene) -> Vec<String> {
        let world = self.world;
        let mut lines = Vec::new();
        for person in &scene.people {
            let standing = self.standing(person, scene);
            let mut heading = world.name(person).to_string();
            if scene.pov.as_ref() == Some(person) {
                heading.push_str(" (the point of view)");
            }
            lines.push(heading);
            lines.extend(self.fields(person, Some(&standing), &[]));
        }
        lines
    }

    /// A short card for each character the scene's plan names who is not
    /// in it: named in the scene's own fields or its events', or whose arc
    /// one of its events is on. Enough to keep their age and looks right
    /// when the prose speaks of them, and how they stand with the point of
    /// view; the rest is on their sheet.
    fn mentioned(&self, scene: &Scene) -> Vec<String> {
        let world = self.world;
        let mut texts: Vec<String> = Vec::new();
        let mut named: Vec<Id> = Vec::new();
        let planned = scene.slot.scene.iter().chain(scene.events.iter());
        for object in planned {
            texts.push(world.name(object).to_string());
            if let Some(found) = world.object(object) {
                texts.extend(
                    found
                        .each_value()
                        .filter_map(|(_, _, value)| value.text().map(str::to_string)),
                );
            }
        }
        for event in &scene.events {
            for arc in world.references(event, "arcs") {
                if let Some(about) = world.reference(&arc, "about")
                    && world.is_kind(&about, "character")
                    && !named.contains(&about)
                {
                    named.push(about);
                }
            }
        }
        for character in world.objects_of_key("character") {
            let id = character.id.clone();
            if named.contains(&id) {
                continue;
            }
            if called_by(world, &id)
                .iter()
                .any(|name| texts.iter().any(|text| has_word(text, name)))
            {
                named.push(id);
            }
        }
        named.retain(|person| !scene.people.contains(person));
        let Some(kind) = world.kind_by_key("character") else {
            return Vec::new();
        };
        // The card: pronouns, age and looks, as they stand here.
        let skip: Vec<&str> = world
            .fields(&kind.id)
            .iter()
            .map(|field| field.key.as_str())
            .filter(|key| !["pronouns", "age", "appearance"].contains(key))
            .collect();
        let mut lines = Vec::new();
        for person in &named {
            let standing = self.standing(person, scene);
            lines.push(format!("{} (not in this scene)", world.name(person)));
            lines.extend(self.fields(person, Some(&standing), &skip));
            if let Some(pov) = &scene.pov {
                for relationship in world.relationships_of(person) {
                    if world.relationships_of(pov).contains(&relationship) {
                        let standing = self.standing(&relationship, scene);
                        let said: Vec<String> = self
                            .entries(&relationship, Some(&standing), &["a", "b"])
                            .into_iter()
                            .map(|entry| entry.line)
                            .collect();
                        if !said.is_empty() {
                            lines.push(format!("  with {}: {}", world.name(pov), said.join("; ")));
                        }
                    }
                }
            }
        }
        lines
    }

    /// The relationships between people in the scene, as they stand.
    fn between(&self, scene: &Scene) -> Vec<String> {
        let mut lines = Vec::new();
        for (relationship, names) in self.relationships(scene) {
            let standing = self.standing(&relationship, scene);
            lines.push(names);
            lines.extend(self.fields(&relationship, Some(&standing), &["a", "b"]));
        }
        lines
    }

    /// The relationships whose two people are both in the scene, each once,
    /// with words naming them: "Mira Castellan and Oswin Hale".
    fn relationships(&self, scene: &Scene) -> Vec<(Id, String)> {
        let world = self.world;
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        for person in &scene.people {
            for relationship in world.relationships_of(person) {
                let (Some(a), Some(b)) = (world.reference(&relationship, "a"), world.reference(&relationship, "b"))
                else {
                    continue;
                };
                if scene.people.contains(&a) && scene.people.contains(&b) && seen.insert(relationship.clone()) {
                    found.push((relationship, format!("{} and {}", world.name(&a), world.name(&b))));
                }
            }
        }
        found
    }

    fn groups(&self, scene: &Scene) -> Vec<String> {
        let mut groups = Vec::new();
        for event in &scene.events {
            for group in self.world.references(event, "groups") {
                if !groups.contains(&group) {
                    groups.push(group);
                }
            }
        }
        self.listing(&groups, scene)
    }

    /// The scene's place, then every place its events happen in, each with
    /// the place it is part of, so the writer knows where it sits.
    fn places(&self, scene: &Scene) -> Vec<String> {
        let world = self.world;
        let mut places: Vec<Id> = Vec::new();
        let mut add = |place: Option<Id>| {
            if let Some(place) = place
                && !places.contains(&place)
            {
                places.push(place);
            }
        };
        add(scene
            .slot
            .scene
            .as_ref()
            .and_then(|scene| world.reference(scene, "place")));
        for event in &scene.events {
            add(world.reference(event, "where"));
        }
        self.listing(&places, scene)
    }

    /// Things held by someone in the scene, or kept at one of its places, as
    /// they stand when it begins.
    fn things(&self, scene: &Scene) -> Vec<String> {
        let world = self.world;
        let mut here: Vec<Id> = scene.people.clone();
        if let Some(place) = scene
            .slot
            .scene
            .as_ref()
            .and_then(|scene| world.reference(scene, "place"))
        {
            here.push(place);
        }
        here.extend(scene.events.iter().filter_map(|event| world.reference(event, "where")));
        let Some(item_kind) = world.kind_by_key("item") else {
            return Vec::new();
        };
        let holder = world.field_by_key(&item_kind.id, "holder");
        let mut items = Vec::new();
        for item in world.objects_of_key("item") {
            let standing = self.standing(&item.id, scene);
            let held_by = holder
                .and_then(|field| standing.get(&(field.id.clone(), Side::Both)))
                .and_then(|stands| stands.value.as_ref())
                .and_then(Value::text)
                .map(Id::new);
            if held_by.is_some_and(|holder| here.contains(&holder)) {
                items.push(item.id.clone());
            }
        }
        self.listing(&items, scene)
    }

    fn arcs(&self, scene: &Scene) -> Vec<String> {
        let mut arcs = Vec::new();
        for event in &scene.events {
            for arc in self.world.references(event, "arcs") {
                if !arcs.contains(&arc) {
                    arcs.push(arc);
                }
            }
        }
        self.listing(&arcs, scene)
    }

    /// Each object by name, with its fields as they stand.
    fn listing(&self, objects: &[Id], scene: &Scene) -> Vec<String> {
        let mut lines = Vec::new();
        for object in objects {
            let standing = self.standing(object, scene);
            lines.push(self.world.name(object).to_string());
            lines.extend(self.fields(object, Some(&standing), &[]));
        }
        lines
    }

    // ---- the scene itself ----

    fn this_scene(&self, scene: &Scene) -> Vec<String> {
        let world = self.world;
        let mut lines = vec![format!("{POSITION}scene {} of {}", scene.at + 1, self.scenes.len())];
        if let Some(chapter) = scene.slot.chapter.as_ref().filter(|chapter| world.contains(chapter)) {
            let mut line = format!("chapter: \"{}\"", world.name(chapter));
            if let Some(part) = world.reference(chapter, "part") {
                line.push_str(&format!(", in the part \"{}\"", world.name(&part)));
            }
            lines.push(line);
        }
        // A scene goes by its title, or else by the first event it tells.
        // An event told in a scene of its own has no scene object until it
        // is first written, and its brief must read the same after as
        // before, or the prose would be stale the moment it was kept.
        if let Some(named) = scene.slot.id() {
            lines.push(format!("title: {}", world.name(named)));
        }
        if let Some(pov) = &scene.pov {
            lines.push(self.point_of_view(pov));
        }
        if let Some(target) = self.targets.target(&Level::Scene(scene.at)) {
            lines.push(format!("length: about {} words", thousands(target.words)));
        }
        // The scene's own sentence and paragraph targets, else its chapter's
        // or its part's; the book's are in the style.
        let chapter = scene.slot.chapter.as_ref().filter(|chapter| world.contains(chapter));
        let nearer: Vec<Id> = scene
            .slot
            .scene
            .iter()
            .chain(chapter)
            .cloned()
            .chain(chapter.and_then(|chapter| world.reference(chapter, "part")))
            .collect();
        lines.extend(
            lengths(world, &nearer)
                .into_iter()
                .map(|line| line.replacen(':', " in this scene:", 1)),
        );
        if let Some(object) = &scene.slot.scene {
            // Which model drafts the scene is for storypnt, not the model.
            let skip = ["tells", "pov", "words", "final", "current", "notes", "model"];
            lines.extend(
                self.fields(object, None, &skip)
                    .into_iter()
                    .map(|line| line.trim_start().to_string()),
            );
            if let Some(notes) = self.notes(object) {
                lines.push(format!("from the author: {notes}"));
            }
        }
        lines
    }

    /// Whose eyes the scene is seen through, and, when the telling stays
    /// close to them, what that rules out.
    fn point_of_view(&self, pov: &Id) -> String {
        let world = self.world;
        let name = world.name(pov);
        let telling = world.story().and_then(|story| world.choice(&story.id, "pov"));
        match telling {
            Some("first person") => format!(
                "point of view: {name}, telling it in the first person. Keep to what {name} can see, hear, \
                 feel, think or recall: the narration knows no more than {name} does."
            ),
            Some("omniscient" | "distant third") => format!("point of view: {name}"),
            _ => format!(
                "point of view: {name}. Keep to what {name} can see, hear, feel, think or recall: the \
                 narration knows no more than {name} does."
            ),
        }
    }

    fn happens(&self, scene: &Scene) -> Vec<String> {
        let world = self.world;
        let mut lines = Vec::new();
        for (n, event) in scene.events.iter().enumerate() {
            lines.push(format!("{}. {}", n + 1, world.name(event)));
            lines.extend(self.fields(event, None, &["chapter"]));
            for impact in world.pointing_at("impact", "event", event) {
                if let Some(line) = self.impact_line(&impact) {
                    lines.push(format!("  {line}"));
                }
            }
        }
        lines
    }

    /// What one impact does, in words: who it touches, how much better or
    /// worse off, what changes, and which of their fields it moves.
    fn impact_line(&self, impact: &Id) -> Option<String> {
        let world = self.world;
        let target = world.reference(impact, "target")?;
        let mut parts = Vec::new();
        match world.number(impact, "amount").unwrap_or(0) {
            0 => {}
            amount if amount > 0 => parts.push(format!("better off by {amount}")),
            amount => parts.push(format!("worse off by {}", -amount)),
        }
        if let Some(what) = world.text(impact, "what").filter(|what| !what.trim().is_empty()) {
            parts.push(what.trim().to_string());
        }
        if let (Some(field), Some(change)) = (world.impact_field(impact), world.change_words(impact)) {
            let label = if field.each_way {
                let side = match world.choice(impact, "direction") {
                    Some("first to second") => Side::AB,
                    Some("second to first") => Side::BA,
                    _ => Side::Both,
                };
                match side {
                    Side::Both => format!("{}, both ways", field.label),
                    side => format!("{}, {}", field.label, world.direction(&target, side)),
                }
            } else {
                field.label.clone()
            };
            parts.push(format!("{label}: {}", change.trim()));
        }
        if parts.is_empty() {
            return None;
        }
        Some(format!("it touches {}: {}", world.name(&target), parts.join("; ")))
    }

    // ---- who knows what ----

    /// Each fact in play here: who in the scene knows it and who does not,
    /// and what the reader knows of it, with a plain instruction where the
    /// reader is to learn it here or is not to learn it yet. (D-013)
    fn knows(&self, scene: &Scene) -> Vec<String> {
        let world = self.world;
        if scene.events.is_empty() {
            return Vec::new();
        }
        let in_scene: HashSet<&Id> = scene.events.iter().collect();
        let first_time = scene
            .events
            .iter()
            .filter_map(|event| self.time_at.get(event))
            .min()
            .copied()
            .unwrap_or(usize::MAX);
        let mut facts: Vec<Id> = Vec::new();
        let mut lines = Vec::new();
        let knowledge: Vec<Id> = world
            .objects_of_key("knowledge")
            .into_iter()
            .map(|entry| entry.id.clone())
            .collect();
        // When each entry is known from: before the scene, during it, or later.
        let when = |entry: &Id, ranks: &HashMap<Id, usize>, start: usize| -> Known {
            match plot::since(world, entry) {
                plot::Since::Start => Known::Before,
                plot::Since::Event(event) if in_scene.contains(&event) => Known::Here,
                plot::Since::Event(event) => match ranks.get(&event) {
                    Some(rank) if *rank < start => Known::Before,
                    _ => Known::Later,
                },
                plot::Since::Gone => Known::Later,
            }
        };
        for entry in &knowledge {
            let Some(fact) = world.reference(entry, "fact") else {
                continue;
            };
            let holder = world.reference(entry, "holder");
            let in_play = match &holder {
                Some(person) => scene.people.contains(person) && when(entry, &self.time_at, first_time) != Known::Later,
                None => world.flag(entry, "reader") && when(entry, &self.told_at, scene.first_told) == Known::Here,
            };
            if in_play && !facts.contains(&fact) {
                facts.push(fact);
            }
        }
        for fact in &facts {
            let untrue = world.choice(fact, "truth") == Some("false");
            let mut line = format!("- {}", world.name(fact));
            if untrue {
                line.push_str(" (untrue)");
            }
            lines.push(line);
            // A fact comes with its notes in every brief that names it, as a
            // character comes with theirs: a model drafting one scene with
            // nothing but its brief cannot look the rest up.
            lines.extend(self.fields(fact, None, &["truth", "about"]));
            let mut knowers = Vec::new();
            let mut reader = Known::Later;
            for entry in &knowledge {
                if world.reference(entry, "fact").as_ref() != Some(fact) {
                    continue;
                }
                match world.reference(entry, "holder") {
                    Some(person) if scene.people.contains(&person) => {
                        let known = when(entry, &self.time_at, first_time);
                        if known != Known::Later {
                            knowers.push((person, known, world.choice(entry, "how").map(str::to_string)));
                        }
                    }
                    Some(_) => {}
                    None if world.flag(entry, "reader") => {
                        reader = reader.min(when(entry, &self.told_at, scene.first_told));
                    }
                    None => {}
                }
            }
            for (person, known, how) in &knowers {
                let name = world.name(person);
                let mut said = match (known, how.as_deref()) {
                    (_, Some("believes it wrongly")) => format!("{name} believes it, wrongly"),
                    (Known::Here, _) => format!("{name} learns it here"),
                    _ => format!("{name} knows it"),
                };
                if let Some(how) = how.as_deref().filter(|how| *how != "believes it wrongly") {
                    said.push_str(&format!(" ({how})"));
                }
                lines.push(format!("  {said}."));
            }
            // Something untrue is only ever believed: the narration may show
            // the belief, and never tells it as so.
            if untrue {
                lines.push(
                    "  It is not so: the narration never tells it as true, though it may show the belief.".to_string(),
                );
                continue;
            }
            let unaware: Vec<&str> = scene
                .people
                .iter()
                .filter(|person| !knowers.iter().any(|(knower, _, _)| knower == *person))
                .map(|person| world.name(person))
                .collect();
            // Not knowing is said as an order about this scene, like the
            // reader's: whoever learns it here is among the knowers, so the
            // rest must end the scene not knowing, even the point of view
            // with the reader already in on it.
            if let Some((last, rest)) = unaware.split_last() {
                let (names, verb) = match rest {
                    [] => (last.to_string(), "is"),
                    _ => (format!("{} or {last}", rest.join(", ")), "are"),
                };
                lines.push(format!("  Not known to {names}, who {verb} not to learn it here."));
            }
            lines.push(
                match reader {
                    Known::Before => "  The reader already knows it.",
                    Known::Here => "  The reader learns it here: leave no doubt of it.",
                    Known::Later => "  The reader is not to learn it here, not even by a hint.",
                }
                .to_string(),
            );
        }
        lines
    }

    // ---- techniques ----

    /// The techniques whose span in the telling takes in this scene, with
    /// where each stands: set up here, turning here, paid off here, or
    /// running through.
    fn techniques(&self, scene: &Scene) -> Vec<String> {
        let world = self.world;
        if scene.events.is_empty() {
            return Vec::new();
        }
        let told = |key: &str, technique: &Id| {
            world
                .reference(technique, key)
                .and_then(|event| self.told_at.get(&event).copied())
        };
        let mut lines = Vec::new();
        for technique in world.objects_of_key("technique") {
            let id = &technique.id;
            let starts = told("starts", id);
            let ends = told("ends", id);
            let Some(start) = starts.or(ends) else { continue };
            let end = ends.unwrap_or(usize::MAX);
            if start > scene.last_told || end < scene.first_told {
                continue;
            }
            let within = |at: Option<usize>| at.is_some_and(|at| at >= scene.first_told && at <= scene.last_told);
            let stage = if within(starts) && within(ends) {
                "set up and paid off in this scene"
            } else if within(starts) {
                "set up in this scene"
            } else if within(ends) {
                "paid off in this scene"
            } else if within(told("turns", id)) {
                "turns in this scene"
            } else {
                "running through this scene"
            };
            lines.push(format!("- {}: {stage}", world.name(id)));
            lines.extend(self.fields(id, None, &["starts", "turns", "ends"]));
        }
        lines
    }

    // ---- content ----

    /// Every content level that reaches the scene, with where it is set and
    /// any ceiling that holds it down, worded as the most the prose may do,
    /// never as something it must do; then the content notes on the scene
    /// and its events. (GEN-015, D-035)
    fn content(&self, scene: &Scene) -> Vec<String> {
        let world = self.world;
        let mut sources: Vec<(Id, String)> = Vec::new();
        let mut add = |object: Id, words: String| {
            if !sources.iter().any(|(id, _)| *id == object) {
                sources.push((object, words));
            }
        };
        if let Some(story) = world.story() {
            add(story.id.clone(), "the story".to_string());
        }
        if let Some(chapter) = scene.slot.chapter.as_ref().filter(|chapter| world.contains(chapter)) {
            if let Some(part) = world.reference(chapter, "part") {
                add(part.clone(), format!("the part \"{}\"", world.name(&part)));
            }
            add(chapter.clone(), format!("the chapter \"{}\"", world.name(chapter)));
        }
        if let Some(object) = &scene.slot.scene {
            add(object.clone(), "this scene".to_string());
        }
        for event in &scene.events {
            add(event.clone(), format!("the event \"{}\"", world.name(event)));
            for arc in world.references(event, "arcs") {
                add(arc.clone(), format!("the arc \"{}\"", world.name(&arc)));
            }
        }
        for person in &scene.people {
            add(person.clone(), world.name(person).to_string());
        }
        for (relationship, names) in self.relationships(scene) {
            add(relationship, names);
        }
        let held_by = scene.slot.scene.clone().or_else(|| scene.events.first().cloned());
        let not_adult = self.not_adult(scene);
        let mut lines = Vec::new();
        for (object, words) in &sources {
            let Some(found) = world.object(object) else { continue };
            // A level is told as it stands here: an event may have moved
            // a person's, as any field of theirs.
            let standing = self.standing(object, scene);
            for field in world.fields(&found.kind) {
                let (Some(key), false) = (&field.content, field.ceiling) else {
                    continue;
                };
                let Some(stands) = standing.get(&(field.id.clone(), Side::Both)) else {
                    continue;
                };
                let (Some(level), Shape::Dial(dial)) = (stands.value.as_ref().and_then(Value::number), &field.shape)
                else {
                    continue;
                };
                let mut line = format!(
                    "- {} at most {level} ({}), set on {words}",
                    field.label,
                    dial.words(level)
                );
                if let Some(event) = &stands.moved_by {
                    line.push_str(&format!(" since \"{}\"", world.name(event)));
                }
                let ceiling = held_by.as_ref().and_then(|held| content::ceiling(world, held, key));
                let mut allowed = level;
                if let Some((ceiling, by)) = ceiling
                    && ceiling < level
                {
                    allowed = ceiling;
                    line.push_str(&format!(
                        "; held to {ceiling} ({}) by the ceiling on {by}",
                        dial.words(ceiling)
                    ));
                }
                if key == "sex" && !not_adult.is_empty() && allowed > KISSING {
                    line.push_str(&format!(
                        "; held to {KISSING} ({}), for the reason below",
                        dial.words(KISSING)
                    ));
                }
                lines.push(line);
            }
        }
        if !lines.is_empty() {
            lines.insert(
                0,
                "Each line is the most the prose may show here, never something it has to show.".to_string(),
            );
            if let Some(most) = self.most_allowed(scene, !not_adult.is_empty()) {
                lines.insert(0, most);
            }
        }
        // Said whatever any level says, and whether or not one is set.
        if !not_adult.is_empty() {
            let why = if scene.before_opening {
                " at this point, which is before the book opens, where their sheets give them"
            } else {
                ""
            };
            lines.push(format!(
                "- Sexual content: nothing beyond kissing in this scene, because not everyone in it is \
                 recorded as an adult{why}: {}.",
                not_adult.join(", ")
            ));
        }
        lines.extend(self.content_notes(scene));
        lines
    }

    /// One line with the most each content dial allows in the scene, all
    /// its limits taken together, before the lines that say where each
    /// comes from. `None` when no dial reaches the scene.
    fn most_allowed(&self, scene: &Scene, minors: bool) -> Option<String> {
        let world = self.world;
        let mut keys: Vec<(String, String)> = Vec::new();
        for kind in world.kinds() {
            for field in world.fields(&kind.id) {
                if let (Some(key), false) = (&field.content, field.ceiling)
                    && !keys.iter().any(|(seen, _)| seen == key)
                {
                    keys.push((key.clone(), field.label.clone()));
                }
            }
        }
        let mut said = Vec::new();
        for (key, label) in keys {
            let Some(limit) = self.content_limit(scene.at, &key) else {
                continue;
            };
            let (level, words) = if key == "sex" && minors && limit.level > KISSING {
                let words = world
                    .kinds()
                    .iter()
                    .flat_map(|kind| world.fields(&kind.id))
                    .find_map(|field| match (&field.content, &field.shape) {
                        (Some(found), Shape::Dial(dial)) if *found == key => Some(dial.words(KISSING).to_string()),
                        _ => None,
                    })
                    .unwrap_or_default();
                (KISSING, words)
            } else {
                (limit.level, limit.words.clone())
            };
            said.push(format!("{label} {level} ({words})"));
        }
        (!said.is_empty()).then(|| format!("In all, the most allowed here: {}.", said.join(", ")))
    }

    /// The level of the content dial `key` that `object` holds when the
    /// scene begins, as events have moved it, with the field that holds it
    /// and which event moved it last, if any did.
    fn level_here(&self, object: &Id, key: &str, scene: &Scene) -> Option<(i64, Field, Option<Id>)> {
        let world = self.world;
        let found = world.object(object)?;
        let field = world
            .fields(&found.kind)
            .iter()
            .find(|field| !field.ceiling && field.content.as_deref() == Some(key))?;
        let standing = self.standing(object, scene);
        let stands = standing.get(&(field.id.clone(), Side::Both))?;
        Some((stands.value.as_ref()?.number()?, field.clone(), stands.moved_by.clone()))
    }

    /// Who in the scene, when it begins, has no record of being an adult
    /// (SAFE-011): of everyone its events name, and the members of the
    /// groups they name. `content::recorded_adult` reads an age and the `adult`
    /// flag. Unknown counts as not recorded. A sheet gives someone as they
    /// are where the book opens, so in a scene set earlier only an age or a
    /// flag an event has given them counts.
    fn not_adult(&self, scene: &Scene) -> Vec<String> {
        let world = self.world;
        let mut on_the_page = scene.people.clone();
        for event in &scene.events {
            for group in world.references(event, "groups") {
                for member in world.references(&group, "members") {
                    if world.is_kind(&member, "character") && !on_the_page.contains(&member) {
                        on_the_page.push(member);
                    }
                }
            }
        }
        let mut found = Vec::new();
        for person in &on_the_page {
            let Some(kind) = world.kind_of(person) else { continue };
            let standing = self.standing(person, scene);
            let value = |key: &str| {
                let field = world.field_by_key(&kind.id, key)?;
                let stands = standing.get(&(field.id.clone(), Side::Both))?;
                if scene.before_opening && stands.moved_by.is_none() {
                    return None;
                }
                stands.value.clone()
            };
            let age = value("age").map(|value| match value {
                Value::Text(text) => text,
                Value::Number(number) => number.to_string(),
            });
            let flagged = value("adult").and_then(|value| value.number()).is_some_and(|n| n != 0);
            if !content::recorded_adult(age.as_deref(), flagged) {
                found.push(world.name(person).to_string());
            }
        }
        found
    }

    /// The content notes tagged on the scene or its events: the topic, how
    /// it is to be shown, and where.
    fn content_notes(&self, scene: &Scene) -> Vec<String> {
        let world = self.world;
        let mut here: Vec<Id> = scene.slot.scene.iter().cloned().collect();
        here.extend(scene.events.iter().cloned());
        let mut lines = Vec::new();
        for note in world.objects_of_key("content_note") {
            let Some(on) = world.reference(&note.id, "on").filter(|on| here.contains(on)) else {
                continue;
            };
            let Some(topic) = world.reference(&note.id, "topic") else {
                continue;
            };
            let shown = world.choice(&note.id, "shown").unwrap_or("on the page");
            let mut line = format!("- {}: {shown}", world.name(&topic));
            if !scene.slot.scene.as_ref().is_some_and(|scene| *scene == on) {
                line.push_str(&format!(", in \"{}\"", world.name(&on)));
            }
            lines.push(line);
        }
        if !lines.is_empty() {
            lines.insert(
                0,
                "Subjects some readers like to be warned about, and how each is handled:".to_string(),
            );
        }
        lines
    }

    // ---- what came before ----

    /// What the scene before told, what happened off the page since, and
    /// how its prose ended.
    fn before(&self, scene: &Scene, before: Before<'_>) -> Vec<String> {
        let before = match before {
            Before::Text(text) => text,
            Before::Withheld => {
                return vec![
                    "The scene before goes only to the author's own model, so nothing of it is given here.".to_string(),
                ];
            }
        };
        let world = self.world;
        let mut lines = Vec::new();
        let previous = scene.at.checked_sub(1).and_then(|at| self.scenes.get(at));
        if let Some(previous) = previous
            && !previous.events.is_empty()
        {
            let told: Vec<String> = previous
                .events
                .iter()
                .map(|event| format!("\"{}\"", world.name(event)))
                .collect();
            lines.push(format!("The scene before told: {}.", told.join("; ")));
        }
        // Events between the two scenes in the telling that are not shown
        // on the page: the new scene may need to carry them.
        let from = previous
            .and_then(|previous| previous.events.iter().filter_map(|event| self.told_at.get(event)).max())
            .map_or(0, |at| at + 1);
        if scene.first_told != usize::MAX {
            for event in self.telling.get(from..scene.first_told).unwrap_or_default() {
                let shown = world.choice(event, "shown").unwrap_or("on the page");
                if shown == "reported" || shown == "implied" {
                    lines.push(format!(
                        "Since then, off the page and to be {shown}: \"{}\".",
                        world.name(event)
                    ));
                }
            }
        }
        if let Some(text) = before.map(last_words).filter(|text| !text.is_empty()) {
            lines.push("It ended:".to_string());
            lines.extend(text.lines().map(|line| format!("  {line}")));
        }
        lines
    }

    /// An object's notes to the model, as one line, if it has any.
    fn notes(&self, object: &Id) -> Option<String> {
        let notes = self.world.text(object, "notes")?;
        let joined = notes.split_whitespace().collect::<Vec<_>>().join(" ");
        (!joined.is_empty()).then_some(joined)
    }
}

/// What a brief is given of the scene before: its prose, if it has any,
/// or nothing at all, for a model it may not go to. (13.12)
#[derive(Clone, Copy)]
enum Before<'a> {
    Text(Option<&'a str>),
    Withheld,
}

/// When a knowledge entry is known from, against a scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Known {
    Before,
    Here,
    Later,
}

/// An object's values as it was made, before any event touched it.
fn opening(world: &World, object: &Id) -> HashMap<(Id, Side), Standing> {
    let mut state = HashMap::new();
    if let Some(found) = world.object(object) {
        for (field, side, value) in found.each_value() {
            state.insert(
                (field.clone(), side),
                Standing {
                    value: Some(value.clone()),
                    moved_by: None,
                },
            );
        }
    }
    state
}

/// The sentence and paragraph targets, as lines: each from the first of
/// `objects` that sets it. (D-032)
fn lengths(world: &World, objects: &[Id]) -> Vec<String> {
    let mut lines = Vec::new();
    for (key, unit) in [("sentence", "words"), ("paragraph", "sentences")] {
        let Some(found) = spread(world, objects, key) else {
            continue;
        };
        let mut line = format!("{key}s: about {} {unit} each", found.typical);
        if let Some(spread) = found.spread {
            line.push_str(&format!(", most within {spread} of that"));
        }
        lines.push(line);
    }
    lines
}

/// The target `key` (`sentence` or `paragraph`) from the first of
/// `objects` that sets it, with the spread set beside it.
fn spread(world: &World, objects: &[Id], key: &str) -> Option<Spread> {
    objects.iter().find_map(|object| {
        world.number(object, key).map(|typical| Spread {
            typical,
            spread: world.number(object, &format!("{key}_spread")),
            set_on: object.clone(),
        })
    })
}

/// The last words of `text`, up to `SEAM_WORDS`, starting at a paragraph
/// if one starts close enough to the end, so the quote reads whole.
fn last_words(text: &str) -> String {
    let paragraphs: Vec<&str> = text.split("\n\n").map(str::trim).filter(|p| !p.is_empty()).collect();
    let mut taken: Vec<String> = Vec::new();
    let mut count = 0;
    for paragraph in paragraphs.iter().rev() {
        let words: Vec<&str> = paragraph.split_whitespace().collect();
        if count + words.len() > SEAM_WORDS {
            if taken.is_empty() {
                let tail = &words[words.len().saturating_sub(SEAM_WORDS)..];
                taken.push(format!("… {}", tail.join(" ")));
            }
            break;
        }
        count += words.len();
        taken.push(words.join(" "));
    }
    taken.reverse();
    taken.join("\n")
}

/// A note that goes with a field's label wherever it is shown, for fields
/// a writer is known to take too literally.
fn label_note(kind: &str, field: &str) -> Option<&'static str> {
    match (kind, field) {
        // An example of how someone talks gets repeated word for word.
        (_, "voice") => Some("a manner to catch, never lines to copy"),
        // A premise often gives away the ending.
        ("story", "premise") => Some("for you, not the page: it may give away what the reader has yet to learn"),
        _ => None,
    }
}

/// One field of an object, as a brief gives it.
/// What a character may be called in a plan: their whole name, each alias,
/// and the first word of their name when it is long enough to be a name.
fn called_by(world: &World, character: &Id) -> Vec<String> {
    let name = world.name(character).trim().to_string();
    let mut names = vec![name.clone()];
    if let Some(first) = name.split_whitespace().next()
        && first != name
        && first.chars().count() >= 3
    {
        names.push(first.to_string());
    }
    if let Some(aliases) = world.text(character, "aliases") {
        names.extend(
            aliases
                .split(',')
                .map(str::trim)
                .filter(|alias| !alias.is_empty())
                .map(str::to_string),
        );
    }
    names.retain(|name| !name.is_empty());
    names
}

/// Whether `word`, which may be several words, is in `text` whole: not
/// inside a longer word.
fn has_word(text: &str, word: &str) -> bool {
    let mut from = 0;
    while let Some(found) = text[from..].find(word) {
        let start = from + found;
        let end = start + word.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        if !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric) {
            return true;
        }
        from = start + word.chars().next().map_or(1, char::len_utf8);
    }
    false
}

struct Entry {
    dial: bool,
    line: String,
}

fn thousands(n: i64) -> String {
    crate::world::thousands(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fingerprint_is_fixed_for_a_text_and_changes_with_it() {
        assert_eq!(fingerprint(""), "cbf29ce484222325");
        assert_eq!(fingerprint("a"), "af63dc4c8601ec8c");
        assert_ne!(fingerprint("the seal"), fingerprint("the seat"));
    }

    #[test]
    fn the_last_words_start_at_a_paragraph_when_they_can() {
        assert_eq!(last_words("One two.\n\nThree four."), "One two.\nThree four.");
        let long = vec!["word"; 100].join(" ");
        let quoted = last_words(&format!("Short.\n\n{long}"));
        assert!(quoted.starts_with("… word"));
        assert_eq!(quoted.split_whitespace().count(), SEAM_WORDS + 1);
    }

    #[test]
    fn a_kept_brief_reads_back_into_its_sections() {
        let brief = Brief {
            sections: vec![
                Section {
                    heading: STORY,
                    lines: vec!["Title: Tides".to_string()],
                },
                Section {
                    heading: HAPPENS,
                    lines: vec!["1. The stair gives way".to_string()],
                },
            ],
        };
        let text = brief.text();
        assert!(brief.changed_since(&text).is_empty());
        let older = text.replace("gives way", "holds");
        assert_eq!(brief.changed_since(&older), vec![HAPPENS]);
        let fewer = Brief {
            sections: brief.sections[..1].to_vec(),
        };
        assert_eq!(fewer.changed_since(&text), vec![HAPPENS]);
    }

    #[test]
    fn a_change_names_the_line_and_what_it_is_under() {
        let brief = |warmth: &str| Brief {
            sections: vec![Section {
                heading: PEOPLE,
                lines: vec![
                    "Mira Castellan (the point of view)".to_string(),
                    "  age: 34".to_string(),
                    format!("  warmth {warmth}"),
                ],
            }],
        };
        let changes = brief("3").changes_since(&brief("5").text());
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].summary(), "people in this scene: Mira Castellan: warmth 3");
        let gone = Brief { sections: Vec::new() }.changes_since(&brief("5").text());
        assert_eq!(gone[0].gone.len(), 3);
        assert!(
            gone[0]
                .summary()
                .starts_with("people in this scene: no longer Mira Castellan")
        );
    }
}

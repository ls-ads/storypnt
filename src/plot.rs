//! The plot, worked out from the events. Nothing here is stored: it is
//! read off a `World` each time, so a moved event or a changed impact
//! shows everywhere at once. (PLOT-005, PLOT-006, WORLD-009, D-030)
//!
//! - **Book order.** Parts, then their chapters, each by the order storypnt
//!   keeps for it. Chapters in no part follow the parts.
//! - **Telling order.** Events by chapter, then by their place in it.
//!   Events in no chapter come last.
//! - **Story time.** Events by when they happen. An event never placed in
//!   time happens just after the event told before it.
//! - **Out of time.** The longest run of events, in telling order, whose
//!   story times never go backwards is the book told straight; an event
//!   placed in time and not on that run is told out of its time.

use std::collections::{HashMap, HashSet};

use crate::model::{Id, Shape, Side, Value};
use crate::values::whole_number;
use crate::world::World;

/// The gap left between neighbours in an order, so one can be put between
/// two others without renumbering the rest.
pub const GAP: i64 = 1024;

/// An object's place in an order storypnt keeps, falling back to the order
/// it was added in.
pub fn place(world: &World, object: &Id, key: &str) -> i64 {
    world.number(object, key).unwrap_or_else(|| {
        world
            .object(object)
            .map_or(0, |found| found.position.saturating_mul(GAP))
    })
}

/// The parts, in order.
pub fn parts(world: &World) -> Vec<Id> {
    let mut parts: Vec<(i64, i64, Id)> = world
        .objects_of_key("part")
        .into_iter()
        .map(|part| (place(world, &part.id, "order"), part.position, part.id.clone()))
        .collect();
    parts.sort();
    parts.into_iter().map(|(_, _, id)| id).collect()
}

/// The chapters, in book order.
pub fn chapters(world: &World) -> Vec<Id> {
    let part_rank: HashMap<Id, usize> = parts(world)
        .into_iter()
        .enumerate()
        .map(|(rank, id)| (id, rank))
        .collect();
    let no_part = part_rank.len();
    let mut chapters: Vec<(usize, i64, i64, Id)> = world
        .objects_of_key("chapter")
        .into_iter()
        .map(|chapter| {
            let part = world
                .reference(&chapter.id, "part")
                .and_then(|part| part_rank.get(&part).copied())
                .unwrap_or(no_part);
            (
                part,
                place(world, &chapter.id, "order"),
                chapter.position,
                chapter.id.clone(),
            )
        })
        .collect();
    chapters.sort();
    chapters.into_iter().map(|(_, _, _, id)| id).collect()
}

/// The chapters of one part (or of none), in order.
pub fn chapters_of(world: &World, part: Option<&Id>) -> Vec<Id> {
    chapters(world)
        .into_iter()
        .filter(|chapter| world.reference(chapter, "part").as_ref() == part)
        .collect()
}

/// The events in the order the book tells them.
pub fn telling(world: &World) -> Vec<Id> {
    let rank: HashMap<Id, usize> = chapters(world)
        .into_iter()
        .enumerate()
        .map(|(rank, id)| (id, rank))
        .collect();
    let none = rank.len();
    let mut events: Vec<(usize, i64, i64, Id)> = world
        .objects_of_key("event")
        .into_iter()
        .map(|event| {
            let chapter = world
                .reference(&event.id, "chapter")
                .and_then(|chapter| rank.get(&chapter).copied())
                .unwrap_or(none);
            (
                chapter,
                place(world, &event.id, "telling"),
                event.position,
                event.id.clone(),
            )
        })
        .collect();
    events.sort();
    events.into_iter().map(|(_, _, _, id)| id).collect()
}

/// Each event's story time as used for sorting: its own if it has one,
/// otherwise just after the event told before it.
fn effective_times(world: &World, telling: &[Id]) -> Vec<(i64, bool)> {
    let mut last = i64::MIN;
    telling
        .iter()
        .map(|event| match world.number(event, "time") {
            Some(time) => {
                last = time;
                (time, true)
            }
            None => (last, false),
        })
        .collect()
}

/// The events in the order they happen in the story's world.
pub fn story_time(world: &World, telling: &[Id]) -> Vec<Id> {
    let times = effective_times(world, telling);
    let mut events: Vec<(i64, usize, Id)> = telling
        .iter()
        .enumerate()
        .map(|(rank, event)| (times[rank].0, rank, event.clone()))
        .collect();
    events.sort();
    events.into_iter().map(|(_, _, id)| id).collect()
}

/// The events the book tells early or late: flashbacks, and the odd flash
/// forward. Of the longest runs told in time order, the one that keeps
/// the earliest-told events is taken as the book told straight.
pub fn out_of_time(world: &World, telling: &[Id]) -> HashSet<Id> {
    let placed: Vec<(usize, i64)> = effective_times(world, telling)
        .into_iter()
        .enumerate()
        .filter(|(_, (_, own))| *own)
        .map(|(rank, (time, _))| (rank, time))
        .collect();
    let n = placed.len();
    // longest[i]: the longest run that starts at i and never goes back in time.
    let mut longest = vec![1usize; n];
    for i in (0..n).rev() {
        for j in i + 1..n {
            if placed[j].1 >= placed[i].1 {
                longest[i] = longest[i].max(longest[j] + 1);
            }
        }
    }
    let best = longest.iter().copied().max().unwrap_or(0);
    let mut kept = HashSet::new();
    let mut need = best;
    let mut floor = i64::MIN;
    for i in 0..n {
        if need > 0 && longest[i] == need && placed[i].1 >= floor {
            kept.insert(i);
            floor = placed[i].1;
            need -= 1;
        }
    }
    (0..n)
        .filter(|i| !kept.contains(i))
        .map(|i| telling[placed[i].0].clone())
        .collect()
}

/// One scene of the manuscript: one the author made, or the scene an event
/// on the page has until the author makes one. (story-model §5)
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    /// The scene object, if the author made one.
    pub scene: Option<Id>,
    /// The events it tells, in order.
    pub events: Vec<Id>,
    pub chapter: Option<Id>,
}

impl Slot {
    /// What the slot is known by: its scene, or its one event.
    pub fn id(&self) -> Option<&Id> {
        self.scene.as_ref().or(self.events.first())
    }
}

/// The scenes of the book, in reading order. An event told on the page
/// that no scene tells has a scene of its own; one that a scene tells is
/// told there, where its first event falls. Scenes telling no event come
/// last.
pub fn scenes(world: &World, telling: &[Id]) -> Vec<Slot> {
    // More than one scene can tell the same event (from two points of view,
    // say): each such scene is placed with it.
    let mut told_by: HashMap<Id, Vec<Id>> = HashMap::new();
    let made = world.objects_of_key("scene");
    for scene in &made {
        for event in world.references(&scene.id, "tells") {
            told_by.entry(event).or_default().push(scene.id.clone());
        }
    }
    let mut slots = Vec::new();
    let mut emitted: HashSet<Id> = HashSet::new();
    for event in telling {
        let chapter = world.reference(event, "chapter");
        match told_by.get(event) {
            Some(scenes) => {
                for scene in scenes {
                    if emitted.insert(scene.clone()) {
                        slots.push(Slot {
                            scene: Some(scene.clone()),
                            events: world.references(scene, "tells"),
                            chapter: chapter.clone(),
                        });
                    }
                }
            }
            None => {
                let shown = world.choice(event, "shown").unwrap_or("on the page");
                if shown == "on the page" {
                    slots.push(Slot {
                        scene: None,
                        events: vec![event.clone()],
                        chapter,
                    });
                }
            }
        }
    }
    for scene in made {
        if !emitted.contains(&scene.id) {
            slots.push(Slot {
                scene: Some(scene.id.clone()),
                events: Vec::new(),
                chapter: None,
            });
        }
    }
    slots
}

/// The fortune amounts each event gives each object: event → (target, amount).
pub fn impacts_by_event(world: &World) -> HashMap<Id, Vec<(Id, i64)>> {
    let mut found: HashMap<Id, Vec<(Id, i64)>> = HashMap::new();
    for impact in world.objects_of_key("impact") {
        let (Some(event), Some(target)) = (
            world.reference(&impact.id, "event"),
            world.reference(&impact.id, "target"),
        ) else {
            continue;
        };
        let amount = world.number(&impact.id, "amount").unwrap_or(0);
        if amount != 0 {
            found.entry(event).or_default().push((target, amount));
        }
    }
    found
}

/// An object's fortune after each event in telling order: the running sum
/// of the amounts events give it. (PLOT-006)
pub fn fortune(by_event: &HashMap<Id, Vec<(Id, i64)>>, telling: &[Id], target: &Id) -> Vec<i64> {
    // Amounts come from the author's own ranges, which may be wide: the sum
    // stops at the ends of the number line rather than wrap round.
    let mut sum: i64 = 0;
    telling
        .iter()
        .map(|event| {
            for (on, amount) in by_event.get(event).into_iter().flatten() {
                if on == target {
                    sum = sum.saturating_add(*amount);
                }
            }
            sum
        })
        .collect()
}

/// One value as it stands at a point in the story.
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    pub value: Option<Value>,
    /// The event that last changed it, if one did.
    pub moved_by: Option<Id>,
}

/// The sides an impact on `field` changes, from its direction.
pub fn sides_of(world: &World, impact: &Id, each_way: bool) -> Vec<Side> {
    if !each_way {
        return vec![Side::Both];
    }
    match world.choice(impact, "direction") {
        Some("first to second") => vec![Side::AB],
        Some("second to first") => vec![Side::BA],
        _ => vec![Side::AB, Side::BA],
    }
}

/// How each of an object's fields stands just after `event`, in story
/// time: its opening value, changed by every impact on that field from an
/// event that happens no later. Nothing static changes: not a static
/// character or relationship, nor a field held static. (WORLD-009, D-030)
pub fn standing(world: &World, object: &Id, event: &Id, telling: &[Id]) -> HashMap<(Id, Side), Standing> {
    let rank = if world.is_dynamic(object) {
        story_ranks(world, telling)
    } else {
        HashMap::new()
    };
    standing_ranked(world, object, event, &rank)
}

/// Each event's place in story time, for `standing_ranked`.
pub fn story_ranks(world: &World, telling: &[Id]) -> HashMap<Id, usize> {
    story_time(world, telling)
        .into_iter()
        .enumerate()
        .map(|(rank, id)| (id, rank))
        .collect()
}

/// `standing`, given each event's place in story time already worked out:
/// for a caller asking about many objects at the same point, as a brief
/// does, so the order is worked out once and not for every object.
pub fn standing_ranked(
    world: &World,
    object: &Id,
    event: &Id,
    rank: &HashMap<Id, usize>,
) -> HashMap<(Id, Side), Standing> {
    let mut state: HashMap<(Id, Side), Standing> = HashMap::new();
    let Some(found) = world.object(object) else {
        return state;
    };
    for (field, side, value) in found.each_value() {
        state.insert(
            (field.clone(), side),
            Standing {
                value: Some(value.clone()),
                moved_by: None,
            },
        );
    }
    if !world.is_dynamic(object) {
        return state;
    }
    let Some(limit) = rank.get(event).copied() else {
        return state;
    };
    let mut changes: Vec<(usize, i64, Id)> = world
        .pointing_at("impact", "target", object)
        .into_iter()
        .filter_map(|impact| {
            let when = rank.get(&world.reference(&impact, "event")?).copied()?;
            let position = world.object(&impact)?.position;
            (when <= limit && world.impact_field(&impact).is_some()).then_some((when, position, impact))
        })
        .collect();
    changes.sort();
    for (_, _, impact) in changes {
        let Some(field) = world.impact_field(&impact) else {
            continue;
        };
        if world.field_owner(&field.id) != Some(&found.kind) || found.held.contains(&field.id) {
            continue;
        }
        let Some(change) = world.text(&impact, "change") else {
            continue;
        };
        let moved_by = world.reference(&impact, "event");
        for side in sides_of(world, &impact, field.each_way) {
            let slot = state.entry((field.id.clone(), side)).or_insert(Standing {
                value: None,
                moved_by: None,
            });
            let next = match &field.shape {
                Shape::Dial(dial) if change.trim_start().starts_with(['+', '-', '−']) => {
                    let Some(steps) = whole_number(change) else { continue };
                    let current = slot.value.as_ref().and_then(Value::number);
                    Some(Value::Number(dial.stepped(current, steps)))
                }
                _ => match crate::values::change_value(field, change, world) {
                    Ok(value) => value,
                    Err(_) => continue,
                },
            };
            slot.value = next;
            slot.moved_by.clone_from(&moved_by);
        }
    }
    state
}

/// When something known began to be known.
#[derive(Clone, Debug, PartialEq)]
pub enum Since {
    /// No event is named: it is known from the start.
    Start,
    Event(Id),
    /// The event it was known since is no longer in the story, so nothing
    /// dates it: it is known at no point, rather than from the start.
    Gone,
}

/// When a piece of knowledge began.
pub fn since(world: &World, knowledge: &Id) -> Since {
    match world.text(knowledge, "since") {
        None => Since::Start,
        Some(_) => world.reference(knowledge, "since").map_or(Since::Gone, Since::Event),
    }
}

/// Whether `holder` knows `fact` just after `event` in story time, and does
/// not merely believe it wrongly: the knowledge that says so, if any.
/// `rank` places each event in story time, as `story_ranks` gives it.
pub fn known_by(world: &World, holder: &Id, fact: &Id, event: &Id, rank: &HashMap<Id, usize>) -> Option<Id> {
    let now = rank.get(event).copied()?;
    world
        .pointing_at("knowledge", "fact", fact)
        .into_iter()
        .find(|knowledge| {
            world.reference(knowledge, "holder").as_ref() == Some(holder)
                && world.choice(knowledge, "how") != Some("believes it wrongly")
                && match since(world, knowledge) {
                    Since::Start => true,
                    Since::Event(from) => rank.get(&from).is_some_and(|at| *at <= now),
                    Since::Gone => false,
                }
        })
}

/// Of `events`, the one the book tells first: where a scene telling them
/// all sits.
pub fn first_told(world: &World, events: &[Id]) -> Option<Id> {
    let rank: HashMap<Id, usize> = chapters(world)
        .into_iter()
        .enumerate()
        .map(|(rank, id)| (id, rank))
        .collect();
    let none = rank.len();
    events
        .iter()
        .filter_map(|event| {
            let found = world.object(event)?;
            let chapter = world
                .reference(event, "chapter")
                .and_then(|chapter| rank.get(&chapter).copied())
                .unwrap_or(none);
            Some(((chapter, place(world, event, "telling"), found.position), event))
        })
        .min_by_key(|(key, _)| *key)
        .map(|(_, event)| event.clone())
}

/// What one character knows at a point in the story.
#[derive(Clone, Debug, PartialEq)]
pub struct Knower {
    pub id: Id,
    /// Facts they know.
    pub knows: Vec<Id>,
    /// Facts they believe wrongly.
    pub believes: Vec<Id>,
}

/// Who knows what at one event: each character in it, and the reader.
/// (KNOW-001, KNOW-002)
#[derive(Clone, Debug, PartialEq)]
pub struct Knowing {
    pub characters: Vec<Knower>,
    pub reader: Vec<Id>,
}

/// Who knows what at `event`. A character learns a fact in story time,
/// from the event it is known since; the reader learns in telling order,
/// from where that event is told. A fact known since no event is known
/// from the start.
pub fn knowing(world: &World, event: &Id, telling: &[Id]) -> Knowing {
    let order = story_time(world, telling);
    let time_rank: HashMap<&Id, usize> = order.iter().enumerate().map(|(rank, id)| (id, rank)).collect();
    let tell_rank: HashMap<&Id, usize> = telling.iter().enumerate().map(|(rank, id)| (id, rank)).collect();
    let now_time = time_rank.get(event).copied().unwrap_or(usize::MAX);
    let now_told = tell_rank.get(event).copied().unwrap_or(usize::MAX);
    let known_by_now = |knowledge: &Id, rank: &HashMap<&Id, usize>, now: usize| match since(world, knowledge) {
        Since::Start => true,
        Since::Event(event) => rank.get(&event).is_some_and(|at| *at <= now),
        Since::Gone => false,
    };
    let entries: Vec<Id> = world
        .objects_of_key("knowledge")
        .into_iter()
        .map(|knowledge| knowledge.id.clone())
        .filter(|knowledge| world.reference(knowledge, "fact").is_some())
        .collect();
    let characters = world
        .references(event, "who")
        .into_iter()
        .filter(|person| world.is_kind(person, "character"))
        .map(|person| {
            let mut knower = Knower {
                id: person.clone(),
                knows: Vec::new(),
                believes: Vec::new(),
            };
            for knowledge in &entries {
                if world.reference(knowledge, "holder").as_ref() != Some(&person)
                    || !known_by_now(knowledge, &time_rank, now_time)
                {
                    continue;
                }
                let Some(fact) = world.reference(knowledge, "fact") else {
                    continue;
                };
                let list = if world.choice(knowledge, "how") == Some("believes it wrongly") {
                    &mut knower.believes
                } else {
                    &mut knower.knows
                };
                if !list.contains(&fact) {
                    list.push(fact);
                }
            }
            knower
        })
        .collect();
    let mut reader = Vec::new();
    for knowledge in &entries {
        if world.flag(knowledge, "reader")
            && known_by_now(knowledge, &tell_rank, now_told)
            && let Some(fact) = world.reference(knowledge, "fact")
            && !reader.contains(&fact)
        {
            reader.push(fact);
        }
    }
    Knowing { characters, reader }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Field, Kind};
    use crate::world::Object;

    fn kind(key: &str) -> Kind {
        Kind {
            id: Id::new(key),
            key: key.to_string(),
            label: key.to_string(),
            plural: key.to_string(),
            built_in: true,
            folded: false,
            single: false,
        }
    }

    fn field(key: &str, shape: Shape) -> Field {
        Field {
            id: Id::new(format!("f-{key}")),
            key: key.to_string(),
            label: key.to_string(),
            hint: String::new(),
            is_name: key == "name",
            shape,
            each_way: false,
            content: None,
            ceiling: false,
            hidden: false,
            built_in: true,
            start: None,
        }
    }

    /// A world of events alone, each told where `telling` says and placed in
    /// time where `time` says (or not at all).
    fn events(list: &[(&str, i64, Option<i64>)]) -> World {
        let event = kind("event");
        let fields = vec![
            (event.id.clone(), field("name", Shape::Line)),
            (event.id.clone(), field("telling", Shape::Order)),
            (event.id.clone(), field("time", Shape::Order)),
        ];
        let objects = list
            .iter()
            .enumerate()
            .map(|(at, (name, telling, time))| {
                let mut object = Object {
                    id: Id::new(*name),
                    kind: event.id.clone(),
                    position: at as i64,
                    locked: false,
                    values: HashMap::new(),
                    held: HashSet::new(),
                };
                object.set(Id::new("f-name"), Side::Both, Value::Text(name.to_string()));
                object.set(Id::new("f-telling"), Side::Both, Value::Number(*telling));
                if let Some(time) = time {
                    object.set(Id::new("f-time"), Side::Both, Value::Number(*time));
                }
                object
            })
            .collect();
        World::new(vec![event], fields, objects)
    }

    fn names(ids: &[Id]) -> Vec<&str> {
        ids.iter().map(Id::as_str).collect()
    }

    #[test]
    fn events_are_told_in_the_order_kept_for_them() {
        let world = events(&[("b", 2048, None), ("a", 1024, None), ("c", 3072, None)]);
        assert_eq!(names(&telling(&world)), ["a", "b", "c"]);
    }

    #[test]
    fn an_event_told_late_is_out_of_its_time_and_unplaced_ones_never_are() {
        // Told: a, b, c, d. Happens: a, c, d, then b — b is a flash forward
        // or c and d a flashback; the earliest told are kept as straight.
        let world = events(&[
            ("a", 1024, Some(10)),
            ("b", 2048, Some(40)),
            ("c", 3072, Some(20)),
            ("d", 4096, Some(30)),
        ]);
        let told = telling(&world);
        let late: Vec<Id> = told
            .iter()
            .filter(|e| out_of_time(&world, &told).contains(*e))
            .cloned()
            .collect();
        assert_eq!(names(&late), ["b"]);
        assert_eq!(names(&story_time(&world, &told)), ["a", "c", "d", "b"]);

        let world = events(&[("a", 1024, Some(10)), ("b", 2048, Some(5)), ("c", 3072, None)]);
        let told = telling(&world);
        assert_eq!(out_of_time(&world, &told), HashSet::from([Id::new("b")]));
        // c was never placed in time: it happens just after b, told before it.
        assert_eq!(names(&story_time(&world, &told)), ["b", "c", "a"]);

        let straight = events(&[("a", 1024, None), ("b", 2048, None)]);
        assert!(out_of_time(&straight, &telling(&straight)).is_empty());
    }

    #[test]
    fn fortune_is_the_running_sum_of_what_events_give() {
        let told = vec![Id::new("e1"), Id::new("e2"), Id::new("e3")];
        let ada = Id::new("ada");
        let mut by_event = HashMap::new();
        by_event.insert(Id::new("e1"), vec![(ada.clone(), 2)]);
        by_event.insert(Id::new("e3"), vec![(ada.clone(), -3), (Id::new("bram"), 5)]);
        assert_eq!(fortune(&by_event, &told, &ada), vec![2, 2, -1]);
    }
}

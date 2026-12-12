//! Checks of the plan itself, before a word is drafted. (CHECK-002, CHECK-009)
//!
//! Each reads only the story: a technique set up and never paid off, or
//! paid off before it is set up; dramatic irony spent before it begins,
//! because its character has learned the secret already, or not open
//! where it starts, because the reader has not been told; an event placed
//! before what caused it; an author's scene with nothing to tell; an arc
//! the book never brings to an end; and one character's view of another
//! shifted by an event the first is absent from. Pure.

use std::collections::HashMap;

use super::{Check, Finding};
use crate::compile::Book;
use crate::model::{Id, Side};
use crate::plot;
use crate::world::World;

/// The sorts of technique that promise the reader an end: a setup with no
/// payoff is a promise broken. The others (a motif, a parallel, an
/// unreliable narrator) can run to the end of the book without one.
const NEED_AN_END: &[&str] = &["foreshadowing", "mystery", "red herring", "ticking clock"];

/// Every finding about the plan, check by check, each in the story's
/// own order.
pub fn state(book: &Book) -> Vec<Finding> {
    let world = book.world();
    let telling = plot::telling(world);
    let told: HashMap<Id, usize> = telling.iter().enumerate().map(|(at, id)| (id.clone(), at)).collect();
    let time = plot::story_ranks(world, &telling);
    let mut found = Vec::new();
    untold(book, &mut found);
    causes(book, &telling, &time, &mut found);
    techniques(book, &told, &time, &mut found);
    seeing(book, &telling, &mut found);
    arcs(book, &mut found);
    dead(book, &telling, &mut found);
    found
}

/// A character an event has with it, in its `who`, who is dead before it
/// begins. (CHECK-011, D-040)
fn dead(book: &Book, telling: &[Id], found: &mut Vec<Finding>) {
    let world = book.world();
    let lives = super::alive::Lives::new(world, telling);
    for event in telling {
        for character in world.references(event, "who") {
            if !lives.dead_at(&character, event) {
                continue;
            }
            found.push(Finding {
                check: Check::Dead,
                scene: scene_of(book, event),
                place: None,
                about: vec![event.clone(), character.clone()],
                text: format!(
                    "{} is in the event {}, but has died before it.",
                    quoted(world, &character),
                    quoted(world, event)
                ),
            });
        }
    }
}

/// The scene an event is told in, by its place in reading order.
fn scene_of(book: &Book, event: &Id) -> Option<usize> {
    book.position(event)
}

fn quoted(world: &World, id: &Id) -> String {
    format!("\"{}\"", world.name(id))
}

/// A scene made by the author that tells no event: the plan says nothing
/// of what happens in it, so nothing can be drafted from it.
fn untold(book: &Book, found: &mut Vec<Finding>) {
    let world = book.world();
    for (at, slot) in book.scenes().iter().enumerate() {
        let Some(scene) = &slot.scene else { continue };
        if slot.events.iter().any(|event| world.contains(event)) {
            continue;
        }
        found.push(Finding {
            check: Check::Untold,
            scene: Some(at),
            place: None,
            about: vec![scene.clone()],
            text: format!(
                "The scene {} tells no event, so the plan says nothing of what happens in it.",
                quoted(world, scene)
            ),
        });
    }
}

/// An event that happens, in story time, before an event it is caused by.
/// The telling may put them in any order; the world may not.
fn causes(book: &Book, telling: &[Id], time: &HashMap<Id, usize>, found: &mut Vec<Finding>) {
    let world = book.world();
    for effect in telling {
        for cause in world.references(effect, "caused_by") {
            if !world.contains(&cause) {
                continue;
            }
            let text = if cause == *effect {
                format!("The event {} is caused by itself.", quoted(world, effect))
            } else {
                match (time.get(effect), time.get(&cause)) {
                    (Some(effect_at), Some(cause_at)) if effect_at < cause_at => format!(
                        "The event {} happens before {}, which it is caused by.",
                        quoted(world, effect),
                        quoted(world, &cause)
                    ),
                    _ => continue,
                }
            };
            found.push(Finding {
                check: Check::Cause,
                scene: scene_of(book, effect),
                place: None,
                about: vec![effect.clone(), cause],
                text,
            });
        }
    }
}

/// Setups left unpaid, payoffs that come before their setups in the
/// telling, and dramatic irony spent or unopened where it starts.
fn techniques(book: &Book, told: &HashMap<Id, usize>, time: &HashMap<Id, usize>, found: &mut Vec<Finding>) {
    let world = book.world();
    for technique in world.objects_of_key("technique") {
        let id = &technique.id;
        let sort = world.choice(id, "sort").unwrap_or("technique");
        let starts = world.reference(id, "starts").filter(|event| world.contains(event));
        let ends = world.reference(id, "ends").filter(|event| world.contains(event));
        match (&starts, &ends) {
            (Some(start), None) if NEED_AN_END.contains(&sort) => found.push(Finding {
                check: Check::Setup,
                scene: scene_of(book, start),
                place: None,
                about: vec![id.clone(), start.clone()],
                text: format!(
                    "The {sort} {} is set up at {} and never paid off: it names no event where it ends.",
                    quoted(world, id),
                    quoted(world, start)
                ),
            }),
            (Some(start), Some(end)) => {
                if let (Some(start_at), Some(end_at)) = (told.get(start), told.get(end))
                    && end_at < start_at
                {
                    found.push(Finding {
                        check: Check::Payoff,
                        scene: scene_of(book, end),
                        place: None,
                        about: vec![id.clone(), end.clone(), start.clone()],
                        text: format!(
                            "The {sort} {} pays off at {}, which the book tells before its setup, {}.",
                            quoted(world, id),
                            quoted(world, end),
                            quoted(world, start)
                        ),
                    });
                }
            }
            _ => {}
        }
        if sort == "dramatic irony"
            && let Some(start) = &starts
        {
            irony(book, id, start, ends.as_ref(), told, time, found);
        }
    }
}

/// Dramatic irony is a gap: the reader knows what a character does not.
/// It has not opened if the book has not told the reader by the event
/// where it starts, and it is spent before it begins if the character
/// knows by then.
///
/// A technique that names its characters is checked against each. One
/// that names none may turn on anyone in the events it covers, from its
/// start to its end in the telling, so it is spent only when every one of
/// them knows already: whose secret it is often stands alone where it
/// starts, and that alone spends nothing.
fn irony(
    book: &Book,
    technique: &Id,
    start: &Id,
    end: Option<&Id>,
    told: &HashMap<Id, usize>,
    time: &HashMap<Id, usize>,
    found: &mut Vec<Finding>,
) {
    let world = book.world();
    let about = world.references(technique, "about");
    let facts: Vec<&Id> = about.iter().filter(|id| world.is_kind(id, "fact")).collect();
    let named: Vec<Id> = about
        .iter()
        .filter(|id| world.is_kind(id, "character"))
        .cloned()
        .collect();
    let knows = |person: &Id, fact: &Id| plot::known_by(world, person, fact, start, time).is_some();
    for fact in &facts {
        kept_from_the_reader(book, technique, fact, start, told, found);
    }
    if named.is_empty() {
        let people = covered(world, start, end, told);
        for fact in &facts {
            if people.is_empty() || !people.iter().all(|person| knows(person, fact)) {
                continue;
            }
            found.push(Finding {
                check: Check::Irony,
                scene: scene_of(book, start),
                place: None,
                about: vec![technique.clone(), (*fact).clone()],
                text: format!(
                    "The dramatic irony {} turns on someone not knowing {}, but everyone in the events it \
                     covers knows it by {}, where it starts.",
                    quoted(world, technique),
                    quoted(world, fact),
                    quoted(world, start)
                ),
            });
        }
        return;
    }
    for person in &named {
        for fact in &facts {
            if !knows(person, fact) {
                continue;
            }
            found.push(Finding {
                check: Check::Irony,
                scene: scene_of(book, start),
                place: None,
                about: vec![technique.clone(), (*fact).clone(), person.clone()],
                text: format!(
                    "The dramatic irony {} turns on {} not knowing {}, but {} knows it by {}, where it starts.",
                    quoted(world, technique),
                    world.name(person),
                    quoted(world, fact),
                    world.name(person),
                    quoted(world, start)
                ),
            });
        }
    }
}

/// The reader's side of the gap: told the fact no later than the event
/// where the irony starts. The reader learns as the book tells, so this
/// goes by the telling, not by story time.
fn kept_from_the_reader(
    book: &Book,
    technique: &Id,
    fact: &Id,
    start: &Id,
    told: &HashMap<Id, usize>,
    found: &mut Vec<Finding>,
) {
    let world = book.world();
    let Some(&opens) = told.get(start) else {
        return;
    };
    // When the book first tells the reader, and in which event.
    let mut first: Option<(usize, Option<Id>)> = None;
    for knowledge in world.pointing_at("knowledge", "fact", fact) {
        if world.reference(&knowledge, "holder").is_some() || !world.flag(&knowledge, "reader") {
            continue;
        }
        let at = match plot::since(world, &knowledge) {
            plot::Since::Start => (0, None),
            plot::Since::Event(event) => match told.get(&event) {
                Some(&at) => (at, Some(event)),
                None => continue,
            },
            plot::Since::Gone => continue,
        };
        if first.as_ref().is_none_or(|(earliest, _)| at.0 < *earliest) {
            first = Some(at);
        }
    }
    let when = match first {
        Some((at, _)) if at <= opens => return,
        Some((_, Some(event))) => format!("the book tells the reader only at {}", quoted(world, &event)),
        _ => "the book never tells the reader".to_string(),
    };
    found.push(Finding {
        check: Check::Withheld,
        scene: scene_of(book, start),
        place: None,
        about: vec![technique.clone(), fact.clone()],
        text: format!(
            "The dramatic irony {} needs the reader to know {} by {}, where it starts, but {when}.",
            quoted(world, technique),
            quoted(world, fact),
            quoted(world, start)
        ),
    });
}

/// Everyone in the events an irony covers, from its start to its end in
/// the telling, or to the end of the book if it names no end.
fn covered(world: &World, start: &Id, end: Option<&Id>, told: &HashMap<Id, usize>) -> Vec<Id> {
    let events: Vec<&Id> = match told.get(start) {
        Some(&from) => {
            let to = end.and_then(|end| told.get(end)).copied().filter(|to| *to >= from);
            told.iter()
                .filter(|(_, at)| **at >= from && to.is_none_or(|to| **at <= to))
                .map(|(event, _)| event)
                .collect()
        }
        None => vec![start],
    };
    let mut people: Vec<Id> = Vec::new();
    for event in events {
        for person in world.references(event, "who") {
            if world.is_kind(&person, "character") && !people.contains(&person) {
                people.push(person);
            }
        }
    }
    people
}

/// An event that shifts one character's view of another, held each way on
/// their relationship, when the first is absent from it. (D-034)
fn seeing(book: &Book, telling: &[Id], found: &mut Vec<Finding>) {
    let world = book.world();
    for event in telling {
        let present = world.references(event, "who");
        for impact in world.pointing_at("impact", "event", event) {
            let Some(relationship) = world.reference(&impact, "target") else {
                continue;
            };
            if !world.is_kind(&relationship, "relationship") {
                continue;
            }
            let Some(field) = world.impact_field(&impact).filter(|field| field.each_way) else {
                continue;
            };
            for side in plot::sides_of(world, &impact, true) {
                let (seer, seen) = match side {
                    Side::AB => ("a", "b"),
                    Side::BA => ("b", "a"),
                    Side::Both => continue,
                };
                let (Some(seer), Some(seen)) = (
                    world.reference(&relationship, seer),
                    world.reference(&relationship, seen),
                ) else {
                    continue;
                };
                if present.contains(&seer) {
                    continue;
                }
                found.push(Finding {
                    check: Check::Seeing,
                    scene: scene_of(book, event),
                    place: None,
                    about: vec![event.clone(), impact.clone(), seer.clone()],
                    text: format!(
                        "The event {} changes how {} sees {} ({}), but {} takes no part in it.",
                        quoted(world, event),
                        world.name(&seer),
                        world.name(&seen),
                        field.label,
                        world.name(&seer)
                    ),
                });
            }
        }
    }
}

/// An arc ends on the page when the book tells at least two of its events:
/// one where it starts and a later one where it ends. With fewer, it is
/// begun and left, or never begun.
fn arcs(book: &Book, found: &mut Vec<Finding>) {
    let world = book.world();
    for arc in world.objects_of_key("arc") {
        let id = &arc.id;
        let mut events: Vec<(usize, Id)> = Vec::new();
        for (at, slot) in book.scenes().iter().enumerate() {
            for event in &slot.events {
                if world.references(event, "arcs").contains(id) && !events.iter().any(|(_, seen)| seen == event) {
                    events.push((at, event.clone()));
                }
            }
        }
        let text = match events.as_slice() {
            [] => format!(
                "The arc {} has no event the book tells, so it neither starts nor ends on the page.",
                quoted(world, id)
            ),
            [(_, only)] => format!(
                "The arc {} is told in one event, {}: it starts there and never ends.",
                quoted(world, id),
                quoted(world, only)
            ),
            _ => continue,
        };
        found.push(Finding {
            check: Check::Arc,
            scene: events.first().map(|(at, _)| *at),
            place: None,
            about: std::iter::once(id.clone())
                .chain(events.into_iter().map(|(_, event)| event))
                .collect(),
            text,
        });
    }
}

//! Moving things in the book: events in telling order or in story time,
//! and parts and chapters. (PLOT-002, PLOT-005)
//!
//! Each kept order is a number with gaps between neighbours, so putting
//! something between two others is one edit. Only when a gap runs out are
//! the neighbours renumbered, in the same change.
//!
//! Moving is by places. Events sit in chapters, and the places run through
//! each chapter and on into the next: an event at the end of chapter 3
//! moved one place later becomes the first of chapter 4, and an empty
//! chapter is one place, so an event can be moved into it.

use std::collections::{HashMap, HashSet};

use crate::history::Recorder;
use crate::model::{Field, Id, Side, Value};
use crate::plot::{self, GAP};
use crate::world::World;

use super::Story;
use super::edit::{built_in_field, create, live_kind};

/// Which order a move is made in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Where the book tells it.
    Telling,
    /// When it happens in the story's world.
    Time,
}

/// Things in groups (events in chapters, chapters in parts), each group's
/// members in order, leaving out those being moved.
struct Groups {
    /// The group's own object (a chapter, a part), or `None` for the last
    /// group: those in none.
    groups: Vec<(Option<Id>, Vec<Id>)>,
    /// The field that says which group a member is in, if there are groups.
    group_field: Option<Field>,
    order_field: Field,
    /// Renumber the whole group whenever any member has no place of its
    /// own yet (story time, where unplaced events borrow one).
    renumber_unplaced: bool,
}

impl Groups {
    /// Every place a run of moved things could go: (group, index).
    fn places(&self) -> Vec<(usize, usize)> {
        self.groups
            .iter()
            .enumerate()
            .flat_map(|(group, (_, members))| (0..=members.len()).map(move |index| (group, index)))
            .collect()
    }

    /// Put `run` at `place`: give each the group's object and an order
    /// between its new neighbours, renumbering the group if needed.
    fn put(
        &self,
        recorder: &mut Recorder<'_>,
        world: &World,
        run: &[Id],
        (group, index): (usize, usize),
    ) -> Result<(), String> {
        let (owner, members) = &self.groups[group];
        if let Some(field) = &self.group_field {
            let value = owner.as_ref().map(|id| Value::Text(id.0.clone()));
            for item in run {
                recorder.set(item, &field.id, Side::Both, value.clone())?;
            }
        }
        let key = &self.order_field.key;
        let own = |id: &Id| world.number(id, key);
        let before = index
            .checked_sub(1)
            .and_then(|at| members.get(at))
            .map(|id| plot::place(world, id, key));
        let after = members.get(index).map(|id| plot::place(world, id, key));
        let count = run.len() as i64;
        let unplaced = self.renumber_unplaced && members.iter().any(|id| own(id).is_none());
        let fitted: Option<Vec<i64>> = match (before, after) {
            _ if unplaced => None,
            (Some(low), Some(high)) if high.saturating_sub(low) > count => {
                Some((1..=count).map(|n| low + (high - low) * n / (count + 1)).collect())
            }
            (Some(_), Some(_)) => None,
            (Some(low), None) => Some((1..=count).map(|n| low.saturating_add(GAP * n)).collect()),
            (None, Some(high)) => Some((0..count).map(|n| high.saturating_sub(GAP * (count - n))).collect()),
            (None, None) => Some((1..=count).map(|n| GAP * n).collect()),
        };
        match fitted {
            Some(places) => {
                for (item, place) in run.iter().zip(places) {
                    recorder.set(item, &self.order_field.id, Side::Both, Some(Value::Number(place)))?;
                }
            }
            None => {
                let mut line: Vec<&Id> = members.iter().collect();
                for (n, item) in run.iter().enumerate() {
                    line.insert(index + n, item);
                }
                for (n, item) in line.into_iter().enumerate() {
                    let place = GAP * (n as i64 + 1);
                    recorder.set(item, &self.order_field.id, Side::Both, Some(Value::Number(place)))?;
                }
            }
        }
        Ok(())
    }
}

/// The groups for events in telling order: chapters in book order, then
/// those in no chapter.
fn telling_groups(world: &World, moving: &HashSet<Id>) -> Result<Groups, String> {
    let chapters = plot::chapters(world);
    let rank: HashMap<&Id, usize> = chapters.iter().enumerate().map(|(rank, id)| (id, rank)).collect();
    let mut groups: Vec<(Option<Id>, Vec<Id>)> = chapters.iter().map(|id| (Some(id.clone()), Vec::new())).collect();
    groups.push((None, Vec::new()));
    let last = groups.len() - 1;
    for event in plot::telling(world) {
        if moving.contains(&event) {
            continue;
        }
        let group = world
            .reference(&event, "chapter")
            .and_then(|chapter| rank.get(&chapter).copied())
            .unwrap_or(last);
        groups[group].1.push(event);
    }
    Ok(Groups {
        groups,
        group_field: Some(built_in_field(world, "event", "chapter")?.clone()),
        order_field: built_in_field(world, "event", "telling")?.clone(),
        renumber_unplaced: false,
    })
}

/// The one group for events in story time.
fn time_groups(world: &World, moving: &HashSet<Id>) -> Result<Groups, String> {
    let told = plot::telling(world);
    let members = plot::story_time(world, &told)
        .into_iter()
        .filter(|event| !moving.contains(event))
        .collect();
    Ok(Groups {
        groups: vec![(None, members)],
        group_field: None,
        order_field: built_in_field(world, "event", "time")?.clone(),
        renumber_unplaced: true,
    })
}

/// The groups for parts (one group) or chapters (in parts).
fn book_groups(world: &World, kind_key: &str, moving: &HashSet<Id>) -> Result<Groups, String> {
    if kind_key == "part" {
        let members = plot::parts(world)
            .into_iter()
            .filter(|id| !moving.contains(id))
            .collect();
        return Ok(Groups {
            groups: vec![(None, members)],
            group_field: None,
            order_field: built_in_field(world, "part", "order")?.clone(),
            renumber_unplaced: false,
        });
    }
    let parts = plot::parts(world);
    let mut groups: Vec<(Option<Id>, Vec<Id>)> = parts
        .iter()
        .map(|part| {
            let members = plot::chapters_of(world, Some(part))
                .into_iter()
                .filter(|id| !moving.contains(id))
                .collect();
            (Some(part.clone()), members)
        })
        .collect();
    let loose = plot::chapters_of(world, None)
        .into_iter()
        .filter(|id| !moving.contains(id))
        .collect();
    groups.push((None, loose));
    Ok(Groups {
        groups,
        group_field: Some(built_in_field(world, "chapter", "part")?.clone()),
        order_field: built_in_field(world, "chapter", "order")?.clone(),
        renumber_unplaced: false,
    })
}

/// Where a run of things sits now, among the places of `groups`.
fn current_place(world: &World, groups: &Groups, first: &Id, order: &[Id]) -> Option<usize> {
    let rank: HashMap<&Id, usize> = order.iter().enumerate().map(|(rank, id)| (id, rank)).collect();
    let mine = *rank.get(first)?;
    let owner = groups
        .group_field
        .as_ref()
        .and_then(|field| world.reference(first, &field.key));
    let group = groups
        .groups
        .iter()
        .position(|(id, _)| *id == owner)
        .unwrap_or(groups.groups.len() - 1);
    let index = groups.groups[group]
        .1
        .iter()
        .filter(|member| rank.get(member).is_some_and(|theirs| *theirs < mine))
        .count();
    groups.places().iter().position(|place| *place == (group, index))
}

fn moving_label(world: &World, run: &[Id], steps: i64) -> String {
    let direction = if steps > 0 { "later" } else { "earlier" };
    match run {
        [one] => format!("move {} {direction}", world.name(one)),
        _ => format!("move {} events {direction}", run.len()),
    }
}

impl Story {
    /// Add an event after (or before) `anchor` in the telling, in its
    /// chapter; at the very end if there is no anchor.
    pub fn add_event_near(&mut self, anchor: Option<&Id>, after: bool, summary: &str) -> Result<Id, String> {
        self.change(|recorder, world| {
            let kind = world.kind_by_key("event").ok_or("this story has no event kind")?;
            let name = Some(Value::Text(summary.to_string()));
            let event = create(recorder, world, kind, name, Vec::new())?;
            let groups = telling_groups(world, &HashSet::new())?;
            let place = match anchor {
                Some(anchor) => {
                    let told = plot::telling(world);
                    let at = current_place(world, &groups, anchor, &told).ok_or("that event is not in the story")?;
                    groups.places()[if after { at + 1 } else { at }]
                }
                None => *groups.places().last().ok_or("there is nowhere to put an event")?,
            };
            groups.put(recorder, world, std::slice::from_ref(&event), place)?;
            Ok((event, format!("add event {summary}")))
        })
    }

    /// Add a beat template's events at the end of the telling, each a
    /// placeholder named for its beat with a note on what the beat does,
    /// and in `arc` when one is given: one change, which one undo takes
    /// back whole. Gives back the events. (FILE-008, PLOT-010)
    pub fn add_beats(&mut self, template: &crate::beats::Template, arc: Option<&Id>) -> Result<Vec<Id>, String> {
        self.change(|recorder, world| {
            let kind = world.kind_by_key("event").ok_or("this story has no event kind")?;
            if let Some(arc) = arc
                && !world.is_kind(arc, "arc")
            {
                return Err(format!("{} is not an arc", world.name(arc)));
            }
            let notes = world.field_by_key(&kind.id, "notes").map(|field| field.id.clone());
            let arcs = world.field_by_key(&kind.id, "arcs").map(|field| field.id.clone());
            let mut events = Vec::new();
            for (summary, does) in template.beats {
                let mut given = Vec::new();
                if let Some(notes) = &notes {
                    given.push((notes.clone(), Side::Both, Value::Text(format!("placeholder: {does}"))));
                }
                if let (Some(arcs), Some(arc)) = (&arcs, arc) {
                    given.push((arcs.clone(), Side::Both, Value::Text(arc.0.clone())));
                }
                events.push(create(
                    recorder,
                    world,
                    kind,
                    Some(Value::Text(summary.to_string())),
                    given,
                )?);
            }
            let groups = telling_groups(world, &HashSet::new())?;
            let place = *groups.places().last().ok_or("there is nowhere to put an event")?;
            groups.put(recorder, world, &events, place)?;
            let label = match arc {
                Some(arc) => format!("add the {} beats to {}", template.name, world.name(arc)),
                None => format!("add the {} beats", template.name),
            };
            Ok((events, label))
        })
    }

    /// Move a run of events, given in the order shown, `steps` places later
    /// (earlier if negative) in that order. Gives back whether they moved.
    pub fn move_events(&mut self, run: &[Id], steps: i64, order: Order) -> Result<bool, String> {
        if run.is_empty() || steps == 0 {
            return Ok(false);
        }
        self.change(|recorder, world| {
            for event in run {
                if !world.is_kind(event, "event") {
                    return Err("only events move in the plot".to_string());
                }
            }
            let moving: HashSet<Id> = run.iter().cloned().collect();
            let (groups, shown) = match order {
                Order::Telling => (telling_groups(world, &moving)?, plot::telling(world)),
                Order::Time => {
                    let told = plot::telling(world);
                    (time_groups(world, &moving)?, plot::story_time(world, &told))
                }
            };
            let places = groups.places();
            let Some(now) = current_place(world, &groups, &run[0], &shown) else {
                return Err("that event is not in the story".to_string());
            };
            let target = (now as i64).saturating_add(steps).clamp(0, places.len() as i64 - 1) as usize;
            if target == now {
                return Ok((false, String::new()));
            }
            groups.put(recorder, world, run, places[target])?;
            Ok((true, moving_label(world, run, steps)))
        })
    }

    /// Put events back after (or before) `anchor`: the far move, after `dd`
    /// took them out. Deleted ones are brought back.
    pub fn put_events(&mut self, run: &[Id], anchor: &Id, after: bool, order: Order) -> Result<(), String> {
        self.change(|recorder, world| {
            let moving: HashSet<Id> = run.iter().cloned().collect();
            if moving.contains(anchor) {
                return Err("an event cannot be put next to itself".to_string());
            }
            // An event `dd` took out comes back with what it took with it:
            // its impacts and content notes.
            for event in run {
                if !world.contains(event) {
                    let taken = recorder.store().deleted_with(event)?;
                    recorder.restore(event)?;
                    for other in taken {
                        recorder.restore(&other)?;
                    }
                }
            }
            let (groups, shown) = match order {
                Order::Telling => (telling_groups(world, &moving)?, plot::telling(world)),
                Order::Time => {
                    let told = plot::telling(world);
                    (time_groups(world, &moving)?, plot::story_time(world, &told))
                }
            };
            let at = current_place(world, &groups, anchor, &shown).ok_or("that event is not in the story")?;
            let place = groups.places()[if after { at + 1 } else { at }];
            groups.put(recorder, world, run, place)?;
            let label = match run {
                [one] if world.contains(one) => format!("put {} next to {}", world.name(one), world.name(anchor)),
                _ => format!("put {} events next to {}", run.len(), world.name(anchor)),
            };
            Ok(((), label))
        })
    }

    /// Move a part, or a chapter, `steps` places later in the book (earlier
    /// if negative). A chapter moved past the end of its part goes into the
    /// next one.
    pub fn move_in_book(&mut self, object: &Id, steps: i64) -> Result<bool, String> {
        self.change(|recorder, world| {
            let kind = live_kind(world, object)?;
            if !kind.built_in || !matches!(kind.key.as_str(), "part" | "chapter") {
                return Err("only parts and chapters move in the book".to_string());
            }
            let moving = HashSet::from([object.clone()]);
            let groups = book_groups(world, &kind.key, &moving)?;
            let shown = if kind.key == "part" {
                plot::parts(world)
            } else {
                plot::chapters(world)
            };
            let places = groups.places();
            let now = current_place(world, &groups, object, &shown).ok_or("that is not in the book")?;
            let target = (now as i64).saturating_add(steps).clamp(0, places.len() as i64 - 1) as usize;
            if target == now {
                return Ok((false, String::new()));
            }
            groups.put(recorder, world, std::slice::from_ref(object), places[target])?;
            Ok((true, moving_label(world, std::slice::from_ref(object), steps)))
        })
    }
}

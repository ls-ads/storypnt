//! Whether a character is dead where the story puts them. A character's
//! `alive` starts at yes; an impact can set it to no, and from then on, in
//! story time, they are dead. (CHECK-011, D-040)
//!
//! A character is dead at an event when an event before it, in story time,
//! has made them so. The event of their death is not one of those: they
//! are there for it. A character with no value in `alive` is alive. Pure.

use std::collections::HashMap;

use crate::model::{Id, Shape, Side, Value};
use crate::plot;
use crate::world::World;

/// The story's events in story time, and each one's place in it, worked
/// out once for every question asked of the same story.
pub struct Lives<'a> {
    world: &'a World,
    time: Vec<Id>,
    rank: HashMap<Id, usize>,
}

impl<'a> Lives<'a> {
    pub fn new(world: &'a World, telling: &[Id]) -> Lives<'a> {
        let time = plot::story_time(world, telling);
        let rank = time.iter().enumerate().map(|(at, id)| (id.clone(), at)).collect();
        Lives { world, time, rank }
    }

    /// Whether `character` is dead when `event` begins.
    pub fn dead_at(&self, character: &Id, event: &Id) -> bool {
        let world = self.world;
        let Some(found) = world.object(character) else {
            return false;
        };
        let Some(field) = world.field_by_key(&found.kind, "alive") else {
            return false;
        };
        let Shape::Choice(options) = &field.shape else {
            return false;
        };
        let Some(no) = options.iter().find(|option| option.label == "no") else {
            return false;
        };
        let held = match self.rank.get(event).copied() {
            // How the events before this one, in story time, leave them.
            Some(at) if at > 0 => plot::standing_ranked(world, character, &self.time[at - 1], &self.rank)
                .remove(&(field.id.clone(), Side::Both))
                .and_then(|standing| standing.value),
            _ => found.value(&field.id, Side::Both).cloned(),
        };
        held.as_ref().and_then(Value::text) == Some(no.id.as_str())
    }

    /// The characters dead when the first of `events` begins: the scene's
    /// start, for a scene telling several.
    pub fn dead_among(&self, characters: &[Id], events: &[Id]) -> Vec<Id> {
        let Some(first) = events
            .iter()
            .min_by_key(|event| self.rank.get(*event).copied().unwrap_or(usize::MAX))
        else {
            return Vec::new();
        };
        characters
            .iter()
            .filter(|character| self.dead_at(character, first))
            .cloned()
            .collect()
    }
}

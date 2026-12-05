//! Word targets at every level of the book: the whole, each part, each
//! chapter, each scene. (D-032, TEXT-005, TEXT-009)
//!
//! The author can set a target on any level. One left without gets part of
//! the target above it, in proportion to how much happens in it (the
//! magnitude of its events), so the big moments get the room. Numbers the
//! author set come first: shares divide only what is left of the target
//! above once those are taken out, and a mismatch between a level and the
//! targets just below it is kept, to be shown. Nothing here is stored; it is worked out from a `World`.

use std::collections::HashMap;

use crate::model::{Id, Shape};
use crate::plot::{self, Slot};
use crate::world::World;

/// A level of the book that can have a target.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    Book,
    Part(Id),
    Chapter(Id),
    /// A scene, by its place among the book's scenes in reading order.
    Scene(usize),
}

/// A level's target, in words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub words: i64,
    /// Set by the author, rather than a share of the parent's.
    pub own: bool,
}

/// Every level's target, and each mismatch between a level and the ones below.
#[derive(Debug, Default)]
pub struct Targets {
    targets: HashMap<Level, Target>,
    gaps: HashMap<Level, i64>,
}

impl Targets {
    pub fn target(&self, level: &Level) -> Option<Target> {
        self.targets.get(level).copied()
    }

    /// How far the targets just below a level fall short of its own
    /// (positive) or go past it (negative). `None` when they add up, or
    /// when the level has no target.
    pub fn gap(&self, level: &Level) -> Option<i64> {
        self.gaps.get(level).copied()
    }
}

/// Work out every level's target, from the book down. `scenes` are the
/// book's scenes in reading order, as `plot::scenes` gives them.
pub fn targets<'a>(world: &World, scenes: impl IntoIterator<Item = &'a Slot>) -> Targets {
    let range = magnitude_range(world);
    let mut book = Book {
        world,
        scene_objects: Vec::new(),
        scene_weights: Vec::new(),
        by_chapter: HashMap::new(),
    };
    for (at, slot) in scenes.into_iter().enumerate() {
        let chapter = slot.chapter.clone().filter(|id| world.contains(id));
        book.by_chapter.entry(chapter).or_default().push(at);
        book.scene_objects.push(slot.scene.clone());
        book.scene_weights
            .push(slot.events.iter().map(|event| weight(world, event, range)).sum());
    }
    let mut found = Targets::default();
    let own = book.own(&Level::Book).map(|words| Target { words, own: true });
    fill(&book, Level::Book, own, &mut found);
    found
}

/// The book's levels: what each holds, what it weighs, and what the author
/// set on it.
struct Book<'a> {
    world: &'a World,
    /// Each scene's own object, if the author has made one.
    scene_objects: Vec<Option<Id>>,
    /// What each scene weighs: the weights of the events it tells.
    scene_weights: Vec<i64>,
    /// The scenes of each chapter, and (under `None`) those in none.
    by_chapter: HashMap<Option<Id>, Vec<usize>>,
}

impl Book<'_> {
    /// The levels just below `level`, in reading order. The book holds its
    /// parts, the chapters in no part and the scenes in no chapter.
    fn children(&self, level: &Level) -> Vec<Level> {
        let scenes_of = |chapter: Option<Id>| -> Vec<Level> {
            self.by_chapter
                .get(&chapter)
                .map_or_else(Vec::new, |scenes| scenes.iter().map(|at| Level::Scene(*at)).collect())
        };
        match level {
            Level::Book => {
                let mut below: Vec<Level> = plot::parts(self.world).into_iter().map(Level::Part).collect();
                below.extend(plot::chapters_of(self.world, None).into_iter().map(Level::Chapter));
                below.extend(scenes_of(None));
                below
            }
            Level::Part(part) => plot::chapters_of(self.world, Some(part))
                .into_iter()
                .map(Level::Chapter)
                .collect(),
            Level::Chapter(chapter) => scenes_of(Some(chapter.clone())),
            Level::Scene(_) => Vec::new(),
        }
    }

    fn weight(&self, level: &Level) -> i64 {
        match level {
            Level::Scene(at) => self.scene_weights.get(*at).copied().unwrap_or(0),
            other => self
                .children(other)
                .iter()
                .fold(0i64, |sum, child| sum.saturating_add(self.weight(child))),
        }
    }

    /// The target the author set on a level, if any.
    fn own(&self, level: &Level) -> Option<i64> {
        let object = match level {
            Level::Book => self.world.story().map(|story| story.id.clone())?,
            Level::Part(id) | Level::Chapter(id) => id.clone(),
            // A scene the author has not made yet is an event, and an event
            // has no target of its own.
            Level::Scene(at) => self.scene_objects.get(*at)?.clone()?,
        };
        self.world.number(&object, "words")
    }
}

/// Give `level` its target, then share it out below.
fn fill(book: &Book, level: Level, target: Option<Target>, found: &mut Targets) {
    let children = book.children(&level);
    let owns: Vec<Option<i64>> = children.iter().map(|child| book.own(child)).collect();
    // Targets are the author's numbers and may be huge: sums stop at the
    // ends of the number line rather than wrap round.
    let set: i64 = owns.iter().flatten().fold(0i64, |sum, own| sum.saturating_add(*own));
    let shares = match target {
        Some(target) if owns.iter().any(Option::is_none) => {
            let weights: Vec<i64> = children
                .iter()
                .zip(&owns)
                .filter(|(_, own)| own.is_none())
                .map(|(child, _)| book.weight(child))
                .collect();
            divide(target.words.saturating_sub(set).max(0), &weights)
        }
        _ => Vec::new(),
    };
    if let Some(target) = target {
        let below = shares.iter().fold(set, |sum, share| sum.saturating_add(*share));
        if !children.is_empty() && below != target.words {
            found.gaps.insert(level.clone(), target.words.saturating_sub(below));
        }
        found.targets.insert(level, target);
    }
    let mut shares = shares.into_iter();
    for (child, own) in children.into_iter().zip(owns) {
        let child_target = match own {
            Some(words) => Some(Target { words, own: true }),
            None => shares.next().map(|words| Target { words, own: false }),
        };
        fill(book, child, child_target, found);
    }
}

/// Divide `total` among `weights` in proportion, in whole words that add up
/// to it exactly; equally when nothing weighs anything.
fn divide(total: i64, weights: &[i64]) -> Vec<i64> {
    let weights: Vec<i128> = if weights.iter().all(|weight| *weight <= 0) {
        vec![1; weights.len()]
    } else {
        weights.iter().map(|weight| i128::from((*weight).max(0))).collect()
    };
    let sum: i128 = weights.iter().sum();
    let mut shares = Vec::with_capacity(weights.len());
    let (mut weighed, mut given) = (0i128, 0i128);
    for weight in weights {
        // Rounding where the running total falls, not each share, so the
        // shares add up to the total exactly.
        weighed += weight;
        let upto = i128::from(total) * weighed / sum;
        shares.push((upto - given) as i64);
        given = upto;
    }
    shares
}

/// The range of an event's magnitude dial.
fn magnitude_range(world: &World) -> (i64, i64) {
    world
        .kind_by_key("event")
        .and_then(|kind| world.field_by_key(&kind.id, "magnitude"))
        .and_then(|field| match &field.shape {
            Shape::Dial(dial) => Some((dial.low, dial.high)),
            _ => None,
        })
        .unwrap_or((0, 10))
}

/// How much room an event asks for: one more than how far its magnitude
/// is above the bottom of the dial, so the smallest still gets some. One
/// whose magnitude is not set counts as the middle of the range.
fn weight(world: &World, event: &Id, (low, high): (i64, i64)) -> i64 {
    let magnitude = world.number(event, "magnitude").unwrap_or((low + high) / 2);
    1 + (magnitude - low).clamp(0, (high - low).max(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_add_up_to_the_whole_and_follow_the_weights() {
        assert_eq!(divide(10, &[1, 1, 1]), [3, 3, 4]);
        assert_eq!(divide(7000, &[3, 9]), [1750, 5250]);
        assert_eq!(divide(100, &[0, 0]), [50, 50]);
        assert_eq!(divide(0, &[5, 5]), [0, 0]);
        assert!(divide(5, &[]).is_empty());
        let shares = divide(90_001, &[11, 6, 1, 7, 3]);
        assert_eq!(shares.iter().sum::<i64>(), 90_001);
    }
}

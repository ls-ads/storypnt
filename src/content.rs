//! Content levels and their ceilings (D-035, SAFE-011): for each kind of
//! content, the most the prose may show, wherever in the book it is set.
//!
//! A level says how far one thing goes; a ceiling, set on the story, a part
//! or a chapter, is the most anything under it may reach. A level above its
//! ceiling is held down to it, and the screen says which ceiling holds it.
//! Every story has four content dials (`sex`, `violence`, `language` and
//! `politics`), and any dial of the author's own can be marked as content
//! too: a field says which content dial it is a level or a ceiling of, so
//! both are found the same way. Pure: everything is read off a `World`.

use crate::model::{Field, Id, Side};
use crate::world::World;

/// The content levels a kind holds, in sheet order: each field's key, and
/// the content dial it is a level of.
pub fn levels_of(world: &World, kind: &Id) -> Vec<(String, String)> {
    world
        .fields(kind)
        .iter()
        .filter(|field| !field.ceiling)
        .filter_map(|field| Some((field.key.clone(), field.content.clone()?)))
        .collect()
}

/// The ceiling over `object` for the content dial `content`: the lowest set
/// on the story, the part and the chapter it is in, with words naming
/// which one sets it. `None` when no ceiling is set.
pub fn ceiling(world: &World, object: &Id, content: &str) -> Option<(i64, String)> {
    containers(world, object)
        .into_iter()
        .filter_map(|(container, words)| dial(world, &container, content, true).map(|value| (value, words)))
        .min_by_key(|(value, _)| *value)
}

/// How far `object` goes on the content dial `content`: its own level, held
/// down to its ceiling. `None` when it has no level set.
pub fn level(world: &World, object: &Id, content: &str) -> Option<i64> {
    let own = dial(world, object, content, false)?;
    Some(match ceiling(world, object, content) {
        Some((ceiling, _)) => own.min(ceiling),
        None => own,
    })
}

/// What `object` holds for its own level of `content`, before any ceiling,
/// with the field it is held in, whose dial has words for every level.
pub fn own(world: &World, object: &Id, content: &str) -> Option<(i64, Field)> {
    let found = world.object(object)?;
    let field = world
        .fields(&found.kind)
        .iter()
        .find(|field| !field.ceiling && field.content.as_deref() == Some(content))?;
    Some((found.value(&field.id, Side::Both)?.number()?, field.clone()))
}

/// What `object` holds for its level of `content`, or for its ceiling.
fn dial(world: &World, object: &Id, content: &str, ceiling: bool) -> Option<i64> {
    let found = world.object(object)?;
    let field = world
        .fields(&found.kind)
        .iter()
        .find(|field| field.ceiling == ceiling && field.content.as_deref() == Some(content))?;
    found.value(&field.id, Side::Both)?.number()
}

/// What holds `object`: the story, the part and the chapter it sits in,
/// each with the words that name it ("the story", "chapter 3 The Letter").
fn containers(world: &World, object: &Id) -> Vec<(Id, String)> {
    let mut found = Vec::new();
    if let Some(story) = world.story() {
        found.push((story.id.clone(), "the story".to_string()));
    }
    let key = world.kind_of(object).map_or("", |kind| kind.key.as_str());
    let chapter = match key {
        "chapter" => Some(object.clone()),
        "event" => world.reference(object, "chapter"),
        // Where the book puts the scene: with the first of its events told.
        "scene" => crate::plot::first_told(world, &world.references(object, "tells"))
            .and_then(|event| world.reference(&event, "chapter")),
        _ => None,
    };
    let part = match key {
        "part" => Some(object.clone()),
        _ => chapter.as_ref().and_then(|chapter| world.reference(chapter, "part")),
    };
    if let Some(part) = part {
        found.push((part.clone(), format!("part {}", world.name(&part))));
    }
    if let Some(chapter) = chapter {
        found.push((chapter.clone(), format!("chapter {}", world.name(&chapter))));
    }
    found
}

//! The story bible: the world as the author has set it up, written out to
//! be read, as one Markdown file. Every object of every kind, with each
//! field that holds something; events in the order the book tells them.
//! (OUT-007)
//!
//! What storypnt keeps for itself (hidden fields), the content topics it
//! ships with and the publishing sheet are left out: they are not the
//! world. Pure.

use crate::model::{Id, Side};
use crate::world::World;

/// The kinds that are storypnt's own lists, not the story's world.
const NOT_THE_WORLD: [&str; 2] = ["topic", "publishing"];

/// The bible of `world`, titled `title` when the story names nothing.
pub fn bible(world: &World, title: &str) -> String {
    let story = world.story().map(|story| story.id.clone());
    let named = story
        .as_ref()
        .map(|story| world.name(story).trim().to_string())
        .filter(|name| !name.is_empty());
    let mut text = format!("# {} — story bible\n", named.as_deref().unwrap_or(title));
    if let Some(story) = &story {
        text.push_str(&fields(world, story));
    }
    for kind in world.kinds() {
        if kind.key == "story" || NOT_THE_WORLD.contains(&kind.key.as_str()) {
            continue;
        }
        let objects: Vec<Id> = if kind.key == "event" {
            crate::plot::telling(world)
        } else {
            world.objects_of(&kind.id).map(|object| object.id.clone()).collect()
        };
        if objects.is_empty() {
            continue;
        }
        text.push_str(&format!("\n## {}\n", kind.plural));
        for object in &objects {
            text.push_str(&format!("\n### {}\n", heading(world, object)));
            text.push_str(&fields(world, object));
        }
    }
    text
}

/// One object as the bible sets it out: its name and kind, then each
/// field that holds something. What the language server shows on hover.
pub fn entry(world: &World, object: &Id) -> String {
    let kind = world
        .kind_of(object)
        .map_or(String::new(), |kind| format!(" ({})", kind.label));
    format!("### {}{kind}\n{}", heading(world, object), fields(world, object))
}

/// What an object is called in its heading: a relationship by its two
/// sides, anything without a name by its kind.
fn heading(world: &World, object: &Id) -> String {
    let name = world.name(object).trim();
    if !name.is_empty() {
        return name.to_string();
    }
    world.kind_of(object).map_or_else(
        || "(unnamed)".to_string(),
        |kind| format!("({} with no name)", kind.label),
    )
}

/// A line for each field that holds something, the name left out since
/// it heads the section.
fn fields(world: &World, object: &Id) -> String {
    let Some(sheet) = world.sheet(object) else {
        return String::new();
    };
    let mut lines = String::new();
    for row in sheet.rows.iter().filter(|row| !row.field.is_name) {
        let shown = row.shown.trim();
        if row.value.is_none() || shown.is_empty() {
            continue;
        }
        let label = match row.side {
            Side::Both => row.field.label.clone(),
            side => format!("{} ({})", row.field.label, world.direction(object, side)),
        };
        // A long text keeps its own lines, set in under its label.
        if shown.contains('\n') {
            let set_in: Vec<String> = shown.lines().map(|line| format!("  {line}")).collect();
            lines.push_str(&format!("- **{label}:**\n{}\n", set_in.join("\n")));
        } else {
            lines.push_str(&format!("- **{label}:** {shown}\n"));
        }
    }
    lines
}

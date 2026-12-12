//! `storypnt status STORY` and `storypnt settings show|set STORY`: the
//! standard read-only overview, and the story's own settings, as every
//! datapnt tool names them. (CLI-016; convention 4)
//!
//! Both read only the story file: nothing here calls a model or the
//! network.

use std::path::Path;

use serde_json::{Value as Json, json};

use crate::model::Side;
use crate::tools::{AUTHOR, Asked, Story, Target};

/// What a person, or a script with `--json`, is told.
#[derive(Debug)]
pub struct Told {
    pub text: String,
    pub json: Json,
}

/// The story at a glance from local state alone: its scenes, what waits
/// in Review, and its runs by how they stand. The `status` tool gives the
/// same. (CLI-013)
pub fn status(path: &Path) -> Result<Told, String> {
    let mut story = Story::open(path)?;
    let glance = story.at_a_glance()?;
    story.close()?;
    let (text, json) = glance.told(true);
    Ok(Told { text, json })
}

/// The story's own settings: every field of the story object, set or not.
pub fn settings_show(path: &Path) -> Result<Told, String> {
    let mut story = Story::open(path)?;
    let world = story.world()?;
    story.close()?;
    let object = world.story().ok_or("the story has no settings object")?;
    let sheet = world
        .sheet(&object.id)
        .ok_or("the story's settings could not be read")?;
    let mut lines = Vec::new();
    let mut items = Vec::new();
    for row in sheet.rows.iter().filter(|row| !row.field.hidden) {
        let value = row
            .value
            .as_ref()
            .map(|value| crate::toolbox::value_words(&row.field, value, &row.shown));
        lines.push(format!("{}: {}", row.field.key, value.as_deref().unwrap_or("—")));
        items.push(json!({ "key": row.field.key, "label": row.field.label, "value": value }));
    }
    Ok(Told {
        text: lines.join("\n"),
        json: json!({ "story_id": object.id.as_str(), "items": items, "next_cursor": null }),
    })
}

/// What a command that only the person may run says to a script: `{what}`
/// says why it is the person's. (Convention A16)
pub const BY_A_PERSON: &str = "{what}, so it runs only for a person typing at a terminal, not from a script or a pipe";

/// Set one of the story's settings, as the author, at a terminal: a choice by its words,
/// a dial by its number, empty to clear it.
pub fn settings_set(path: &Path, key: &str, value: &str, at_terminal: bool) -> Result<Told, String> {
    let mut story = Story::open(path)?;
    let world = story.world()?;
    let object = world.story().ok_or("the story has no settings object")?.id.clone();
    if world
        .field_by_key(&world.kind_of(&object).ok_or("the story has no kind")?.id, key)
        .is_none()
    {
        return Err(format!(
            "the story has no setting called {key}: storypnt settings show lists them"
        ));
    }
    // A setting is the author's to choose, and among them are the content
    // levels, which a script must not widen. (Convention A16)
    if !at_terminal {
        story.close()?;
        return Err(BY_A_PERSON.replace("{what}", "settings set changes what the author chose"));
    }
    let asked = Asked::Set {
        object: Target::Named(object.as_str().to_string()),
        field: key.to_string(),
        way: Side::Both,
        value: value.to_string(),
    };
    let done = story.write_directly(AUTHOR, &[asked]);
    story.close()?;
    let done = done?;
    Ok(Told {
        text: format!("set {key}: {}", if value.is_empty() { "cleared" } else { value }),
        json: json!({ "changed": { "key": key, "applied": done.applied }, "story_id": object.as_str() }),
    })
}

//! `storypnt status STORY` and `storypnt settings show|set STORY`: the
//! standard read-only overview, and the story's own settings, as every
//! datapnt tool names them. (CLI-016; convention 4)
//!
//! Both read only the story file: nothing here calls a model or the
//! network.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value as Json, json};

use crate::model::Side;
use crate::tools::{AUTHOR, Asked, Standing, Story, Target};

/// What a person, or a script with `--json`, is told.
pub struct Told {
    pub text: String,
    pub json: Json,
}

/// The story at a glance from local state alone: its scenes, what waits
/// in Review, and its runs by how they stand.
pub fn status(path: &Path) -> Result<Told, String> {
    let mut story = Story::open(path)?;
    let world = story.world()?;
    let scenes = story.scene_lines()?;
    let written = scenes.iter().filter(|line| line.version.is_some()).count();
    let stale = scenes.iter().filter(|line| !line.stale.is_empty()).count();
    let words: i64 = scenes
        .iter()
        .filter_map(|line| line.version.as_ref())
        .map(|v| v.words)
        .sum();
    let waiting = story
        .proposals()?
        .iter()
        .filter(|proposal| proposal.standing == Standing::Waiting)
        .count();
    let mut runs: BTreeMap<String, usize> = BTreeMap::new();
    for run in story.runs()? {
        *runs.entry(run.state).or_default() += 1;
    }
    let title = world.story().map(|object| world.name(&object.id)).unwrap_or_default();
    let story_id = world.story().map(|object| object.id.as_str().to_string());
    story.close()?;

    let runs_said = match runs.is_empty() {
        true => "no runs".to_string(),
        false => runs
            .iter()
            .map(|(state, count)| format!("{count} {state}"))
            .collect::<Vec<_>>()
            .join(", "),
    };
    let scenes_said = match scenes.len() {
        1 => "1 scene".to_string(),
        n => format!("{n} scenes"),
    };
    let text = format!(
        "{title}\n{scenes_said}: {written} written, {stale} stale; {words} words.\n{waiting} waiting in Review.\nRuns: {runs_said}."
    );
    let mut json = json!({
        "story_id": story_id,
        "scenes": scenes.len(),
        "written": written,
        "stale": stale,
        "words": words,
        "waiting": waiting,
    });
    // Nothing empty is sent. (Convention A3)
    if !runs.is_empty() {
        json["runs"] = json!(runs);
    }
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

/// Set one of the story's settings, as the author: a choice by its words,
/// a dial by its number, empty to clear it.
pub fn settings_set(path: &Path, key: &str, value: &str) -> Result<Told, String> {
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

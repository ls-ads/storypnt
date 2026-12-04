//! A story file made on one machine opens on another. (FILE-002)
//!
//! `tests/fixtures/format-1.storypnt` was made by storypnt on Windows and is
//! kept in the repository as it was written. CI opens it on Linux and macOS
//! too, which is as close as a test can come to carrying a story from one
//! computer to another.
//!
//! It also pins the format. If a change to the code stops this file opening,
//! the format number should have gone up and an upgrade been written.

mod common;

use std::path::Path;

use common::Folder;
use storypnt::model::{Id, Value};
use storypnt::tools::Story;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/format-1.storypnt");

fn object(story: &Story, kind_key: &str, name: &str) -> Id {
    let kinds = story.kinds().unwrap();
    let kind = kinds.into_iter().find(|kind| kind.key == kind_key).unwrap();
    let entries = story.entries(&kind.id).unwrap();
    entries.into_iter().find(|entry| entry.name == name).unwrap().id
}

fn field(story: &Story, object: &Id, key: &str) -> Id {
    let sheet = story.sheet(object).unwrap().unwrap();
    sheet
        .rows
        .into_iter()
        .find(|row| row.field.key == key)
        .unwrap()
        .field
        .id
}

fn shown(story: &Story, object: &Id, key: &str) -> String {
    let sheet = story.sheet(object).unwrap().unwrap();
    sheet.rows.iter().find(|row| row.field.key == key).unwrap().text()
}

#[test]
fn a_story_made_on_another_machine_opens_here_with_nothing_lost() {
    // Work on a copy: the fixture must stay exactly as it was made.
    let folder = Folder::new();
    let path = folder.file("carried.storypnt");
    std::fs::copy(FIXTURE, &path).unwrap();
    let mut story = Story::open(&path).unwrap();

    let mira = object(&story, "character", "Mira Castellan");
    let stair = object(&story, "place", "The Salt Stair");
    assert_eq!(shown(&story, &mira, "want"), "to find her brother");
    assert_eq!(shown(&story, &mira, "role"), "protagonist");
    assert_eq!(shown(&story, &mira, "agency"), "7");
    assert_eq!(shown(&story, &mira, "honesty"), "9");
    assert_eq!(shown(&story, &stair, "mood"), "grey, and listening");
    assert_eq!(shown(&story, &stair, "danger"), "6");

    // The history came too. The last change made on the other machine had
    // been undone there, and redo still brings it back here...
    assert_eq!(shown(&story, &mira, "warmth"), "");
    assert_eq!(story.redo().unwrap().unwrap().text, "warmth on Mira Castellan");
    assert_eq!(shown(&story, &mira, "warmth"), "3");
    // ...and undo walks back through the changes before it.
    story.undo().unwrap();
    assert_eq!(story.undo().unwrap().unwrap().text, "danger on The Salt Stair");
    assert_eq!(shown(&story, &stair, "danger"), "");

    story.close().unwrap();
    assert_eq!(folder.names(), ["carried.storypnt"]);
}

/// Makes the fixture. Run once, by hand, on purpose:
///
///     cargo test --test fixture -- --ignored
///
/// It will not replace the file: a fixture remade by today's code proves
/// nothing about a file written by yesterday's.
#[test]
#[ignore = "makes the fixture file; run by hand when a new format needs one"]
fn make_the_fixture() {
    let mut story = Story::create(Path::new(FIXTURE)).unwrap();
    let kinds = story.kinds().unwrap();
    let kind = |key: &str| kinds.iter().find(|kind| kind.key == key).unwrap().id.clone();

    let mira = story.add_object(&kind("character"), "Mira Castellan").unwrap();
    let set = |story: &mut Story, object: &Id, key: &str, text: &str| {
        let field = field(story, object, key);
        story.set_text(object, &field, text).unwrap();
    };
    set(&mut story, &mira, "want", "to find her brother");
    set(&mut story, &mira, "role", "protagonist");
    set(&mut story, &mira, "agency", "7");
    set(&mut story, &mira, "honesty", "9");

    let stair = story.add_object(&kind("place"), "The Salt Stair").unwrap();
    set(&mut story, &stair, "mood", "grey, and listening");
    set(&mut story, &stair, "danger", "6");

    // Leave one change undone, so the file carries a redo.
    let warmth = field(&story, &mira, "warmth");
    story.set_value(&mira, &warmth, Some(Value::Number(3))).unwrap();
    story.undo().unwrap();
    story.close().unwrap();
}

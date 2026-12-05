//! The history as a tree: undo, redo, branches, and walking all the states
//! the story passed through. (D-033, SAFE-001)

mod common;

use std::path::Path;

use common::Folder;
use rusqlite::{Connection, OpenFlags};
use storypnt::model::{Id, Side};
use storypnt::tools::Story;

/// A story with Mira in it, and her `want` field.
fn story_with_mira(folder: &Folder) -> (Story, Id, Id) {
    let mut story = Story::create(&folder.file("s.storypnt")).unwrap();
    let world = story.world().unwrap();
    let character = world.kind_by_key("character").unwrap();
    let want = world.field_by_key(&character.id, "want").unwrap().id.clone();
    let mira = story.add_object(&character.id, "Mira Castellan").unwrap();
    (story, mira, want)
}

fn want_of(story: &mut Story, mira: &Id) -> String {
    let world = story.world().unwrap();
    if !world.contains(mira) {
        return "(not there)".to_string();
    }
    world.text(mira, "want").unwrap_or("").to_string()
}

/// The `state` column of every change, oldest first.
fn states(path: &Path) -> Vec<String> {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .unwrap()
        .prepare("SELECT state FROM change ORDER BY seq")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// The story as it was left by: Mira added (1), `want` set to the old plan
/// (2), that undone, and `want` set to the new plan (3).
fn story_with_a_branch(folder: &Folder) -> (Story, Id, Id) {
    let (mut story, mira, want) = story_with_mira(folder);
    story.set_text(&mira, &want, Side::Both, "the old plan").unwrap();
    story.undo().unwrap();
    story.set_text(&mira, &want, Side::Both, "the new plan").unwrap();
    (story, mira, want)
}

#[test]
fn changing_with_something_undone_grows_a_branch_and_keeps_what_was_undone() {
    let folder = Folder::new();
    let (mut story, mira, _) = story_with_a_branch(&folder);

    // The new change says it started a branch, and how much it left there:
    // once.
    assert_eq!(story.take_branch_notice(), Some(1));
    assert_eq!(story.take_branch_notice(), None);
    assert_eq!(want_of(&mut story, &mira), "the new plan");
    assert_eq!(story.redo().unwrap(), None);
    assert_eq!(story.redoable().unwrap(), 0);

    // Nothing was thrown away: the old plan is still in the file, undone.
    assert_eq!(states(&folder.file("s.storypnt")), ["applied", "undone", "applied"]);
    let branches = story.branches().unwrap();
    assert_eq!(branches.len(), 2);
    let here = branches.iter().find(|branch| branch.current).unwrap();
    let there = branches.iter().find(|branch| !branch.current).unwrap();
    assert_eq!((here.end.seq, there.end.seq), (3, 2));
    assert_eq!(there.own, 1);
    assert_eq!(there.end.label, "want on Mira Castellan");

    // Undo then redo comes back along the branch walked last.
    story.undo().unwrap();
    assert_eq!(story.redoable().unwrap(), 1);
    story.redo().unwrap();
    assert_eq!(want_of(&mut story, &mira), "the new plan");

    // Going to the other branch's end brings the old plan back, and moves
    // the story onto that branch.
    let receipts = story.go_to_change(2).unwrap();
    assert!(!receipts.is_empty());
    assert_eq!(want_of(&mut story, &mira), "the old plan");
    let current: Vec<i64> = story
        .branches()
        .unwrap()
        .iter()
        .filter(|branch| branch.current)
        .map(|branch| branch.end.seq)
        .collect();
    assert_eq!(current, [2]);
    // Now redo, from the fork, follows the branch walked last: this one.
    story.undo().unwrap();
    assert_eq!(want_of(&mut story, &mira), "");
    story.redo().unwrap();
    assert_eq!(want_of(&mut story, &mira), "the old plan");
}

#[test]
fn a_change_with_nothing_undone_starts_no_branch() {
    let folder = Folder::new();
    let (mut story, mira, want) = story_with_mira(&folder);
    story.set_text(&mira, &want, Side::Both, "first").unwrap();
    story.set_text(&mira, &want, Side::Both, "second").unwrap();
    assert_eq!(story.take_branch_notice(), None);
    assert_eq!(story.branches().unwrap().len(), 1);
    // Nor does one made after undoing and redoing everything again.
    story.undo().unwrap();
    story.redo().unwrap();
    story.set_text(&mira, &want, Side::Both, "third").unwrap();
    assert_eq!(story.take_branch_notice(), None);
}

#[test]
fn stepping_in_time_visits_every_state_oldest_first_whatever_its_branch() {
    let folder = Folder::new();
    let (mut story, mira, _) = story_with_a_branch(&folder);

    // Back: the old plan (which no undo reaches from here), then the story
    // with Mira and no plan, then the story before Mira, then no further.
    story.step_in_time(false).unwrap();
    assert_eq!(want_of(&mut story, &mira), "the old plan");
    story.step_in_time(false).unwrap();
    assert_eq!(want_of(&mut story, &mira), "");
    story.step_in_time(false).unwrap();
    assert_eq!(want_of(&mut story, &mira), "(not there)");
    assert!(story.step_in_time(false).unwrap().is_empty());

    // And forward again, the same way, to the newest state and no further.
    for _ in 0..3 {
        assert!(!story.step_in_time(true).unwrap().is_empty());
    }
    assert_eq!(want_of(&mut story, &mira), "the new plan");
    assert!(story.step_in_time(true).unwrap().is_empty());
}

#[test]
fn the_tree_and_where_the_story_stands_in_it_survive_closing() {
    let folder = Folder::new();
    let (mut story, mira, _) = story_with_a_branch(&folder);
    story.go_to_change(2).unwrap();
    story.close().unwrap();

    let mut story = Story::open(&folder.file("s.storypnt")).unwrap();
    assert_eq!(want_of(&mut story, &mira), "the old plan");
    assert_eq!(story.branches().unwrap().len(), 2);
    assert_eq!(story.head().unwrap(), 2);
    // The branch walked last is remembered too.
    story.undo().unwrap();
    story.redo().unwrap();
    assert_eq!(want_of(&mut story, &mira), "the old plan");
    story.go_to_change(3).unwrap();
    assert_eq!(want_of(&mut story, &mira), "the new plan");
}

#[test]
fn deleting_several_things_at_once_is_one_change_and_one_undo() {
    let folder = Folder::new();
    let (mut story, mira, _) = story_with_mira(&folder);
    let mut events = Vec::new();
    for summary in ["The stair gives way", "Mira climbs", "The letter"] {
        events.push(story.add_event_near(None, true, summary).unwrap());
    }
    let impact = story
        .add_joined("impact", &[("event", &events[0]), ("target", &mira)])
        .unwrap();
    let head = story.head().unwrap();

    story.delete_objects(&events).unwrap();
    assert_eq!(story.head().unwrap(), head + 1);
    let world = story.world().unwrap();
    assert!(events.iter().all(|event| !world.contains(event)));
    // An event takes its impacts with it.
    assert!(!world.contains(&impact));

    let receipt = story.undo().unwrap().unwrap();
    assert_eq!(receipt.text, "delete 3 events");
    let world = story.world().unwrap();
    assert!(events.iter().all(|event| world.contains(event)));
    assert!(world.contains(&impact));
}

#[test]
fn each_change_says_who_made_it() {
    let folder = Folder::new();
    let (mut story, mira, want) = story_with_mira(&folder);
    story.act_as("agent");
    story.set_text(&mira, &want, Side::Both, "to be found").unwrap();
    let receipt = story.undo().unwrap().unwrap();
    assert_eq!(receipt.who, "agent");
    let receipt = story.undo().unwrap().unwrap();
    assert_eq!(receipt.who, "author");
}

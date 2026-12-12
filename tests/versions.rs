//! Versions: numbered versions of the state, versions of each scene's
//! prose, and numbered drafts of the whole book. (D-029, D-014, WORLD-010,
//! TEXT-002, TEXT-008)

mod common;

use std::time::{SystemTime, UNIX_EPOCH};

use common::Folder;
use storypnt::model::{Id, Side};
use storypnt::tools::{AUTHOR, Story, count_words};

fn story_with_mira(folder: &Folder) -> (Story, Id, Id) {
    let mut story = Story::create(&folder.file("s.storypnt")).unwrap();
    let world = story.world().unwrap();
    let character = world.kind_by_key("character").unwrap();
    let want = world.field_by_key(&character.id, "want").unwrap().id.clone();
    let mira = story.add_object(&character.id, "Mira Castellan").unwrap();
    (story, mira, want)
}

fn want_of(story: &mut Story, mira: &Id) -> String {
    story.world().unwrap().text(mira, "want").unwrap_or("").to_string()
}

#[test]
fn state_versions_are_numbered_and_made_only_when_something_changed() {
    let folder = Folder::new();
    let (mut story, mira, want) = story_with_mira(&folder);
    assert_eq!(story.state_name().unwrap(), None);
    assert_eq!(story.make_state_version("the cast").unwrap(), Some(1));
    assert_eq!(story.state_name().unwrap().as_deref(), Some("state 1"));
    // Nothing has changed: no new version.
    assert_eq!(story.make_state_version("again").unwrap(), None);

    story.set_text(&mira, &want, Side::Both, "to find her brother").unwrap();
    assert_eq!(story.state_name().unwrap().as_deref(), Some("state 1+"));
    assert_eq!(story.make_state_version("").unwrap(), Some(2));
    let versions = story.state_versions().unwrap();
    let labels: Vec<(i64, &str)> = versions.iter().map(|v| (v.number, v.label.as_str())).collect();
    assert_eq!(labels, [(1, "the cast"), (2, "")]);
    assert!(versions.iter().all(|version| version.who == AUTHOR));
}

#[test]
fn two_states_are_compared_field_by_field() {
    let folder = Folder::new();
    let (mut story, mira, want) = story_with_mira(&folder);
    story.make_state_version("").unwrap();
    story.set_text(&mira, &want, Side::Both, "to find her brother").unwrap();
    let place = story.world().unwrap().kind_by_key("place").unwrap().id.clone();
    story.add_object(&place, "The Salt Stair").unwrap();
    story.make_state_version("").unwrap();

    let found = story.compare_states(1, Some(2)).unwrap();
    let lines: Vec<String> = found
        .iter()
        .map(|d| format!("{} | {} | {} → {}", d.object, d.field, d.before, d.after))
        .collect();
    assert!(
        lines.contains(&"Mira Castellan | want | — → to find her brother".to_string()),
        "{lines:?}"
    );
    assert!(
        lines.contains(&"The Salt Stair |  | not there → there".to_string()),
        "{lines:?}"
    );
    // Against now, when nothing has changed since: nothing differs.
    assert!(story.compare_states(2, None).unwrap().is_empty());
    assert!(story.compare_states(9, None).is_err());
}

#[test]
fn going_back_to_a_state_is_one_change_that_undo_takes_back() {
    let folder = Folder::new();
    let (mut story, mira, want) = story_with_mira(&folder);
    story.set_text(&mira, &want, Side::Both, "to go home").unwrap();
    story.make_state_version("").unwrap();
    story.set_text(&mira, &want, Side::Both, "to find her brother").unwrap();
    let place = story.world().unwrap().kind_by_key("place").unwrap().id.clone();
    let stair = story.add_object(&place, "The Salt Stair").unwrap();

    assert_eq!(story.go_to_state(1).unwrap(), 2);
    assert_eq!(want_of(&mut story, &mira), "to go home");
    assert!(!story.world().unwrap().contains(&stair));
    // The versions after it are not lost, and the move is undoable.
    let receipt = story.undo().unwrap().unwrap();
    assert_eq!(receipt.text, "go back to state 1");
    assert_eq!(want_of(&mut story, &mira), "to find her brother");
    assert!(story.world().unwrap().contains(&stair));
    assert!(story.go_to_state(7).is_err());
}

/// Going back to an older state leaves the newer versions in the list, and
/// any of them can be gone to in turn with its values whole. (WORLD-010)
#[test]
fn going_back_to_an_older_state_keeps_the_newer_ones_to_return_to() {
    let folder = Folder::new();
    let (mut story, mira, want) = story_with_mira(&folder);
    story.set_text(&mira, &want, Side::Both, "to go home").unwrap();
    assert_eq!(story.make_state_version("first").unwrap(), Some(1));
    story.set_text(&mira, &want, Side::Both, "to find her brother").unwrap();
    let place = story.world().unwrap().kind_by_key("place").unwrap().id.clone();
    let stair = story.add_object(&place, "The Salt Stair").unwrap();
    assert_eq!(story.make_state_version("second").unwrap(), Some(2));

    story.go_to_state(1).unwrap();
    assert_eq!(want_of(&mut story, &mira), "to go home");
    let numbers: Vec<i64> = story.state_versions().unwrap().iter().map(|v| v.number).collect();
    assert_eq!(numbers, [1, 2]);

    story.go_to_state(2).unwrap();
    assert_eq!(want_of(&mut story, &mira), "to find her brother");
    assert!(story.world().unwrap().contains(&stair));
}

/// A version of a scene's prose carries the time it was kept, and the list
/// of the scene's versions gives the same time. (TEXT-003)
#[test]
fn a_prose_version_records_when_it_was_kept() {
    let seconds = || {
        let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        since.as_secs() as i64
    };
    let folder = Folder::new();
    let (mut story, _, _) = story_with_mira(&folder);
    let event = story.add_event_near(None, true, "Mira finds the letter").unwrap();

    let before = seconds();
    let kept = story
        .save_prose(&event, "The letter was in the drawer.", AUTHOR, "")
        .unwrap()
        .unwrap();
    let after = seconds();
    assert!(
        before <= kept.made && kept.made <= after,
        "{before} {} {after}",
        kept.made
    );

    let listed = story.scene_versions(&kept.scene).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].made, kept.made);
}

#[test]
fn saved_prose_is_kept_as_versions_and_any_can_be_made_current_again() {
    let folder = Folder::new();
    let (mut story, _, _) = story_with_mira(&folder);
    let event = story.add_event_near(None, true, "Mira finds the letter").unwrap();
    assert_eq!(story.prose(&event).unwrap(), None);

    // Saving prose for an event gives it a scene of its own.
    let first = story
        .save_prose(&event, "The letter was in the drawer.", AUTHOR, "")
        .unwrap()
        .unwrap();
    assert_eq!((first.number, first.words), (1, 6));
    let second = story
        .save_prose(&event, "The letter was in the drawer, under the bills.", AUTHOR, "")
        .unwrap()
        .unwrap();
    assert_eq!(second.number, 2);
    // The same words again are not a new version.
    assert_eq!(
        story
            .save_prose(&event, "The letter was in the drawer, under the bills.", AUTHOR, "")
            .unwrap(),
        None
    );

    let scene = second.scene.clone();
    let world = story.world().unwrap();
    assert!(world.is_kind(&scene, "scene"));
    assert_eq!(world.references(&scene, "tells"), std::slice::from_ref(&event));
    let (current, text) = story.prose(&scene).unwrap().unwrap();
    assert_eq!(current.number, 2);
    assert!(text.ends_with("under the bills."));

    // Version 1 made current again: the text comes back, nothing is lost,
    // and undo puts version 2 back.
    assert!(story.make_current(&scene, &first.id).unwrap());
    let (current, text) = story.prose(&event).unwrap().unwrap();
    assert_eq!((current.number, text.as_str()), (1, "The letter was in the drawer."));
    assert_eq!(story.scene_versions(&scene).unwrap().len(), 2);
    story.undo().unwrap();
    assert_eq!(story.prose(&scene).unwrap().unwrap().0.number, 2);
    // A version of another scene cannot be made this one's.
    let other = story.add_event_near(None, true, "Oswin lies").unwrap();
    let theirs = story.save_prose(&other, "He lied.", AUTHOR, "").unwrap().unwrap();
    assert!(story.make_current(&scene, &theirs.id).is_err());
    // Prose belongs to scenes and events only.
    let character = story.world().unwrap().kind_by_key("character").unwrap().id.clone();
    let bram = story.add_object(&character, "Bram").unwrap();
    assert!(story.save_prose(&bram, "Words.", AUTHOR, "").is_err());
}

#[test]
fn a_draft_of_the_book_remembers_the_version_each_scene_had() {
    let folder = Folder::new();
    let (mut story, _, _) = story_with_mira(&folder);
    let a = story.add_event_near(None, true, "a").unwrap();
    let b = story.add_event_near(None, true, "b").unwrap();
    story.save_prose(&a, "One two three.", AUTHOR, "").unwrap();
    story.save_prose(&b, "Four five.", AUTHOR, "").unwrap();
    assert_eq!(story.make_draft("first").unwrap(), 1);
    let drafts = story.drafts().unwrap();
    assert_eq!(
        (drafts[0].number, drafts[0].words, drafts[0].label.as_str()),
        (1, 5, "first")
    );

    story.save_prose(&a, "One two three, rewritten.", AUTHOR, "").unwrap();
    story.save_prose(&b, "Four five, rewritten.", AUTHOR, "").unwrap();
    assert_eq!(story.make_draft("").unwrap(), 2);
    assert_eq!(story.restore_draft(1).unwrap(), 2);
    assert_eq!(story.prose(&a).unwrap().unwrap().1, "One two three.");
    assert_eq!(story.prose(&b).unwrap().unwrap().1, "Four five.");
    // Restoring is one change; undo goes back to the rewritten versions.
    story.undo().unwrap();
    assert_eq!(story.prose(&a).unwrap().unwrap().1, "One two three, rewritten.");
    assert!(story.restore_draft(5).is_err());
}

#[test]
fn the_book_lists_its_scenes_in_order_with_their_current_prose() {
    let folder = Folder::new();
    let (mut story, _, _) = story_with_mira(&folder);
    let a = story.add_event_near(None, true, "a").unwrap();
    let _b = story.add_event_near(None, true, "b").unwrap();
    story.save_prose(&a, "Words here.", AUTHOR, "").unwrap();
    let lines = story.scene_lines().unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].version.as_ref().map(|v| v.words), Some(2));
    assert_eq!(lines[1].version, None);
}

#[test]
fn words_are_counted_as_a_reader_counts_them() {
    assert_eq!(count_words("Mira's well-worn coat, torn — and the stair."), 7);
}

/// A scene goes stale when the brief it would be given now differs from the
/// one kept with its current version, and says what moved. A change its
/// brief does not read leaves it alone, and undo makes it fresh again.
/// (TEXT-004, D-014)
#[test]
fn a_scene_goes_stale_when_what_its_brief_reads_changes() {
    let folder = Folder::new();
    let (mut story, mira, want) = story_with_mira(&folder);
    let world = story.world().unwrap();
    let event = world.kind_by_key("event").unwrap().id.clone();
    let who = world.field_by_key(&event, "who").unwrap().id.clone();
    let character = world.kind_by_key("character").unwrap().id.clone();
    let finds = story.add_event_near(None, true, "Mira finds the letter").unwrap();
    story.set_text(&finds, &who, Side::Both, "Mira Castellan").unwrap();
    let lies = story.add_event_near(Some(&finds), true, "Oswin lies").unwrap();
    story
        .save_prose(&finds, "The letter was in the drawer.", AUTHOR, "")
        .unwrap();
    story.save_prose(&lies, "He lied.", AUTHOR, "").unwrap();
    let stale = |story: &mut Story| -> Vec<Vec<String>> {
        let lines = story.scene_lines().unwrap();
        lines
            .iter()
            .map(|line| line.stale.iter().map(|change| change.summary()).collect())
            .collect()
    };
    let fresh: Vec<Vec<String>> = vec![vec![], vec![]];
    assert_eq!(stale(&mut story), fresh);
    // The brief is kept with the version, whoever wrote it.
    let (version, _) = story.prose(&finds).unwrap().unwrap();
    let brief = story.brief(&finds).unwrap().unwrap();
    assert_eq!(version.fingerprint, brief.fingerprint());

    // Someone in no scene's brief changes nothing.
    story.add_object(&character, "Bram").unwrap();
    assert_eq!(stale(&mut story), fresh);

    // What Mira wants is in the first scene's brief, and only there.
    story.set_text(&mira, &want, Side::Both, "to keep the light").unwrap();
    let now = stale(&mut story);
    assert_eq!(
        now[0],
        ["people in this scene: Mira Castellan: want: to keep the light"]
    );
    assert!(now[1].is_empty());

    // The second scene's brief quotes the end of the first, so rewriting
    // the first makes the second stale at the seam; the first, written
    // from its brief as it now stands, is fresh.
    story
        .save_prose(&finds, "The letter was not in the drawer.", AUTHOR, "")
        .unwrap();
    let now = stale(&mut story);
    assert!(now[0].is_empty(), "{now:?}");
    assert_eq!(
        now[1],
        ["before this scene: It ended: The letter was not in the drawer."]
    );

    // Undo puts the first version back: the first is stale again, as it
    // was, and the seam the second was written from is back.
    story.undo().unwrap();
    let now = stale(&mut story);
    assert_eq!(now[0].len(), 1);
    assert!(now[1].is_empty(), "{now:?}");
}

/// A scene written again reaches the scenes after it only through what it
/// changes: the records it leaves, and, for the next scene alone, how it
/// ends. New words that end as before, and leave the records as they
/// were, make nothing after it stale; a new ending makes the next scene
/// stale at its opening, and the ripple stops there. (GEN-014, D-031)
#[test]
fn a_scene_written_again_makes_later_scenes_stale_only_by_what_it_changes() {
    let folder = Folder::new();
    let (mut story, _, _) = story_with_mira(&folder);
    let finds = story.add_event_near(None, true, "Mira finds the letter").unwrap();
    let lies = story.add_event_near(Some(&finds), true, "Oswin lies").unwrap();
    let leaves = story.add_event_near(Some(&lies), true, "Mira leaves").unwrap();
    // Long enough to be all the next scene's brief quotes of it.
    let ending = "She folded it away and went on down the stair, slowly. ".repeat(10);
    story
        .save_prose(
            &finds,
            &format!("The letter was in the drawer.\n\n{ending}"),
            AUTHOR,
            "",
        )
        .unwrap();
    story.save_prose(&lies, "He lied.", AUTHOR, "").unwrap();
    story.save_prose(&leaves, "She left.", AUTHOR, "").unwrap();
    let stale = |story: &mut Story| -> Vec<usize> {
        let lines = story.scene_lines().unwrap();
        lines.iter().map(|line| line.stale.len()).collect()
    };
    assert_eq!(stale(&mut story), [0, 0, 0]);

    // The opening written again, the ending and the records as they were.
    story
        .save_prose(
            &finds,
            &format!("The letter lay under a glove.\n\n{ending}"),
            AUTHOR,
            "",
        )
        .unwrap();
    assert_eq!(stale(&mut story), [0, 0, 0]);

    // A new ending: the next scene is stale at its seam, and only that.
    story
        .save_prose(&finds, "The letter lay under a glove.\n\nShe burned it.", AUTHOR, "")
        .unwrap();
    let lines = story.scene_lines().unwrap();
    assert!(lines[0].stale.is_empty());
    assert!(
        lines[1].stale.iter().all(|change| change.is_of_the_scene_before()),
        "{:?}",
        lines[1].stale.iter().map(|change| change.summary()).collect::<Vec<_>>()
    );
    assert_eq!(lines[1].stale.len(), 1);
    assert!(lines[2].stale.is_empty(), "the ripple stops at the next scene");
}

/// A draft gives the book back as it was: a scene it had no prose for has
/// none current once the draft is restored. (TEXT-008)
#[test]
fn restoring_a_draft_gives_back_the_book_as_it_was() {
    let folder = Folder::new();
    let (mut story, _, _) = story_with_mira(&folder);
    let a = story.add_event_near(None, true, "a").unwrap();
    let b = story.add_event_near(None, true, "b").unwrap();
    story.save_prose(&a, "One two three.", AUTHOR, "").unwrap();
    assert_eq!(story.make_draft("first").unwrap(), 1);
    story.save_prose(&b, "Four five.", AUTHOR, "").unwrap();
    story.restore_draft(1).unwrap();
    assert_eq!(story.prose(&a).unwrap().unwrap().1, "One two three.");
    assert_eq!(story.prose(&b).unwrap(), None, "draft 1 had no prose for b");
    // Undo brings the prose back.
    story.undo().unwrap();
    assert_eq!(story.prose(&b).unwrap().unwrap().1, "Four five.");
}

/// Two drafts compared name each scene that holds another version, in the
/// order of the book and then those that have left it, with what changed
/// in the story between them, when that can be known. (TEXT-008)
#[test]
fn two_drafts_compared_name_the_scenes_that_differ_and_the_story_behind_them() {
    let folder = Folder::new();
    let (mut story, mira, want) = story_with_mira(&folder);
    let a = story.add_event_near(None, true, "a").unwrap();
    let b = story.add_event_near(Some(&a), true, "b").unwrap();
    let c = story.add_event_near(Some(&b), true, "c").unwrap();
    story.save_prose(&a, "One two three.", AUTHOR, "").unwrap();
    story.save_prose(&c, "Gone soon.", AUTHOR, "").unwrap();
    // A draft records the state it is made from, making a state version
    // when the newest does not hold it: here, state 1.
    assert_eq!(story.make_draft("first").unwrap(), 1);
    assert_eq!(story.drafts().unwrap()[0].state_version, 1);
    let scene_of = |story: &mut Story, event: &Id| story.prose(event).unwrap().unwrap().0.scene;
    let scene_c = scene_of(&mut story, &c);
    story.save_prose(&b, "Four five.", AUTHOR, "").unwrap();
    story.save_prose(&a, "One two.", AUTHOR, "").unwrap();
    // A scene telling no event stays at the end of the book: c's scene
    // leaves it only when it goes too.
    story.delete_objects(&[c.clone(), scene_c.clone()]).unwrap();
    story.make_state_version("").unwrap();
    assert_eq!(story.make_draft("").unwrap(), 2);

    let compared = story.compare_drafts(1, Some(2)).unwrap();
    assert_eq!(compared.words, (5, 4));
    let numbers: Vec<(Option<i64>, Option<i64>)> = compared
        .scenes
        .iter()
        .map(|scene| {
            (
                scene.before.as_ref().map(|version| version.number),
                scene.after.as_ref().map(|version| version.number),
            )
        })
        .collect();
    // a rewritten, b written for the first time, then c, which has left
    // the book.
    assert_eq!(numbers, [(Some(1), Some(2)), (None, Some(1)), (Some(1), None)]);
    assert_eq!(compared.scenes[2].scene, scene_c);
    // The story behind them: event c went, named as it was. Its scene held
    // prose, so it is the book's, not the story's.
    let gone: Vec<(String, String, String)> = compared
        .story
        .unwrap()
        .into_iter()
        .map(|difference| (difference.object, difference.before, difference.after))
        .collect();
    assert_eq!(gone, [("c".to_string(), "there".to_string(), "not there".to_string())]);

    // Against the book as it stands, once there is a state to start from.
    story.set_text(&mira, &want, Side::Both, "to go home").unwrap();
    let compared = story.compare_drafts(2, None).unwrap();
    assert!(compared.scenes.is_empty());
    assert_eq!(compared.words, (4, 4));
    let story_changed = compared.story.unwrap();
    assert_eq!(story_changed.len(), 1, "{story_changed:?}");
    assert_eq!(story_changed[0].after, "to go home");
    assert_eq!(story.compare_drafts(3, None).unwrap_err(), "there is no draft 3");
}

/// Returning to an earlier state leaves the book alone: prose written since
/// stays current, and the scene that holds it stays. (D-029)
#[test]
fn going_back_to_a_state_keeps_the_prose_written_since() {
    let folder = Folder::new();
    let (mut story, mira, want) = story_with_mira(&folder);
    let event = story.add_event_near(None, true, "Mira finds the letter").unwrap();
    story.make_state_version("the plan").unwrap();
    story
        .save_prose(&event, "The letter was in the drawer.", AUTHOR, "")
        .unwrap();
    // Prose alone does not make a new state.
    assert_eq!(story.make_state_version("prose only").unwrap(), None);
    story.set_text(&mira, &want, Side::Both, "to go home").unwrap();
    story.go_to_state(1).unwrap();
    assert_eq!(want_of(&mut story, &mira), "");
    assert_eq!(
        story.prose(&event).unwrap().map(|(_, text)| text).as_deref(),
        Some("The letter was in the drawer.")
    );
    // Comparing the two states says nothing of the prose.
    story.set_text(&mira, &want, Side::Both, "to go home").unwrap();
    let found = story.compare_states(1, None).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
}

// ---- review of M2: defects found, each shown by a test that fails ----

/// Two drafts made either side of a change to the story, with no state
/// version made between them, both record state 1. Comparing them must not
/// say the story is the same in both: it is not. (TEXT-008, D-029)
#[test]
fn review_drafts_made_either_side_of_a_change_do_not_say_the_story_is_the_same() {
    let folder = Folder::new();
    let (mut story, mira, want) = story_with_mira(&folder);
    let a = story.add_event_near(None, true, "a").unwrap();
    story.save_prose(&a, "One two three.", AUTHOR, "").unwrap();
    story.make_state_version("").unwrap();
    assert_eq!(story.make_draft("").unwrap(), 1);
    story.set_text(&mira, &want, Side::Both, "to go home").unwrap();
    assert_eq!(story.make_draft("").unwrap(), 2);
    let compared = story.compare_drafts(1, Some(2)).unwrap();
    // `Some(empty)` is what the Draft view shows as "the story is the same
    // in both: state 1".
    assert_ne!(compared.story, Some(Vec::new()), "{compared:#?}");
}

/// An event added at the end of the book changes nothing the first scene
/// is built from: no character, knowledge, place or seam of its own. The
/// first scene is still up to date. (TEXT-004, D-031)
#[test]
fn review_an_event_added_at_the_end_does_not_make_every_scene_stale() {
    let folder = Folder::new();
    let (mut story, _, _) = story_with_mira(&folder);
    let finds = story.add_event_near(None, true, "Mira finds the letter").unwrap();
    story
        .save_prose(&finds, "The letter was in the drawer.", AUTHOR, "")
        .unwrap();
    story.add_event_near(Some(&finds), true, "Oswin lies").unwrap();
    let lines = story.scene_lines().unwrap();
    let stale: Vec<String> = lines[0].stale.iter().map(|change| change.summary()).collect();
    assert!(stale.is_empty(), "{stale:?}");
}

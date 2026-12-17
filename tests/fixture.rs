//! Story files made by earlier storypnt, and on other machines, open here.
//! (FILE-002, FILE-003)
//!
//! `tests/fixtures/` keeps one story for each format, each made by storypnt
//! on Windows and kept as it was written. CI opens them on Linux and macOS
//! too, which is as close as a test can come to carrying a story from one
//! computer to another.
//!
//! They also pin the formats. If a change to the code stops one opening, the
//! format number should have gone up and an upgrade been written.

mod common;

use std::path::Path;

use common::Folder;
use rusqlite::{Connection, OpenFlags};
use storypnt::model::{Id, Side, Value};
use storypnt::plot;
use storypnt::tools::{AUTHOR, NewRun, StepEnd, Story};

const FORMAT_1: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/format-1.storypnt");
const FORMAT_2: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/format-2.storypnt");
const FORMAT_3: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/format-3.storypnt");
const FORMAT_4: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/format-4.storypnt");

fn object(story: &mut Story, kind_key: &str, name: &str) -> Id {
    let world = story.world().unwrap();
    let kind = world.kind_by_key(kind_key).unwrap();
    world
        .entries(&kind.id)
        .into_iter()
        .find(|entry| entry.name == name)
        .unwrap()
        .id
}

fn field(story: &mut Story, object: &Id, key: &str) -> Id {
    let world = story.world().unwrap();
    let kind = world.kind_of(object).unwrap();
    world.field_by_key(&kind.id, key).unwrap().id.clone()
}

/// What `object` holds for `key` (on `side`), as a person would read it.
fn shown_on(story: &mut Story, object: &Id, key: &str, side: Side) -> String {
    let sheet = story.world().unwrap().sheet(object).unwrap();
    let row = sheet
        .rows
        .into_iter()
        .find(|row| row.field.key == key && row.side == side);
    row.unwrap().shown
}

fn shown(story: &mut Story, object: &Id, key: &str) -> String {
    shown_on(story, object, key, Side::Both)
}

fn format_of(path: &Path) -> i64 {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .unwrap()
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn a_format_1_story_is_upgraded_with_its_old_self_kept_and_nothing_lost() {
    // Work on a copy: the fixture must stay exactly as it was made.
    let folder = Folder::new();
    let path = folder.file("carried.storypnt");
    std::fs::copy(FORMAT_1, &path).unwrap();
    let mut story = Story::open(&path).unwrap();
    assert_eq!(
        story.take_notice().as_deref(),
        Some("upgraded to story format 9; the file as it was is kept as carried.format-1.storypnt")
    );
    // Said once.
    assert_eq!(story.take_notice(), None);

    let mira = object(&mut story, "character", "Mira Castellan");
    let stair = object(&mut story, "place", "The Salt Stair");
    assert_eq!(shown(&mut story, &mira, "want"), "to find her brother");
    assert_eq!(shown(&mut story, &mira, "role"), "protagonist");
    assert_eq!(shown(&mut story, &mira, "agency"), "7");
    assert_eq!(shown(&mut story, &mira, "honesty"), "9");
    assert_eq!(shown(&mut story, &stair, "mood"), "grey, and listening");
    assert_eq!(shown(&mut story, &stair, "danger"), "6");
    // What format 2 added is there too: the story's own object, named for
    // the file, and a character starts static.
    let world = story.world().unwrap();
    assert_eq!(world.story().map(|it| world.name(&it.id)), Some("carried"));
    assert_eq!(shown(&mut story, &mira, "over_time"), "static");
    // And what format 3 added: a scene can say which model writes it.
    assert!(
        world
            .field_by_key(&world.kind_by_key("scene").unwrap().id, "model")
            .is_some()
    );
    // And format 4: the sheet of the book's publishing details.
    has_its_publishing_sheet(&mut story);

    // The history came too. The last change made on the other machine had
    // been undone there, and redo still brings it back here...
    assert_eq!(shown(&mut story, &mira, "warmth"), "");
    assert_eq!(story.redo().unwrap().unwrap().text, "warmth on Mira Castellan");
    assert_eq!(shown(&mut story, &mira, "warmth"), "3");
    // ...and undo walks back through the changes before it.
    story.undo().unwrap();
    assert_eq!(story.undo().unwrap().unwrap().text, "danger on The Salt Stair");
    assert_eq!(shown(&mut story, &stair, "danger"), "");

    story.close().unwrap();
    assert_eq!(folder.names(), ["carried.format-1.storypnt", "carried.storypnt"]);
    // The copy is the story as it was, still format 1; the story is format 4
    // and opens again without another upgrade.
    assert_eq!(format_of(&folder.file("carried.format-1.storypnt")), 1);
    assert_eq!(format_of(&path), 9);
    let mut again = Story::open(&path).unwrap();
    assert_eq!(again.take_notice(), None);
    again.close().unwrap();
    assert_eq!(folder.names().len(), 2);
}

#[test]
fn a_format_2_story_is_upgraded_with_its_old_self_kept_and_nothing_lost() {
    let folder = Folder::new();
    let path = folder.file("carried.storypnt");
    std::fs::copy(FORMAT_2, &path).unwrap();
    let mut story = Story::open(&path).unwrap();
    assert_eq!(
        story.take_notice().as_deref(),
        Some("upgraded to story format 9; the file as it was is kept as carried.format-2.storypnt")
    );

    // What format 3 added: a scene can say which model writes it, and a
    // step of a run can end stopped part way through its answer.
    let world = story.world().unwrap();
    assert!(
        world
            .field_by_key(&world.kind_by_key("scene").unwrap().id, "model")
            .is_some()
    );
    let run = story
        .start_run(&NewRun {
            model: "local",
            model_id: "",
            actor: "",
            scope: "book",
            limit_tokens: 1_000,
            limit_cost: 0,
            estimate: 0,
            steps: &[("draft", "a scene", "local")],
        })
        .unwrap();
    let stopped = StepEnd {
        state: "stopped",
        tokens_in: 10,
        tokens_out: 5,
        cost: 0,
        version: None,
        note: "you stopped it",
    };
    story.end_step(run.seq, 1, &stopped).unwrap();
    assert_eq!(story.run_steps(run.seq).unwrap()[0].state, "stopped");

    has_its_publishing_sheet(&mut story);
    holds_what_the_fixture_made(&mut story);
    story.close().unwrap();
    assert_eq!(folder.names(), ["carried.format-2.storypnt", "carried.storypnt"]);
    assert_eq!(format_of(&folder.file("carried.format-2.storypnt")), 2);
    assert_eq!(format_of(&path), 9);
}

#[test]
fn a_format_3_story_is_upgraded_with_its_old_self_kept_and_nothing_lost() {
    let folder = Folder::new();
    let path = folder.file("carried.storypnt");
    std::fs::copy(FORMAT_3, &path).unwrap();
    let mut story = Story::open(&path).unwrap();
    assert_eq!(
        story.take_notice().as_deref(),
        Some("upgraded to story format 9; the file as it was is kept as carried.format-3.storypnt")
    );
    has_its_publishing_sheet(&mut story);
    holds_what_format_3_made(&mut story);
    holds_what_the_fixture_made(&mut story);
    story.close().unwrap();
    assert_eq!(folder.names(), ["carried.format-3.storypnt", "carried.storypnt"]);
    assert_eq!(format_of(&folder.file("carried.format-3.storypnt")), 3);
    assert_eq!(format_of(&path), 9);
}

/// The sheet format 4 adds, with nothing set on it but what a new one
/// starts with.
fn has_its_publishing_sheet(story: &mut Story) {
    let world = story.world().unwrap();
    let kind = world.kind_by_key("publishing").unwrap();
    assert!(kind.single);
    let entries = world.entries(&kind.id);
    assert_eq!(entries.len(), 1);
    let sheet = entries[0].id.clone();
    assert_eq!(shown(story, &sheet, "name"), "");
    assert_eq!(shown(story, &sheet, "isbn_ebook"), "");
}

#[test]
fn a_story_made_on_another_machine_opens_here_with_nothing_lost() {
    let folder = Folder::new();
    let path = folder.file("carried.storypnt");
    std::fs::copy(FORMAT_4, &path).unwrap();
    let mut story = Story::open(&path).unwrap();
    // Format 4 gains only the character's alive field. (D-040)
    assert_eq!(
        story.take_notice().as_deref(),
        Some("upgraded to story format 9; the file as it was is kept as carried.format-4.storypnt")
    );

    // The book's publishing details.
    let world = story.world().unwrap();
    let sheet = world.entries(&world.kind_by_key("publishing").unwrap().id)[0]
        .id
        .clone();
    assert_eq!(shown(&mut story, &sheet, "name"), "Ana Ruiz");
    assert_eq!(shown(&mut story, &sheet, "isbn_ebook"), "978-1-4028-9462-6");
    assert_eq!(shown(&mut story, &sheet, "content_notes"), "at the back");

    holds_what_format_3_made(&mut story);
    holds_what_the_fixture_made(&mut story);
    story.close().unwrap();
    assert_eq!(folder.names(), ["carried.format-4.storypnt", "carried.storypnt"]);
}

/// What format 3 added, as the fixtures from format 3 on hold it.
fn holds_what_format_3_made(story: &mut Story) {
    // A run stopped part way, and a scene that names its model.
    let runs = story.runs().unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!((runs[0].state.as_str(), runs[0].tokens_in), ("stopped", 2_400));
    let steps = story.run_steps(runs[0].seq).unwrap();
    let states: Vec<&str> = steps.iter().map(|step| step.state.as_str()).collect();
    assert_eq!(states, ["done", "stopped"]);
    let world = story.world().unwrap();
    let scene = world.entries(&world.kind_by_key("scene").unwrap().id)[0].id.clone();
    assert_eq!(shown(story, &scene, "model"), "local");
}

/// What `make_the_fixture` made, from format 2 on: a cast, a relationship,
/// a plot, prose in versions, a draft, state versions and a history with a
/// branch. Last of all it goes to that branch.
fn holds_what_the_fixture_made(story: &mut Story) {
    let mira = object(story, "character", "Mira Castellan");
    let oswin = object(story, "character", "Oswin Hale");
    assert_eq!(shown(story, &mira, "want"), "to find her brother");
    assert_eq!(shown(story, &mira, "over_time"), "dynamic");
    assert_eq!(shown(story, &mira, "warmth"), "3");

    // A relationship, held each way.
    let world = story.world().unwrap();
    let pair = world.relationships_of(&mira)[0].clone();
    assert_eq!(world.relationships_of(&oswin), std::slice::from_ref(&pair));
    assert_eq!(shown_on(story, &pair, "trust", Side::AB), "2");
    assert_eq!(shown_on(story, &pair, "trust", Side::BA), "8");

    // The plot: two chapters, three events, an impact that moves a field.
    let world = story.world().unwrap();
    let told: Vec<&str> = plot::telling(&world).iter().map(|id| world.name(id)).collect();
    assert_eq!(
        told,
        [
            "The stair gives way",
            "Oswin lies about the letter",
            "Mira finds the letter"
        ]
    );
    let lie = object(story, "event", "Oswin lies about the letter");
    let found = object(story, "event", "Mira finds the letter");
    let warmth = field(story, &mira, "warmth");
    let world = story.world().unwrap();
    let told = plot::telling(&world);
    let before = plot::standing(&world, &mira, &lie, &told);
    let after = plot::standing(&world, &mira, &found, &told);
    assert_eq!(before[&(warmth.clone(), Side::Both)].value, Some(Value::Number(3)));
    assert_eq!(after[&(warmth.clone(), Side::Both)].value, Some(Value::Number(1)));
    assert_eq!(after[&(warmth, Side::Both)].moved_by, Some(found.clone()));
    // Who knows what.
    let knowing = plot::knowing(&world, &found, &told);
    assert_eq!(knowing.reader.len(), 1);
    assert_eq!(world.name(&knowing.reader[0]), "Oswin burned the first letter");

    // Prose, in versions, and a draft of the book.
    let (version, text) = story.prose(&found).unwrap().unwrap();
    assert_eq!(version.number, 2);
    assert_eq!(version.writer, AUTHOR);
    assert!(text.starts_with("The letter was in the drawer"));
    assert_eq!(story.drafts().unwrap().len(), 1);
    // State versions: the newest is 2, and something has changed since.
    assert_eq!(story.state_versions().unwrap().len(), 2);
    assert_eq!(story.state_name().unwrap().as_deref(), Some("state 2+"));
    // The history is a tree: an undone change was left on a branch of its
    // own, and is still there to go back to.
    let branches = story.branches().unwrap();
    assert_eq!(branches.len(), 2);
    let other = branches.iter().find(|branch| !branch.current).unwrap();
    assert_eq!(other.end.label, "want on Mira Castellan");
    story.go_to_change(other.end.seq).unwrap();
    assert_eq!(shown(story, &mira, "want"), "to go home");
}

/// Makes the format 4 fixture. Run once, by hand, on purpose:
///
///     cargo test --test fixture -- --ignored
///
/// It will not replace the file: a fixture remade by today's code proves
/// nothing about a file written by yesterday's.
#[test]
#[ignore = "makes the fixture file; run by hand when a new format needs one"]
fn make_the_fixture() {
    let mut story = Story::create(Path::new(FORMAT_4)).unwrap();
    let world = story.world().unwrap();
    let kind = |key: &str| world.kind_by_key(key).unwrap().id.clone();
    let set = |story: &mut Story, object: &Id, key: &str, text: &str| {
        let field = field(story, object, key);
        story.set_text(object, &field, Side::Both, text).unwrap();
    };

    let mira = story.add_object(&kind("character"), "Mira Castellan").unwrap();
    let oswin = story.add_object(&kind("character"), "Oswin Hale").unwrap();
    // An undone change, then another: the first is left on a branch.
    set(&mut story, &mira, "want", "to go home");
    story.undo().unwrap();
    set(&mut story, &mira, "want", "to find her brother");
    set(&mut story, &mira, "over_time", "dynamic");
    set(&mut story, &mira, "warmth", "3");
    story.make_state_version("the cast").unwrap();

    let pair = story.add_relationship(&mira, &oswin).unwrap();
    let trust = field(&mut story, &pair, "trust");
    story.set_text(&pair, &trust, Side::AB, "2").unwrap();
    story.set_text(&pair, &trust, Side::BA, "8").unwrap();

    let one = story.add_object(&kind("chapter"), "The Stair").unwrap();
    let two = story.add_object(&kind("chapter"), "Letters").unwrap();
    let fall = story.add_event_near(None, true, "The stair gives way").unwrap();
    set(&mut story, &fall, "chapter", "The Stair");
    let lie = story
        .add_event_near(Some(&fall), true, "Oswin lies about the letter")
        .unwrap();
    let found = story.add_event_near(Some(&lie), true, "Mira finds the letter").unwrap();
    for event in [&lie, &found] {
        let chapter = field(&mut story, event, "chapter");
        story
            .set_value(event, &chapter, Side::Both, Some(Value::Text(two.0.clone())))
            .unwrap();
    }
    let _ = one;
    let impact = story
        .add_joined("impact", &[("event", &found), ("target", &mira)])
        .unwrap();
    set(&mut story, &impact, "amount", "-2");
    let warmth = field(&mut story, &mira, "warmth");
    let on = field(&mut story, &impact, "field");
    story
        .set_value(&impact, &on, Side::Both, Some(Value::Text(warmth.0.clone())))
        .unwrap();
    set(&mut story, &impact, "change", "-2");

    let fact = story
        .add_object(&kind("fact"), "Oswin burned the first letter")
        .unwrap();
    let known = story.add_joined("knowledge", &[("fact", &fact)]).unwrap();
    set(&mut story, &known, "reader", "yes");
    set(&mut story, &known, "since", "Oswin lies about the letter");

    story
        .save_prose(&found, "The letter was in the drawer, under the bills.", AUTHOR, "")
        .unwrap();
    story
        .save_prose(
            &found,
            "The letter was in the drawer, under the bills, folded twice.",
            AUTHOR,
            "",
        )
        .unwrap();
    story.make_draft("first look").unwrap();
    story.make_state_version("the plot").unwrap();
    set(&mut story, &oswin, "fear", "being found out");

    // Format 3: a scene that names its model, and a run stopped part way.
    let scene = story.world().unwrap().entries(&kind("scene"))[0].id.clone();
    set(&mut story, &scene, "model", "local");
    let run = story
        .start_run(&NewRun {
            model: "local",
            model_id: "",
            actor: "",
            scope: "book",
            limit_tokens: 20_000,
            limit_cost: 0,
            estimate: 0,
            steps: &[("draft", fall.as_str(), "local"), ("draft", lie.as_str(), "local")],
        })
        .unwrap();
    let ended = |state, tokens_out, note| StepEnd {
        state,
        tokens_in: 1_200,
        tokens_out,
        cost: 0,
        version: None,
        note,
    };
    story.end_step(run.seq, 1, &ended("done", 300, "120 words")).unwrap();
    story
        .end_step(run.seq, 2, &ended("stopped", 80, "you stopped it"))
        .unwrap();
    story.set_run_state(run.seq, "stopped", "you stopped it").unwrap();

    // Format 4: the book's publishing details.
    let world = story.world().unwrap();
    let sheet = world.entries(&kind("publishing"))[0].id.clone();
    set(&mut story, &sheet, "name", "Ana Ruiz");
    set(&mut story, &sheet, "isbn_ebook", "978-1-4028-9462-6");
    set(&mut story, &sheet, "content_notes", "at the back");
    story.close().unwrap();
}

/// A copy of the format 3 fixture in which the author had made a kind of
/// their own labelled Publishing, as `add_kind` made it then (its key is
/// `publishing`), with two entries; `deleted` says whether they then took
/// the kind away again.
fn format_3_with_a_publishing_kind_of_the_authors(folder: &Folder, deleted: bool) -> std::path::PathBuf {
    let path = folder.file("carried.storypnt");
    std::fs::copy(FORMAT_3, &path).unwrap();
    let conn = Connection::open(&path).unwrap();
    conn.execute(
        "INSERT INTO kind (id, key, label, plural, position, built_in, deleted)
           VALUES ('a1a1a1a1a1a1a1a1', 'publishing', 'Publishing', 'Publishing', 19, 0, ?1)",
        [deleted],
    )
    .unwrap();
    conn.execute_batch(
        "INSERT INTO field (id, kind_id, key, label, hint, type, is_name, position, built_in)
           VALUES ('b2b2b2b2b2b2b2b2', 'a1a1a1a1a1a1a1a1', 'name', 'name', 'what the story calls it', 'line', 1, 1, 0);
         INSERT INTO object (id, kind_id, position, created)
           VALUES ('c3c3c3c3c3c3c3c3', 'a1a1a1a1a1a1a1a1', 1, 0),
                  ('d4d4d4d4d4d4d4d4', 'a1a1a1a1a1a1a1a1', 2, 0);
         INSERT INTO value (object_id, field_id, side, value)
           VALUES ('c3c3c3c3c3c3c3c3', 'b2b2b2b2b2b2b2b2', '', 'Harbour Press, sent 3 March, no reply'),
                  ('d4d4d4d4d4d4d4d4', 'b2b2b2b2b2b2b2b2', '', 'Tidewater Books, declined');",
    )
    .unwrap();
    drop(conn);
    path
}

/// A kind of the author's own labelled Publishing, made before
/// format 4, is not taken for the book's publishing sheet when the story
/// is upgraded: the name of one of its entries does not become the book's
/// author. (OUT-005, FILE-003)
#[test]
fn an_authors_own_publishing_kind_is_not_taken_for_the_books_sheet() {
    let folder = Folder::new();
    let path = format_3_with_a_publishing_kind_of_the_authors(&folder, false);
    let mut story = Story::open(&path).unwrap();
    assert!(story.take_notice().is_some(), "the story was not upgraded");
    let exported = story.export(storypnt::export::Format::Html, "carried", None).unwrap();
    let storypnt::tools::Files::One(html) = &exported.files else {
        panic!("one file of HTML was wanted")
    };
    let head: Vec<&str> = html.lines().filter(|line| line.contains("<meta")).collect();
    assert!(
        !html.contains("Harbour Press"),
        "an entry of the author's own kind is the book's author: {head:#?}"
    );
    has_its_publishing_sheet(&mut story);
}

/// A story whose author once made a kind labelled Publishing,
/// and took it away again, still has its publishing sheet after the
/// upgrade. (OUT-005, FILE-003)
#[test]
fn a_publishing_kind_the_author_took_away_does_not_hide_the_sheet() {
    let folder = Folder::new();
    let path = format_3_with_a_publishing_kind_of_the_authors(&folder, true);
    let mut story = Story::open(&path).unwrap();
    assert!(story.take_notice().is_some(), "the story was not upgraded");
    let world = story.world().unwrap();
    assert!(
        world.kind_by_key("publishing").is_some(),
        "the upgraded story has no publishing sheet"
    );
}

/// A format 5 story gains who decided each change, and a record of moves
/// through its history. Who decided a change before then is not known, so
/// it is the author: no agent takes back what the author may have
/// decided. (CLI-011, SAFE-002)
#[test]
fn a_format_5_story_is_upgraded_to_record_who_decided_and_each_move() {
    let folder = Folder::new();
    let path = folder.file("five.storypnt");
    let mut story = Story::create(&path).unwrap();
    let world = story.world().unwrap();
    let character = world.kind_by_key("character").unwrap().id.clone();
    story.act_as("mcp:claude-code");
    story.add_object(&character, "Mira").unwrap();
    story.close().unwrap();
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "DROP TABLE move;
             ALTER TABLE change DROP COLUMN decided;
             ALTER TABLE proposal DROP COLUMN actor;
             ALTER TABLE proposal DROP COLUMN model;
             ALTER TABLE proposal DROP COLUMN profile;
             ALTER TABLE proposal DROP COLUMN scene;
             ALTER TABLE run_step DROP COLUMN batch;
             PRAGMA user_version = 5;",
        )
        .unwrap();
    }

    let mut story = Story::open(&path).unwrap();
    assert_eq!(
        story.take_notice().as_deref(),
        Some("upgraded to story format 9; the file as it was is kept as five.format-5.storypnt")
    );
    assert_eq!(format_of(&path), 9);
    let head = story.head().unwrap();
    let change = story.history_change(head).unwrap().unwrap();
    assert_eq!(
        (change.who.as_str(), change.decided.as_str()),
        ("mcp:claude-code", "author")
    );
    assert!(story.moves().unwrap().is_empty());
    story.undo().unwrap();
    let moves = story.moves().unwrap();
    assert_eq!((moves.len(), moves[0].left, moves[0].reached), (1, head, change.parent));
    // Format 8: a run's step can keep the batch it went in. (MODEL-011)
    let conn = Connection::open(&path).unwrap();
    let has: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('run_step') WHERE name = 'batch'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(has, 1);
}

/// Before the command line told the person at a terminal from a script,
/// all it did was kept under one name, and its prose as an agent's. A
/// story from then, at format 8 or before, is upgraded to take that as the
/// author's: its prose is the author's and the changes it made are the
/// author's decisions, so no agent may take them back. (SAFE-002, SAFE-020)
#[test]
fn what_the_command_line_did_before_it_told_a_script_apart_is_the_authors() {
    let folder = Folder::new();
    let path = folder.file("eight.storypnt");
    let mut story = Story::create(&path).unwrap();
    story.act_as("storypnt cli");
    let scene = story.add_event_near(None, true, "The stair gives way").unwrap();
    story
        .save_prose(&scene, "The stair gave way under her.", AUTHOR, "")
        .unwrap();
    story.close().unwrap();
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "UPDATE version SET writer = 'agent', name = 'storypnt cli', actor = 'storypnt cli';
             UPDATE change SET decided = 'storypnt cli' WHERE who = 'storypnt cli';
             PRAGMA user_version = 8;",
        )
        .unwrap();
    }

    let mut story = Story::open(&path).unwrap();
    assert_eq!(
        story.take_notice().as_deref(),
        Some("upgraded to story format 9; the file as it was is kept as eight.format-8.storypnt")
    );
    let versions = story.versions().unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].writer, "author");
    let _ = scene;
    let head = story.head().unwrap();
    let change = story.history_change(head).unwrap().unwrap();
    assert_eq!(
        (change.who.as_str(), change.decided.as_str()),
        ("storypnt cli", "author")
    );
}

/// Check the complete original rows and edit history in addition to the interactive upgrade checks.
#[test]
fn the_upgrade_keeps_every_row_of_format_1() {
    let folder = Folder::new();
    let path = folder.file("carried.storypnt");
    std::fs::copy(FORMAT_1, &path).unwrap();
    let rows = |conn: &Connection, sql: &str| -> Vec<String> {
        let mut statement = conn.prepare(sql).unwrap();
        let mut found: Vec<String> = statement
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        found.sort();
        found
    };
    let queries = [
        "SELECT id || '|' || key || '|' || label || '|' || plural FROM kind",
        "SELECT id || '|' || kind_id || '|' || key || '|' || label || '|' || hint || '|' || type || '|' || \
         COALESCE(low, '') || '|' || COALESCE(high, '') || '|' || COALESCE(step, '') FROM field",
        "SELECT field_id || '|' || low || '|' || high || '|' || words FROM band",
        "SELECT id || '|' || field_id || '|' || label FROM choice",
        "SELECT id || '|' || kind_id || '|' || position || '|' || created || '|' || deleted FROM object",
        "SELECT object_id || '|' || field_id || '|' || typeof(value) || '|' || value FROM value",
        "SELECT value FROM meta WHERE key = 'story_id'",
    ];
    let before: Vec<Vec<String>> = {
        let conn = Connection::open(&path).unwrap();
        queries.iter().map(|sql| rows(&conn, sql)).collect()
    };
    let old_changes = {
        let conn = Connection::open(&path).unwrap();
        rows(
            &conn,
            "SELECT seq || '|' || id || '|' || at || '|' || who || '|' || what || '|' || object_id || '|' || \
             COALESCE(field_id, '') || '|' || COALESCE(quote(before), '') || '|' || COALESCE(quote(after), '') FROM change",
        )
    };
    Story::open(&path).unwrap().close().unwrap();
    let conn = Connection::open(&path).unwrap();
    for (sql, old) in queries.iter().zip(&before) {
        let new = rows(&conn, sql);
        let lost: Vec<&String> = old.iter().filter(|row| !new.contains(row)).collect();
        assert!(lost.is_empty(), "{sql}: lost {lost:?}");
    }
    let new_changes = rows(
        &conn,
        "SELECT change.seq || '|' || change.id || '|' || change.at || '|' || change.who || '|' || edit.what || '|' || \
         edit.object_id || '|' || COALESCE(edit.field_id, '') || '|' || COALESCE(quote(edit.before), '') || '|' || \
         COALESCE(quote(edit.after), '') FROM change JOIN edit ON edit.change_seq = change.seq",
    );
    assert_eq!(old_changes, new_changes);
}

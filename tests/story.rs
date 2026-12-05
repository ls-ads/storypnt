//! The story file and the operations on it, tested through `Story`, the way
//! every face of the program uses it. Where a test needs to see the file as
//! another program would, it opens it with plain SQLite.

mod common;

use std::path::Path;

use common::{Folder, MARKER};
use rusqlite::{Connection, OpenFlags};
use storypnt::model::{Id, Kind, Shape, Value};
use storypnt::store::FORMAT;
use storypnt::tools::Story;

fn kind(story: &Story, key: &str) -> Kind {
    let kinds = story.kinds().unwrap();
    kinds.into_iter().find(|kind| kind.key == key).expect("a built-in kind")
}

fn field(story: &Story, object: &Id, key: &str) -> Id {
    let sheet = story.sheet(object).unwrap().expect("the object's sheet");
    let row = sheet.rows.into_iter().find(|row| row.field.key == key);
    row.expect("a field with that key").field.id
}

/// What `object` holds for the field `key`, as a person would read it.
fn shown(story: &Story, object: &Id, key: &str) -> String {
    let sheet = story.sheet(object).unwrap().expect("the object's sheet");
    let row = sheet.rows.iter().find(|row| row.field.key == key);
    row.expect("a field with that key").text()
}

fn names(story: &Story, kind_key: &str) -> Vec<String> {
    let entries = story.entries(&kind(story, kind_key).id).unwrap();
    entries.into_iter().map(|entry| entry.name).collect()
}

/// A story with one character in it.
fn story_with_mira(folder: &Folder) -> (Story, Id) {
    let mut story = Story::create(&folder.file("s.storypnt")).unwrap();
    let character = kind(&story, "character").id;
    let mira = story.add_object(&character, "Mira Castellan").unwrap();
    (story, mira)
}

/// The file as any other program would open it: plain SQLite, read-only.
fn raw(path: &Path) -> Connection {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap()
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

// ---- a new story ----

#[test]
fn a_new_story_has_characters_and_places_and_nothing_in_them() {
    let folder = Folder::new();
    let story = Story::create(&folder.file("s.storypnt")).unwrap();
    let kinds: Vec<String> = story.kinds().unwrap().into_iter().map(|kind| kind.plural).collect();
    assert_eq!(kinds, ["Characters", "Places"]);
    assert!(names(&story, "character").is_empty());
    assert!(names(&story, "place").is_empty());
}

#[test]
fn new_never_replaces_a_file_that_is_there() {
    let folder = Folder::new();
    let path = folder.file("s.storypnt");
    std::fs::write(&path, b"someone's notes").unwrap();
    let error = Story::create(&path).err().expect("create must refuse");
    assert!(error.contains("already exists"), "{error}");
    assert_eq!(std::fs::read(&path).unwrap(), b"someone's notes");
}

// ---- objects and values (WORLD-001, WORLD-002) ----

#[test]
fn added_objects_are_listed_under_their_kind_in_the_order_added() {
    let folder = Folder::new();
    let (mut story, _) = story_with_mira(&folder);
    let character = kind(&story, "character").id;
    let place = kind(&story, "place").id;
    story.add_object(&character, "Oswin Hale").unwrap();
    story.add_object(&place, "The Salt Stair").unwrap();
    assert_eq!(names(&story, "character"), ["Mira Castellan", "Oswin Hale"]);
    assert_eq!(names(&story, "place"), ["The Salt Stair"]);
}

#[test]
fn a_sheet_lists_every_field_of_the_kind_and_starts_unset() {
    let folder = Folder::new();
    let (story, mira) = story_with_mira(&folder);
    let sheet = story.sheet(&mira).unwrap().unwrap();
    assert_eq!(sheet.name, "Mira Castellan");
    assert_eq!(sheet.kind.key, "character");
    assert!(sheet.rows[0].field.is_name);
    assert!(sheet.rows.iter().any(|row| matches!(row.field.shape, Shape::Line)));
    assert!(sheet.rows.iter().any(|row| matches!(row.field.shape, Shape::Dial(_))));
    assert!(sheet.rows.iter().any(|row| matches!(row.field.shape, Shape::Choice(_))));
    // Only the name has been said so far.
    assert_eq!(sheet.rows.iter().filter(|row| row.value.is_some()).count(), 1);
}

#[test]
fn each_sort_of_field_is_set_and_read_back() {
    let folder = Folder::new();
    let (mut story, mira) = story_with_mira(&folder);
    let want = field(&story, &mira, "want");
    let agency = field(&story, &mira, "agency");
    let role = field(&story, &mira, "role");

    assert!(story.set_text(&mira, &want, "to find her brother").unwrap());
    assert!(story.set_value(&mira, &agency, Some(Value::Number(7))).unwrap());
    assert!(story.set_text(&mira, &role, "Protagonist").unwrap());

    assert_eq!(shown(&story, &mira, "want"), "to find her brother");
    assert_eq!(shown(&story, &mira, "agency"), "7");
    assert_eq!(shown(&story, &mira, "role"), "protagonist");
}

#[test]
fn a_dial_carries_words_for_every_value_it_can_hold() {
    let folder = Folder::new();
    let (story, mira) = story_with_mira(&folder);
    let sheet = story.sheet(&mira).unwrap().unwrap();
    let dials = sheet.rows.iter().filter_map(|row| match &row.field.shape {
        Shape::Dial(dial) => Some((&row.field.key, dial)),
        _ => None,
    });
    for (key, dial) in dials {
        for value in dial.low..=dial.high {
            assert!(!dial.words(value).is_empty(), "{key} has no words for {value}");
        }
    }
}

#[test]
fn a_line_is_kept_to_one_line_and_an_empty_line_clears_the_field() {
    let folder = Folder::new();
    let (mut story, mira) = story_with_mira(&folder);
    let want = field(&story, &mira, "want");
    story.set_text(&mira, &want, "  a way\nout\tof here  ").unwrap();
    assert_eq!(shown(&story, &mira, "want"), "a way out of here");
    story.set_text(&mira, &want, "   ").unwrap();
    let sheet = story.sheet(&mira).unwrap().unwrap();
    let row = sheet.rows.iter().find(|row| row.field.key == "want").unwrap();
    assert_eq!(row.value, None);
}

#[test]
fn a_value_the_field_cannot_hold_is_refused_and_nothing_changes() {
    let folder = Folder::new();
    let path = folder.file("s.storypnt");
    let (mut story, mira) = story_with_mira(&folder);
    let agency = field(&story, &mira, "agency");
    let role = field(&story, &mira, "role");
    let name = field(&story, &mira, "name");
    let before = count(&raw(&path), "SELECT count(*) FROM change");

    assert!(story.set_value(&mira, &agency, Some(Value::Number(11))).is_err());
    assert!(story.set_value(&mira, &agency, Some(Value::Number(-1))).is_err());
    assert!(story.set_text(&mira, &agency, "very").is_err());
    assert!(story.set_value(&mira, &agency, Some(Value::Text("7".into()))).is_err());
    assert!(story.set_text(&mira, &role, "villainess").is_err());
    assert!(
        story
            .set_value(&mira, &role, Some(Value::Text("not-an-option".into())))
            .is_err()
    );
    assert!(story.set_text(&mira, &name, "").is_err());
    // A field of another kind does not belong to a character.
    let place = kind(&story, "place").id;
    let stair = story.add_object(&place, "The Salt Stair").unwrap();
    let danger = field(&story, &stair, "danger");
    assert!(story.set_value(&mira, &danger, Some(Value::Number(3))).is_err());

    assert_eq!(shown(&story, &mira, "agency"), "");
    assert_eq!(shown(&story, &mira, "name"), "Mira Castellan");
    // Only adding the place was recorded.
    assert_eq!(count(&raw(&path), "SELECT count(*) FROM change"), before + 1);
}

#[test]
fn an_object_needs_a_name() {
    let folder = Folder::new();
    let mut story = Story::create(&folder.file("s.storypnt")).unwrap();
    let character = kind(&story, "character").id;
    assert!(story.add_object(&character, "   ").is_err());
    assert!(names(&story, "character").is_empty());
}

#[test]
fn a_dial_steps_from_the_bottom_when_unset_and_stops_at_its_ends() {
    let folder = Folder::new();
    let (mut story, mira) = story_with_mira(&folder);
    let warmth = field(&story, &mira, "warmth");

    assert!(story.step_dial(&mira, &warmth, 3).unwrap());
    assert_eq!(shown(&story, &mira, "warmth"), "3");
    assert!(story.step_dial(&mira, &warmth, 50).unwrap());
    assert_eq!(shown(&story, &mira, "warmth"), "10");
    // Already at the top: nothing changes, and nothing is recorded.
    assert!(!story.step_dial(&mira, &warmth, 1).unwrap());
    assert!(story.step_dial(&mira, &warmth, -4).unwrap());
    assert_eq!(shown(&story, &mira, "warmth"), "6");

    let want = field(&story, &mira, "want");
    assert!(story.step_dial(&mira, &want, 1).is_err());
}

// ---- the change log (SAFE-001, WORLD-006) ----

#[test]
fn each_change_is_one_entry_in_the_log_and_a_change_to_nothing_is_none() {
    let folder = Folder::new();
    let path = folder.file("s.storypnt");
    let (mut story, mira) = story_with_mira(&folder);
    let entries = |path: &Path| count(&raw(path), "SELECT count(*) FROM change");
    assert_eq!(entries(&path), 1);

    let want = field(&story, &mira, "want");
    let agency = field(&story, &mira, "agency");
    story.set_text(&mira, &want, "to be left alone").unwrap();
    assert_eq!(entries(&path), 2);
    // Many steps in one call are still one change, and one undo.
    story.step_dial(&mira, &agency, 6).unwrap();
    assert_eq!(entries(&path), 3);
    // Saying the same thing again changes nothing, so records nothing.
    assert!(!story.set_text(&mira, &want, "to be left alone").unwrap());
    assert_eq!(entries(&path), 3);
    story.delete_object(&mira).unwrap();
    assert_eq!(entries(&path), 4);
}

#[test]
fn undo_takes_changes_back_newest_first_and_redo_returns_them() {
    let folder = Folder::new();
    let (mut story, mira) = story_with_mira(&folder);
    let want = field(&story, &mira, "want");
    let agency = field(&story, &mira, "agency");
    story.set_text(&mira, &want, "first").unwrap();
    story.set_text(&mira, &want, "second").unwrap();
    story.step_dial(&mira, &agency, 4).unwrap();

    let receipt = story.undo().unwrap().unwrap();
    assert_eq!(receipt.text, "agency on Mira Castellan");
    assert_eq!(receipt.object, mira);
    assert_eq!(receipt.field, Some(agency));
    assert_eq!(shown(&story, &mira, "agency"), "");

    story.undo().unwrap();
    assert_eq!(shown(&story, &mira, "want"), "first");
    story.undo().unwrap();
    assert_eq!(shown(&story, &mira, "want"), "");

    story.redo().unwrap();
    assert_eq!(shown(&story, &mira, "want"), "first");
    story.redo().unwrap();
    story.redo().unwrap();
    assert_eq!(shown(&story, &mira, "want"), "second");
    assert_eq!(shown(&story, &mira, "agency"), "4");
    assert_eq!(story.redo().unwrap(), None);
}

#[test]
fn undoing_everything_empties_the_story_and_then_there_is_nothing_to_undo() {
    let folder = Folder::new();
    let (mut story, mira) = story_with_mira(&folder);
    let receipt = story.undo().unwrap().unwrap();
    assert_eq!(receipt.text, "add character Mira Castellan");
    assert!(names(&story, "character").is_empty());
    assert_eq!(story.sheet(&mira).unwrap(), None);
    assert_eq!(story.undo().unwrap(), None);

    story.redo().unwrap();
    assert_eq!(names(&story, "character"), ["Mira Castellan"]);
}

#[test]
fn a_deleted_object_comes_back_whole() {
    let folder = Folder::new();
    let (mut story, mira) = story_with_mira(&folder);
    let want = field(&story, &mira, "want");
    story.set_text(&mira, &want, "to go home").unwrap();

    story.delete_object(&mira).unwrap();
    assert!(names(&story, "character").is_empty());
    assert_eq!(story.sheet(&mira).unwrap(), None);
    // What is deleted cannot be changed or deleted again.
    assert!(story.set_text(&mira, &want, "anything").is_err());
    assert!(story.delete_object(&mira).is_err());

    let receipt = story.undo().unwrap().unwrap();
    assert_eq!(receipt.text, "delete character Mira Castellan");
    assert_eq!(names(&story, "character"), ["Mira Castellan"]);
    assert_eq!(shown(&story, &mira, "want"), "to go home");
}

#[test]
fn a_new_change_after_an_undo_puts_the_undone_one_out_of_redos_reach() {
    let folder = Folder::new();
    let path = folder.file("s.storypnt");
    let (mut story, mira) = story_with_mira(&folder);
    let want = field(&story, &mira, "want");
    story.set_text(&mira, &want, "the old plan").unwrap();
    story.undo().unwrap();
    story.set_text(&mira, &want, "the new plan").unwrap();

    assert_eq!(story.redo().unwrap(), None);
    assert_eq!(shown(&story, &mira, "want"), "the new plan");
    // Undoing the new change must not make the old, abandoned one redoable.
    story.undo().unwrap();
    story.redo().unwrap();
    assert_eq!(shown(&story, &mira, "want"), "the new plan");
    // The abandoned change is still in the history: nothing is thrown away.
    let states: Vec<String> = raw(&path)
        .prepare("SELECT state FROM change ORDER BY seq")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(states, ["applied", "discarded", "applied"]);
}

#[test]
fn undo_and_redo_still_work_after_closing_and_reopening() {
    let folder = Folder::new();
    let path = folder.file("s.storypnt");
    let (mut story, mira) = story_with_mira(&folder);
    let want = field(&story, &mira, "want");
    let agency = field(&story, &mira, "agency");
    story.set_text(&mira, &want, "to find her brother").unwrap();
    story.step_dial(&mira, &agency, 8).unwrap();
    story.undo().unwrap();
    story.close().unwrap();

    let mut story = Story::open(&path).unwrap();
    assert_eq!(shown(&story, &mira, "want"), "to find her brother");
    assert_eq!(shown(&story, &mira, "agency"), "");
    // The redo left pending by the last session is still there...
    story.redo().unwrap();
    assert_eq!(shown(&story, &mira, "agency"), "8");
    // ...and so is every earlier change, all the way back to nothing.
    story.undo().unwrap();
    story.undo().unwrap();
    story.undo().unwrap();
    assert!(names(&story, "character").is_empty());
}

// ---- the file itself (FILE-001..006) ----

#[test]
fn closing_leaves_exactly_one_file() {
    let folder = Folder::new();
    let (mut story, mira) = story_with_mira(&folder);
    let want = field(&story, &mira, "want");
    story.set_text(&mira, &want, "to be found").unwrap();
    // While a story is open, its changes go through a log kept beside it.
    assert!(folder.names().contains(&"s.storypnt-wal".to_string()));
    story.close().unwrap();
    assert_eq!(folder.names(), ["s.storypnt"]);

    // Opening and leaving without a proper close must not leave more either.
    let story = Story::open(&folder.file("s.storypnt")).unwrap();
    drop(story);
    assert_eq!(folder.names(), ["s.storypnt"]);
}

#[test]
fn a_story_whose_program_died_keeps_every_change_it_was_shown() {
    let folder = Folder::new();
    let (mut story, mira) = story_with_mira(&folder);
    let want = field(&story, &mira, "want");
    story.set_text(&mira, &want, "to be found").unwrap();

    // What a crash or a pulled plug leaves behind is the story and its log,
    // with nobody left to fold one into the other. Copying both while the
    // story is still open gives exactly that. (The log's index, the third
    // file, is rebuilt by whoever opens the story next.)
    let wreck = Folder::new();
    for name in ["s.storypnt", "s.storypnt-wal"] {
        std::fs::copy(folder.file(name), wreck.file(name)).unwrap();
    }

    let mut found = Story::open(&wreck.file("s.storypnt")).unwrap();
    assert_eq!(names(&found, "character"), ["Mira Castellan"]);
    assert_eq!(shown(&found, &mira, "want"), "to be found");
    // The history came through with it.
    found.undo().unwrap();
    assert_eq!(shown(&found, &mira, "want"), "");
    found.close().unwrap();
    assert_eq!(wreck.names(), ["s.storypnt"]);
}

/// Two connections in one process. Two processes on one story is FILE-005,
/// for when agents arrive.
#[test]
fn two_connections_can_share_one_story() {
    let folder = Folder::new();
    let (mut first, mira) = story_with_mira(&folder);
    let mut second = Story::open(&folder.file("s.storypnt")).unwrap();
    let want = field(&first, &mira, "want");
    let fear = field(&first, &mira, "fear");

    // What one writes the other reads, and both can write.
    first.set_text(&mira, &want, "to be found").unwrap();
    assert_eq!(shown(&second, &mira, "want"), "to be found");
    second.set_text(&mira, &fear, "the dark under the stair").unwrap();
    assert_eq!(shown(&first, &mira, "fear"), "the dark under the stair");

    // They share one history: undo takes back the newest change, whoever
    // made it.
    assert_eq!(first.undo().unwrap().unwrap().text, "fear on Mira Castellan");
    assert_eq!(shown(&second, &mira, "fear"), "");

    // The side files stay while either has the story open, and go with the
    // last one to close it.
    first.close().unwrap();
    assert!(folder.names().len() > 1);
    second.close().unwrap();
    assert_eq!(folder.names(), ["s.storypnt"]);
}

#[test]
fn a_copy_of_the_file_is_the_whole_story() {
    let folder = Folder::new();
    let (mut story, mira) = story_with_mira(&folder);
    let want = field(&story, &mira, "want");
    story.set_text(&mira, &want, "to be found").unwrap();
    story.close().unwrap();

    let elsewhere = Folder::new();
    let copy = elsewhere.file("copy.storypnt");
    std::fs::copy(folder.file("s.storypnt"), &copy).unwrap();
    let mut story = Story::open(&copy).unwrap();
    assert_eq!(shown(&story, &mira, "want"), "to be found");
    story.undo().unwrap();
    assert_eq!(shown(&story, &mira, "want"), "");
}

#[test]
fn the_file_says_what_it_is_and_which_format() {
    let folder = Folder::new();
    let path = folder.file("s.storypnt");
    Story::create(&path).unwrap().close().unwrap();
    let conn = raw(&path);
    // The four letters `spnt`.
    assert_eq!(count(&conn, "PRAGMA application_id"), 0x7370_6E74);
    assert_eq!(count(&conn, "PRAGMA user_version"), i64::from(FORMAT));
}

#[test]
fn a_story_from_a_newer_storypnt_is_refused_and_left_alone() {
    let folder = Folder::new();
    let path = folder.file("s.storypnt");
    Story::create(&path).unwrap().close().unwrap();
    let newer = FORMAT + 1;
    Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", newer)
        .unwrap();
    let before = std::fs::read(&path).unwrap();

    let error = Story::open(&path).err().expect("a newer format must be refused");
    assert!(error.contains("newer storypnt"), "{error}");
    assert!(error.contains(&newer.to_string()), "{error}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn what_is_not_a_story_is_refused_in_plain_words() {
    let folder = Folder::new();

    let missing = Story::open(&folder.file("nowhere.storypnt")).err().unwrap();
    assert!(missing.contains("there is no story at"), "{missing}");
    // Refusing to open must not create the file as a side effect.
    assert!(folder.names().is_empty());

    let a_folder = Story::open(folder.path()).err().unwrap();
    assert!(a_folder.contains("is a folder"), "{a_folder}");

    let notes = folder.file("notes.txt");
    std::fs::write(&notes, "Chapter one. It was raining.").unwrap();
    let text = Story::open(&notes).err().unwrap();
    assert!(text.contains("is not a storypnt story"), "{text}");

    let other = folder.file("other.db");
    Connection::open(&other)
        .unwrap()
        .execute_batch("CREATE TABLE t (x);")
        .unwrap();
    let database = Story::open(&other).err().unwrap();
    assert!(database.contains("is not a storypnt story"), "{database}");

    let empty = folder.file("empty.storypnt");
    std::fs::write(&empty, b"").unwrap();
    let nothing = Story::open(&empty).err().unwrap();
    assert!(nothing.contains("is not a storypnt story"), "{nothing}");
}

#[test]
fn a_story_another_program_has_locked_is_waited_for() {
    let folder = Folder::new();
    let path = folder.file("s.storypnt");
    Story::create(&path).unwrap().close().unwrap();

    // A connection in exclusive locking mode that has written keeps every
    // other reader out until it closes. This one lets go after a moment.
    let holder = Connection::open(&path).unwrap();
    holder
        .execute_batch(
            "PRAGMA locking_mode = EXCLUSIVE;
             BEGIN EXCLUSIVE; UPDATE meta SET value = value; COMMIT;",
        )
        .unwrap();
    let impatient = Connection::open(&path).unwrap();
    impatient.busy_timeout(std::time::Duration::ZERO).unwrap();
    let read = impatient.query_row("SELECT count(*) FROM kind", [], |row| row.get::<_, i64>(0));
    assert!(read.is_err(), "the lock should keep other readers out");
    drop(impatient);
    let released = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(holder);
    });

    // Opening waits its turn, and then the story opens as usual.
    let opened = Story::open(&path);
    released.join().unwrap();
    assert!(opened.is_ok(), "{:?}", opened.err());
}

#[test]
fn objects_of_a_kind_with_no_name_field_are_still_listed() {
    let folder = Folder::new();
    let path = folder.file("s.storypnt");
    let (story, _) = story_with_mira(&folder);
    story.close().unwrap();
    // storypnt cannot do this yet; the file allows it.
    Connection::open(&path)
        .unwrap()
        .execute_batch(
            "UPDATE field SET is_name = 0
             WHERE key = 'name' AND kind_id = (SELECT id FROM kind WHERE key = 'character')",
        )
        .unwrap();
    let story = Story::open(&path).unwrap();
    assert_eq!(names(&story, "character"), [""]);
}

#[test]
fn a_dial_whose_ends_were_edited_the_wrong_way_round_is_refused_not_a_crash() {
    let folder = Folder::new();
    let path = folder.file("s.storypnt");
    let (story, mira) = story_with_mira(&folder);
    story.close().unwrap();
    // The table's own checks forbid this, so they are switched off first,
    // as only a program set on breaking the file would.
    Connection::open(&path)
        .unwrap()
        .execute_batch(
            "PRAGMA ignore_check_constraints = ON;
             UPDATE field SET low = 10, high = 0 WHERE key = 'agency';",
        )
        .unwrap();

    let mut story = Story::open(&path).unwrap();
    let agency = field(&story, &mira, "agency");
    assert!(story.step_dial(&mira, &agency, 3).is_err());
    assert!(story.set_text(&mira, &agency, "5").is_err());
    assert_eq!(shown(&story, &mira, "agency"), "");
}

#[test]
fn nothing_in_the_file_says_where_or_by_whom_it_was_made() {
    let folder = Folder::new();
    let path = folder.file("s.storypnt");
    let (mut story, mira) = story_with_mira(&folder);
    let want = field(&story, &mira, "want");
    story.set_text(&mira, &want, "to find her brother").unwrap();
    story.undo().unwrap();
    story.close().unwrap();

    // The folder's name is a marker no story text contains, so finding it
    // anywhere in the bytes would mean a path had been written down.
    let bytes = std::fs::read(&path).unwrap();
    let found = bytes.windows(MARKER.len()).any(|window| window == MARKER.as_bytes());
    assert!(!found, "the file names the folder it was made in");

    // No cell of any table is the name of this user or this machine, and the
    // log says only that the author made each change.
    let conn = raw(&path);
    let who: Vec<String> = conn
        .prepare("SELECT DISTINCT who FROM change")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(who, ["author"]);
    let local: Vec<String> = ["USER", "USERNAME", "LOGNAME", "HOSTNAME", "COMPUTERNAME"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .filter(|value| !value.is_empty())
        .collect();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'table'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(tables.contains(&"change".to_string()));
    for table in tables {
        let mut statement = conn.prepare(&format!("SELECT * FROM \"{table}\"")).unwrap();
        let columns = statement.column_count();
        let mut rows = statement.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            for column in 0..columns {
                if let Ok(cell) = row.get::<_, String>(column) {
                    assert!(!local.contains(&cell), "{table} holds a local name");
                }
            }
        }
    }
}

#[test]
fn ids_are_random_so_two_stories_never_share_them() {
    let folder = Folder::new();
    let one = Story::create(&folder.file("one.storypnt")).unwrap();
    let two = Story::create(&folder.file("two.storypnt")).unwrap();
    let ids = |story: &Story| -> Vec<Id> { story.kinds().unwrap().into_iter().map(|kind| kind.id).collect() };
    for id in ids(&one) {
        assert_eq!(id.as_str().len(), 16);
        assert!(!ids(&two).contains(&id));
    }
    one.close().unwrap();
    two.close().unwrap();
    let story_id = |name: &str| -> String {
        raw(&folder.file(name))
            .query_row("SELECT value FROM meta WHERE key = 'story_id'", [], |row| row.get(0))
            .unwrap()
    };
    assert_ne!(story_id("one.storypnt"), story_id("two.storypnt"));
}

#[test]
fn another_program_can_read_a_dial_with_its_words_in_plain_sql() {
    let folder = Folder::new();
    let path = folder.file("s.storypnt");
    let (mut story, mira) = story_with_mira(&folder);
    let honesty = field(&story, &mira, "honesty");
    story.set_value(&mira, &honesty, Some(Value::Number(9))).unwrap();
    story.close().unwrap();

    let (label, value, words): (String, i64, String) = raw(&path)
        .query_row(
            "SELECT field.label, value.value, band.words
             FROM value
             JOIN field ON field.id = value.field_id
             JOIN band ON band.field_id = field.id AND value.value BETWEEN band.low AND band.high
             WHERE field.key = 'honesty'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!((label.as_str(), value), ("honesty", 9));
    assert!(!words.is_empty());
}

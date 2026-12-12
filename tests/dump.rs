//! A whole story written out as text, and made into a story file again
//! without losing anything. (FILE-009)

mod common;

use std::path::Path;

use common::Folder;
use rusqlite::Connection;
use rusqlite::types::Value as Sql;
use storypnt::model::{Id, Side, Value};
use storypnt::tools::{AUTHOR, DefinitionTarget, Story};

/// Every row a query gives, as SQLite holds it.
fn rows(path: &Path, sql: &str) -> Vec<Vec<Sql>> {
    let file = Connection::open(path).unwrap();
    let mut statement = file.prepare(sql).unwrap();
    let width = statement.column_count();
    statement
        .query_map([], |row| (0..width).map(|index| row.get::<_, Sql>(index)).collect())
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// The field `key` of the kind `kind`.
fn field(story: &mut Story, kind: &str, key: &str) -> Id {
    let world = story.world().unwrap();
    let kind = world.kind_by_key(kind).unwrap().id.clone();
    world.field_by_key(&kind, key).unwrap().id.clone()
}

fn kind(story: &mut Story, key: &str) -> Id {
    story.world().unwrap().kind_by_key(key).unwrap().id.clone()
}

/// What each scene's staleness says, scene by scene.
fn stale(story: &mut Story) -> Vec<Vec<String>> {
    let lines = story.scene_lines().unwrap();
    lines
        .iter()
        .map(|line| line.stale.iter().map(|change| change.summary()).collect())
        .collect()
}

/// A story holding something of every sort a dump has to carry: values of
/// each type, text of awkward shapes, values held each way, a field held
/// static, a locked object and a deleted one, a kind and fields of the
/// author's own, a field taken away and an option taken away, prose by the
/// author and by an agent, one scene stale and one with an older version.
fn varied_story(path: &Path) -> Story {
    let mut story = Story::create(path).unwrap();
    let character = kind(&mut story, "character");
    let mira = story.add_object(&character, "Mira Castellan").unwrap();
    let oswin = story.add_object(&character, "Oswin").unwrap();
    let want = field(&mut story, "character", "want");
    story.set_text(&mira, &want, Side::Both, "to keep the light").unwrap();
    let text = |text: &str| Some(Value::Text(text.to_string()));
    let backstory = field(&mut story, "character", "backstory");
    let awkward = "Born above the chandler's.\n\n  She left at sixteen.  \n~~~\n# not a heading\n";
    story.set_value(&mira, &backstory, Side::Both, text(awkward)).unwrap();
    story.set_value(&oswin, &want, Side::Both, text("42")).unwrap();
    story
        .set_value(&oswin, &backstory, Side::Both, text(" \"quoted\", padded\tand tabbed "))
        .unwrap();
    let role = field(&mut story, "character", "role");
    story.set_text(&mira, &role, Side::Both, "protagonist").unwrap();

    // Held each way, and held static.
    let over_time = field(&mut story, "character", "over_time");
    story.set_text(&mira, &over_time, Side::Both, "dynamic").unwrap();
    story.toggle_hold(&mira, &want).unwrap();
    let pair = story.add_relationship(&mira, &oswin).unwrap();
    let trust = field(&mut story, "relationship", "trust");
    story.step_dial(&pair, &trust, Side::AB, 2).unwrap();
    story.step_dial(&pair, &trust, Side::BA, -1).unwrap();
    let kinds = field(&mut story, "relationship", "kinds");
    story.set_text(&pair, &kinds, Side::Both, "rivals, kin").unwrap();
    story.toggle_lock(&oswin).unwrap();
    let bram = story.add_object(&character, "Bram").unwrap();
    story.delete_object(&bram).unwrap();

    // The author's own kind and fields, one taken away with its value kept,
    // and a choice of their own with one option taken away.
    let ship = story.add_kind("Ship").unwrap();
    let crew = story.add_field(&ship, "Crew size", "number").unwrap();
    let kestrel = story.add_object(&ship, "The Kestrel").unwrap();
    story.set_text(&kestrel, &crew, Side::Both, "12").unwrap();
    let scar = story.add_field(&character, "Scar", "line").unwrap();
    story.set_text(&mira, &scar, Side::Both, "a burn on her hand").unwrap();
    story.remove_field(&scar).unwrap();
    let mood = story.add_field(&character, "Mood", "choice").unwrap();
    let target = DefinitionTarget::Field(mood.clone());
    let definition = story.definition_text(&target).unwrap();
    let options = format!("{}\noptions:\n  - calm\n  - tense\n  - grim\n", definition.trim_end());
    story.define(&target, &options).unwrap();
    story.set_text(&mira, &mood, Side::Both, "grim").unwrap();
    let fewer = story.definition_text(&target).unwrap().replace("  - grim\n", "");
    story.define(&target, &fewer).unwrap();

    // Events, an impact naming the field it changes, and prose.
    let finds = story.add_event_near(None, true, "Mira finds the letter").unwrap();
    let who = field(&mut story, "event", "who");
    story
        .set_text(&finds, &who, Side::Both, "Mira Castellan, Oswin")
        .unwrap();
    let lies = story.add_event_near(Some(&finds), true, "Oswin lies").unwrap();
    let impact = story
        .add_joined("impact", &[("event", &finds), ("target", &mira)])
        .unwrap();
    let changed = field(&mut story, "impact", "field");
    story
        .set_value(&impact, &changed, Side::Both, text(want.as_str()))
        .unwrap();
    story
        .save_prose(&finds, "The letter was in the drawer.", AUTHOR, "")
        .unwrap();
    story
        .save_prose(&finds, "The letter was in the drawer, under the bills.", AUTHOR, "")
        .unwrap();
    story
        .save_prose(&lies, "He lied.\n\n“Not I,” he said.", "agent", "claude-code")
        .unwrap();
    // The first scene goes stale: what Mira wants is in its brief.
    story.set_text(&mira, &want, Side::Both, "to find her brother").unwrap();
    story
}

#[test]
fn a_story_written_out_as_text_reads_back_with_nothing_lost() {
    let folder = Folder::new();
    let first = folder.file("tides.storypnt");
    let mut story = varied_story(&first);
    let text = story.dump().unwrap();
    let was_stale = stale(&mut story);
    assert_eq!(
        was_stale.iter().filter(|reasons| !reasons.is_empty()).count(),
        1,
        "{was_stale:?}"
    );
    let story_id = story.story_id().unwrap();
    story.close().unwrap();

    let second = folder.file("again.storypnt");
    let mut again = Story::load(&text, &second).unwrap();
    assert_eq!(again.story_id().unwrap(), story_id, "the same story, not a likeness");
    assert_eq!(stale(&mut again), was_stale);
    assert_eq!(again.dump().unwrap(), text, "written out again, it is the same text");
    // A story read back has no history to undo.
    assert_eq!(again.head().unwrap(), 0);
    assert!(again.undo().unwrap().is_none());
    again.close().unwrap();

    // Every row of the story's state is the same, deleted ones and all.
    for sql in [
        "SELECT * FROM kind ORDER BY id",
        "SELECT * FROM field ORDER BY id",
        "SELECT * FROM band ORDER BY field_id, low",
        "SELECT * FROM choice ORDER BY id",
        "SELECT * FROM object ORDER BY id",
        "SELECT * FROM value ORDER BY object_id, field_id, side",
        "SELECT * FROM held ORDER BY object_id, field_id",
    ] {
        let before = rows(&first, sql);
        assert!(!before.is_empty(), "{sql}");
        assert_eq!(rows(&second, sql), before, "{sql}");
    }
    let deleted = rows(&second, "SELECT count(*) FROM object WHERE deleted = 1");
    assert_eq!(deleted, [[Sql::Integer(1)]]);

    // Each scene's current prose is the same version, but for the version
    // of the state it was drafted under, which the text leaves out.
    let current = "SELECT id, scene_id, number, writer, name, made, fingerprint, words,
                          tokens_in, tokens_out, cost, text, brief FROM version
                   WHERE id IN (SELECT value FROM value) ORDER BY id";
    let before = rows(&first, current);
    assert_eq!(before.len(), 2);
    assert_eq!(rows(&second, current), before);
    assert_eq!(
        rows(&second, "SELECT count(*) FROM version WHERE state_version <> 0"),
        [[Sql::Integer(0)]]
    );
    // The older version the first scene's current one was made from is
    // kept, and still named as what it was made from, so the authorship
    // record reads the same. (SAFE-009)
    let made_from = "SELECT newer.number, older.number FROM version newer
                     JOIN version older ON newer.based_on = older.id";
    assert_eq!(rows(&second, made_from), rows(&first, made_from));
    assert_eq!(rows(&second, made_from), [[Sql::Integer(2), Sql::Integer(1)]]);
    for table in ["change", "edit", "state_version", "draft", "proposal"] {
        assert_eq!(
            rows(&second, &format!("SELECT count(*) FROM {table}")),
            [[Sql::Integer(0)]],
            "{table}"
        );
    }
}

#[test]
fn the_text_reads_as_the_story_it_is() {
    let folder = Folder::new();
    let story = varied_story(&folder.file("tides.storypnt"));
    let text = story.dump().unwrap();
    let mut lines = text.lines().filter(|line| !line.starts_with('#') && !line.is_empty());
    assert_eq!(lines.next(), Some("format 9"));
    assert!(lines.next().unwrap().starts_with("story "));
    // Values are named by their fields' keys; options by their labels; a
    // field held as a value by its kind and key; each way by its side.
    for expected in [
        "  name: Mira Castellan",
        "  want: to find her brother",
        "  role: protagonist",
        "  mood: grim",
        "  trust ab: 2",
        "  trust ba: 0",
        "  kinds: rivals, kin",
        "  field: character.want",
        "  want: \"42\"",
        "  backstory: ~~~~",
        "  text: ~~~",
        "  writer: agent",
        "  name: claude-code",
    ] {
        assert!(
            text.lines().any(|line| line == expected),
            "{expected:?} is not in:\n{text}"
        );
    }
    // A line of tildes in the text gets a longer fence; a line that would
    // be a note outside the fences is text inside them.
    assert!(text.contains("\n~~~\n# not a heading\n~~~~\n"), "{text}");
    let held = text
        .lines()
        .find(|line| line.starts_with("object ") && line.contains(" held "))
        .unwrap();
    assert!(
        held.contains(" character position ") && held.ends_with(" held want"),
        "{held}"
    );
    assert!(
        text.lines()
            .any(|line| line.starts_with("object ") && line.ends_with(" locked"))
    );
    assert!(
        text.lines()
            .any(|line| line.starts_with("object ") && line.ends_with(" deleted"))
    );
}

#[test]
fn text_edited_by_hand_reads_back_or_is_refused_with_its_line() {
    let folder = Folder::new();
    let story = varied_story(&folder.file("tides.storypnt"));
    let text = story.dump().unwrap();
    story.close().unwrap();
    let load = |text: &str, name: &str| Story::load(text, &folder.file(name)).map(|story| story.close().unwrap());

    // Windows line endings, as git may give them, read the same.
    load(&text.replace('\n', "\r\n"), "windows.storypnt").unwrap();

    // A changed value is taken as it stands, and a label for the option.
    let edited = text
        .replace("  want: to find her brother", "  want: to sail north")
        .replace("  mood: grim", "  mood: calm");
    load(&edited, "edited.storypnt").unwrap();
    let mut story = Story::open(&folder.file("edited.storypnt")).unwrap();
    let world = story.world().unwrap();
    let mira = world
        .objects_of_key("character")
        .into_iter()
        .find(|person| world.name(&person.id) == "Mira Castellan")
        .unwrap();
    assert_eq!(world.text(&mira.id, "want"), Some("to sail north"));
    assert_eq!(world.choice(&mira.id, "mood"), Some("calm"));
    story.close().unwrap();

    let line_of = |needle: &str| text.lines().position(|line| line == needle).unwrap() + 1;
    let refused = |edited: String, name: &str| load(&edited, name).unwrap_err();
    let line = line_of("  role: protagonist");
    assert_eq!(
        refused(
            text.replace("  role: protagonist", "  rôle: protagonist"),
            "typo.storypnt"
        ),
        format!("line {line}: a character has no field called rôle")
    );
    assert!(!folder.file("typo.storypnt").exists(), "nothing is left behind");
    assert!(
        refused(text.replacen("format 9", "format 10", 1), "newer.storypnt").contains("written by a newer storypnt")
    );
    assert!(refused(text.replacen("format 9", "", 1), "none.storypnt").contains("does not begin with its format"));
    assert!(refused(format!("{text}\nmystery 12\n"), "odd.storypnt").contains("a story holds nothing called mystery"));
    // An object of a kind the text does not hold is refused whole.
    let kind_line = text.lines().find(|line| line.starts_with("kind ")).unwrap().to_string();
    let without = text.replacen(&format!("{kind_line}\n"), "", 1);
    assert!(
        refused(without, "orphan.storypnt").contains("there is no kind called"),
        "the first kind's objects"
    );
    // And a file is never replaced.
    assert!(load(&text, "tides.storypnt").unwrap_err().contains("already exists"));
}

/// An option label its field does not have is refused with its line, as a
/// field key its kind does not have is; it is not stored as the option.
#[test]
fn an_option_named_wrongly_by_hand_is_refused_with_its_line() {
    let folder = Folder::new();
    let story = varied_story(&folder.file("tides.storypnt"));
    let text = story
        .dump()
        .unwrap()
        .replace("  over_time: dynamic", "  over_time: Dynamic");
    story.close().unwrap();
    let Ok(mut story) = Story::load(&text, &folder.file("edited.storypnt")) else {
        return;
    };
    let world = story.world().unwrap();
    let mira = world.called("Mira Castellan")[0].clone();
    let (held, dynamic) = (world.choice(&mira, "over_time"), world.is_dynamic(&mira));
    panic!("loaded: over_time holds {held:?}, and Mira is dynamic: {dynamic}");
}

/// Prose edited in the text loads with its own word count, not the count
/// written beside the prose it replaced.
#[test]
fn prose_edited_in_the_text_loads_with_its_own_word_count() {
    let folder = Folder::new();
    let story = varied_story(&folder.file("tides.storypnt"));
    let (old, new) = ("under the bills.", "under the bills and the rent of three winters.");
    let text = story.dump().unwrap().replace(old, new);
    story.close().unwrap();
    let mut again = Story::load(&text, &folder.file("edited.storypnt")).unwrap();
    let finds = again.world().unwrap().called("Mira finds the letter")[0].clone();
    let (version, prose) = again.prose(&finds).unwrap().unwrap();
    assert_eq!(version.words, storypnt::tools::count_words(&prose), "{prose}");
}

/// Two options of one field may share a label (only by an edit outside
/// storypnt): an option is then written by its id, and still reads back.
#[test]
fn an_option_whose_label_another_shares_is_written_by_its_id() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let story = varied_story(&path);
    story.close().unwrap();
    let file = Connection::open(&path).unwrap();
    file.execute("UPDATE choice SET label = 'grim' WHERE label = 'tense'", [])
        .unwrap();
    drop(file);
    let story = Story::open(&path).unwrap();
    let text = story.dump().unwrap();
    story.close().unwrap();
    assert!(!text.lines().any(|line| line == "  mood: grim"), "{text}");
    Story::load(&text, &folder.file("again.storypnt"))
        .unwrap()
        .close()
        .unwrap();
    let sql = "SELECT * FROM value ORDER BY object_id, field_id, side";
    assert_eq!(rows(&folder.file("again.storypnt"), sql), rows(&path, sql));
}

/// Text written out in the format before this one loads, and gains what
/// that format lacked: a character's alive field. (D-040)
#[test]
fn text_of_the_format_before_loads_and_gains_what_it_lacked() {
    let folder = Folder::new();
    let story = varied_story(&folder.file("tides.storypnt"));
    let text = story.dump().unwrap();
    story.close().unwrap();
    // The field's record, its options' and each character's value in it
    // are taken out, as the storypnt before wrote none of them.
    let text = text.replace("\r\n", "\n").replacen("format 9", "format 4", 1);
    let records: Vec<&str> = text.split("\n\n").collect();
    let field = records
        .iter()
        .find(|record| record.starts_with("field ") && record.contains("\n  key: alive\n"))
        .and_then(|record| record.lines().next())
        .and_then(|line| line.strip_prefix("field "))
        .unwrap()
        .to_string();
    let older: String = records
        .iter()
        .filter(|record| {
            !record.starts_with(&format!("field {field}")) && !record.contains(&format!("field_id: {field}"))
        })
        .map(|record| {
            record
                .lines()
                .filter(|line| !line.starts_with("  alive:"))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    let path = folder.file("older.storypnt");
    let mut loaded = Story::load(&older, &path).unwrap();
    let world = loaded.world().unwrap();
    let kind = world.kind_by_key("character").unwrap();
    assert!(world.field_by_key(&kind.id, "alive").is_some());
    loaded.close().unwrap();
}

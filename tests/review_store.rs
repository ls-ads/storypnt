//! Review probes for the layers below the TUI. Each test states what the
//! code should do; a failing one is a fault found by the review.

mod common;

use std::time::Duration;

use common::Folder;
use rusqlite::Connection;
use storypnt::content;
use storypnt::model::{Id, Side, Value};
use storypnt::plot;
use storypnt::tools::{AUTHOR, DefinitionTarget, Order, Story};

struct Book {
    story: Story,
    folder: Folder,
}

impl Book {
    fn new() -> Book {
        let folder = Folder::new();
        let story = Story::create(&folder.file("s.storypnt")).unwrap();
        Book { story, folder }
    }

    fn kind(&mut self, key: &str) -> Id {
        self.story.world().unwrap().kind_by_key(key).unwrap().id.clone()
    }

    fn add(&mut self, kind_key: &str, name: &str) -> Id {
        let kind = self.kind(kind_key);
        self.story.add_object(&kind, name).unwrap()
    }

    fn field(&mut self, object: &Id, key: &str) -> Id {
        let world = self.story.world().unwrap();
        let kind = world.kind_of(object).unwrap();
        world.field_by_key(&kind.id, key).unwrap().id.clone()
    }

    fn set(&mut self, object: &Id, key: &str, text: &str) {
        let field = self.field(object, key);
        self.story.set_text(object, &field, Side::Both, text).unwrap();
    }

    fn shown(&mut self, object: &Id, key: &str) -> String {
        let sheet = self.story.world().unwrap().sheet(object).unwrap();
        sheet.rows.into_iter().find(|row| row.field.key == key).unwrap().shown
    }

    /// An impact of `event` on `target` that changes its field `key`.
    fn impact(&mut self, event: &Id, target: &Id, key: &str, change: &str) -> Id {
        let impact = self
            .story
            .add_joined("impact", &[("event", event), ("target", target)])
            .unwrap();
        let field = self.field(target, key);
        let on = self.field(&impact, "field");
        self.story
            .set_value(&impact, &on, Side::Both, Some(Value::Text(field.0.clone())))
            .unwrap();
        self.set(&impact, "change", change);
        impact
    }

    /// What `object` holds for `key` just after `event`.
    fn after(&mut self, object: &Id, key: &str, event: &Id) -> Option<Value> {
        let field = self.field(object, key);
        let world = self.story.world().unwrap();
        let told = plot::telling(&world);
        let standing = plot::standing(&world, object, event, &told);
        standing.get(&(field, Side::Both)).and_then(|it| it.value.clone())
    }

    /// Rename one option of a choice field, through its definition.
    fn rename_option(&mut self, object: &Id, key: &str, from: &str, to: &str) {
        let target = DefinitionTarget::Field(self.field(object, key));
        let text = self.story.definition_text(&target).unwrap();
        let edited = text.replace(&format!("  - {from}\n"), &format!("  - {to}\n"));
        assert_ne!(text, edited, "{text}");
        assert!(self.story.define(&target, &edited).unwrap());
    }
}

// ---- 1. another process writing while a change is made ----

#[test]
fn a_dial_step_is_made_on_the_value_the_file_holds_not_an_older_one() {
    let mut book = Book::new();
    let path = book.folder.file("s.storypnt");
    let mira = book.add("character", "Mira");
    book.set(&mira, "warmth", "5");
    let warmth = book.field(&mira, "warmth");
    book.story.world().unwrap();

    // Another process is in the middle of writing warmth 8 when the author
    // turns the dial up one step.
    let (ready, wait) = std::sync::mpsc::channel();
    let (object, field) = (mira.0.clone(), warmth.0.clone());
    let other = std::thread::spawn(move || {
        let conn = Connection::open(&path).unwrap();
        conn.busy_timeout(Duration::from_secs(5)).unwrap();
        conn.execute_batch("BEGIN IMMEDIATE").unwrap();
        conn.execute(
            "UPDATE value SET value = 8 WHERE object_id = ?1 AND field_id = ?2",
            [&object, &field],
        )
        .unwrap();
        ready.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        conn.execute_batch("COMMIT").unwrap();
    });
    wait.recv().unwrap();
    book.story.step_dial(&mira, &warmth, Side::Both, 1).unwrap();
    other.join().unwrap();

    let world = book.story.world().unwrap();
    assert_eq!(world.value(&mira, &warmth, Side::Both), Some(&Value::Number(9)));
}

// ---- 2. impacts that name their new value ----

#[test]
fn an_impact_that_hands_an_item_to_someone_survives_their_renaming() {
    let mut book = Book::new();
    let bram = book.add("character", "Bram");
    let letter = book.add("item", "The letter");
    let taken = book.story.add_event_near(None, true, "Bram takes the letter").unwrap();
    book.impact(&taken, &letter, "holder", "Bram");
    assert_eq!(book.after(&letter, "holder", &taken), Some(Value::Text(bram.0.clone())));

    book.set(&bram, "name", "Bram Okafor");
    assert_eq!(book.after(&letter, "holder", &taken), Some(Value::Text(bram.0.clone())));
}

// ---- 3. meanings tied to the words of an option ----

#[test]
fn renaming_the_dynamic_option_leaves_a_dynamic_character_dynamic() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira");
    book.set(&mira, "over_time", "dynamic");
    book.set(&mira, "warmth", "5");
    let blow = book.story.add_event_near(None, true, "Oswin lies").unwrap();
    book.impact(&blow, &mira, "warmth", "-3");
    assert_eq!(book.after(&mira, "warmth", &blow), Some(Value::Number(2)));

    book.rename_option(&mira, "over_time", "dynamic", "changes");
    assert_eq!(book.shown(&mira, "over_time"), "changes");
    assert_eq!(book.after(&mira, "warmth", &blow), Some(Value::Number(2)));
}

#[test]
fn renaming_the_on_the_page_option_keeps_events_in_the_book() {
    let mut book = Book::new();
    let event = book.story.add_event_near(None, true, "The stair gives way").unwrap();
    let count = |book: &mut Book| {
        let world = book.story.world().unwrap();
        plot::scenes(&world, &plot::telling(&world)).len()
    };
    assert_eq!(count(&mut book), 1);
    book.rename_option(&event, "shown", "on the page", "in full");
    assert_eq!(count(&mut book), 1);
}

// ---- 4. an event told by two scenes ----

#[test]
fn a_second_scene_telling_the_same_event_is_placed_with_that_event() {
    let mut book = Book::new();
    let night = book.add("chapter", "The Night");
    let fire = book.story.add_event_near(None, true, "The fire").unwrap();
    book.set(&fire, "chapter", "The Night");
    let ada = book.add("scene", "Ada's night");
    book.set(&ada, "tells", "The fire");
    let bram = book.add("scene", "Bram's night");
    book.set(&bram, "tells", "The fire");

    let world = book.story.world().unwrap();
    let slots = plot::scenes(&world, &plot::telling(&world));
    let slot = slots.iter().find(|slot| slot.scene.as_ref() == Some(&bram)).unwrap();
    assert_eq!(
        (slot.events.clone(), slot.chapter.clone()),
        (vec![fire.clone()], Some(night.clone()))
    );
}

// ---- 5. knowledge since an event that is deleted ----

#[test]
fn a_secret_learned_at_a_deleted_event_is_not_known_from_the_start() {
    let mut book = Book::new();
    let ada = book.add("character", "Ada");
    let arrives = book.story.add_event_near(None, true, "Ada arrives").unwrap();
    book.set(&arrives, "who", "Ada");
    let reads = book.story.add_event_near(None, true, "Ada reads the letter").unwrap();
    let fact = book.add("fact", "Bram forged the letter");
    let known = book
        .story
        .add_joined("knowledge", &[("fact", &fact), ("holder", &ada)])
        .unwrap();
    book.set(&known, "since", "Ada reads the letter");
    let knows_on_arrival = |book: &mut Book| {
        let world = book.story.world().unwrap();
        let told = plot::telling(&world);
        plot::knowing(&world, &arrives, &told).characters[0].knows.clone()
    };
    assert!(knows_on_arrival(&mut book).is_empty());

    book.story.delete_object(&reads).unwrap();
    assert!(knows_on_arrival(&mut book).is_empty(), "Ada knows it as she arrives");
}

// ---- 6. the ceiling over a scene ----

#[test]
fn a_scene_is_held_to_the_ceiling_of_the_chapter_the_book_puts_it_in() {
    let mut book = Book::new();
    let gentle = book.add("chapter", "Gentle");
    let harsh = book.add("chapter", "Harsh");
    book.set(&gentle, "violence_ceiling", "0");
    book.set(&harsh, "violence_ceiling", "4");
    let quarrel = book.story.add_event_near(None, true, "The quarrel").unwrap();
    book.set(&quarrel, "chapter", "Gentle");
    let supper = book.story.add_event_near(Some(&quarrel), true, "Supper").unwrap();
    let scene = book.add("scene", "Supper");
    book.set(&scene, "tells", "The quarrel, Supper");
    book.set(&scene, "violence", "4");
    // The quarrel is moved on into the next chapter; supper stays.
    assert!(book.story.move_events(std::slice::from_ref(&quarrel), 2, Order::Telling).unwrap());

    let world = book.story.world().unwrap();
    assert_eq!(world.reference(&supper, "chapter"), Some(gentle.clone()));
    assert_eq!(world.reference(&quarrel, "chapter"), Some(harsh.clone()));
    let slots = plot::scenes(&world, &plot::telling(&world));
    let slot = slots.iter().find(|slot| slot.scene.as_ref() == Some(&scene)).unwrap();
    assert_eq!(slot.chapter, Some(gentle.clone()));
    assert_eq!(content::level(&world, &scene, "violence"), Some(0));
}

// ---- 7. drafts of the book ----

#[test]
fn restoring_a_draft_gives_back_the_book_as_it_was() {
    let mut book = Book::new();
    let a = book.story.add_event_near(None, true, "a").unwrap();
    let b = book.story.add_event_near(None, true, "b").unwrap();
    book.story.save_prose(&a, "One two three.", AUTHOR, "").unwrap();
    assert_eq!(book.story.make_draft("first").unwrap(), 1);
    book.story.save_prose(&b, "Four five.", AUTHOR, "").unwrap();

    book.story.restore_draft(1).unwrap();
    assert_eq!(book.story.prose(&a).unwrap().unwrap().1, "One two three.");
    assert_eq!(book.story.prose(&b).unwrap(), None, "draft 1 had no prose for b");
}

// ---- 8. state versions and prose ----

#[test]
fn going_back_to_a_state_keeps_the_prose_written_since() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira");
    let event = book.story.add_event_near(None, true, "Mira finds the letter").unwrap();
    book.story.make_state_version("the plan").unwrap();
    book.story
        .save_prose(&event, "The letter was in the drawer.", AUTHOR, "")
        .unwrap();
    book.set(&mira, "want", "to go home");

    book.story.go_to_state(1).unwrap();
    assert_eq!(book.shown(&mira, "want"), "");
    assert_eq!(
        book.story.prose(&event).unwrap().map(|(_, text)| text).as_deref(),
        Some("The letter was in the drawer.")
    );
}

#[test]
fn going_back_to_a_state_brings_back_a_kind_taken_away_since() {
    let mut book = Book::new();
    let ship = book.story.add_kind("ship").unwrap();
    let kestrel = book.story.add_object(&ship, "The Kestrel").unwrap();
    book.story.make_state_version("with ships").unwrap();
    book.story.remove_kind(&ship).unwrap();
    // The removal is not even something a new version would record.
    assert_eq!(book.story.make_state_version("without ships").unwrap(), None);

    let changed = book.story.go_to_state(1).unwrap();
    let world = book.story.world().unwrap();
    assert!(world.contains(&kestrel), "go_to_state(1) changed {changed} things");
}

#[test]
fn the_name_field_of_a_kind_of_the_authors_own_stays() {
    let mut book = Book::new();
    let ship = book.story.add_kind("ship").unwrap();
    let name = book
        .story
        .world()
        .unwrap()
        .fields(&ship)
        .iter()
        .find(|field| field.is_name)
        .unwrap()
        .id
        .clone();
    let removed = book.story.remove_field(&name);
    let kestrel = book.story.add_object(&ship, "The Kestrel").unwrap();
    let world = book.story.world().unwrap();
    assert_eq!(world.name(&kestrel), "The Kestrel", "remove_field gave {removed:?}");
}

// ---- the upgrade carries every row ----

#[test]
fn the_upgrade_keeps_every_row_of_format_1() {
    let folder = Folder::new();
    let path = folder.file("carried.storypnt");
    std::fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/format-1.storypnt"),
        &path,
    )
    .unwrap();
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

// ---- 9. numbers at their limits ----

#[test]
fn word_targets_at_the_top_of_the_range_do_not_crash_the_shares() {
    let mut book = Book::new();
    for title in ["One", "Two"] {
        let part = book.add("part", title);
        book.set(&part, "words", "9223372036854775807");
    }
    let world = book.story.world().unwrap();
    let told = plot::telling(&world);
    let scenes = plot::scenes(&world, &told);
    let _ = storypnt::targets::targets(&world, scenes.iter());
}

//! The world a story keeps between changes. After a change, an undo, a redo
//! or a step through the history, only the objects it touched are read
//! again and the rest is kept, which is what lets a keystroke on a big story
//! be quick. What is kept must always be what reading the whole file afresh
//! gives, names and order included. (PERF-004)

mod common;

use std::path::PathBuf;

use common::Folder;
use storypnt::model::{Field, Id, Shape, Side, Value};
use storypnt::tools::{AUTHOR, Order, Story};
use storypnt::world::World;

/// All a world holds, as lines to compare: every object in order, with its
/// name, place, lock, values and held fields.
fn picture(world: &World) -> Vec<String> {
    world
        .all()
        .iter()
        .map(|object| {
            let mut values: Vec<String> = object
                .each_value()
                .map(|(field, side, value)| format!("{} {side:?} {value:?}", field.as_str()))
                .collect();
            values.sort();
            let mut held: Vec<&str> = object.held.iter().map(Id::as_str).collect();
            held.sort();
            format!(
                "{} {} at {} locked {} named {:?}: {values:?} held {held:?}",
                object.id.as_str(),
                object.kind.as_str(),
                object.position,
                object.locked,
                world.name(&object.id),
            )
        })
        .collect()
}

struct Book {
    story: Story,
    path: PathBuf,
    _folder: Folder,
}

impl Book {
    /// A story with one of nearly everything, and everything that is named
    /// from something else: a relationship, impacts, a scene, knowledge and
    /// a content note.
    fn new() -> Book {
        let folder = Folder::new();
        let path = folder.file("s.storypnt");
        let mut story = Story::create(&path).unwrap();
        let world = story.world().unwrap();
        let kind = |key: &str| world.kind_by_key(key).unwrap().id.clone();
        let mira = story.add_object(&kind("character"), "Mira Castellan").unwrap();
        let oswin = story.add_object(&kind("character"), "Oswin Hale").unwrap();
        let ada = story.add_object(&kind("character"), "Ada Voss").unwrap();
        story.add_object(&kind("place"), "The Salt Stair").unwrap();
        story.add_object(&kind("arc"), "The letter").unwrap();
        let chapter = story.add_object(&kind("chapter"), "One").unwrap();
        story.add_object(&kind("chapter"), "Two").unwrap();
        let first = story.add_event_near(None, true, "The letter comes").unwrap();
        let second = story.add_event_near(Some(&first), true, "Mira reads it").unwrap();
        story.add_event_near(Some(&second), true, "Oswin lies").unwrap();
        let pair = story.add_relationship(&mira, &oswin).unwrap();
        story.add_relationship(&mira, &ada).unwrap();
        story
            .add_joined("impact", &[("event", &first), ("target", &mira)])
            .unwrap();
        story
            .add_joined("impact", &[("event", &second), ("target", &pair)])
            .unwrap();
        let fact = story.add_object(&kind("fact"), "The letter is a forgery").unwrap();
        story.add_object(&kind("fact"), "Oswin wrote it").unwrap();
        story
            .add_joined("knowledge", &[("holder", &ada), ("fact", &fact)])
            .unwrap();
        let topic = story.add_object(&kind("topic"), "Grief").unwrap();
        story.add_object(&kind("topic"), "Deceit").unwrap();
        story
            .add_joined("content_note", &[("topic", &topic), ("on", &chapter)])
            .unwrap();
        story
            .save_prose(&first, "The letter came at noon.", AUTHOR, "")
            .unwrap();
        story.save_prose(&second, "She read it twice.", AUTHOR, "").unwrap();
        Book {
            story,
            path,
            _folder: folder,
        }
    }

    /// The world kept is the world read afresh from the file.
    fn check(&mut self, after: &str) {
        // Nothing else has written to the file, so the world is the kept one.
        assert!(!self.story.changed_elsewhere().unwrap(), "after {after}");
        let kept = picture(&self.story.world().unwrap());
        let mut other = Story::open(&self.path).unwrap();
        let afresh = picture(&other.world().unwrap());
        // Dropped, not closed: closing folds the log back into the file,
        // which the story still open counts as a change made elsewhere.
        drop(other);
        assert_eq!(kept, afresh, "after {after}");
    }

    /// Set a choice field by the label of its option.
    fn choose(&mut self, object: &Id, key: &str, label: &str) {
        let field = self.field(object, key);
        let world = self.story.world().unwrap();
        let Shape::Choice(options) = &world.field(&field).unwrap().shape else {
            panic!("{key} is not a choice");
        };
        let option = options.iter().find(|option| option.label == label).unwrap();
        let value = Some(Value::Text(option.id.0.clone()));
        self.story.set_value(object, &field, Side::Both, value).unwrap();
    }

    fn id(&mut self, kind_key: &str, name: &str) -> Id {
        let world = self.story.world().unwrap();
        let kind = world.kind_by_key(kind_key).unwrap().id.clone();
        let found = world.objects_of(&kind).find(|object| world.name(&object.id) == name);
        found.unwrap().id.clone()
    }

    fn field(&mut self, object: &Id, key: &str) -> Id {
        let world = self.story.world().unwrap();
        let kind = world.kind_of(object).unwrap();
        world.field_by_key(&kind.id, key).unwrap().id.clone()
    }
}

/// Something `field` of `object` could hold that it does not hold now.
fn another_value(world: &World, object: &Id, field: &Field, side: Side) -> Option<Value> {
    let now = world.value(object, &field.id, side);
    let other_object = |kind: &Option<Id>| {
        world
            .all()
            .iter()
            .filter(|found| kind.as_ref().is_none_or(|kind| found.kind == *kind))
            .map(|found| &found.id)
            .find(|id| *id != object && now.and_then(Value::text) != Some(id.as_str()))
            .map(|id| Value::Text(id.0.clone()))
    };
    match &field.shape {
        Shape::Line | Shape::Prose | Shape::Tags | Shape::When => {
            let text = now.and_then(Value::text).unwrap_or("");
            Some(Value::Text(format!("{text} again").trim().to_string()))
        }
        Shape::Dial(dial) => {
            let n = now.and_then(Value::number).unwrap_or(dial.low);
            Some(Value::Number(if n + dial.step <= dial.high {
                n + dial.step
            } else {
                dial.low
            }))
        }
        Shape::Number => Some(Value::Number(now.and_then(Value::number).unwrap_or(0) + 7)),
        Shape::Flag => Some(Value::Number(if now.and_then(Value::number) == Some(1) {
            0
        } else {
            1
        })),
        Shape::Choice(options) => options
            .iter()
            .find(|option| now.and_then(Value::text) != Some(option.id.as_str()))
            .map(|option| Value::Text(option.id.0.clone())),
        Shape::Ref(kind) | Shape::Refs(kind) => other_object(kind),
        Shape::Field => {
            let target = world.reference(object, "target")?;
            let kind = world.kind_of(&target)?;
            world
                .fields(&kind.id)
                .iter()
                .filter(|found| matches!(found.shape, Shape::Dial(_)))
                .find(|found| now.and_then(Value::text) != Some(found.id.as_str()))
                .map(|found| Value::Text(found.id.0.clone()))
        }
        Shape::Order => None,
    }
}

#[test]
fn the_world_kept_after_a_change_to_any_field_of_any_object_is_the_world_read_afresh() {
    let mut book = Book::new();
    book.check("the story was made");
    let world = book.story.world().unwrap();
    let objects: Vec<Id> = world.all().iter().map(|object| object.id.clone()).collect();
    let mut changes = 0;
    for object in &objects {
        let world = book.story.world().unwrap();
        let kind = world.kind_of(object).unwrap().clone();
        for field in world.fields(&kind.id).to_vec() {
            let side = if field.each_way { Side::AB } else { Side::Both };
            let world = book.story.world().unwrap();
            let Some(value) = another_value(&world, object, &field, side) else {
                continue;
            };
            // Some values are refused (a relationship of one person with
            // themself, say); those change nothing, which is checked too.
            let what = format!("{} of a {} set to {value:?}", field.key, kind.key);
            if book.story.set_value(object, &field.id, side, Some(value)) == Ok(true) {
                changes += 1;
                book.check(&what);
                book.story.undo().unwrap();
                book.check(&format!("{what}, then undone"));
            }
        }
    }
    // Every kind's fields were reached, not a few.
    assert!(changes > 60, "only {changes} changes made");
}

#[test]
fn the_world_kept_after_adding_moving_holding_deleting_and_going_through_the_history_is_the_world_read_afresh() {
    let mut book = Book::new();
    let mira = book.id("character", "Mira Castellan");
    let oswin = book.id("character", "Oswin Hale");
    let lies = book.id("event", "Oswin lies");
    let reads = book.id("event", "Mira reads it");

    // A rename, which every name made from hers follows.
    let name = book.field(&mira, "name");
    book.story.set_text(&mira, &name, Side::Both, "Mira Hale").unwrap();
    book.check("a rename");
    let world = book.story.world().unwrap();
    assert!(
        world
            .all()
            .iter()
            .any(|object| world.name(&object.id) == "Mira Hale ⇄ Oswin Hale")
    );

    // Objects added, moved, held, locked and deleted.
    let kind = book.story.world().unwrap().kind_by_key("character").unwrap().id.clone();
    let bram = book.story.add_object(&kind, "Bram").unwrap();
    book.check("an object added");
    book.story
        .move_events(std::slice::from_ref(&lies), -1, Order::Telling)
        .unwrap();
    book.check("an event moved");
    book.story
        .move_events(std::slice::from_ref(&reads), -1, Order::Telling)
        .unwrap();
    book.check("another event moved");
    book.choose(&oswin, "over_time", "dynamic");
    book.check("a character made dynamic");
    let warmth = book.field(&oswin, "warmth");
    book.story.toggle_hold(&oswin, &warmth).unwrap();
    book.check("a field held");
    book.story.toggle_lock(&oswin).unwrap();
    book.check("an object locked");
    book.story.toggle_lock(&oswin).unwrap();
    book.check("an object unlocked");
    book.story.delete_object(&bram).unwrap();
    book.check("an object deleted");
    book.story.delete_object(&oswin).unwrap();
    book.check("an object with a relationship and an impact deleted");

    // Back and forth through the history, and across a branch.
    for step in 0..4 {
        book.story.undo().unwrap();
        book.check(&format!("undo {step}"));
    }
    book.story.redo().unwrap();
    book.check("a redo");
    book.story
        .set_text(&mira, &name, Side::Both, "Mira Castellan-Hale")
        .unwrap();
    book.check("a change that starts a branch");
    for step in 0..3 {
        book.story.step_in_time(false).unwrap();
        book.check(&format!("a step back in time {step}"));
    }
    book.story.step_in_time(true).unwrap();
    book.check("a step forward in time");
    book.story.go_to_change(1).unwrap();
    book.check("going to the first change");
    for step in 0..6 {
        book.story.step_in_time(true).unwrap();
        book.check(&format!("a step forward from the first change {step}"));
    }
}

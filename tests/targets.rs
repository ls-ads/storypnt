//! Word targets: the author's own, at any level of the book, and for a
//! level without one, part of the target above it in proportion to the
//! magnitude of its events. (D-032, TEXT-005, TEXT-009)

mod common;

use common::Folder;
use storypnt::model::{Id, Side, Value};
use storypnt::plot;
use storypnt::targets::{Level, Target, Targets, targets};
use storypnt::tools::{AUTHOR, Story};

struct Book {
    story: Story,
    _folder: Folder,
}

impl Book {
    fn new() -> Book {
        let folder = Folder::new();
        let story = Story::create(&folder.file("s.storypnt")).unwrap();
        Book { story, _folder: folder }
    }

    fn add(&mut self, kind_key: &str, name: &str) -> Id {
        let kind = self.story.world().unwrap().kind_by_key(kind_key).unwrap().id.clone();
        self.story.add_object(&kind, name).unwrap()
    }

    fn set(&mut self, object: &Id, key: &str, value: Option<Value>) {
        let world = self.story.world().unwrap();
        let kind = world.kind_of(object).unwrap();
        let field = world.field_by_key(&kind.id, key).unwrap().id.clone();
        self.story.set_value(object, &field, Side::Both, value).unwrap();
    }

    /// An event at the end of `chapter`, of the magnitude given.
    fn event(&mut self, summary: &str, chapter: &Id, magnitude: i64) -> Id {
        let event = self.story.add_event_near(None, true, summary).unwrap();
        self.set(&event, "chapter", Some(Value::Text(chapter.0.clone())));
        self.set(&event, "magnitude", Some(Value::Number(magnitude)));
        event
    }

    fn book_target(&mut self) -> Id {
        self.story.world().unwrap().story().unwrap().id.clone()
    }

    fn targets(&mut self) -> Targets {
        let world = self.story.world().unwrap();
        let told = plot::telling(&world);
        targets(&world, &plot::scenes(&world, &told))
    }
}

fn own(words: i64) -> Option<Target> {
    Some(Target { words, own: true })
}

fn share(words: i64) -> Option<Target> {
    Some(Target { words, own: false })
}

#[test]
fn a_level_with_no_target_gets_a_share_weighted_by_magnitude() {
    let mut book = Book::new();
    let first = book.add("chapter", "The Stair");
    let second = book.add("chapter", "The Letter");
    book.event("The stair gives way", &first, 5);
    book.event("Mira climbs out", &second, 2);
    book.event("Mira finds the letter", &second, 8);
    let whole = book.book_target();
    book.set(&whole, "words", Some(Value::Number(10_000)));
    book.set(&first, "words", Some(Value::Number(3_000)));

    let found = book.targets();
    assert_eq!(found.target(&Level::Book), own(10_000));
    // The author's number wins; the other chapter gets what is left.
    assert_eq!(found.target(&Level::Chapter(first.clone())), own(3_000));
    assert_eq!(found.target(&Level::Chapter(second.clone())), share(7_000));
    // Its scenes weigh one more than their magnitude: 3 and 9.
    assert_eq!(found.target(&Level::Scene(0)), share(3_000));
    assert_eq!(found.target(&Level::Scene(1)), share(1_750));
    assert_eq!(found.target(&Level::Scene(2)), share(5_250));
    assert_eq!(found.gap(&Level::Book), None);
}

#[test]
fn where_the_targets_below_do_not_add_up_the_difference_is_kept() {
    let mut book = Book::new();
    let first = book.add("chapter", "The Stair");
    let second = book.add("chapter", "The Letter");
    book.event("The stair gives way", &first, 5);
    let letter = book.event("Mira finds the letter", &second, 8);
    let whole = book.book_target();
    book.set(&whole, "words", Some(Value::Number(10_000)));
    book.set(&first, "words", Some(Value::Number(3_000)));
    book.set(&second, "words", Some(Value::Number(8_000)));

    // The chapters ask for 1,000 more than the book has.
    let found = book.targets();
    assert_eq!(found.gap(&Level::Book), Some(-1_000));
    assert_eq!(found.target(&Level::Chapter(second.clone())), own(8_000));

    // A scene of the author's own with a smaller target leaves the
    // chapter short, and says by how much.
    let scene = book
        .story
        .save_prose(&letter, "She found it.", AUTHOR, "")
        .unwrap()
        .unwrap()
        .scene;
    book.set(&scene, "words", Some(Value::Number(6_500)));
    let found = book.targets();
    assert_eq!(found.target(&Level::Scene(1)), own(6_500));
    assert_eq!(found.gap(&Level::Chapter(second.clone())), Some(1_500));
}

#[test]
fn with_nothing_set_above_a_level_has_no_share() {
    let mut book = Book::new();
    let part = book.add("part", "One");
    let chapter = book.add("chapter", "The Stair");
    book.set(&chapter, "part", Some(Value::Text(part.0.clone())));
    book.event("The stair gives way", &chapter, 5);
    book.event("Mira climbs out", &chapter, 5);

    let found = book.targets();
    assert_eq!(found.target(&Level::Book), None);
    assert_eq!(found.target(&Level::Part(part.clone())), None);
    assert_eq!(found.target(&Level::Scene(0)), None);

    // A target on the part is shared down through the chapter, evenly
    // between two events of the same magnitude.
    book.set(&part, "words", Some(Value::Number(4_001)));
    let found = book.targets();
    assert_eq!(found.target(&Level::Chapter(chapter)), share(4_001));
    assert_eq!(found.target(&Level::Scene(0)), share(2_000));
    assert_eq!(found.target(&Level::Scene(1)), share(2_001));
}

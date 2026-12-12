//! The plot: events in telling order and in story time, moved one place or
//! far, chapters and parts moved in the book, the scenes the book is made
//! of, fortune lines, and who knows what. (PLOT-002, PLOT-005, PLOT-006,
//! KNOW-001, KNOW-002, TEXT-001)

mod common;

use common::Folder;
use storypnt::model::{Id, Side, Value};
use storypnt::plot;
use storypnt::tools::{Order, Story};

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

    fn event(&mut self, summary: &str) -> Id {
        self.story.add_event_near(None, true, summary).unwrap()
    }

    fn set(&mut self, object: &Id, key: &str, text: &str) {
        let world = self.story.world().unwrap();
        let kind = world.kind_of(object).unwrap();
        let field = world.field_by_key(&kind.id, key).unwrap().id.clone();
        self.story.set_text(object, &field, Side::Both, text).unwrap();
    }

    fn put_in(&mut self, event: &Id, chapter: &Id) {
        let world = self.story.world().unwrap();
        let kind = world.kind_of(event).unwrap();
        let field = world.field_by_key(&kind.id, "chapter").unwrap().id.clone();
        self.story
            .set_value(event, &field, Side::Both, Some(Value::Text(chapter.0.clone())))
            .unwrap();
    }

    fn told(&mut self) -> Vec<String> {
        let world = self.story.world().unwrap();
        plot::telling(&world)
            .iter()
            .map(|id| world.name(id).to_string())
            .collect()
    }

    fn in_time(&mut self) -> Vec<String> {
        let world = self.story.world().unwrap();
        let told = plot::telling(&world);
        plot::story_time(&world, &told)
            .iter()
            .map(|id| world.name(id).to_string())
            .collect()
    }

    fn chapters(&mut self) -> Vec<String> {
        let world = self.story.world().unwrap();
        plot::chapters(&world)
            .iter()
            .map(|id| world.name(id).to_string())
            .collect()
    }

    fn chapter_of(&mut self, event: &Id) -> Option<String> {
        let world = self.story.world().unwrap();
        world.reference(event, "chapter").map(|id| world.name(&id).to_string())
    }
}

#[test]
fn a_new_event_goes_where_it_is_asked_to() {
    let mut book = Book::new();
    let a = book.event("a");
    let c = book.event("c");
    book.story.add_event_near(Some(&a), true, "b").unwrap();
    book.story.add_event_near(Some(&a), false, "first").unwrap();
    book.story.add_event_near(Some(&c), true, "last").unwrap();
    assert_eq!(book.told(), ["first", "a", "b", "c", "last"]);
}

#[test]
fn events_move_by_places_through_chapters_and_into_empty_ones() {
    let mut book = Book::new();
    let one = book.add("chapter", "One");
    let two = book.add("chapter", "Two");
    let three = book.add("chapter", "Three");
    let a = book.event("a");
    let b = book.event("b");
    let c = book.event("c");
    book.put_in(&a, &one);
    book.put_in(&b, &one);
    book.put_in(&c, &three);
    assert_eq!(book.told(), ["a", "b", "c"]);

    // b, the last of chapter One, one place later: the first of chapter Two,
    // which was empty.
    assert!(
        book.story
            .move_events(std::slice::from_ref(&b), 1, Order::Telling)
            .unwrap()
    );
    assert_eq!(book.chapter_of(&b).as_deref(), Some("Two"));
    // One more: into Three, before c.
    book.story
        .move_events(std::slice::from_ref(&b), 1, Order::Telling)
        .unwrap();
    assert_eq!(book.chapter_of(&b).as_deref(), Some("Three"));
    assert_eq!(book.told(), ["a", "b", "c"]);
    book.story
        .move_events(std::slice::from_ref(&b), 1, Order::Telling)
        .unwrap();
    assert_eq!(book.told(), ["a", "c", "b"]);
    // Past the last chapter it goes into none, which the plot shows last;
    // past that it goes no further, and says so.
    assert!(
        book.story
            .move_events(std::slice::from_ref(&b), 5, Order::Telling)
            .unwrap()
    );
    assert_eq!(book.chapter_of(&b), None);
    assert!(
        !book
            .story
            .move_events(std::slice::from_ref(&b), 5, Order::Telling)
            .unwrap()
    );
    // Two together keep their order; one move is one undo.
    book.story
        .move_events(&[a.clone(), c.clone()], 5, Order::Telling)
        .unwrap();
    assert_eq!(book.told(), ["b", "a", "c"]);
    book.story.undo().unwrap();
    assert_eq!(book.told(), ["a", "c", "b"]);
    let _ = two;
}

#[test]
fn many_moves_into_one_gap_renumber_rather_than_run_out() {
    let mut book = Book::new();
    let a = book.event("a");
    let b = book.event("b");
    let mut between = Vec::new();
    for n in 0..20 {
        let id = book.story.add_event_near(Some(&a), true, &format!("x{n}")).unwrap();
        between.push(id);
    }
    let told = book.told();
    assert_eq!(told.len(), 22);
    assert_eq!(told.first().map(String::as_str), Some("a"));
    assert_eq!(told.last().map(String::as_str), Some("b"));
    // Each new one went straight after a, so they read newest first.
    assert_eq!(told[1], "x19");
    assert_eq!(told[20], "x0");
    let _ = (b, between);
}

#[test]
fn events_cut_out_are_put_back_far_away_with_what_they_took() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    let a = book.event("a");
    let b = book.event("b");
    let c = book.event("c");
    let d = book.event("d");
    let impact = book
        .story
        .add_joined("impact", &[("event", &b), ("target", &mira)])
        .unwrap();
    book.set(&impact, "amount", "-2");

    // `dd`, then `p` after d: b and c go to the end, b's impact with it.
    book.story.delete_objects(&[b.clone(), c.clone()]).unwrap();
    assert_eq!(book.told(), ["a", "d"]);
    book.story
        .put_events(&[b.clone(), c.clone()], &d, true, Order::Telling)
        .unwrap();
    assert_eq!(book.told(), ["a", "d", "b", "c"]);
    let world = book.story.world().unwrap();
    assert!(world.contains(&impact));
    assert_eq!(world.number(&impact, "amount"), Some(-2));
    // Before a, too; and next to itself makes no sense.
    book.story
        .put_events(std::slice::from_ref(&c), &a, false, Order::Telling)
        .unwrap();
    assert_eq!(book.told(), ["c", "a", "d", "b"]);
    assert!(
        book.story
            .put_events(std::slice::from_ref(&c), &c, true, Order::Telling)
            .is_err()
    );
}

#[test]
fn story_time_is_its_own_order_and_a_late_telling_is_marked() {
    let mut book = Book::new();
    let a = book.event("a");
    let b = book.event("b");
    let c = book.event("c");
    assert_eq!(book.in_time(), ["a", "b", "c"]);
    // c happened first: told last, a flashback.
    book.story
        .move_events(std::slice::from_ref(&c), -2, Order::Time)
        .unwrap();
    assert_eq!(book.in_time(), ["c", "a", "b"]);
    assert_eq!(book.told(), ["a", "b", "c"]);
    let world = book.story.world().unwrap();
    let told = plot::telling(&world);
    let late = plot::out_of_time(&world, &told);
    assert_eq!(late.len(), 1);
    assert!(late.contains(&c));
    let _ = (a, b);
}

#[test]
fn chapters_and_parts_move_in_the_book() {
    let mut book = Book::new();
    let climb = book.add("part", "The Climb");
    let fall = book.add("part", "The Fall");
    let one = book.add("chapter", "One");
    let two = book.add("chapter", "Two");
    let three = book.add("chapter", "Three");
    book.set(&one, "part", "The Climb");
    book.set(&two, "part", "The Climb");
    book.set(&three, "part", "The Fall");
    assert_eq!(book.chapters(), ["One", "Two", "Three"]);

    // Two, moved one place later, goes past the end of its part into the next.
    assert!(book.story.move_in_book(&two, 1).unwrap());
    let world = book.story.world().unwrap();
    assert_eq!(world.reference(&two, "part"), Some(fall.clone()));
    assert_eq!(book.chapters(), ["One", "Two", "Three"]);
    book.story.move_in_book(&two, 1).unwrap();
    assert_eq!(book.chapters(), ["One", "Three", "Two"]);
    // A part takes its chapters with it.
    book.story.move_in_book(&fall, -1).unwrap();
    assert_eq!(book.chapters(), ["Three", "Two", "One"]);
    // Events are not moved this way.
    let event = book.event("a");
    assert!(book.story.move_in_book(&event, 1).is_err());
    let _ = climb;
}

#[test]
fn the_book_is_made_of_scenes_one_for_each_event_on_the_page_until_the_author_joins_them() {
    let mut book = Book::new();
    let one = book.add("chapter", "One");
    let a = book.event("Mira climbs");
    let b = book.event("The letter");
    let c = book.event("Years before, Oswin");
    let d = book.event("The stair falls");
    for event in [&a, &b, &c, &d] {
        book.put_in(event, &one);
    }
    book.set(&c, "shown", "backstory");
    let world = book.story.world().unwrap();
    let told = plot::telling(&world);
    let slots = plot::scenes(&world, &told);
    let firsts: Vec<&str> = slots.iter().map(|slot| world.name(&slot.events[0])).collect();
    // The backstory is in no scene of its own.
    assert_eq!(firsts, ["Mira climbs", "The letter", "The stair falls"]);
    assert!(
        slots
            .iter()
            .all(|slot| slot.scene.is_none() && slot.chapter == Some(one.clone()))
    );

    // A scene the author makes, telling two events, is one scene, where its
    // first event falls.
    let scene = book.add("scene", "On the stair");
    book.set(&scene, "tells", "Mira climbs, The stair falls");
    let world = book.story.world().unwrap();
    let told = plot::telling(&world);
    let slots = plot::scenes(&world, &told);
    assert_eq!(slots.len(), 2);
    assert_eq!(slots[0].scene, Some(scene.clone()));
    assert_eq!(slots[0].events, [a.clone(), d.clone()]);
    assert_eq!(slots[1].events, std::slice::from_ref(&b));
}

#[test]
fn a_fortune_line_is_the_running_sum_of_impacts_in_telling_order() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    let events: Vec<Id> = ["a", "b", "c"].iter().map(|name| book.event(name)).collect();
    for (event, amount) in [(&events[0], "2"), (&events[2], "-3")] {
        let impact = book
            .story
            .add_joined("impact", &[("event", event), ("target", &mira)])
            .unwrap();
        book.set(&impact, "amount", amount);
    }
    let world = book.story.world().unwrap();
    let told = plot::telling(&world);
    let by_event = plot::impacts_by_event(&world);
    assert_eq!(plot::fortune(&by_event, &told, &mira), [2, 2, -1]);
}

#[test]
fn a_character_knows_from_when_it_happened_and_the_reader_from_when_it_is_told() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    let oswin = book.add("character", "Oswin Hale");
    let burn = book.event("Oswin burns the letter");
    let meet = book.event("Mira meets Oswin");
    let reveal = book.event("The ash in the grate");
    for event in [&meet, &reveal] {
        book.set(event, "who", "Mira Castellan, Oswin Hale");
    }
    let fact = book.add("fact", "Oswin burned the letter");
    let lie = book.add("fact", "The letter never came");
    book.set(&lie, "truth", "false");
    // Oswin knows from the burning; Mira believes the lie from the start;
    // the reader learns the truth only at the reveal.
    let his = book
        .story
        .add_joined("knowledge", &[("fact", &fact), ("holder", &oswin)])
        .unwrap();
    book.set(&his, "since", "Oswin burns the letter");
    let hers = book
        .story
        .add_joined("knowledge", &[("fact", &lie), ("holder", &mira)])
        .unwrap();
    book.set(&hers, "how", "believes it wrongly");
    let reader = book.story.add_joined("knowledge", &[("fact", &fact)]).unwrap();
    book.set(&reader, "reader", "yes");
    book.set(&reader, "since", "The ash in the grate");

    let world = book.story.world().unwrap();
    let told = plot::telling(&world);
    let at_meeting = plot::knowing(&world, &meet, &told);
    let knower = |knowing: &plot::Knowing, who: &Id| knowing.characters.iter().find(|k| k.id == *who).cloned().unwrap();
    assert_eq!(knower(&at_meeting, &oswin).knows, std::slice::from_ref(&fact));
    assert!(knower(&at_meeting, &mira).knows.is_empty());
    assert_eq!(knower(&at_meeting, &mira).believes, std::slice::from_ref(&lie));
    assert!(at_meeting.reader.is_empty());
    let at_reveal = plot::knowing(&world, &reveal, &told);
    assert_eq!(at_reveal.reader, std::slice::from_ref(&fact));

    // Moved to the end of the telling, an event never placed in story time
    // happens where it is told: Oswin no longer knows at the meeting.
    book.story
        .move_events(std::slice::from_ref(&burn), 2, Order::Telling)
        .unwrap();
    let world = book.story.world().unwrap();
    let told = plot::telling(&world);
    assert_eq!(told.last(), Some(&burn));
    assert!(knower(&plot::knowing(&world, &meet, &told), &oswin).knows.is_empty());

    // Put back first in story time, it is a flashback: told last, it
    // happens first, and Oswin knows at the meeting again.
    book.story
        .move_events(std::slice::from_ref(&burn), -2, Order::Time)
        .unwrap();
    assert_eq!(
        book.in_time().first().map(String::as_str),
        Some("Oswin burns the letter")
    );
    let world = book.story.world().unwrap();
    let told = plot::telling(&world);
    assert_eq!(told.last(), Some(&burn));
    assert_eq!(knower(&plot::knowing(&world, &meet, &told), &oswin).knows, [fact]);
}

/// A scene is held to the ceilings of the chapter the book puts it in: the
/// chapter of the first of its events to be told, whichever it lists
/// first. (D-035)
#[test]
fn a_scene_is_held_to_the_ceiling_of_the_chapter_the_book_puts_it_in() {
    let mut book = Book::new();
    let gentle = book.add("chapter", "Gentle");
    let harsh = book.add("chapter", "Harsh");
    book.set(&gentle, "violence_ceiling", "0");
    book.set(&harsh, "violence_ceiling", "4");
    let quarrel = book.event("The quarrel");
    book.put_in(&quarrel, &harsh);
    let supper = book.event("Supper");
    book.put_in(&supper, &gentle);
    let scene = book.add("scene", "Supper");
    // The quarrel is listed first, but supper is told first.
    book.set(&scene, "tells", "The quarrel, Supper");
    book.set(&scene, "violence", "4");
    let world = book.story.world().unwrap();
    let slots = plot::scenes(&world, &plot::telling(&world));
    let slot = slots.iter().find(|slot| slot.scene.as_ref() == Some(&scene)).unwrap();
    assert_eq!(slot.chapter, Some(gentle.clone()));
    assert_eq!(storypnt::content::level(&world, &scene, "violence"), Some(0));
}

/// More than one scene can tell the same event (from two points of view):
/// each is placed with it, in its chapter.
#[test]
fn a_second_scene_telling_the_same_event_is_placed_with_that_event() {
    let mut book = Book::new();
    let night = book.add("chapter", "The Night");
    let fire = book.event("The fire");
    book.put_in(&fire, &night);
    let ada = book.add("scene", "Ada's night");
    book.set(&ada, "tells", "The fire");
    let bram = book.add("scene", "Bram's night");
    book.set(&bram, "tells", "The fire");
    let world = book.story.world().unwrap();
    let slots = plot::scenes(&world, &plot::telling(&world));
    let placed: Vec<(Option<Id>, Vec<Id>, Option<Id>)> = slots
        .into_iter()
        .map(|slot| (slot.scene, slot.events, slot.chapter))
        .collect();
    assert_eq!(
        placed,
        [
            (Some(ada), vec![fire.clone()], Some(night.clone())),
            (Some(bram), vec![fire], Some(night)),
        ]
    );
}

/// Something learned at an event that is then deleted is known at no point,
/// not from the start: nothing dates it any more. (KNOW-001)
#[test]
fn a_secret_learned_at_a_deleted_event_is_not_known_from_the_start() {
    let mut book = Book::new();
    let ada = book.add("character", "Ada");
    let arrives = book.event("Ada arrives");
    book.set(&arrives, "who", "Ada");
    let reads = book.event("Ada reads the letter");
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

/// A beat template's events come in at the end of the telling, each a
/// placeholder with a note on its beat, in the arc given; one undo takes
/// them all back. (PLOT-010, FILE-008)
#[test]
fn a_beat_template_adds_its_events_to_an_arc_in_one_change() {
    use storypnt::beats;
    let folder = common::Folder::new();
    let mut story = storypnt::tools::Story::create(&folder.file("b.storypnt")).unwrap();
    let world = story.world().unwrap();
    let arc_kind = world.kind_by_key("arc").unwrap().id.clone();
    let character = world.kind_by_key("character").unwrap().id.clone();
    let arc = story.add_object(&arc_kind, "The theft").unwrap();
    let mira = story.add_object(&character, "Mira").unwrap();
    let first = story.add_event_near(None, true, "Mira wakes").unwrap();

    let template = beats::named("mystery").unwrap();
    let added = story.add_beats(template, Some(&arc)).unwrap();
    assert_eq!(added.len(), template.beats.len());
    let world = story.world().unwrap();
    let told = storypnt::plot::telling(&world);
    assert_eq!(told[0], first, "the beats come after what the story tells already");
    assert_eq!(&told[1..], added.as_slice());
    assert_eq!(world.name(&added[0]), "The crime");
    assert!(world.text(&added[0], "notes").unwrap().starts_with("placeholder: "));
    assert!(
        added
            .iter()
            .all(|event| world.references(event, "arcs") == [arc.clone()])
    );

    // Not an arc: refused, and nothing added.
    let refused = story.add_beats(template, Some(&mira)).unwrap_err();
    assert_eq!(refused, "Mira is not an arc");

    story.undo().unwrap();
    let world = story.world().unwrap();
    assert_eq!(storypnt::plot::telling(&world), [first]);
}

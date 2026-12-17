//! The story model beyond one object and its fields: relationships held each
//! way, static and dynamic people, fields held static, locks, kinds and
//! fields of the author's own, and content levels under their ceilings.
//! (D-030, D-034, D-035, WORLD-003, WORLD-007, WORLD-009)

mod common;

use common::Folder;
use storypnt::content;
use storypnt::model::{Id, Shape, Side, Value};
use storypnt::plot;
use storypnt::tools::{DefinitionTarget, Order, Story};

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

    fn try_set(&mut self, object: &Id, key: &str, text: &str) -> Result<bool, String> {
        let field = self.field(object, key);
        self.story.set_text(object, &field, Side::Both, text)
    }

    fn set_side(&mut self, object: &Id, key: &str, side: Side, text: &str) {
        let field = self.field(object, key);
        self.story.set_text(object, &field, side, text).unwrap();
    }

    fn shown(&mut self, object: &Id, key: &str, side: Side) -> String {
        let sheet = self.story.world().unwrap().sheet(object).unwrap();
        let row = sheet
            .rows
            .into_iter()
            .find(|row| row.field.key == key && row.side == side);
        row.unwrap().shown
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

    /// What `object` holds for `key` (on `side`) just after `event`.
    fn after(&mut self, object: &Id, key: &str, side: Side, event: &Id) -> Option<Value> {
        let field = self.field(object, key);
        let world = self.story.world().unwrap();
        let told = plot::telling(&world);
        let standing = plot::standing(&world, object, event, &told);
        standing.get(&(field, side)).and_then(|it| it.value.clone())
    }
}

// ---- relationships (D-034) ----

#[test]
fn a_relationship_joins_two_characters_and_holds_its_fields_each_way() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    let oswin = book.add("character", "Oswin Hale");
    let pair = book.story.add_relationship(&mira, &oswin).unwrap();

    let world = book.story.world().unwrap();
    assert_eq!(world.name(&pair), "Mira Castellan ⇄ Oswin Hale");
    assert_eq!(world.direction(&pair, Side::AB), "Mira → Oswin");
    assert_eq!(world.direction(&pair, Side::BA), "Oswin → Mira");
    assert_eq!(world.relationships_of(&mira), std::slice::from_ref(&pair));
    assert_eq!(world.relationships_of(&oswin), std::slice::from_ref(&pair));
    // Trust is held each way: a row for each direction, and a value for each.
    let sheet = world.sheet(&pair).unwrap();
    let sides: Vec<Side> = sheet
        .rows
        .iter()
        .filter(|row| row.field.key == "trust")
        .map(|row| row.side)
        .collect();
    assert_eq!(sides, [Side::AB, Side::BA]);
    book.set_side(&pair, "trust", Side::AB, "2");
    book.set_side(&pair, "trust", Side::BA, "8");
    assert_eq!(book.shown(&pair, "trust", Side::AB), "2");
    assert_eq!(book.shown(&pair, "trust", Side::BA), "8");
    // Tension is between them, held once.
    book.set(&pair, "tension", "6");
    assert_eq!(book.shown(&pair, "tension", Side::Both), "6");
    let trust = book.field(&pair, "trust");
    let error = book.story.set_text(&pair, &trust, Side::Both, "5").unwrap_err();
    assert!(error.contains("say which way"), "{error}");

    // The same two people have one relationship, whichever way round.
    assert_eq!(book.story.add_relationship(&mira, &oswin).unwrap(), pair);
    assert_eq!(book.story.add_relationship(&oswin, &mira).unwrap(), pair);
    assert!(book.story.add_relationship(&mira, &mira).is_err());
    let stair = book.add("place", "The Salt Stair");
    assert!(book.story.add_relationship(&mira, &stair).is_err());
}

#[test]
fn a_relationship_cannot_be_pointed_twice_at_one_person_or_doubled() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    let oswin = book.add("character", "Oswin Hale");
    let bram = book.add("character", "Bram");
    let pair = book.story.add_relationship(&mira, &oswin).unwrap();
    let other = book.story.add_relationship(&mira, &bram).unwrap();

    let b = book.field(&pair, "b");
    let error = book
        .story
        .set_value(&pair, &b, Side::Both, Some(Value::Text(mira.0.clone())))
        .unwrap_err();
    assert!(error.contains("two different characters"), "{error}");
    let error = book
        .story
        .set_value(&other, &b, Side::Both, Some(Value::Text(oswin.0.clone())))
        .unwrap_err();
    assert!(error.contains("already has a relationship"), "{error}");
}

// ---- static and dynamic (D-030, D-034) and the story at a point (WORLD-009) ----

#[test]
fn a_static_character_takes_no_change_from_an_event_and_a_dynamic_one_does() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    book.set(&mira, "warmth", "5");
    let opening = book.story.add_event_near(None, true, "The stair gives way").unwrap();
    let blow = book.story.add_event_near(None, true, "Oswin lies").unwrap();

    // Mira starts static: an event may not change her fields.
    let impact = book
        .story
        .add_joined("impact", &[("event", &blow), ("target", &mira)])
        .unwrap();
    let warmth = book.field(&mira, "warmth");
    let on = book.field(&impact, "field");
    let error = book
        .story
        .set_value(&impact, &on, Side::Both, Some(Value::Text(warmth.0.clone())))
        .unwrap_err();
    assert!(error.contains("static"), "{error}");

    // Made dynamic, she can be changed, from that event on.
    book.set(&mira, "over_time", "dynamic");
    book.story
        .set_value(&impact, &on, Side::Both, Some(Value::Text(warmth.0.clone())))
        .unwrap();
    book.set(&impact, "change", "+2");
    assert_eq!(
        book.after(&mira, "warmth", Side::Both, &opening),
        Some(Value::Number(5))
    );
    assert_eq!(book.after(&mira, "warmth", Side::Both, &blow), Some(Value::Number(7)));
    let world = book.story.world().unwrap();
    let told = plot::telling(&world);
    let standing = plot::standing(&world, &mira, &blow, &told);
    assert_eq!(standing[&(warmth.clone(), Side::Both)].moved_by, Some(blow.clone()));
    // A change that is not a step sets the value outright.
    book.set(&impact, "change", "1");
    assert_eq!(book.after(&mira, "warmth", Side::Both, &blow), Some(Value::Number(1)));
    // And one the field cannot hold is refused.
    assert!(book.try_set(&impact, "change", "very warm").is_err());

    // Made static again, events pass her by.
    book.set(&mira, "over_time", "static");
    assert_eq!(book.after(&mira, "warmth", Side::Both, &blow), Some(Value::Number(5)));
}

#[test]
fn a_field_held_static_is_never_moved_by_an_event() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    let stair = book.add("place", "The Salt Stair");
    let warmth = book.field(&mira, "warmth");
    // Only a dynamic character's fields can be held: a static one's all are.
    assert!(book.story.toggle_hold(&mira, &warmth).is_err());
    book.set(&mira, "over_time", "dynamic");
    book.set(&mira, "warmth", "5");
    let blow = book.story.add_event_near(None, true, "Oswin lies").unwrap();
    book.impact(&blow, &mira, "warmth", "-3");
    assert_eq!(book.after(&mira, "warmth", Side::Both, &blow), Some(Value::Number(2)));

    assert!(book.story.toggle_hold(&mira, &warmth).unwrap());
    let world = book.story.world().unwrap();
    assert!(
        world
            .sheet(&mira)
            .unwrap()
            .rows
            .iter()
            .any(|row| row.field.key == "warmth" && row.held)
    );
    assert_eq!(book.after(&mira, "warmth", Side::Both, &blow), Some(Value::Number(5)));
    assert_eq!(
        book.story.undo().unwrap().unwrap().text,
        "hold warmth on Mira Castellan static"
    );
    assert_eq!(book.after(&mira, "warmth", Side::Both, &blow), Some(Value::Number(2)));

    // A place has no "over time": holding is for people and relationships.
    let danger = book.field(&stair, "danger");
    assert!(book.story.toggle_hold(&stair, &danger).is_err());
}

#[test]
fn an_impact_on_a_relationship_moves_the_way_it_is_told_to() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    let oswin = book.add("character", "Oswin Hale");
    let pair = book.story.add_relationship(&mira, &oswin).unwrap();
    book.set(&pair, "over_time", "dynamic");
    book.set_side(&pair, "trust", Side::AB, "8");
    book.set_side(&pair, "trust", Side::BA, "8");
    let lie = book.story.add_event_near(None, true, "Oswin lies").unwrap();
    let impact = book.impact(&lie, &pair, "trust", "-3");

    // Both ways, unless told otherwise.
    assert_eq!(book.after(&pair, "trust", Side::AB, &lie), Some(Value::Number(5)));
    assert_eq!(book.after(&pair, "trust", Side::BA, &lie), Some(Value::Number(5)));
    // Mira's trust in Oswin falls; his in her does not.
    book.set(&impact, "direction", "first to second");
    assert_eq!(book.after(&pair, "trust", Side::AB, &lie), Some(Value::Number(5)));
    assert_eq!(book.after(&pair, "trust", Side::BA, &lie), Some(Value::Number(8)));
}

#[test]
fn a_static_relationship_takes_no_change_from_an_event() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    let oswin = book.add("character", "Oswin Hale");
    let pair = book.story.add_relationship(&mira, &oswin).unwrap();
    let lie = book.story.add_event_near(None, true, "Oswin lies").unwrap();

    // A relationship starts static, as a character does, and is refused
    // in the same words.
    let impact = book
        .story
        .add_joined("impact", &[("event", &lie), ("target", &pair)])
        .unwrap();
    let trust = book.field(&pair, "trust");
    let on = book.field(&impact, "field");
    let error = book
        .story
        .set_value(&impact, &on, Side::Both, Some(Value::Text(trust.0.clone())))
        .unwrap_err();
    assert!(error.contains("static"), "{error}");
}

/// Moving the event that carries an impact takes the change with it: put
/// before another event, the change is already there at that one; put
/// back, it is not. (PLOT-011)
#[test]
fn moving_an_event_moves_the_change_it_makes() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    book.set(&mira, "over_time", "dynamic");
    book.set(&mira, "warmth", "5");
    let stair = book.story.add_event_near(None, true, "The stair gives way").unwrap();
    let lie = book.story.add_event_near(None, true, "Oswin lies").unwrap();
    book.impact(&lie, &mira, "warmth", "+2");
    assert_eq!(book.after(&mira, "warmth", Side::Both, &stair), Some(Value::Number(5)));

    assert!(
        book.story
            .move_events(std::slice::from_ref(&lie), -1, Order::Telling)
            .unwrap()
    );
    assert_eq!(book.after(&mira, "warmth", Side::Both, &stair), Some(Value::Number(7)));

    assert!(
        book.story
            .move_events(std::slice::from_ref(&lie), 1, Order::Telling)
            .unwrap()
    );
    assert_eq!(book.after(&mira, "warmth", Side::Both, &stair), Some(Value::Number(5)));
}

/// What counts is when an event happens, not where the book tells it: an
/// event told second but set earlier in the story's world has already
/// changed a dynamic character by the event told first. (WORLD-011, PLOT-011)
#[test]
fn a_change_holds_from_when_its_event_happens_not_from_where_it_is_told() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    book.set(&mira, "over_time", "dynamic");
    book.set(&mira, "warmth", "5");
    let stair = book.story.add_event_near(None, true, "The stair gives way").unwrap();
    let lie = book.story.add_event_near(None, true, "Oswin lies").unwrap();
    book.impact(&lie, &mira, "warmth", "+2");
    assert_eq!(book.after(&mira, "warmth", Side::Both, &stair), Some(Value::Number(5)));

    // Set the lie earlier in story time only, by its time field.
    book.set(&stair, "time", "20");
    book.set(&lie, "time", "10");
    let told = plot::telling(&book.story.world().unwrap());
    assert_eq!(told, [stair.clone(), lie.clone()]);
    assert_eq!(book.after(&mira, "warmth", Side::Both, &stair), Some(Value::Number(7)));

    // Set back later, it no longer reaches the stair.
    book.set(&lie, "time", "30");
    assert_eq!(book.after(&mira, "warmth", Side::Both, &stair), Some(Value::Number(5)));

    // Moved earlier in the story-time order, as the plot does it, the same.
    assert!(
        book.story
            .move_events(std::slice::from_ref(&lie), -1, Order::Time)
            .unwrap()
    );
    let told = plot::telling(&book.story.world().unwrap());
    assert_eq!(told, [stair.clone(), lie.clone()]);
    assert_eq!(book.after(&mira, "warmth", Side::Both, &stair), Some(Value::Number(7)));
}

/// On a dynamic relationship, one field held static keeps its value in
/// both directions while an event still moves its other fields. (WORLD-014)
#[test]
fn a_field_held_static_on_a_relationship_stays_while_the_others_move() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    let oswin = book.add("character", "Oswin Hale");
    let pair = book.story.add_relationship(&mira, &oswin).unwrap();
    book.set(&pair, "over_time", "dynamic");
    book.set_side(&pair, "trust", Side::AB, "8");
    book.set_side(&pair, "trust", Side::BA, "8");
    book.set(&pair, "tension", "4");
    let lie = book.story.add_event_near(None, true, "Oswin lies").unwrap();
    book.impact(&lie, &pair, "trust", "-3");
    book.impact(&lie, &pair, "tension", "+2");
    assert_eq!(book.after(&pair, "trust", Side::AB, &lie), Some(Value::Number(5)));
    assert_eq!(book.after(&pair, "trust", Side::BA, &lie), Some(Value::Number(5)));

    let trust = book.field(&pair, "trust");
    assert!(book.story.toggle_hold(&pair, &trust).unwrap());
    assert_eq!(book.after(&pair, "trust", Side::AB, &lie), Some(Value::Number(8)));
    assert_eq!(book.after(&pair, "trust", Side::BA, &lie), Some(Value::Number(8)));
    assert_eq!(book.after(&pair, "tension", Side::Both, &lie), Some(Value::Number(6)));
}

#[test]
fn a_locked_object_says_so_until_it_is_unlocked() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    assert!(book.story.toggle_lock(&mira).unwrap());
    assert!(book.story.world().unwrap().sheet(&mira).unwrap().locked);
    assert_eq!(book.story.undo().unwrap().unwrap().text, "lock Mira Castellan");
    assert!(!book.story.world().unwrap().sheet(&mira).unwrap().locked);
}

// ---- kinds and fields of the author's own (WORLD-003) ----

#[test]
fn a_kind_of_the_authors_own_is_named_and_takes_fields_of_any_type() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    let ship = book.story.add_kind("ship").unwrap();
    let world = book.story.world().unwrap();
    let kind = world.kind(&ship).unwrap();
    assert_eq!(
        (kind.label.as_str(), kind.plural.as_str(), kind.built_in),
        ("ship", "Ships", false)
    );
    assert!(book.story.add_kind("Ship").is_err());
    assert!(book.story.add_kind("  ").is_err());

    let kestrel = book.story.add_object(&ship, "The Kestrel").unwrap();
    let speed = book.story.add_field(&ship, "speed", "dial").unwrap();
    let captain = book.story.add_field(&ship, "captain", "ref").unwrap();
    assert!(book.story.add_field(&ship, "Speed", "line").is_err());
    let error = book.story.add_field(&ship, "crew", "list").unwrap_err();
    assert!(error.contains("dial"), "{error}");

    book.story.set_text(&kestrel, &speed, Side::Both, "7").unwrap();
    book.story
        .set_text(&kestrel, &captain, Side::Both, "Mira Castellan")
        .unwrap();
    let world = book.story.world().unwrap();
    assert_eq!(world.reference(&kestrel, "captain"), Some(mira.clone()));
    assert!(matches!(world.field(&speed).unwrap().shape, Shape::Dial(_)));

    // A field of its own can be taken away and brought back with its values.
    book.story.remove_field(&speed).unwrap();
    assert!(
        book.story
            .world()
            .unwrap()
            .sheet(&kestrel)
            .unwrap()
            .rows
            .iter()
            .all(|row| row.field.id != speed)
    );
    book.story.undo().unwrap();
    assert_eq!(book.shown(&kestrel, "speed", Side::Both), "7");
    // What storypnt relies on stays.
    let name = book.field(&mira, "name");
    assert!(book.story.remove_field(&name).is_err());
    let character = book.kind("character");
    assert!(book.story.remove_kind(&character).is_err());

    // The kind can go too, its objects with it, and undo brings all back.
    book.story.remove_kind(&ship).unwrap();
    let world = book.story.world().unwrap();
    assert!(world.kind(&ship).is_none());
    assert!(!world.contains(&kestrel));
    book.story.undo().unwrap();
    assert_eq!(book.story.world().unwrap().name(&kestrel), "The Kestrel");
}

#[test]
fn a_definition_is_edited_as_text_and_read_back() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira Castellan");
    book.set(&mira, "agency", "1");
    let agency = book.field(&mira, "agency");
    let target = DefinitionTarget::Field(agency.clone());
    let text = book.story.definition_text(&target).unwrap();
    assert!(text.contains("label: agency"), "{text}");
    assert!(text.contains("range: 0 to 10"), "{text}");
    assert!(text.contains("  0 to 1: swept along by events"), "{text}");

    let edited = text
        .replace("label: agency", "label: drive")
        .replace("swept along by events", "a leaf on the water");
    assert!(book.story.define(&target, &edited).unwrap());
    let world = book.story.world().unwrap();
    let field = world.field(&agency).unwrap();
    assert_eq!(field.label, "drive");
    let Shape::Dial(dial) = &field.shape else {
        panic!("agency is a dial")
    };
    assert_eq!(dial.words(1), "a leaf on the water");
    // Saving it unchanged changes nothing.
    let again = book.story.definition_text(&target).unwrap();
    assert!(!book.story.define(&target, &again).unwrap());
    // A band outside the range is refused, and nothing changes.
    let broken = again.replace("  9 to 10:", "  9 to 12:");
    assert!(book.story.define(&target, &broken).is_err());
    // Undo puts the whole definition back.
    book.story.undo().unwrap();
    let world = book.story.world().unwrap();
    assert_eq!(world.field(&agency).unwrap().label, "agency");

    // Renaming an option renames it wherever it is held.
    book.set(&mira, "role", "minor");
    let role = DefinitionTarget::Field(book.field(&mira, "role"));
    let text = book.story.definition_text(&role).unwrap();
    book.story
        .define(&role, &text.replace("  - minor", "  - walk-on"))
        .unwrap();
    assert_eq!(book.shown(&mira, "role", Side::Both), "walk-on");

    // A kind's definition is its name, one and many.
    let character = DefinitionTarget::Kind(book.kind("character"));
    let text = book.story.definition_text(&character).unwrap();
    book.story
        .define(&character, &text.replace("plural: Characters", "plural: People"))
        .unwrap();
    assert_eq!(
        book.story.world().unwrap().kind_by_key("character").unwrap().plural,
        "People"
    );
}

// ---- content levels and ceilings (D-035) ----

#[test]
fn a_content_level_is_held_down_by_the_lowest_ceiling_over_it() {
    let mut book = Book::new();
    let story_object = book.story.world().unwrap().story().unwrap().id.clone();
    let part = book.add("part", "The Climb");
    let chapter = book.add("chapter", "The Letter");
    book.set(&chapter, "part", "The Climb");
    let event = book.story.add_event_near(None, true, "They kiss on the stair").unwrap();
    book.set(&event, "chapter", "The Letter");
    let scene = book.add("scene", "");
    book.set(&scene, "tells", "They kiss on the stair");
    book.set(&scene, "sex", "4");

    let world = book.story.world().unwrap();
    assert_eq!(content::ceiling(&world, &scene, "sex"), None);
    assert_eq!(content::level(&world, &scene, "sex"), Some(4));

    book.set(&story_object, "sex_ceiling", "3");
    let world = book.story.world().unwrap();
    assert_eq!(
        content::ceiling(&world, &scene, "sex"),
        Some((3, "the story".to_string()))
    );
    assert_eq!(content::level(&world, &scene, "sex"), Some(3));

    book.set(&part, "sex_ceiling", "2");
    book.set(&chapter, "sex_ceiling", "5");
    let world = book.story.world().unwrap();
    assert_eq!(
        content::ceiling(&world, &scene, "sex"),
        Some((2, "part The Climb".to_string()))
    );
    assert_eq!(content::level(&world, &scene, "sex"), Some(2));
    // The event sits under the same ceilings; violence has none.
    assert_eq!(content::ceiling(&world, &event, "sex").map(|(n, _)| n), Some(2));
    assert_eq!(content::ceiling(&world, &scene, "violence"), None);
    assert_eq!(content::level(&world, &scene, "violence"), None);
}

#[test]
fn a_dial_of_the_authors_own_marked_as_content_takes_a_ceiling_as_the_built_in_ones_do() {
    let mut book = Book::new();
    let (event_kind, story_kind) = (book.kind("event"), book.kind("story"));
    let drugs = book.story.add_field(&event_kind, "drug use", "dial").unwrap();
    let cap = book.story.add_field(&story_kind, "drug use ceiling", "dial").unwrap();
    let mark = |book: &mut Book, field: &Id, ceiling: &str| {
        let target = DefinitionTarget::Field(field.clone());
        let text = book.story.definition_text(&target).unwrap();
        assert!(
            text.contains("\ncontent: \n") && text.contains("\nceiling: no\n"),
            "{text}"
        );
        let text = text
            .replace("\ncontent: \n", "\ncontent: drugs\n")
            .replace("\nceiling: no\n", &format!("\nceiling: {ceiling}\n"));
        book.story.define(&target, &text)
    };
    mark(&mut book, &drugs, "no").unwrap();
    mark(&mut book, &cap, "yes").unwrap();

    let event = book.story.add_event_near(None, true, "The party on the quay").unwrap();
    book.story.set_text(&event, &drugs, Side::Both, "4").unwrap();
    let world = book.story.world().unwrap();
    assert_eq!(
        content::levels_of(&world, &event_kind).last(),
        Some(&("drug_use".to_string(), "drugs".to_string()))
    );
    assert_eq!(content::level(&world, &event, "drugs"), Some(4));
    let story_object = world.story().unwrap().id.clone();
    book.story.set_text(&story_object, &cap, Side::Both, "1").unwrap();
    let world = book.story.world().unwrap();
    assert_eq!(
        content::ceiling(&world, &event, "drugs"),
        Some((1, "the story".to_string()))
    );
    assert_eq!(content::level(&world, &event, "drugs"), Some(1));

    // A ceiling where nothing sits under it, or capping nothing, is refused.
    let character = book.kind("character");
    let nerve = book.story.add_field(&character, "nerve", "dial").unwrap();
    let error = mark(&mut book, &nerve, "yes").unwrap_err();
    assert!(error.contains("the story, a part or a chapter"), "{error}");
    let target = DefinitionTarget::Field(cap.clone());
    let text = book.story.definition_text(&target).unwrap();
    let error = book
        .story
        .define(&target, &text.replace("\ncontent: drugs\n", "\ncontent: \n"))
        .unwrap_err();
    assert!(error.contains("say which"), "{error}");
}

// ---- what the M1 review found ----

/// A change to a reference is kept as the object it names, so renaming the
/// object later does not lose it; it reads by the new name. (WORLD-009)
#[test]
fn an_impact_that_hands_an_item_to_someone_survives_their_renaming() {
    let mut book = Book::new();
    let bram = book.add("character", "Bram");
    let letter = book.add("item", "The letter");
    let taken = book.story.add_event_near(None, true, "Bram takes the letter").unwrap();
    let impact = book.impact(&taken, &letter, "holder", "Bram");
    let holder = Some(Value::Text(bram.0.clone()));
    assert_eq!(book.after(&letter, "holder", Side::Both, &taken), holder);
    book.set(&bram, "name", "Bram Okafor");
    assert_eq!(book.after(&letter, "holder", Side::Both, &taken), holder);
    let world = book.story.world().unwrap();
    assert_eq!(world.change_words(&impact).as_deref(), Some("Bram Okafor"));
}

/// storypnt acts on some options by their words: they keep them, so a
/// dynamic character stays dynamic and an event on the page stays in the
/// book. Options can still be added.
#[test]
fn the_options_storypnt_reads_keep_their_words() {
    let mut book = Book::new();
    let mira = book.add("character", "Mira");
    book.set(&mira, "over_time", "dynamic");
    let target = DefinitionTarget::Field(book.field(&mira, "over_time"));
    let text = book.story.definition_text(&target).unwrap();
    let renamed = text.replace("  - dynamic\n", "  - changes\n");
    assert_ne!(text, renamed);
    let refused = book.story.define(&target, &renamed).unwrap_err();
    assert!(refused.contains("by their words"), "{refused}");
    let world = book.story.world().unwrap();
    assert!(world.is_dynamic(&mira));
    // Adding one is allowed.
    let more = text.replace("  - dynamic\n", "  - dynamic\n  - in flux\n");
    assert!(book.story.define(&target, &more).unwrap());
    // A choice storypnt does not act on can still be renamed.
    let role = DefinitionTarget::Field(book.field(&mira, "role"));
    let text = book.story.definition_text(&role).unwrap();
    let renamed = text.replace("  - ally\n", "  - friend\n");
    assert_ne!(text, renamed);
    assert!(book.story.define(&role, &renamed).unwrap());
}

/// A kind is listed by its name, so the name field of a kind of the
/// author's own stays, as storypnt's own kinds' names do.
#[test]
fn the_name_field_of_a_kind_of_the_authors_own_stays() {
    let mut book = Book::new();
    let ship = book.story.add_kind("ship").unwrap();
    let world = book.story.world().unwrap();
    let name = world
        .fields(&ship)
        .iter()
        .find(|field| field.is_name)
        .unwrap()
        .id
        .clone();
    let refused = book.story.remove_field(&name).unwrap_err();
    assert!(refused.contains("stays"), "{refused}");
    let kestrel = book.story.add_object(&ship, "The Kestrel").unwrap();
    assert_eq!(book.story.world().unwrap().name(&kestrel), "The Kestrel");
}

/// A tab typed in an option is taken as a space, not as the mark that parts
/// one setting from the next where definitions are kept.
#[test]
fn a_tab_in_an_option_is_read_as_a_space() {
    let mut book = Book::new();
    let ship = book.story.add_kind("ship").unwrap();
    let rig = book.story.add_field(&ship, "rig", "choice").unwrap();
    let target = DefinitionTarget::Field(rig);
    let text = book.story.definition_text(&target).unwrap();
    let edited = format!("{text}  - square\trigged\n");
    assert!(book.story.define(&target, &edited).unwrap());
    let world = book.story.world().unwrap();
    let Shape::Choice(options) = &world.fields(&ship).iter().find(|f| f.key == "rig").unwrap().shape else {
        panic!("rig is a choice");
    };
    assert_eq!(options.last().unwrap().label, "square rigged");
}

/// Word targets are the author's numbers and may be as large as a number
/// goes: the shares are worked out without overflowing.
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

#[test]
fn renaming_the_on_the_page_option_keeps_events_in_the_book() {
    let mut book = Book::new();
    let event = book.story.add_event_near(None, true, "The stair gives way").unwrap();
    let target = DefinitionTarget::Field(book.field(&event, "shown"));
    let text = book.story.definition_text(&target).unwrap();
    let renamed = text.replace("  - on the page\n", "  - in full\n");
    assert_ne!(text, renamed);
    let refused = book.story.define(&target, &renamed).unwrap_err();
    assert!(refused.contains("by their words"), "{refused}");
    assert_eq!(book.story.definition_text(&target).unwrap(), text);
    let world = book.story.world().unwrap();
    let scenes = plot::scenes(&world, &plot::telling(&world));
    assert_eq!(scenes.len(), 1);
    assert_eq!(scenes[0].events, [event]);
}

/// A state picture covers the object's values. The history cursor used by
/// revert --to also recovers a custom kind that was removed afterwards.
#[test]
fn reverting_to_the_state_head_restores_a_removed_kind_and_its_objects() {
    let mut book = Book::new();
    let ship = book.story.add_kind("ship").unwrap();
    let kestrel = book.story.add_object(&ship, "The Kestrel").unwrap();
    let state = book.story.make_state_version("with ships").unwrap().unwrap();
    book.story.remove_kind(&ship).unwrap();
    assert!(!book.story.world().unwrap().contains(&kestrel));
    let head = book.story.state_head(state).unwrap().unwrap();
    book.story.go_to_change(head).unwrap();
    let world = book.story.world().unwrap();
    assert_eq!(world.kind(&ship).unwrap().label, "ship");
    assert_eq!(world.name(&kestrel), "The Kestrel");
}

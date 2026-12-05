//! The brief for each scene, against the files in `tests/briefs/` (ENG-011).
//!
//! A change to what a writer is told shows up here as a difference from
//! those files, to be read and accepted on purpose: run the tests with
//! `STORYPNT_BLESS=1` to write the files afresh, then read the diff.
//!
//! The story below is made to exercise every part of a brief: people as
//! events have left them, a relationship held each way, who knows what
//! (a fact kept from the reader for now among them), a technique, content
//! levels under their ceilings, a content note, a girl of fifteen in a
//! scene, and an event told off the page.
//! (GEN-002, GEN-003, GEN-012, GEN-015, SAFE-011)

mod common;

use std::path::PathBuf;

use common::Folder;
use storypnt::compile::Book as Briefs;
use storypnt::model::{Id, Side, Value};
use storypnt::tools::Story;

struct Book {
    story: Story,
    _folder: Folder,
}

impl Book {
    fn new() -> Book {
        let folder = Folder::new();
        let story = Story::create(&folder.file("tides.storypnt")).unwrap();
        Book { story, _folder: folder }
    }

    fn add(&mut self, kind_key: &str, name: &str) -> Id {
        let kind = self.story.world().unwrap().kind_by_key(kind_key).unwrap().id.clone();
        self.story.add_object(&kind, name).unwrap()
    }

    fn field(&mut self, object: &Id, key: &str) -> Id {
        let world = self.story.world().unwrap();
        let kind = world.kind_of(object).unwrap();
        world.field_by_key(&kind.id, key).unwrap().id.clone()
    }

    fn set(&mut self, object: &Id, key: &str, text: &str) {
        self.set_side(object, key, Side::Both, text);
    }

    fn set_side(&mut self, object: &Id, key: &str, side: Side, text: &str) {
        let field = self.field(object, key);
        self.story.set_text(object, &field, side, text).unwrap();
    }

    fn story_id(&mut self) -> Id {
        self.story.world().unwrap().story().unwrap().id.clone()
    }

    fn event(&mut self, summary: &str) -> Id {
        self.story.add_event_near(None, true, summary).unwrap()
    }

    /// An impact of `event` on `target`: better or worse off by `amount`,
    /// and, if `key` is given, a change to that field.
    fn impact(&mut self, event: &Id, target: &Id, amount: &str, what: &str, change: Option<(&str, &str)>) -> Id {
        let impact = self
            .story
            .add_joined("impact", &[("event", event), ("target", target)])
            .unwrap();
        self.set(&impact, "amount", amount);
        self.set(&impact, "what", what);
        if let Some((key, change)) = change {
            let field = self.field(target, key);
            let on = self.field(&impact, "field");
            self.story
                .set_value(&impact, &on, Side::Both, Some(Value::Text(field.0.clone())))
                .unwrap();
            self.set(&impact, "change", change);
        }
        impact
    }

    /// `holder` knows `fact` (the reader, if `None`), since `since`.
    fn knows(&mut self, fact: &Id, holder: Option<&Id>, since: Option<&str>, how: &str) {
        let knowledge = match holder {
            Some(holder) => self
                .story
                .add_joined("knowledge", &[("fact", fact), ("holder", holder)])
                .unwrap(),
            None => {
                let knowledge = self.story.add_joined("knowledge", &[("fact", fact)]).unwrap();
                self.set(&knowledge, "reader", "yes");
                knowledge
            }
        };
        if let Some(since) = since {
            self.set(&knowledge, "since", since);
        }
        if !how.is_empty() {
            self.set(&knowledge, "how", how);
        }
    }

    /// Every scene's brief, in reading order, each given the prose of the
    /// scene before it.
    fn briefs(&mut self) -> Vec<String> {
        let world = self.story.world().unwrap();
        let book = Briefs::new(&world);
        let mut briefs = Vec::new();
        let mut before: Option<String> = None;
        for (at, slot) in book.scenes().iter().enumerate() {
            briefs.push(book.brief(at, before.as_deref()).unwrap().text());
            let id = slot.scene.clone().or_else(|| slot.events.first().cloned()).unwrap();
            before = self.story.prose(&id).unwrap().map(|(_, text)| text);
        }
        briefs
    }
}

/// The story the golden files are made from.
fn tides() -> Book {
    let mut book = Book::new();
    let story = book.story_id();
    for (key, text) in [
        ("name", "Tides"),
        (
            "logline",
            "A lighthouse keeper holds on to her light while the town sells it off.",
        ),
        (
            "premise",
            "Mira keeps the light at Gull Head.\n\nOswin forged the letter that closes it.",
        ),
        ("genre", "quiet historical"),
        ("pov", "close third"),
        ("tense", "past"),
        ("spelling", "English (UK)"),
        ("themes", "what is owed, pride"),
        ("words", "3000"),
        ("pace", "4"),
        ("dialogue", "3"),
        ("banned", "heart pounded, little did"),
        ("notes", "Keep the sea in every scene."),
        ("sentence", "14"),
        ("sentence_spread", "6"),
        ("paragraph", "4"),
        ("violence", "3"),
        ("violence_ceiling", "2"),
        ("sex", "3"),
    ] {
        book.set(&story, key, text);
    }
    let law = book.add("lore", "The tide law");
    book.set(&law, "sort", "law");
    book.set(&law, "details", "Nobody crosses the flats after the second bell.");

    let mira = book.add("character", "Mira Castellan");
    for (key, text) in [
        ("role", "protagonist"),
        ("pronouns", "she"),
        ("age", "34"),
        ("voice", "clipped; never apologises"),
        ("want", "to keep the light"),
        ("fear", "deep water"),
        ("over_time", "dynamic"),
        ("warmth", "3"),
        ("agency", "7"),
    ] {
        book.set(&mira, key, text);
    }
    let oswin = book.add("character", "Oswin Hale");
    for (key, text) in [
        ("role", "ally"),
        ("pronouns", "he"),
        ("age", "late forties"),
        ("adult", "yes"),
        ("honesty", "2"),
    ] {
        book.set(&oswin, key, text);
    }
    let pell = book.add("character", "Pell");
    for (key, text) in [("role", "minor"), ("pronouns", "she"), ("age", "15")] {
        book.set(&pell, key, text);
    }
    let pair = book.story.add_relationship(&mira, &oswin).unwrap();
    book.set(&pair, "kinds", "old friends");
    book.set(&pair, "over_time", "dynamic");
    book.set_side(&pair, "trust", Side::AB, "8");
    book.set_side(&pair, "trust", Side::BA, "6");

    let stair = book.add("place", "The Salt Stair");
    book.set(&stair, "sort", "a stone stair down the cliff");
    book.set(&stair, "sights", "seven landings, the sixth one cracked");
    book.set(&stair, "danger", "6");
    let light = book.add("place", "The lighthouse");
    book.set(&light, "smells", "lamp oil and salt");
    let ledger = book.add("item", "The ledger");
    book.set(&ledger, "what", "the keeper's book of every night's oil");
    book.set(&ledger, "holder", "Mira Castellan");
    let board = book.add("group", "The Harbour Board");
    book.set(&board, "aims", "to close the light and sell the head");
    let arc = book.add("arc", "Mira holds on");
    book.set(&arc, "summary", "Mira refuses to let the light go dark");

    let part = book.add("part", "Spring");
    let letter = book.add("chapter", "The Letter");
    book.set(&letter, "part", "Spring");
    let low = book.add("chapter", "Low Water");
    book.set(&low, "part", "Spring");
    book.set(&low, "paragraph", "3");
    let _ = part;

    let fall = book.event("The stair gives way");
    for (key, text) in [
        ("chapter", "The Letter"),
        ("who", "Mira Castellan, Oswin Hale"),
        ("where", "The Salt Stair"),
        ("arcs", "Mira holds on"),
        ("magnitude", "6"),
        ("tension", "7"),
        ("violence", "3"),
    ] {
        book.set(&fall, key, text);
    }
    book.impact(&fall, &mira, "-2", "she cannot climb", Some(("warmth", "+2")));
    let lie = book.event("Oswin lies about the letter");
    for (key, text) in [
        ("chapter", "The Letter"),
        ("who", "Oswin Hale, Mira Castellan, Pell"),
        ("where", "The lighthouse"),
        ("groups", "The Harbour Board"),
        ("caused_by", "The stair gives way"),
        ("magnitude", "5"),
        ("tension", "6"),
    ] {
        book.set(&lie, key, text);
    }
    let broken = book.impact(&lie, &pair, "-1", "", Some(("trust", "-3")));
    book.set(&broken, "direction", "first to second");
    let storm = book.event("The storm passes");
    book.set(&storm, "chapter", "Low Water");
    book.set(&storm, "shown", "reported");
    let found = book.event("Pell finds the ledger");
    for (key, text) in [
        ("chapter", "Low Water"),
        ("who", "Pell, Mira Castellan"),
        ("where", "The lighthouse"),
        ("magnitude", "4"),
    ] {
        book.set(&found, key, text);
    }

    let scene = book.add("scene", "The fall");
    for (key, text) in [
        ("tells", "The stair gives way"),
        ("pov", "Mira Castellan"),
        ("place", "The Salt Stair"),
        ("daytime", "first light"),
        ("goal", "to reach the boat"),
        ("words", "1200"),
        ("notes", "End on the sound of the stone hitting the water."),
    ] {
        book.set(&scene, key, text);
    }
    let lying = book.add("scene", "The lie");
    for (key, text) in [
        ("tells", "Oswin lies about the letter"),
        ("pov", "Mira Castellan"),
        ("place", "The lighthouse"),
    ] {
        book.set(&lying, key, text);
    }

    let rotten = book.add("fact", "The stair is rotten");
    book.knows(&rotten, Some(&mira), None, "saw it");
    book.knows(&rotten, None, Some("The stair gives way"), "");
    let forged = book.add("fact", "The letter is forged");
    book.set(
        &forged,
        "notes",
        "Oswin wrote it himself, copying the Board's seal from an old notice.",
    );
    book.knows(&forged, Some(&oswin), None, "");
    let sent = book.add("fact", "The Board sent the letter");
    book.set(&sent, "truth", "false");
    book.knows(
        &sent,
        Some(&mira),
        Some("Oswin lies about the letter"),
        "believes it wrongly",
    );

    let irony = book.add("technique", "The forged letter");
    for (key, text) in [
        ("sort", "dramatic irony"),
        ("about", "The letter is forged"),
        ("starts", "Oswin lies about the letter"),
        ("ends", "Pell finds the ledger"),
        ("intensity", "7"),
        ("subtlety", "5"),
    ] {
        book.set(&irony, key, text);
    }
    let topic = {
        let world = book.story.world().unwrap();
        world
            .objects_of_key("topic")
            .into_iter()
            .find(|topic| world.name(&topic.id) == "death of a parent")
            .unwrap()
            .id
            .clone()
    };
    let note = book
        .story
        .add_joined("content_note", &[("topic", &topic), ("on", &found)])
        .unwrap();
    book.set(&note, "shown", "only mentioned");

    book.story
        .save_prose(
            &scene,
            "The wind came off the flats.\n\nShe counted the landings on the way down. Seven. The sixth \
             gave under her heel, and the stone went into the sea.",
            "author",
            "",
        )
        .unwrap();
    book
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/briefs")
        .join(name)
}

#[test]
fn every_brief_of_the_book_reads_as_its_file_says() {
    let briefs = tides().briefs();
    assert_eq!(briefs.len(), 3, "two scenes made, one an event has on its own");
    let bless = std::env::var_os("STORYPNT_BLESS").is_some();
    for (n, brief) in briefs.iter().enumerate() {
        let path = golden(&format!("tides-{}.txt", n + 1));
        if bless {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, brief).unwrap();
            continue;
        }
        // A checkout may have turned the file's line endings into CRLF.
        let expected = std::fs::read_to_string(&path)
            .unwrap_or_else(|_| panic!("{} is missing: run with STORYPNT_BLESS=1", path.display()))
            .replace("\r\n", "\n");
        assert!(
            *brief == expected,
            "the brief for scene {} differs from {}; if the change is wanted, run with STORYPNT_BLESS=1 and \
             read the diff.\n--- now ---\n{brief}",
            n + 1,
            path.display()
        );
    }
}

#[test]
fn one_story_always_compiles_to_identical_bytes() {
    let mut book = tides();
    assert_eq!(book.briefs(), book.briefs());
}

#[test]
fn a_story_with_only_a_title_still_gives_a_brief() {
    let mut book = Book::new();
    book.event("Something happens");
    let briefs = book.briefs();
    assert_eq!(briefs.len(), 1);
    assert!(briefs[0].contains("# THE STORY\ntitle: tides\n"), "{}", briefs[0]);
    assert!(briefs[0].contains("1. Something happens"), "{}", briefs[0]);
}

#[test]
fn a_brief_says_what_changed_since_one_kept_from_before() {
    let mut book = tides();
    let world = book.story.world().unwrap();
    let kept = Briefs::new(&world).brief(1, None).unwrap();
    let mira = world.objects_of_key("character")[0].id.clone();
    drop(world);
    book.set(&mira, "fear", "the dark");
    let world = book.story.world().unwrap();
    let now = Briefs::new(&world).brief(1, None).unwrap();
    assert_ne!(now.fingerprint(), kept.fingerprint());
    assert_eq!(now.changed_since(&kept.text()), vec!["PEOPLE IN THIS SCENE"]);
}

#[test]
fn nobody_under_age_is_in_a_scene_that_goes_past_kissing_whatever_is_set() {
    let mut book = tides();
    let pell = book.story.world().unwrap().objects_of_key("character")[2].id.clone();
    // However the story is set, while Pell is fifteen the brief holds the
    // scene to kissing, and says why.
    let story = book.story_id();
    book.set(&story, "sex", "5");
    let held = "nothing beyond kissing in this scene, because not everyone in it is recorded as an adult: Pell";
    assert!(book.briefs()[1].contains(held));
    // An age in words is not a record of being an adult.
    book.set(&pell, "age", "nearly grown");
    assert!(book.briefs()[1].contains(held));
    book.set(&pell, "age", "18");
    assert!(!book.briefs()[1].contains("nothing beyond kissing"));
    book.set(&pell, "age", "");
    book.set(&pell, "adult", "yes");
    assert!(!book.briefs()[1].contains("nothing beyond kissing"));
}

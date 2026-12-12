//! The checks, against the file in `tests/checks/` (ENG-011).
//!
//! The story below is seeded with one mistake of every sort the checks look
//! for, and with near misses they must let pass: a technique that is paid
//! off in time, irony about something its character does not know, a
//! change to how someone sees another made with them there, an arc told
//! from start to end, and a scene whose draft is clean. A change to what
//! the checks report shows up as a difference from the file, to be read
//! and accepted on purpose: run with `STORYPNT_BLESS=1` to write it
//! afresh, then read the diff. (CHECK-001, CHECK-002, CHECK-004,
//! CHECK-006, CHECK-008, CHECK-009, TEXT-010)

mod common;

use std::collections::HashSet;
use std::path::PathBuf;

use common::Folder;
use storypnt::check::{self, Check};
use storypnt::model::{Id, Side, Value};
use storypnt::tools::Story;

struct Book {
    story: Story,
    _folder: Folder,
}

impl Book {
    fn new() -> Book {
        let folder = Folder::new();
        let story = Story::create(&folder.file("harbour.storypnt")).unwrap();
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
        let field = self.field(object, key);
        self.story.set_text(object, &field, Side::Both, text).unwrap();
    }

    fn set_all(&mut self, object: &Id, pairs: &[(&str, &str)]) {
        for (key, text) in pairs {
            self.set(object, key, text);
        }
    }

    fn event(&mut self, summary: &str, pairs: &[(&str, &str)]) -> Id {
        let event = self.story.add_event_near(None, true, summary).unwrap();
        self.set_all(&event, pairs);
        event
    }

    /// An impact of `event` on the relationship `pair`, changing `key` one
    /// way.
    fn change_seeing(&mut self, event: &Id, pair: &Id, key: &str, change: &str, direction: &str) {
        let impact = self
            .story
            .add_joined("impact", &[("event", event), ("target", pair)])
            .unwrap();
        let field = self.field(pair, key);
        let on = self.field(&impact, "field");
        self.story
            .set_value(&impact, &on, Side::Both, Some(Value::Text(field.0.clone())))
            .unwrap();
        self.set_all(&impact, &[("change", change), ("direction", direction)]);
    }

    /// That `holder`, or the reader if there is none, knows `fact`, from
    /// the start or `since` an event.
    fn knows(&mut self, fact: &Id, holder: Option<&Id>, since: Option<&str>) {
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
    }

    fn scene(&mut self, name: &str, pairs: &[(&str, &str)], prose: Option<&str>) -> Id {
        let scene = self.add("scene", name);
        self.set_all(&scene, pairs);
        if let Some(prose) = prose {
            self.story.save_prose(&scene, prose, "author", "").unwrap();
        }
        scene
    }
}

/// A draft with a name the story lacks, twice, a banned phrase, strong
/// language past the story's level, and half its target's length.
const THE_LETTER: &str = "Ada Vale found the letter under the door. She knew Marcus had left it there. \
Her heart pounded as she read it, and the shit of it was that the hand was Bram's. It was like Marcus to \
sign nothing.\n\n“Bram,” she said to the empty room. The gulls went on.";

/// Eleven sentences of about twenty words, each a paragraph of its own,
/// where the story asks for sentences of ten and paragraphs of three.
const THE_SHIP: &str =
    "The ship left the harbour on the turn of the tide with Cora at the rail and the whole town watching.

Nobody waved, because a wave would have been a promise, and the town had made enough of those to the sea.

She stood with her hands in her pockets and counted the gulls that followed the wake out past the bar.

The wind came round from the north as they cleared the point, and the sails filled with a sound like applause.

Behind them the lighthouse grew small and grey, a finger raised against the weather, and then it was gone entirely.

Cora went below when the rain began and sat on her trunk with the ledger open across her knees for an hour.

The figures did not change however long she looked at them, and she had looked at them for most of a year.

Somewhere above her a sailor was singing about a girl in a port she would never see, flat and out of time.

She closed the ledger and put it under the blanket in the trunk, as if the sea might read it over her shoulder.

By dark the coast was a line of small lights, each one a house that owed money to somebody she knew.

She slept in the end, with her boots on and her hand on the lid, and dreamed of nothing at all.";

/// A clean draft: speech, names the story has, and its length.
const THE_DEBT: &str = "Cora counted it twice. The debt came to more than the ship.\n\n“Ada will pay,” Cora told \
Bram Holt, who had not been asked.\n\n“Ada Vale pays nobody,” Cora said.";

/// Told in the present where the story is told in the past, seen through
/// Cora's eyes without naming her, with Bram speaking where the scene's
/// event does not have him, and a phrase it keeps coming back to.
const THE_CONFESSION: &str = "She stands at the window and looks at the harbour. The tide is out. The \
boats are on their sides in the mud, and she thinks of the debt. She knows what it is. It is more than \
the ship.\n\n“Ada knows,” Bram Holt says behind her.\n\nShe turns from the window. He is right: Ada \
knows, and has known all along. The light is going. The gulls are loud.\n\nShe turns from the window \
and looks at him. He looks tired. He has the letter in his hand, and he does not give it to her.\n\nShe \
turns from the window a third time, and the room is empty.";

/// Narration that says "I", where the story is told in close third.
const THE_WATCH: &str = "I kept the lamp lit until the oil ran low. I counted the boats that came in, and \
I wrote each one down. My hand shook. I did not stop until dawn, and by then the harbour was grey and \
still.";

fn harbour() -> Book {
    let mut book = Book::new();
    let story = book.story.world().unwrap().story().unwrap().id.clone();
    book.set_all(
        &story,
        &[
            ("name", "Harbour"),
            ("spelling", "English (UK)"),
            ("banned", "heart pounded, little did"),
            ("sentence", "10"),
            ("sentence_spread", "3"),
            ("paragraph", "3"),
            ("paragraph_spread", "1"),
            ("language", "1"),
            ("pov", "close third"),
            ("tense", "past"),
        ],
    );
    let ada = book.add("character", "Ada Vale");
    let bram = book.add("character", "Bram Holt");
    let cora = book.add("character", "Cora");
    for person in [&ada, &bram, &cora] {
        book.set(person, "adult", "yes");
    }
    let pair = book.story.add_relationship(&ada, &bram).unwrap();
    book.set(&pair, "over_time", "dynamic");
    book.add("arc", "The debt");
    book.add("arc", "The light");
    book.add("arc", "The feud");
    book.add("chapter", "One");
    book.add("chapter", "Two");

    let finds = book.event("Ada finds the letter", &[("chapter", "One"), ("who", "Ada Vale")]);
    let reads = book.event("Bram reads the letter", &[("chapter", "One"), ("who", "Bram Holt")]);
    book.event(
        "The ship sails",
        &[("chapter", "Two"), ("who", "Cora"), ("arcs", "The light")],
    );
    let counts = book.event(
        "Cora counts the debt",
        &[("chapter", "Two"), ("who", "Cora"), ("arcs", "The debt, The light")],
    );
    // Its cause is told later, so it happens later: the effect comes first.
    book.set(&reads, "caused_by", "Cora counts the debt");
    // How Ada sees Bram, changed where Ada is not; how Bram sees Ada,
    // changed with Bram there.
    book.change_seeing(&counts, &pair, "trust", "-2", "first to second");
    book.change_seeing(&reads, &pair, "trust", "-1", "second to first");
    let _ = finds;

    // The reader is told both secrets from the start; Ada knows the first
    // already, so the irony on her is spent, and Bram does not know the
    // second.
    let forged = book.add("fact", "The letter is forged");
    book.knows(&forged, Some(&ada), None);
    book.knows(&forged, None, None);
    let wrote = book.add("fact", "Cora wrote it");
    book.knows(&wrote, None, None);
    // Cora does not know the ship is sold, but the reader is told only
    // after the irony on her starts.
    let sold = book.add("fact", "The ship is sold");
    book.knows(&sold, None, Some("Cora counts the debt"));

    let step = book.add("technique", "The cracked step");
    book.set_all(&step, &[("sort", "foreshadowing"), ("starts", "Ada finds the letter")]);
    let ledger = book.add("technique", "The ledger");
    book.set_all(
        &ledger,
        &[
            ("sort", "foreshadowing"),
            ("starts", "Ada finds the letter"),
            ("ends", "Cora counts the debt"),
        ],
    );
    let sender = book.add("technique", "Who sent it");
    book.set_all(
        &sender,
        &[
            ("sort", "mystery"),
            ("starts", "The ship sails"),
            ("ends", "Ada finds the letter"),
        ],
    );
    let spent = book.add("technique", "The forged letter");
    book.set_all(
        &spent,
        &[
            ("sort", "dramatic irony"),
            ("about", "The letter is forged, Ada Vale"),
            ("starts", "Bram reads the letter"),
        ],
    );
    let kept = book.add("technique", "The second hand");
    book.set_all(
        &kept,
        &[
            ("sort", "dramatic irony"),
            ("about", "Cora wrote it, Bram Holt"),
            ("starts", "Bram reads the letter"),
        ],
    );
    let sale = book.add("technique", "The sale");
    book.set_all(
        &sale,
        &[
            ("sort", "dramatic irony"),
            ("about", "The ship is sold, Cora"),
            ("starts", "The ship sails"),
        ],
    );

    book.scene(
        "The letter",
        &[("tells", "Ada finds the letter"), ("words", "100")],
        Some(THE_LETTER),
    );
    book.scene(
        "The ship",
        &[("tells", "The ship sails"), ("words", "230")],
        Some(THE_SHIP),
    );
    book.scene(
        "The debt",
        &[("tells", "Cora counts the debt"), ("words", "30")],
        Some(THE_DEBT),
    );
    book.scene("An empty room", &[], None);
    book.event("The debt comes due", &[("who", "Ada Vale")]);
    book.scene(
        "The confession",
        &[("tells", "The debt comes due"), ("pov", "Cora")],
        Some(THE_CONFESSION),
    );
    book.event("Cora keeps watch", &[("who", "Cora")]);
    book.scene("The watch", &[("tells", "Cora keeps watch")], Some(THE_WATCH));
    book
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/checks")
        .join(name)
}

#[test]
fn every_finding_about_the_book_reads_as_its_file_says() {
    let mut book = harbour();
    let checked = book.story.check().unwrap();
    let world = book.story.world().unwrap();
    let text = format!(
        "{} of {} scenes drafted\n\n{}",
        checked.drafted,
        checked.scenes,
        check::report(&world, &checked.findings)
    );
    let path = golden("harbour.txt");
    if std::env::var_os("STORYPNT_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &text).unwrap();
        return;
    }
    // A checkout may have turned the file's line endings into CRLF.
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("{} is missing: run with STORYPNT_BLESS=1", path.display()))
        .replace("\r\n", "\n");
    assert!(
        text == expected,
        "the findings differ from {}; if the change is wanted, run with STORYPNT_BLESS=1 and read the \
         diff.\n--- now ---\n{text}",
        path.display()
    );
}

#[test]
fn the_story_holds_a_mistake_of_every_sort_and_each_is_found() {
    let mut book = harbour();
    let found: HashSet<Check> = book
        .story
        .check()
        .unwrap()
        .findings
        .iter()
        .map(|finding| finding.check)
        .collect();
    for check in [
        Check::Untold,
        Check::Cause,
        Check::Setup,
        Check::Payoff,
        Check::Irony,
        Check::Withheld,
        Check::Seeing,
        Check::Arc,
        Check::Name,
        Check::Length,
        Check::Sentences,
        Check::Paragraphs,
        Check::Banned,
        Check::Language,
        Check::Tense,
        Check::Person,
        Check::Viewpoint,
        Check::Speaker,
        Check::Repeated,
    ] {
        assert!(found.contains(&check), "nothing was found for {check:?}");
    }
}

#[test]
fn the_near_misses_are_let_pass() {
    let mut book = harbour();
    let findings = book.story.check().unwrap().findings;
    let all: Vec<&str> = findings.iter().map(|finding| finding.text.as_str()).collect();
    for passing in ["The ledger", "The second hand", "The light", "\"Holt\"", "\"Cora\""] {
        assert!(
            !all.iter().any(|text| text.contains(passing)),
            "{passing} should pass, but: {all:#?}"
        );
    }
    let debt = book.story.world().unwrap().called("The debt");
    let scene = debt
        .iter()
        .find(|id| book.story.world().unwrap().is_kind(id, "scene"))
        .unwrap()
        .clone();
    let here = book.story.check_scene(&scene).unwrap().unwrap();
    assert!(
        here.iter().all(|finding| finding.check.of_the_plan()),
        "the clean draft has findings: {here:#?}"
    );
}

/// A check reports and changes nothing: not the story, not its history.
/// (CHECK-006)
#[test]
fn checking_changes_nothing() {
    let mut book = harbour();
    let head = book.story.head().unwrap();
    let before = picture(&mut book.story);
    let versions = book.story.versions().unwrap().len();
    book.story.check().unwrap();
    let scenes: Vec<Id> = book
        .story
        .world()
        .unwrap()
        .objects_of_key("scene")
        .iter()
        .map(|scene| scene.id.clone())
        .collect();
    for scene in &scenes {
        book.story.check_scene(scene).unwrap();
    }
    assert_eq!(book.story.head().unwrap(), head);
    assert_eq!(picture(&mut book.story), before);
    assert_eq!(book.story.versions().unwrap().len(), versions);
}

/// Every object and every value it holds, in an order that does not
/// depend on how they were read.
fn picture(story: &mut Story) -> Vec<String> {
    let world = story.world().unwrap();
    let mut lines: Vec<String> = Vec::new();
    for object in world.all() {
        lines.push(format!(
            "{:?} {:?} {} {}",
            object.id, object.kind, object.position, object.locked
        ));
        for (field, side, value) in object.each_value() {
            lines.push(format!("{:?} {field:?} {side:?} {value:?}", object.id));
        }
    }
    lines.sort();
    lines
}

#[test]
fn one_story_always_gives_the_same_findings() {
    let first = harbour().story.check().unwrap().findings;
    let second = harbour().story.check().unwrap().findings;
    let texts = |findings: &[check::Finding]| findings.iter().map(|f| f.text.clone()).collect::<Vec<_>>();
    assert_eq!(texts(&first), texts(&second));
}

/// The findings about dramatic irony, as text.
fn ironies(book: &mut Book) -> Vec<String> {
    book.story
        .check()
        .unwrap()
        .findings
        .into_iter()
        .filter(|finding| matches!(finding.check, Check::Irony | Check::Withheld))
        .map(|finding| finding.text)
        .collect()
}

// ---- review of M2: defects found, each shown by a test that fails ----

/// The texts of the findings of one sort.
fn found(book: &mut Book, sort: Check) -> Vec<String> {
    let findings = book.story.check().unwrap().findings;
    findings
        .into_iter()
        .filter(|finding| finding.check == sort)
        .map(|finding| finding.text)
        .collect()
}

/// Irony that names no character may turn on anyone in the events it
/// covers. Whose secret it is often stands alone where it starts, and that
/// spends nothing; everyone knowing already does. The reader has to be
/// told by where it starts, whoever it turns on. (CHECK-002)
#[test]
fn irony_that_names_nobody_is_spent_only_when_everyone_it_covers_knows() {
    let mut book = Book::new();
    let ada = book.add("character", "Ada Vale");
    let bram = book.add("character", "Bram Holt");
    book.event("Bram walks the quay", &[("who", "Bram Holt")]);
    book.event("Ada asks about the fire", &[("who", "Ada Vale, Bram Holt")]);
    let fire = book.add("fact", "Bram set the fire");
    book.knows(&fire, Some(&bram), None);
    book.knows(&fire, None, Some("Bram walks the quay"));
    let irony = book.add("technique", "The fire");
    book.set_all(
        &irony,
        &[
            ("sort", "dramatic irony"),
            ("about", "Bram set the fire"),
            ("starts", "Bram walks the quay"),
            ("ends", "Ada asks about the fire"),
        ],
    );
    assert_eq!(ironies(&mut book), Vec::<String>::new());

    book.knows(&fire, Some(&ada), None);
    assert_eq!(
        ironies(&mut book),
        vec![
            "The dramatic irony \"The fire\" turns on someone not knowing \"Bram set the fire\", but everyone in \
             the events it covers knows it by \"Bram walks the quay\", where it starts."
                .to_string()
        ]
    );

    let key = book.add("fact", "Ada hid the key");
    let hidden = book.add("technique", "The key");
    book.set_all(
        &hidden,
        &[
            ("sort", "dramatic irony"),
            ("about", "Ada hid the key, Bram Holt"),
            ("starts", "Bram walks the quay"),
        ],
    );
    let _ = key;
    assert!(
        ironies(&mut book).contains(
            &"The dramatic irony \"The key\" needs the reader to know \"Ada hid the key\" by \"Bram walks the \
              quay\", where it starts, but the book never tells the reader."
                .to_string()
        ),
        "{:?}",
        ironies(&mut book)
    );
}

/// Dramatic irony at its plainest: Oswin, who forged the letter, lies to
/// Mira about it. That Oswin knows is the point; Mira does not, so the irony
/// is not spent. With no character named, the check takes every character
/// in its first event, and fires on the one who holds the secret. (CHECK-002)
#[test]
fn review_irony_is_not_spent_while_someone_in_its_first_event_does_not_know() {
    let mut book = Book::new();
    book.add("character", "Mira Castellan");
    let oswin = book.add("character", "Oswin Hale");
    let forged = book.add("fact", "The letter is forged");
    book.story
        .add_joined("knowledge", &[("fact", &forged), ("holder", &oswin)])
        .unwrap();
    book.event("Oswin lies about the letter", &[("who", "Oswin Hale, Mira Castellan")]);
    let irony = book.add("technique", "The forged letter");
    book.set_all(
        &irony,
        &[
            ("sort", "dramatic irony"),
            ("about", "The letter is forged"),
            ("starts", "Oswin lies about the letter"),
        ],
    );
    let spent = found(&mut book, Check::Irony);
    assert!(spent.is_empty(), "{spent:#?}");
}

/// The author typed the name with a straight apostrophe; the draft has the
/// curly one, as a model or a smart editor writes it. Same name. (CHECK-001)
#[test]
fn review_a_name_the_story_has_is_known_whichever_apostrophe_it_is_written_with() {
    let mut book = Book::new();
    book.add("character", "Liam O'Brien");
    book.event("Liam waits", &[("who", "Liam O'Brien")]);
    book.scene(
        "The wait",
        &[("tells", "Liam waits")],
        Some("She waited at the door for O’Brien to come."),
    );
    let names = found(&mut book, Check::Name);
    assert!(names.is_empty(), "{names:#?}");
}

/// The story bans "couldn't help but"; the draft writes it with a curly
/// apostrophe. (CHECK-001)
#[test]
fn review_a_banned_phrase_is_caught_whichever_apostrophe_the_draft_uses() {
    let mut book = Book::new();
    let story = book.story.world().unwrap().story().unwrap().id.clone();
    book.set(&story, "banned", "couldn't help but");
    book.event("Cora laughs", &[]);
    book.scene(
        "The laugh",
        &[("tells", "Cora laughs")],
        Some("She couldn’t help but laugh at the ship."),
    );
    let banned = found(&mut book, Check::Banned);
    assert_eq!(banned.len(), 1, "{banned:#?}");
}

/// A character's own name is not strong language: Dick Hale is in the
/// story, and the story's language level is 0. (CHECK-008)
#[test]
fn review_a_name_the_story_has_is_not_strong_language() {
    let mut book = Book::new();
    let story = book.story.world().unwrap().story().unwrap().id.clone();
    book.set(&story, "language", "0");
    book.add("character", "Dick Hale");
    book.event("Dick rows out", &[("who", "Dick Hale")]);
    book.scene(
        "The boat",
        &[("tells", "Dick rows out")],
        Some("She watched the boat until Dick was out of sight."),
    );
    let language = found(&mut book, Check::Language);
    assert!(language.is_empty(), "{language:#?}");
}

/// A story whose spelling is a tag, as the ebook's warning suggests
/// (`en-GB`), is read as English, so the checks that need English still
/// run; one in another language is left out of them.
#[test]
fn review_english_written_as_a_tag_is_still_checked_as_english() {
    let mut book = Book::new();
    let story = book.story.world().unwrap().story().unwrap().id.clone();
    book.event("Ada rows out", &[]);
    book.scene(
        "The boat",
        &[("tells", "Ada rows out")],
        Some("She watched the boat until Quillon was out of sight."),
    );
    for spelling in ["en-GB", "en", "British"] {
        book.set(&story, "spelling", spelling);
        let names = found(&mut book, Check::Name);
        assert_eq!(names.len(), 1, "{spelling}: {names:#?}");
    }
    book.set(&story, "spelling", "fr");
    let names = found(&mut book, Check::Name);
    assert!(names.is_empty(), "{names:#?}");
}

/// Speech in straight single quotes, as British prose typed in a plain
/// editor has it, is still speech, and is counted on its own rather than
/// as narration, just as the same words in curly quotes are. (TEXT-010)
#[test]
fn review_speech_in_straight_single_quotes_is_counted_as_speech() {
    let curly = check::measure("‘Come in,’ she said. ‘The tea is hot.’\n\nHe stood a while.");
    let straight = check::measure("'Come in,' she said. 'The tea is hot.'\n\nHe stood a while.");
    assert_eq!(straight.sentences, curly.sentences);
    assert_eq!(straight.paragraphs, curly.paragraphs);
}

/// The texts of the sentence and paragraph findings.
fn lengths(book: &mut Book) -> Vec<String> {
    let mut lengths = found(book, Check::Sentences);
    lengths.extend(found(book, Check::Paragraphs));
    lengths
}

/// A draft is measured against the sentence and paragraph targets nearest
/// it: prose that keeps to the story's targets is found off once its
/// chapter asks for others, the finding naming the chapter; a scene's own
/// targets then come before the chapter's, and are named as the scene's.
/// (TEXT-010)
#[test]
fn a_draft_is_measured_against_its_chapters_targets_and_then_its_scenes() {
    // Twelve sentences of ten words, three to a paragraph.
    let sentence = "The tide came in slowly over the grey stones today.";
    let paragraph = [sentence; 3].join(" ");
    let prose = [paragraph.as_str(); 4].join("\n\n");
    let mut book = Book::new();
    let story = book.story.world().unwrap().story().unwrap().id.clone();
    let targets = [
        ("sentence", "10"),
        ("sentence_spread", "3"),
        ("paragraph", "3"),
        ("paragraph_spread", "1"),
    ];
    book.set_all(&story, &targets);
    let chapter = book.add("chapter", "Two");
    book.event("The tide turns", &[("chapter", "Two")]);
    let scene = book.scene("The flats", &[("tells", "The tide turns")], Some(&prose));
    assert_eq!(lengths(&mut book), Vec::<String>::new(), "it keeps to the story's");

    book.set_all(
        &chapter,
        &[
            ("sentence", "20"),
            ("sentence_spread", "3"),
            ("paragraph", "6"),
            ("paragraph_spread", "1"),
        ],
    );
    assert_eq!(
        lengths(&mut book),
        [
            "Narration's sentences run to 10 words typically, against about 20 set on the chapter \"Two\", most within 3 of that: 0% of 12 are within 3.",
            "Narration's paragraphs run to 3 sentences typically, against about 6 set on the chapter \"Two\", most within 1 of that: 0% of 4 are within 1.",
        ]
    );

    book.set_all(
        &scene,
        &[
            ("sentence", "5"),
            ("sentence_spread", "1"),
            ("paragraph", "1"),
            ("paragraph_spread", "1"),
        ],
    );
    assert_eq!(
        lengths(&mut book),
        [
            "Narration's sentences run to 10 words typically, against about 5 set on this scene, most within 1 of that: 0% of 12 are within 1.",
            "Narration's paragraphs run to 3 sentences typically, against about 1 set on this scene, most within 1 of that: 0% of 4 are within 1.",
        ]
    );

    // Set back to what the prose keeps, the scene's own targets hold and
    // the chapter's are passed over.
    book.set_all(&scene, &targets);
    assert_eq!(lengths(&mut book), Vec::<String>::new());
}

/// A word target as large as a number goes, as the Draft view is tested
/// with, does not break checking a scene: it is a finding, far short.
#[test]
fn review_a_huge_word_target_does_not_break_the_length_check() {
    let mut book = Book::new();
    book.event("Cora counts the debt", &[]);
    book.scene(
        "The debt",
        &[("tells", "Cora counts the debt"), ("words", "9000000000000000000")],
        Some("Cora counted it twice."),
    );
    let length = found(&mut book, Check::Length);
    assert_eq!(length.len(), 1, "{length:#?}");
}

// ---- review of M3: defects found, each shown by a test that fails ----

/// A scene told in close third at a coal mine: "the mine" is a place, not
/// the narrator saying "mine". (CHECK-001)
#[test]
fn review_a_mine_in_the_narration_is_not_the_first_person() {
    let mut book = Book::new();
    let story = book.story.world().unwrap().story().unwrap().id.clone();
    book.set(&story, "pov", "close third");
    book.event("Oswin goes down the pit", &[]);
    book.scene(
        "The pit",
        &[("tells", "Oswin goes down the pit")],
        Some(
            "Oswin walked up the hill to the mine before dawn. The mine had been shut for ten years, and the \
             fence round the mine had rusted through. He stood at the mouth of the mine and listened. \
             Somewhere inside the mine water was dripping.",
        ),
    );
    let person = found(&mut book, Check::Person);
    assert!(person.is_empty(), "{person:#?}");
}

/// The crew's song comes back to its refrain, as songs do. Verse is a song
/// in the story, not its telling, and the draft is not coming back to a
/// phrase of its own. (CHECK-001)
#[test]
fn review_a_refrain_in_verse_is_not_a_phrase_the_draft_keeps_coming_back_to() {
    let mut book = Book::new();
    book.event("The crew hauls the boat", &[]);
    book.scene(
        "The haul",
        &[("tells", "The crew hauls the boat")],
        Some(
            "The men sang as they hauled the boat up the shingle.\n\n\
             | Haul away, my bonny boys,\n| The tide is on the turn;\n\
             | Haul away, my bonny boys,\n| And none of us will learn.\n|\n\
             | Haul away, my bonny boys,\n| The sea will have her due.\n",
        ),
    );
    let repeated = found(&mut book, Check::Repeated);
    assert!(repeated.is_empty(), "{repeated:#?}");
}

/// The scene is seen through AJ's eyes, and names AJ twice: a name
/// written in capitals is still the name. (CHECK-001)
#[test]
fn review_a_point_of_view_named_in_capitals_is_named() {
    let mut book = Book::new();
    let story = book.story.world().unwrap().story().unwrap().id.clone();
    book.set(&story, "pov", "close third");
    book.add("character", "AJ");
    book.event("AJ counts the boats", &[("who", "AJ")]);
    book.scene(
        "The count",
        &[("tells", "AJ counts the boats"), ("pov", "AJ")],
        Some("AJ waited at the end of the quay. The boats came in one by one, and AJ counted them."),
    );
    let viewpoint = found(&mut book, Check::Viewpoint);
    assert!(viewpoint.is_empty(), "{viewpoint:#?}");
}

/// The story is told in the present. Cora remembers a day at sea, and the
/// memory is told in the past, as a flashback is. (CHECK-001)
#[test]
fn review_a_flashback_in_a_book_told_in_the_present_is_not_the_wrong_tense() {
    let mut book = Book::new();
    let story = book.story.world().unwrap().story().unwrap().id.clone();
    book.set(&story, "tense", "present");
    book.event("Cora sails", &[]);
    book.scene(
        "The rail",
        &[("tells", "Cora sails")],
        Some(
            "Cora stands at the rail and looks back at the town. It is smaller than she remembers.\n\n\
             The last time she sailed, she was nine. Her father had a boat then, and he took her out past \
             the bar on a morning like this one. The wind came up from the south. She was sick over the \
             side, and he said nothing; he stood behind her and held her coat until it was over. They came \
             home at dark. Her mother was on the quay, and she knew at once what had happened. Nobody said \
             a word about it again.\n\nThe rope is wet under her hand.",
        ),
    );
    let tense = found(&mut book, Check::Tense);
    assert!(tense.is_empty(), "{tense:#?}");
}

/// Zoë's name written with a combining diaeresis, as text from some
/// editors and file systems has it, is the name the story has. (CHECK-001)
#[test]
fn review_a_name_with_a_combining_accent_is_the_name_the_story_has() {
    let mut book = Book::new();
    book.add("character", "Zoë Hale");
    book.event("Zoë waits", &[("who", "Zoë Hale")]);
    book.scene(
        "The wait",
        &[("tells", "Zoë waits")],
        Some("At dawn Zoe\u{308} walked down to the quay."),
    );
    let names = found(&mut book, Check::Name);
    assert!(names.is_empty(), "{names:#?}");
}

/// Forms of address and ranks are not names: "Your Majesty", "His Grace",
/// "Captain" before a name the story has. (CHECK-001)
#[test]
fn forms_of_address_and_ranks_are_not_taken_for_names() {
    let mut book = Book::new();
    book.add("character", "Orlov");
    book.event("Orlov bows", &[("who", "Orlov")]);
    book.scene(
        "The bow",
        &[("tells", "Orlov bows")],
        Some("He bowed low to Your Majesty, as His Grace had, and Captain Orlov after them both."),
    );
    let names = found(&mut book, Check::Name);
    assert!(names.is_empty(), "{names:#?}");
}

/// A cry set in italics between dashes starts afresh, as speech does:
/// "Duck" there is no name. A capital met after a dash without italics
/// still is. (CHECK-001)
#[test]
fn a_cry_in_italics_after_a_dash_is_not_a_name() {
    let mut book = Book::new();
    book.add("character", "Cassian");
    book.event("Cassian hides", &[("who", "Cassian")]);
    book.scene(
        "The hiding",
        &[("tells", "Cassian hides")],
        Some("Cassian heard the bolt—*Duck*—and dropped. He called to the stair—Marrow—and waited."),
    );
    let names = found(&mut book, Check::Name);
    assert_eq!(names.len(), 1, "{names:#?}");
    assert!(names[0].contains("\"Marrow\""), "{names:#?}");
}

/// A name a character's name begins with is still unknown until it is one
/// of their aliases, but the finding says so. (CHECK-001)
#[test]
fn a_short_form_of_a_name_says_to_add_it_as_an_alias() {
    let mut book = Book::new();
    book.add("character", "Cassian Vale");
    book.event("Cassian hides", &[("who", "Cassian Vale")]);
    book.scene(
        "The hiding",
        &[("tells", "Cassian hides")],
        Some("She whispered that Cass should stay down."),
    );
    let names = found(&mut book, Check::Name);
    assert_eq!(names.len(), 1, "{names:#?}");
    assert!(
        names[0].contains("If it is Cassian Vale, add it to Cassian Vale's aliases."),
        "{names:#?}"
    );
}

/// A place named again and again is the place, not a habit of the prose:
/// "the Hall of Ashes" three times is no repeated phrase. A phrase of the
/// prose's own said as often still is. (CHECK-001)
#[test]
fn a_name_said_again_is_not_a_repeated_phrase() {
    let mut book = Book::new();
    book.add("place", "Hall of Ashes");
    book.event("The trial", &[]);
    book.scene(
        "The trial",
        &[("tells", "The trial")],
        Some(
            "They came to the Hall of Ashes at dawn. She shook her head slowly.\n\n\
             Nobody left the Hall of Ashes that day. She shook her head slowly.\n\n\
             At dusk the Hall of Ashes was empty. She shook her head slowly.",
        ),
    );
    let repeated = found(&mut book, Check::Repeated);
    assert_eq!(repeated.len(), 1, "{repeated:#?}");
    assert!(repeated[0].contains("shook her head"), "{repeated:#?}");
}

/// A model trained on Markdown writes a heading and bold; storypnt reads
/// neither, so the book would print the bare characters. Emphasis and a
/// break inside the scene are storypnt's own marks and pass. (CHECK-001)
#[test]
fn markdown_marks_storypnt_does_not_read_are_found() {
    let mut book = Book::new();
    book.event("The crew hauls the boat", &[]);
    book.scene(
        "The haul",
        &[("tells", "The crew hauls the boat")],
        Some("## The Haul\n\nThe men **hauled** the boat, and *sang*.\n\n***\n\nThe tide turned."),
    );
    let stray = found(&mut book, Check::Markup);
    assert_eq!(stray.len(), 2, "{stray:#?}");
    assert!(
        stray[0].starts_with("bold marks (**) in the prose, 2 times"),
        "{stray:#?}"
    );
    assert!(stray[1].starts_with("a heading (#) in the prose"), "{stray:#?}");
    assert!(stray[1].contains("First: \"## The Haul\""), "{stray:#?}");
}

/// A character an event kills is dead from the next event on: one an
/// event has with it after that, or who speaks in a scene told after it,
/// is a finding. At the event of the death they are there. (CHECK-011,
/// D-040)
#[test]
fn a_character_dead_by_an_event_is_found_where_the_story_still_has_them() {
    let mut book = Book::new();
    let ada = book.add("character", "Ada Vale");
    book.set(&ada, "over_time", "dynamic");
    let cora = book.add("character", "Cora");
    let fall = book.event("Ada falls from the quay", &[("who", "Ada Vale")]);
    let funeral = book.event("The funeral", &[("who", "Cora")]);
    let wake = book.event("The wake", &[("who", "Ada Vale, Cora")]);
    let impact = book
        .story
        .add_joined("impact", &[("event", &fall), ("target", &ada)])
        .unwrap();
    let alive = book.field(&ada, "alive");
    let on = book.field(&impact, "field");
    book.story
        .set_value(&impact, &on, Side::Both, Some(Value::Text(alive.0.clone())))
        .unwrap();
    book.set(&impact, "change", "no");

    let dead = found(&mut book, Check::Dead);
    assert_eq!(
        dead,
        vec!["\"Ada Vale\" is in the event \"The wake\", but has died before it.".to_string()]
    );

    // Speaking in a scene told after the death.
    book.scene(
        "At the grave",
        &[("tells", "The funeral")],
        Some("“Cora,” Ada Vale said. The rain came on."),
    );
    let spoke = found(&mut book, Check::DeadSpeaks);
    assert_eq!(spoke.len(), 1, "{spoke:?}");
    assert!(spoke[0].starts_with("Ada Vale speaks here"), "{spoke:?}");
    let _ = (cora, funeral, wake);
}

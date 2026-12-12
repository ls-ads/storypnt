//! Who wrote the book: the words of each scene's text counted by who
//! wrote them, from the versions kept, and every version listed with its
//! writer. (SAFE-009)

mod common;

use common::Folder;
use storypnt::authorship::{Origin, Scene, Share, Writer, report, scene_report};
use storypnt::model::Id;
use storypnt::policy::{Agent, Powers, Trust};
use storypnt::tools::{AUTHOR, Story, Written};

const MODEL: &str = "claude-opus-5-5 (Anthropic)";

/// What a stand-in model's answer cost: no model is called.
fn written(brief: &str) -> Written<'_> {
    Written {
        signature: MODEL,
        model: "claude-opus-5-5",
        profile: "opus",
        actor: "author",
        brief,
        fingerprint: "",
        tokens_in: 1_200,
        tokens_out: 300,
        cost: 41_000,
    }
}

fn model() -> Writer {
    Writer::Model(MODEL.to_string())
}

fn agent() -> Writer {
    Writer::Agent("claude-code".to_string())
}

fn share(writer: Writer, words: usize) -> Share {
    Share { writer, words }
}

/// The report with its lines joined, so a phrase is found wherever the
/// lines broke.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A book of four scenes: one the author wrote alone, one a model drafted
/// and the author then changed, one the author wrote and an agent changed,
/// with a model's version kept beside it, and one not written.
struct Written4 {
    story: Story,
    events: Vec<Id>,
    /// The scene that tells "Oswin lies".
    oswin: Id,
    // Kept so the story's folder lasts as long as the book.
    _folder: Folder,
}

fn book() -> Written4 {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = Story::create(&path).unwrap();
    let mut events = Vec::new();
    for name in [
        "The stair gives way",
        "Mira finds the letter",
        "Oswin lies",
        "The tide turns",
    ] {
        events.push(story.add_event_near(None, true, name).unwrap());
    }

    story
        .save_prose(&events[0], "The stair gave way under Pell.", AUTHOR, "")
        .unwrap();

    story
        .save_model_prose(
            &events[1],
            "The letter was in the drawer, under the bills.",
            &written("the brief"),
        )
        .unwrap();
    story
        .save_prose(
            &events[1],
            "The letter was in the drawer, under the bills, where Pell had left it.",
            AUTHOR,
            "",
        )
        .unwrap();

    let first = story
        .save_prose(&events[2], "Oswin said he had never seen the ledger.", AUTHOR, "")
        .unwrap()
        .unwrap();
    let mut agent = Agent::open(&path, Trust::at(folder.file("trust")), Powers::person()).unwrap();
    agent.call("claude-code");
    let saved = agent
        .save_prose(&first.scene, "Oswin swore he had never seen the ledger, not once.")
        .unwrap()
        .unwrap();
    story
        .apply_proposals(&[saved.proposal.expect("over the author's words it waits")])
        .unwrap();
    story
        .save_model_prose_aside(&events[2], "Oswin lied about the ledger.", &written("the brief"))
        .unwrap();

    Written4 {
        story,
        events,
        oswin: first.scene,
        _folder: folder,
    }
}

#[test]
fn each_scenes_words_are_counted_by_who_wrote_them() {
    let mut book = book();
    let record = book.story.authorship("tides").unwrap();
    assert_eq!(record.title, "tides");
    let names: Vec<&str> = record.scenes.iter().map(|scene| scene.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "The stair gives way",
            "Mira finds the letter",
            "Oswin lies",
            "The tide turns"
        ]
    );
    let origins: Vec<Origin> = record.scenes.iter().map(Scene::origin).collect();
    assert_eq!(
        origins,
        [
            Origin::AuthorAlone,
            Origin::MachineChanged,
            Origin::AuthorChanged,
            Origin::Empty
        ]
    );

    assert_eq!(record.scenes[0].shares, vec![share(Writer::Author, 6)]);
    // The model's first eight words are still there; the author took out
    // "bills." and put in six of their own.
    assert_eq!(
        record.scenes[1].shares,
        vec![share(model(), 8), share(Writer::Author, 6)]
    );
    // The agent kept five of the author's words in a row, and the lone
    // "Oswin" it kept counts as its own.
    assert_eq!(
        record.scenes[2].shares,
        vec![share(Writer::Author, 5), share(agent(), 5)]
    );
    assert!(record.scenes[3].shares.is_empty());

    // Every version is listed, with what it was kept over, and the
    // model's version kept beside the text is not counted.
    let oswin: Vec<(i64, Writer, Option<i64>, bool)> = record.scenes[2]
        .versions
        .iter()
        .map(|version| {
            (
                version.number,
                version.writer.clone(),
                version.based_on,
                version.in_text,
            )
        })
        .collect();
    assert_eq!(
        oswin,
        vec![
            (1, Writer::Author, None, true),
            (2, agent(), Some(1), true),
            (3, model(), Some(2), false),
        ]
    );
    let drafted = &record.scenes[1].versions[0];
    assert_eq!(
        (drafted.tokens_in, drafted.tokens_out, drafted.cost),
        (1_200, 300, 41_000)
    );

    assert_eq!(record.words(), 30);
    assert_eq!(
        record.shares(),
        vec![share(Writer::Author, 17), share(model(), 8), share(agent(), 5)]
    );
}

#[test]
fn the_report_names_every_writer_and_every_version() {
    let mut book = book();
    let record = book.story.authorship("tides").unwrap();
    let text = report(&record);
    assert!(text.starts_with("Who wrote \"tides\"\n\n"), "{text}");
    assert!(
        text.lines().all(|line| line.chars().count() <= 72),
        "a line is too wide for a box on the screen:\n{text}"
    );
    let lines: Vec<&str> = text.lines().collect();
    for (writer, words, percent) in [
        ("the author", "17 words", "57%"),
        ("model claude-opus-5-5 (Anthropic)", "8 words", "27%"),
        ("agent claude-code", "5 words", "17%"),
    ] {
        assert!(
            lines.iter().any(|line| {
                line.starts_with(&format!("  {writer} ")) && line.contains(words) && line.trim_end().ends_with(percent)
            }),
            "no line for {writer}:\n{text}"
        );
    }

    let flat = flat(&text);
    for said in [
        "The book as it stands has 4 scenes and 30 words.",
        "Its scenes: 1 the author's alone 1 the author's, changed by a model or an agent \
         1 a model's or an agent's draft, changed by the author 1 without text",
        "Scene 2, \"Mira finds the letter\" a model's or an agent's draft, changed by the author \
         14 words: model claude-opus-5-5 (Anthropic) 57%, the author 43%",
        "model claude-opus-5-5 (Anthropic), 9 words; 1,200 tokens in and 300 out, $0.04",
        "the author, 14 words, from v1",
        "agent claude-code, 10 words, from v1",
        "model claude-opus-5-5 (Anthropic), 5 words, from v2; 1,200 tokens in and 300 out, \
         $0.04; not in the text",
        "Scene 4, \"The tide turns\" without text No version of it has been kept.",
        "fewer than three kept in a row by a model or an agent count as its own",
    ] {
        assert!(flat.contains(said), "the report does not say {said:?}:\n{text}");
    }
}

#[test]
fn one_scene_is_reported_by_itself_and_follows_the_version_made_current() {
    let mut book = book();
    let oswin = book.events[2].clone();
    let scene = book.story.scene_authorship(&oswin).unwrap().unwrap();
    let text = scene_report(&scene);
    assert!(text.starts_with("Who wrote \"Oswin lies\"\n\n"), "{text}");
    assert!(
        flat(&text).contains("Its text is the author's, changed by a model or an agent. 10 words:"),
        "{text}"
    );

    // The author's own version made current again: the scene is theirs
    // alone, and the agent's and the model's versions are listed as not in
    // the text.
    let versions = book.story.scene_versions(&book.oswin).unwrap();
    assert!(book.story.make_current(&book.oswin, &versions[0].id).unwrap());
    let scene = book.story.scene_authorship(&book.oswin).unwrap().unwrap();
    assert_eq!(scene.origin(), Origin::AuthorAlone);
    assert_eq!(scene.shares, vec![share(Writer::Author, 8)]);
    let in_text: Vec<bool> = scene.versions.iter().map(|version| version.in_text).collect();
    assert_eq!(in_text, [true, false, false]);

    // Something not in the book has no record.
    let character = book.story.world().unwrap().kind_by_key("character").unwrap().id.clone();
    let mira = book.story.add_object(&character, "Mira").unwrap();
    assert_eq!(book.story.scene_authorship(&mira).unwrap(), None);
}

#[test]
fn a_book_with_nothing_written_says_so() {
    let folder = Folder::new();
    let mut story = Story::create(&folder.file("empty.storypnt")).unwrap();
    let record = story.authorship("empty").unwrap();
    assert!(record.scenes.is_empty());
    let text = report(&record);
    assert!(
        text.starts_with("Who wrote \"empty\"\n\nThe book as it stands has 0 scenes and 0 words.\n\nHow"),
        "{text}"
    );
}

/// The author moving a model's paragraph, without changing a
/// word of it, does not make its words the author's. (SAFE-009)
#[test]
fn moving_a_models_paragraph_does_not_make_it_the_authors() {
    let drafted = "The harbour wall gave way at dawn and nobody saw it go.\n\n\
                   Pell counted the gulls on the roof of the customs house.\n\n\
                   By noon the whole town knew the ledger was gone for good.";
    let moved = "Pell counted the gulls on the roof of the customs house.\n\n\
                 The harbour wall gave way at dawn and nobody saw it go.\n\n\
                 By noon the whole town knew the ledger was gone for good.";
    let found = storypnt::authorship::shares(&[(model(), drafted.to_string()), (Writer::Author, moved.to_string())]);
    assert_eq!(
        found,
        vec![share(model(), 35)],
        "the author wrote no word of it, but is given some"
    );
}

/// A long scene a model drafted and the author then revised
/// throughout, adding a line at the end, is still mostly the model's
/// words. (SAFE-009)
#[test]
fn a_revision_of_a_long_draft_leaves_the_model_its_words() {
    // A hundred paragraphs of forty words, the model's: 4,000 words.
    let paragraph = |n: usize, changed: bool| -> String {
        (0..40)
            .map(|w| {
                if changed && w % 5 == 0 {
                    format!("new{n}x{w}")
                } else {
                    format!("old{n}x{w}")
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    let drafted: Vec<String> = (0..100).map(|n| paragraph(n, false)).collect();
    // The author changes one word in five of every paragraph, and adds a
    // line of their own at the end.
    let mut revised: Vec<String> = (0..100).map(|n| paragraph(n, true)).collect();
    revised.push("And that was that.".to_string());
    let found = storypnt::authorship::shares(&[
        (
            model(),
            drafted.join(
                "

",
            ),
        ),
        (
            Writer::Author,
            revised.join(
                "

",
            ),
        ),
    ]);
    // Thirty-two of each forty words are still the model's: 3,200 of 4,004.
    let model_words = found
        .iter()
        .find(|share| share.writer == model())
        .map_or(0, |share| share.words);
    assert_eq!(model_words, 3_200, "{found:?}");
}

/// A story read back from `storypnt load` still names the model
/// whose draft a scene began as. (SAFE-009; docs/trust.md, "Agents")
#[test]
fn a_story_loaded_from_a_dump_still_names_the_machine_it_began_with() {
    let book = book();
    let text = book.story.dump().unwrap();
    let folder = Folder::new();
    let mut loaded = Story::load(&text, &folder.file("again.storypnt")).unwrap();
    let record = loaded.authorship("again").unwrap();
    let letter = record
        .scenes
        .iter()
        .find(|scene| scene.name == "Mira finds the letter")
        .unwrap();
    assert_ne!(
        letter.origin(),
        Origin::AuthorAlone,
        "a model's draft is now reported as the author's alone: {letter:?}"
    );
}

/// The record's lines are at most 72 characters wide, as
/// docs/books.md says, whatever the model's id. (SAFE-009)
#[test]
fn no_line_of_the_record_is_wider_than_72_for_a_long_model_id() {
    let long = Writer::Model("meta-llama/Meta-Llama-3.1-405B-Instruct-Turbo (Together)".to_string());
    let record = storypnt::authorship::Book {
        title: "tides".to_string(),
        scenes: vec![Scene {
            name: "The stair gives way".to_string(),
            versions: Vec::new(),
            shares: vec![share(long, 1_204), share(Writer::Author, 96)],
        }],
    };
    let text = report(&record);
    let wide: Vec<&str> = text.lines().filter(|line| line.chars().count() > 72).collect();
    assert!(wide.is_empty(), "lines wider than 72: {wide:#?}");
}

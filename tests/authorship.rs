//! Who wrote the book: the words of each scene's text counted by who
//! wrote them, from the versions kept, and every version listed with its
//! writer. (SAFE-009)

mod common;

use common::Folder;
use storypnt::authorship::{Origin, Scene, Share, Writer, report, scene_report};
use storypnt::model::Id;
use storypnt::policy::{Agent, Trust};
use storypnt::tools::{AUTHOR, Story, Written};

const MODEL: &str = "claude-opus-5-5 (Anthropic)";

/// What a stand-in model's answer cost: no model is called.
fn written(brief: &str) -> Written<'_> {
    Written {
        signature: MODEL,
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
    let mut agent = Agent::open(&path, Trust::at(folder.file("direct"))).unwrap();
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

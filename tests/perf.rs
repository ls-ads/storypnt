//! How fast storypnt is on a big story, measured. (PERF-001, PERF-004,
//! PERF-006, PERF-007, PERF-008)
//!
//! A big story, of 2,000 objects with 500,000 words, is made through the calls an
//! agent makes, then opened, and keys are timed with the screen drawn after
//! each, as the real loop draws it. Making the story takes a while, so this
//! runs only when asked for, and the limits are only held to in a release
//! build, where they mean something:
//!
//!     cargo test --release --test perf -- --ignored --nocapture
//!
//! What is timed is storypnt's own work on this machine: opening, each key
//! with its screen drawn into memory (no terminal is written to), a write
//! made on the view's thread through to the disk as the story syncs it,
//! and compiling a brief and an export. Not timed: a terminal's own
//! drawing, or any model. CI runs it on Linux, and on macOS, where a write
//! waits for the disk itself (fullfsync), the slowest case.

mod common;

use std::process::Command;
use std::time::{Duration, Instant};

use common::Folder;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use storypnt::compile::Book as Briefs;
use storypnt::export::Format;
use storypnt::model::{Id, Side, Value};
use storypnt::tools::{AUTHOR, Story};
use storypnt::tui::App;
use storypnt::tui::theme::Theme;
use storypnt::workcopy::Places;

const CHAPTERS: usize = 25;
const EVENTS_PER_CHAPTER: usize = 20;
const WORDS_PER_SCENE: usize = 1_000;

/// A scene's worth of prose: ten paragraphs of a hundred words.
fn prose(scene: usize) -> String {
    let words = [
        "the", "stair", "salt", "quay", "letter", "Mira", "turned", "slowly", "and", "tide",
    ];
    let mut text = String::new();
    for paragraph in 0..10 {
        for at in 0..WORDS_PER_SCENE / 10 {
            text.push_str(words[(scene + paragraph * 7 + at * 3) % words.len()]);
            text.push_str(if at % 12 == 11 { ". " } else { " " });
        }
        text.push_str(".\n\n");
    }
    text
}

/// Make the big story: 300 characters, 150 places, 20 arcs, 25 chapters of
/// 20 events with three people in each, an impact on each event, and a scene
/// of 1,000 words telling each event. With the story itself and its topics,
/// 2,007 objects.
fn build(story: &mut Story) {
    let world = story.world().unwrap();
    let kind = |key: &str| world.kind_by_key(key).unwrap().id.clone();
    let field = |kind_key: &str, key: &str| world.field_by_key(&kind(kind_key), key).unwrap().id.clone();
    let chapter_field = field("event", "chapter");
    let (magnitude, tension, arcs, who, amount) = (
        field("event", "magnitude"),
        field("event", "tension"),
        field("event", "arcs"),
        field("event", "who"),
        field("impact", "amount"),
    );
    let characters: Vec<Id> = (0..300)
        .map(|n| story.add_object(&kind("character"), &format!("Character {n}")).unwrap())
        .collect();
    for n in 0..150 {
        story.add_object(&kind("place"), &format!("Place {n}")).unwrap();
    }
    for n in 0..20 {
        story.add_object(&kind("arc"), &format!("Arc {n}")).unwrap();
    }
    let mut events = Vec::new();
    let mut last: Option<Id> = None;
    for c in 0..CHAPTERS {
        let chapter = story.add_object(&kind("chapter"), &format!("Chapter {c}")).unwrap();
        for e in 0..EVENTS_PER_CHAPTER {
            let event = story
                .add_event_near(last.as_ref(), true, &format!("Event {c}.{e}"))
                .unwrap();
            if e == 0 {
                let value = Some(Value::Text(chapter.0.clone()));
                story.set_value(&event, &chapter_field, Side::Both, value).unwrap();
            }
            let n = (c * EVENTS_PER_CHAPTER + e) as i64;
            story
                .set_value(&event, &magnitude, Side::Both, Some(Value::Number(n % 11)))
                .unwrap();
            story
                .set_value(&event, &tension, Side::Both, Some(Value::Number((n * 7) % 11)))
                .unwrap();
            story
                .set_text(&event, &arcs, Side::Both, &format!("Arc {}", n % 20))
                .unwrap();
            // The one the event's impact falls on, and two more.
            let people = format!(
                "Character {}, Character {}, Character {}",
                n % 50,
                (n * 7) % 300,
                (n * 13) % 300
            );
            story.set_text(&event, &who, Side::Both, &people).unwrap();
            events.push(event.clone());
            last = Some(event);
        }
    }
    for (n, event) in events.iter().enumerate() {
        let impact = story
            .add_joined("impact", &[("event", event), ("target", &characters[n % 50])])
            .unwrap();
        let value = Some(Value::Number((n % 7) as i64 - 3));
        story.set_value(&impact, &amount, Side::Both, value).unwrap();
    }
    for (n, event) in events.iter().enumerate() {
        story.save_prose(event, &prose(n), AUTHOR, "").unwrap();
    }
}

fn key(c: char) -> KeyEvent {
    match c {
        '\n' => KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
        '\t' => KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE),
        '⇤' => KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT),
        '\x1b' => KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        c if c.is_ascii_uppercase() => KeyEvent::new(KeyCode::Char(c), KeyModifiers::SHIFT),
        c => KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE),
    }
}

struct Screen {
    app: App,
    terminal: Terminal<TestBackend>,
}

impl Screen {
    fn draw(&mut self) {
        self.terminal.draw(|frame| self.app.draw(frame)).unwrap();
    }

    /// Type `keys` without timing them.
    fn keys(&mut self, keys: &str) {
        for c in keys.chars() {
            self.app.on_input(&[Event::Key(key(c))]);
        }
        self.draw();
    }

    /// The slowest of `times` goes at one key and the screen drawn after it.
    fn worst(&mut self, keys: &str, times: usize) -> Duration {
        let mut worst = Duration::ZERO;
        for _ in 0..times {
            for c in keys.chars() {
                let started = Instant::now();
                self.app.on_input(&[Event::Key(key(c))]);
                self.draw();
                worst = worst.max(started.elapsed());
            }
        }
        worst
    }

    /// The whole of the screen as text, to check where the keys led.
    fn shows(&mut self, needle: &str) -> bool {
        self.draw();
        let buffer = self.terminal.backend().buffer();
        let text: String = buffer.content().iter().map(|cell| cell.symbol()).collect();
        text.contains(needle)
    }
}

/// What this process holds in memory, as the system reports it, in MB.
fn resident_mb() -> Option<f64> {
    let pid = std::process::id().to_string();
    let kb: String = if cfg!(windows) {
        // "storypnt.exe","1234","Console","1","12,345 K"
        let filter = format!("PID eq {pid}");
        let out = Command::new("tasklist")
            .args(["/FI", &filter, "/FO", "CSV", "/NH"])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.rsplit(",\"")
            .next()?
            .chars()
            .filter(char::is_ascii_digit)
            .collect()
    } else {
        let out = Command::new("ps").args(["-o", "rss=", "-p", &pid]).output().ok()?;
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    kb.parse::<f64>().ok().map(|kb| kb / 1024.0)
}

/// Check a measurement against its limit, in a release build only.
fn within(what: &str, took: Duration, limit: Duration) {
    eprintln!("{what}: {took:.2?} (limit {limit:?})");
    if !cfg!(debug_assertions) {
        assert!(took <= limit, "{what} took {took:?}, over {limit:?}");
    }
}

/// Where `the_big_story_is_made_apart` makes the story, when it is run
/// for that.
const MAKE_AT: &str = "STORYPNT_PERF_MAKE_AT";

/// Make the big story at `MAKE_AT`, in a process of its own, so that the
/// memory the timed test reads is what opening and showing the story
/// takes, not what making it left behind: an allocator may keep pages it
/// was given, as macOS's does. Run alone, it does nothing. (PERF-007)
#[test]
#[ignore = "run by the test below, in a process of its own"]
fn the_big_story_is_made_apart() {
    let Some(path) = std::env::var_os(MAKE_AT) else {
        return;
    };
    let mut story = Story::create(std::path::Path::new(&path)).unwrap();
    build(&mut story);
    story.close().unwrap();
}

#[test]
#[ignore = "makes a story of 500,000 words first; run with --release --ignored"]
fn a_story_of_2000_objects_and_500000_words_stays_quick() {
    let folder = Folder::new();
    let path = folder.file("big.storypnt");
    let started = Instant::now();
    let made = Command::new(std::env::current_exe().unwrap())
        .args(["the_big_story_is_made_apart", "--exact", "--ignored", "--quiet"])
        .env(MAKE_AT, &path)
        .status()
        .unwrap();
    assert!(made.success() && path.exists(), "the big story was not made");
    eprintln!("made the story in {:.1?}", started.elapsed());

    // A change written straight to the story, with nothing drawn: what the
    // write itself costs, flush to the disk included (D-025).
    let mut story = Story::open(&path).unwrap();
    let world = story.world().unwrap();
    let character = world.kind_by_key("character").unwrap().id.clone();
    let someone = world.objects_of(&character).next().unwrap().id.clone();
    let warmth = world.field_by_key(&character, "warmth").unwrap().id.clone();
    let mut writes: Vec<Duration> = (0..40)
        .map(|n| {
            let started = Instant::now();
            story
                .step_dial(&someone, &warmth, Side::Both, if n % 2 == 0 { 1 } else { -1 })
                .unwrap();
            started.elapsed()
        })
        .collect();
    writes.sort();
    eprintln!(
        "a change written, flush included: fastest {:.2?}, middle {:.2?}, 9 in 10 within {:.2?}, slowest {:.2?}",
        writes[0], writes[20], writes[36], writes[39]
    );
    // The write stays on the view's thread so that a change is on the disk
    // before it is shown (D-025): it must fit in one frame. One slower now
    // and then, as a disk is, is what the saving notice is for. (PERF-002)
    within("a change written, 9 in 10", writes[36], Duration::from_millis(16));

    // PERF-008: one scene's brief, the book's order worked out first as it
    // is for each brief shown; then every brief of the book, each given the
    // end of the scene before it.
    let world = story.world().unwrap();
    let started = Instant::now();
    let book = Briefs::new(&world);
    let middle = book.scenes().len() / 2;
    assert!(book.brief(middle, None).unwrap().text().contains("Character"));
    within("one scene's brief", started.elapsed(), Duration::from_millis(10));
    let started = Instant::now();
    let book = Briefs::new(&world);
    let mut before: Option<String> = None;
    for (at, slot) in book.scenes().iter().enumerate() {
        assert!(book.brief(at, before.as_deref()).is_some());
        let id = slot.scene.clone().or_else(|| slot.events.first().cloned()).unwrap();
        before = story.prose(&id).unwrap().map(|(_, text)| text);
    }
    assert_eq!(book.scenes().len(), CHAPTERS * EVENTS_PER_CHAPTER);
    within("every brief of the book", started.elapsed(), Duration::from_secs(1));

    // OUT-001: the whole book set out as one HTML file, its draft made
    // first. Done on the loop's thread, so it must not be felt as a wait.
    let started = Instant::now();
    let exported = story.export(Format::Html, "big", None).unwrap();
    assert_eq!(exported.unwritten, 0);
    within("export the book as HTML", started.elapsed(), Duration::from_millis(500));

    // FILE-009: the whole story written out as text, then loaded into a
    // file of its own. Run from the command line, where a few seconds would do;
    // held to less, so a slow query is noticed.
    let started = Instant::now();
    let text = story.dump().unwrap();
    let took = started.elapsed();
    eprintln!(
        "the story as text: {:.1} MB, {} lines",
        text.len() as f64 / 1e6,
        text.lines().count()
    );
    within("dump the whole story", took, Duration::from_millis(1_000));
    let started = Instant::now();
    Story::load(&text, &folder.file("again.storypnt"))
        .unwrap()
        .close()
        .unwrap();
    within(
        "load it into a new file",
        started.elapsed(),
        Duration::from_millis(2_000),
    );

    // PERF-006: one search through every name, value and scene's prose,
    // for a word in every scene and for one in a single name. The world is
    // read first, as it is whenever the story is shown.
    story.world().unwrap();
    let started = Instant::now();
    let found = story.find("mira and").unwrap();
    within(
        "find a phrase in every scene",
        started.elapsed(),
        Duration::from_millis(50),
    );
    assert_eq!(found.len(), CHAPTERS * EVENTS_PER_CHAPTER);
    let started = Instant::now();
    let found = story.find("Character 299").unwrap();
    within("find a name", started.elapsed(), Duration::from_millis(50));
    assert!(!found.is_empty());
    story.close().unwrap();

    // PERF-001: from opening the file to the first screen drawn.
    let started = Instant::now();
    let story = Story::open(&path).unwrap();
    let mut app = App::new(story, "big".to_string(), Theme::catppuccin_mocha()).unwrap();
    // Told where the story is kept, as the terminal view is: Draft is then
    // measured against the briefs on a thread of its own. (PERF-002)
    app.copying(Places::at(folder.file("places")), &path);
    let mut screen = Screen {
        app,
        terminal: Terminal::new(TestBackend::new(100, 30)).unwrap(),
    };
    screen.draw();
    within("open and first screen", started.elapsed(), Duration::from_millis(100));

    // PERF-004: single edits in World, drawn. A character's dial, stepped.
    screen.keys("jj\t18j");
    assert!(screen.shows("Character 0 · character"));
    within(
        "World: move in the list",
        screen.worst("k", 1),
        Duration::from_millis(16),
    );
    screen.keys("j");
    within("World: a dial step", screen.worst("lh", 5), Duration::from_millis(16));

    // In Plot: a magnitude step and an event moved, with every lane, curve
    // and fortune line drawn again.
    let started = Instant::now();
    screen.keys("gt");
    eprintln!("Plot shown in {:.2?}", started.elapsed());
    screen.keys("zR");
    screen.keys("/Event 12.4\n");
    assert!(screen.shows("Event 12.4"));
    within(
        "Plot: move the cursor",
        screen.worst("jk", 5),
        Duration::from_millis(16),
    );
    // From the first column back round to the last two: tension, magnitude.
    screen.keys("bb");
    assert!(screen.shows("h l magnitude"));
    within(
        "Plot: a magnitude step",
        screen.worst("lh", 5),
        Duration::from_millis(16),
    );
    within("Plot: move an event", screen.worst("JK", 5), Duration::from_millis(16));
    within("Plot: undo", screen.worst("u", 4), Duration::from_millis(16));

    // PERF-006, for the search there is: each key of a search in the plot.
    within(
        "Plot: a search, key by key",
        screen.worst("/Event 24.19", 1),
        Duration::from_millis(50),
    );
    screen.keys("\n");

    // The Draft view, with 500 scenes and their words against targets, as
    // it is drawn again after each change. Which are stale is worked out
    // from every brief on a thread of its own, which takes about a third
    // of a second here; the view does not wait for it. (PERF-002)
    let started = Instant::now();
    screen.keys("gt");
    within("Draft shown", started.elapsed(), Duration::from_millis(50));
    within(
        "Draft: move the cursor",
        screen.worst("jk", 5),
        Duration::from_millis(16),
    );
    within(
        "Draft: to the end and back",
        screen.worst("Ggg", 2),
        Duration::from_millis(16),
    );

    // PERF-007: memory with the story open, read in a process that does
    // only that. This one has also dumped, loaded, exported and briefed
    // the whole book, and an allocator may keep what those took.
    let measured = Command::new(std::env::current_exe().unwrap())
        .args([
            "the_big_story_is_opened_apart",
            "--exact",
            "--ignored",
            "--nocapture",
            "--quiet",
        ])
        .env(OPEN_AT, &path)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&measured.stdout).into_owned();
    assert!(measured.status.success(), "the story was not opened apart: {said}");
    match said.lines().find_map(|line| line.strip_prefix("resident: ")) {
        Some(mb) => {
            let mb: f64 = mb.trim().parse().unwrap();
            eprintln!("memory, the story open: {mb:.1} MB (limit 50 MB)");
            if !cfg!(debug_assertions) {
                assert!(mb < 50.0, "{mb:.1} MB in memory with the story open");
            }
        }
        None => eprintln!("memory: could not be read here"),
    }
}

/// Where `the_big_story_is_opened_apart` opens the story, when it is run
/// for that.
const OPEN_AT: &str = "STORYPNT_PERF_OPEN_AT";

/// Open the big story as the viewer does, show World, Plot and Draft, and
/// say on standard output how much memory this process holds: what
/// PERF-007 bounds, with nothing else done first. Run alone, it does
/// nothing.
#[test]
#[ignore = "run by the test above, in a process of its own"]
fn the_big_story_is_opened_apart() {
    let Some(path) = std::env::var_os(OPEN_AT) else {
        return;
    };
    let path = std::path::PathBuf::from(path);
    let story = Story::open(&path).unwrap();
    let mut app = App::new(story, "big".to_string(), Theme::catppuccin_mocha()).unwrap();
    app.copying(Places::at(path.with_extension("places")), &path);
    let mut screen = Screen {
        app,
        terminal: Terminal::new(TestBackend::new(100, 30)).unwrap(),
    };
    screen.draw();
    screen.keys("jj\t18j");
    screen.keys("gtzR");
    screen.keys("/Event 12.4\n");
    screen.keys("gt");
    if let Some(mb) = resident_mb() {
        println!("resident: {mb:.1}");
    }
}

/// TEXT-006: `c` lays a scene's versions side by side on the loop's
/// thread, so it must not be felt as a wait: a long scene of 10,000 words,
/// revised throughout and rewritten whole.
#[test]
#[ignore = "the limits mean something only in a release build; run with --release --ignored"]
fn comparing_two_versions_of_a_long_scene_is_quick() {
    let scene = |word: &dyn Fn(usize, usize) -> String| -> String {
        (0..50)
            .map(|p| (0..200).map(|i| word(p, i)).collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    let old = scene(&|p, i| format!("w{p}x{i}"));
    // Every fifth word changed, in every paragraph.
    let revised = scene(&|p, i| match i % 5 {
        0 => format!("y{p}x{i}"),
        _ => format!("w{p}x{i}"),
    });
    let rewritten = scene(&|p, i| format!("z{p}x{i}"));
    for (what, new) in [("revised throughout", &revised), ("rewritten whole", &rewritten)] {
        let started = Instant::now();
        let pieces = storypnt::diff::compare(&old, new);
        let took = started.elapsed();
        assert!(!pieces.is_empty());
        within(
            &format!("compare a 10,000-word scene {what}"),
            took,
            Duration::from_millis(50),
        );
    }
}

/// SAFE-009: who wrote the book is worked out on the loop's thread from
/// every version each scene's text grew from. The hard case for the
/// comparison is a model's draft over the author's: the same words in
/// another order, so little can be kept and much must be searched. A book
/// of 100,000 words, each scene the author's, then a model's, then the
/// author's revision of it.
#[test]
#[ignore = "the limits mean something only in a release build; run with --release --ignored"]
fn who_wrote_a_book_drafted_over_and_revised_is_quick() {
    let folder = Folder::new();
    let path = folder.file("drafted.storypnt");
    let mut story = Story::create(&path).unwrap();
    let written = |brief: &'static str| storypnt::tools::Written {
        signature: "claude-opus-5-5 (Anthropic)",
        model: "claude-opus-5-5",
        profile: "opus",
        actor: "author",
        brief,
        fingerprint: "",
        tokens_in: 1,
        tokens_out: 1,
        cost: 1,
    };
    for scene in 0..100 {
        let event = story.add_event_near(None, true, &format!("Event {scene}")).unwrap();
        story.save_prose(&event, &prose(scene), AUTHOR, "").unwrap();
        let drafted = prose(scene + 1);
        story.save_model_prose(&event, &drafted, &written("brief")).unwrap();
        let revised = drafted.replacen("salt", "brine", 5);
        story.save_prose(&event, &revised, AUTHOR, "").unwrap();
    }
    let started = Instant::now();
    let record = story.authorship("drafted").unwrap();
    let text = storypnt::authorship::report(&record);
    within(
        "who wrote a book of 100,000 words",
        started.elapsed(),
        Duration::from_millis(1_000),
    );
    assert_eq!(record.scenes.len(), 100);
    assert!(text.contains("model claude-opus-5-5 (Anthropic)"));
}

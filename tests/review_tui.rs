//! Review of the terminal view: each test here shows one suspected fault.

mod common;

use std::path::PathBuf;

use common::Folder;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::CellWidth;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use storypnt::model::{Id, Side, Value};
use storypnt::tools::{AUTHOR, Story};
use storypnt::tui::theme::Theme;
use storypnt::tui::{App, Request};

struct Session {
    app: App,
    terminal: Terminal<TestBackend>,
    #[allow(dead_code)]
    path: PathBuf,
    #[allow(dead_code)]
    folder: Folder,
}

impl Session {
    fn made(width: u16, height: u16, build: impl FnOnce(&mut Story)) -> Session {
        let folder = Folder::new();
        let path = folder.file("tides.storypnt");
        let mut story = Story::create(&path).unwrap();
        build(&mut story);
        let app = App::new(story, "tides".to_string(), Theme::catppuccin_mocha()).unwrap();
        let terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        Session {
            app,
            terminal,
            path,
            folder,
        }
    }

    fn new() -> Session {
        Session::made(80, 24, |_| {})
    }

    fn with_two_objects() -> Session {
        let mut session = Session::new();
        session.keys("jaMira Castellan\n");
        session.keys("2jaThe Salt Stair\n");
        session
    }

    fn keys(&mut self, text: &str) {
        for c in text.chars() {
            self.app.on_input(&[Event::Key(key(c))]);
        }
    }

    fn burst(&mut self, text: &str) {
        let events: Vec<Event> = text.chars().map(|c| Event::Key(key(c))).collect();
        self.app.on_input(&events);
    }

    fn paste(&mut self, text: &str) {
        self.app.on_input(&[Event::Paste(text.to_string())]);
    }

    fn write_in_editor(&mut self, text: &str) {
        match self.app.take_request() {
            Some(Request::Edit(request)) => self.app.edited(request, Ok(text.to_string())),
            _ => panic!("nothing was handed to the editor"),
        }
    }

    fn copied(&mut self) -> Option<String> {
        match self.app.take_request() {
            Some(Request::Copy(text)) => Some(text),
            Some(Request::Edit(_)) => panic!("asked to edit, not to copy"),
            None => None,
        }
    }

    fn screen(&mut self) -> Vec<String> {
        self.terminal.draw(|frame| self.app.draw(frame)).unwrap();
        let buffer = self.terminal.backend().buffer();
        let area = buffer.area;
        let mut lines = Vec::new();
        for y in 0..area.height {
            let mut line = String::new();
            let mut x = 0;
            while x < area.width {
                let symbol = buffer[(x, y)].symbol();
                line.push_str(symbol);
                x += symbol.cell_width().max(1);
            }
            lines.push(line);
        }
        lines
    }

    fn shows(&mut self, needle: &str) -> bool {
        self.screen().iter().any(|line| line.contains(needle))
    }

    fn panes(&mut self) -> Vec<String> {
        let mut screen = self.screen();
        screen.pop();
        screen
    }

    fn lists(&mut self, needle: &str) -> bool {
        self.panes().iter().any(|line| line.contains(needle))
    }

    fn line(&mut self, needle: &str) -> String {
        let found: Vec<String> = self
            .panes()
            .into_iter()
            .skip(1)
            .filter(|line| !line.contains('┌') && !line.contains('└'))
            .filter(|line| line.contains(needle))
            .collect();
        assert_eq!(found.len(), 1, "{} lines show {needle:?}", found.len());
        found[0].clone()
    }

    fn status(&mut self) -> String {
        let line = self.screen().last().unwrap().trim().to_string();
        match line.find("   ") {
            Some(at) => line[..at].trim_end().to_string(),
            None => line,
        }
    }
}

fn key(c: char) -> KeyEvent {
    match c {
        '\n' => KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
        '\t' => KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE),
        '\x1b' => KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        c if c.is_uppercase() || "?@:".contains(c) => KeyEvent::new(KeyCode::Char(c), KeyModifiers::SHIFT),
        c => KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE),
    }
}

fn kind(story: &mut Story, key: &str) -> Id {
    story.world().unwrap().kind_by_key(key).unwrap().id.clone()
}

fn field(story: &mut Story, kind_key: &str, key: &str) -> Id {
    let world = story.world().unwrap();
    let kind = world.kind_by_key(kind_key).unwrap().id.clone();
    world.field_by_key(&kind, key).unwrap().id.clone()
}

// ---- 1. G in the reading pane ----

#[test]
fn capital_g_in_the_reading_pane_goes_to_the_end_of_the_scene() {
    let mut session = Session::new();
    session.keys("gtoThe stair gives way\ngtjje");
    let prose: Vec<String> = (1..=60).map(|n| format!("Paragraph {n}.")).collect();
    session.write_in_editor(&prose.join("\n\n"));
    session.keys("\n");
    assert!(session.shows("Paragraph 1."));
    session.keys("jjj");
    assert!(!session.shows("Paragraph 1."), "j scrolls");
    session.keys("G");
    assert!(
        session.shows("Paragraph 60."),
        "G went to the top instead:\n{}",
        session.screen().join("\n")
    );
}

// ---- 2. J on a chapter in Draft ----

#[test]
fn capital_j_on_a_chapter_in_draft_keeps_the_cursor_on_that_chapter() {
    let mut session = Session::made(80, 24, |story| {
        let chapter_kind = kind(story, "chapter");
        let in_chapter = field(story, "event", "chapter");
        let stair = story.add_object(&chapter_kind, "The Stair").unwrap();
        let letter = story.add_object(&chapter_kind, "The Letter").unwrap();
        for (summary, chapter) in [("The stair gives way", &stair), ("Mira finds the letter", &letter)] {
            let event = story.add_event_near(None, true, summary).unwrap();
            story
                .set_value(&event, &in_chapter, Side::Both, Some(Value::Text(chapter.0.clone())))
                .unwrap();
        }
    });
    session.keys("gtgtj");
    assert!(session.shows("┌ 1  The Stair"));
    session.keys("J");
    // The Stair is chapter 2 now; the cursor ought to have gone with it.
    assert!(
        session.shows("┌ 2  The Stair"),
        "the cursor stayed on the line, now another chapter:\n{}",
        session.screen().join("\n")
    );
}

// ---- 3. Enter at a point in the story ----

#[test]
fn enter_on_a_field_at_a_point_in_the_story_leaves_the_opening_value_alone() {
    let mut session = Session::with_two_objects();
    // Mira is dynamic, and an event raises her warmth by 2 (as in tests/app.rs).
    session.keys("4G\t18G\nj\n");
    session.keys("gtoThe stair gives way\nia\nf");
    session.keys(&"j".repeat(18));
    session.keys("\n+2\n");
    session.keys("gT20G");
    assert!(session.line("warmth").contains("—"), "the opening warmth is not set");
    session.keys("@j\n20G");
    assert!(session.line("warmth").contains("2  wary"));
    // Enter, then Enter again without touching the number.
    session.keys("\n");
    assert!(session.status().contains("warmth (0 to 10): 2"), "{}", session.status());
    session.keys("\n");
    let said = session.status();
    session.keys("@@");
    let warmth = session.line("warmth");
    assert!(
        warmth.contains("—"),
        "the opening warmth was never set, and now holds the later value: {warmth}\nstatus after Enter: {said}"
    );
}

// ---- 4. :content goes to the chapter named ----

#[test]
fn content_enter_goes_to_the_chapter_the_note_is_in() {
    let mut session = Session::made(80, 24, |story| {
        let chapter_kind = kind(story, "chapter");
        let in_chapter = field(story, "event", "chapter");
        story.add_object(&chapter_kind, "Before the Storm").unwrap();
        let storm = story.add_object(&chapter_kind, "Storm").unwrap();
        let cut = story.add_event_near(None, true, "Mira cuts her hand").unwrap();
        story
            .set_value(&cut, &in_chapter, Side::Both, Some(Value::Text(storm.0.clone())))
            .unwrap();
        let world = story.world().unwrap();
        let topic_kind = world.kind_by_key("topic").unwrap().id.clone();
        let topic = world
            .objects_of(&topic_kind)
            .find(|topic| world.name(&topic.id) == "self-harm")
            .unwrap()
            .id
            .clone();
        story
            .add_joined("content_note", &[("topic", &topic), ("on", &cut)])
            .unwrap();
    });
    session.keys(":content\n");
    assert!(session.shows("self-harm · not said how · chapters 2"));
    session.keys("\n");
    assert!(
        session.shows("┌ 2  Storm"),
        "went to another chapter:\n{}",
        session.screen().join("\n")
    );
}

// ---- 5. what dd cut, after u ----

#[test]
fn undoing_dd_in_the_plot_lets_go_of_what_was_cut() {
    let mut session = Session::new();
    session.keys("gtoThe stair gives way\noThe storm breaks\n");
    session.keys("dd");
    assert!(session.status().starts_with("cut the event"));
    session.keys("u");
    assert!(session.lists("The storm breaks"));
    let line = session.line("The storm breaks");
    assert!(!line.contains('✂'), "the event is back, yet still marked cut: {line}");
}

// ---- 6. keys after y in one batch ----

#[test]
fn a_key_that_comes_with_y_is_not_lost() {
    let mut session = Session::with_two_objects();
    session.keys("4G");
    session.burst("yj");
    assert_eq!(session.copied().as_deref(), Some("Mira Castellan"));
    // j should have moved down to the Relationships line.
    assert_eq!(
        session.status(),
        "a add a relationship · Enter fold · gt next view · ? keys"
    );
}

// ---- 7. a search pasted into / ----

#[test]
fn a_search_pasted_into_the_slash_prompt_goes_to_the_match() {
    let mut session = Session::with_two_objects();
    session.keys("gg/");
    session.paste("salt");
    session.keys("\n");
    assert!(
        session.shows("The Salt Stair · place"),
        "Enter found a match but never went to it: {}",
        session.status()
    );
}

// ---- 8. / while reading ----

#[test]
fn slash_while_reading_does_not_change_the_scene_being_read() {
    let mut session = Session::new();
    session.keys("gtoThe stair gives way\noMira finds the letter\ngtjje");
    session.write_in_editor("She found the letter under the stair.");
    session.keys("\n");
    assert!(session.shows("┌ 1 The stair gives way"));
    session.keys("/letter\n");
    assert!(
        session.shows("┌ 1 The stair gives way"),
        "the search ran over the list on the left and changed the scene:\n{}",
        session.screen().join("\n")
    );
}

// ---- 9. a big word target ----

#[test]
fn a_big_word_target_does_not_overflow_the_draft() {
    let mut session = Session::made(80, 24, |story| {
        let chapter_kind = kind(story, "chapter");
        let words = field(story, "chapter", "words");
        let chapter = story.add_object(&chapter_kind, "The Stair").unwrap();
        story
            .set_text(&chapter, &words, Side::Both, "9000000000000000000")
            .unwrap();
    });
    session.keys("gtgt");
    session.screen();
}

// ---- 10. many keys on a full story at small sizes ----

/// A story with something of every sort, names wide and narrow.
fn rich(story: &mut Story) {
    let character = kind(story, "character");
    let mira = story
        .add_object(&character, "宮崎 美羅 Castellan 👨‍👩‍👧 who has a name longer than any pane")
        .unwrap();
    let oswin = story.add_object(&character, "Oswin Ha\u{301}le").unwrap();
    let over_time = field(story, "character", "over_time");
    story.set_text(&mira, &over_time, Side::Both, "dynamic").unwrap();
    story.add_relationship(&mira, &oswin).unwrap();
    let arc = kind(story, "arc");
    story.add_object(&arc, "主要な plot").unwrap();
    story.add_object(&arc, "Bellringers").unwrap();
    let part_kind = kind(story, "part");
    let part = story.add_object(&part_kind, "Part One").unwrap();
    let chapter_kind = kind(story, "chapter");
    let first = story.add_object(&chapter_kind, "Before the Storm 嵐の前").unwrap();
    let second = story.add_object(&chapter_kind, "Storm").unwrap();
    let chapter_part = field(story, "chapter", "part");
    story
        .set_value(&first, &chapter_part, Side::Both, Some(Value::Text(part.0.clone())))
        .unwrap();
    let in_chapter = field(story, "event", "chapter");
    let arcs = field(story, "event", "arcs");
    let magnitude = field(story, "event", "magnitude");
    let tension = field(story, "event", "tension");
    let mut events = Vec::new();
    let mut last: Option<Id> = None;
    for (n, summary) in [
        "The stair gives way 階段が崩れる",
        "Mira finds the letter ❤️",
        "The tide comes in",
        "Oswin remembers",
        "e\u{301}e\u{301}e\u{301} a word with accents",
    ]
    .iter()
    .enumerate()
    {
        let event = story.add_event_near(last.as_ref(), true, summary).unwrap();
        let chapter = if n < 2 { &first } else { &second };
        story
            .set_value(&event, &in_chapter, Side::Both, Some(Value::Text(chapter.0.clone())))
            .unwrap();
        story.set_text(&event, &arcs, Side::Both, "Bellringers").unwrap();
        story
            .set_value(&event, &magnitude, Side::Both, Some(Value::Number(n as i64 * 2)))
            .unwrap();
        story
            .set_value(&event, &tension, Side::Both, Some(Value::Number(10 - n as i64)))
            .unwrap();
        events.push(event.clone());
        last = Some(event);
    }
    let amount = field(story, "impact", "amount");
    let impact = story
        .add_joined("impact", &[("event", &events[0]), ("target", &mira)])
        .unwrap();
    story.set_text(&impact, &amount, Side::Both, "-2").unwrap();
    let warmth = field(story, "character", "warmth");
    let moves = story
        .add_joined("impact", &[("event", &events[1]), ("target", &mira)])
        .unwrap();
    let impact_field = field(story, "impact", "field");
    story
        .set_value(&moves, &impact_field, Side::Both, Some(Value::Text(warmth.0.clone())))
        .unwrap();
    let change = field(story, "impact", "change");
    story.set_text(&moves, &change, Side::Both, "+2").unwrap();
    let technique_kind = kind(story, "technique");
    let technique = story.add_object(&technique_kind, "Foreshadowing the fall").unwrap();
    let starts = field(story, "technique", "starts");
    story
        .set_value(&technique, &starts, Side::Both, Some(Value::Text(events[0].0.clone())))
        .unwrap();
    let ends = field(story, "technique", "ends");
    story
        .set_value(&technique, &ends, Side::Both, Some(Value::Text(events[3].0.clone())))
        .unwrap();
    let prose: Vec<String> = (1..=40)
        .map(|n| format!("Paragraph {n}: 彼女は *走った* and kept running, a longwordwithoutanyspacesatallthatgoeson."))
        .collect();
    story
        .save_prose(&events[0], &prose.join("\n\n"), AUTHOR, "")
        .unwrap();
}

#[test]
fn many_keys_at_small_sizes_never_panic() {
    // A fixed walk through keys that do something in every view.
    const KEYS: &[&str] = &[
        "j", "k", "G", "gg", "l", "h", "\n", "\t", "\x1b", "?", "j", "\x1b", "@", "j", "\n", "y", "gd", "o",
        "ma", "'a", "gt", "J", "K", "v", "j", "J", "\t", "l", "h", " ", "i", "j", "\t", "C", "\t", "t", "zc",
        "zo", "zM", "zR", "c", " ", "\n", "u", "\x12", "g-", "g+", "dd", "p", "P", "/e", "\n", "n", "N",
        ":knows\n", "\x1b", ":content\n", "\x1b", ":versions\n", "\x1b", ":branches\n", "\x1b", "5j", "3k",
        "e", "v", "\x1b", "s", "\n", "G", "gg", "u", "u", "u",
    ];
    let sizes = [(12, 4), (20, 5), (30, 7), (40, 10), (80, 24), (21, 6)];
    let builders: [fn(&mut Story); 2] = [rich, |_| {}];
    let mut rng: u64 = 0x5eed;
    for ((width, height), build) in sizes.iter().flat_map(|size| builders.iter().map(move |build| (*size, *build))) {
        let mut session = Session::made(width, height, build);
        for round in 0..200 {
            // Mostly the fixed walk, now and then a key at random.
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let pick = (rng >> 33) as usize;
            let keys = KEYS[pick % KEYS.len()];
            for c in keys.chars() {
                let event = match c {
                    '\x12' => KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL),
                    c => key(c),
                };
                session.app.on_input(&[Event::Key(event)]);
                if let Some(request) = session.app.take_request() {
                    if let Request::Edit(request) = request {
                        let text = format!("{}\n\nwritten again {round}", request.text);
                        session.app.edited(request, Ok(text));
                    }
                }
            }
            session.screen();
        }
    }
}

// ---- 10b. a key that arrives with another program's change ----

#[test]
fn dd_after_another_program_deletes_the_object_on_screen_deletes_nothing_unseen() {
    let mut session = Session::with_two_objects();
    session.keys("4GaOswin Hale\n4G");
    assert!(session.shows("Mira Castellan · character"));
    // The author sees Mira under the cursor and presses d ...
    session.keys("d");
    // ... an agent deletes Mira through its own connection ...
    let mut agent = Story::open(&session.path).unwrap();
    let world = agent.world().unwrap();
    let mira = world
        .all()
        .iter()
        .find(|object| world.name(&object.id) == "Mira Castellan")
        .unwrap()
        .id
        .clone();
    agent.delete_object(&mira).unwrap();
    agent.close().unwrap();
    // ... and the second d arrives.
    session.keys("d");
    assert!(
        session.lists("Oswin Hale"),
        "dd deleted Oswin, who was never under the cursor: {}",
        session.status()
    );
}

// ---- 1b. G in the impacts pane ----

#[test]
fn capital_g_in_the_impacts_pane_moves_through_the_impacts() {
    let mut session = Session::made(80, 24, |story| {
        let character = kind(story, "character");
        let mira = story.add_object(&character, "Mira Castellan").unwrap();
        let oswin = story.add_object(&character, "Oswin Hale").unwrap();
        let stair = story.add_event_near(None, true, "The stair gives way").unwrap();
        story.add_event_near(Some(&stair), true, "The storm breaks").unwrap();
        for target in [&mira, &oswin] {
            story
                .add_joined("impact", &[("event", &stair), ("target", target)])
                .unwrap();
        }
    });
    session.keys("gtggi");
    assert!(session.shows("┌ 1  The stair gives way"));
    session.keys("G");
    assert!(
        session.shows("┌ 1  The stair gives way"),
        "G in the impacts pane moved the event cursor instead:\n{}",
        session.screen().join("\n")
    );
}

// ---- 10c. the plot's dial columns on a narrow screen ----

#[test]
fn the_plot_keeps_inside_its_border_on_a_narrow_screen() {
    let mut session = Session::made(22, 12, |_| {});
    session.keys("gtoThe stair gives way\n");
    let screen = session.screen();
    // Every line of the upper pane ends with its border.
    for line in &screen[2..6] {
        assert!(line.ends_with('│'), "the border is overwritten:\n{}", screen.join("\n"));
    }
}

// ---- 11. EDITOR="code --wait" on Windows ----

/// editor::run starts `words[0]` with `Command::new`, exactly as here. On
/// Windows that looks only for `code.exe`; VS Code puts `code.cmd` on PATH.
#[cfg(windows)]
#[test]
fn code_wait_as_editor_starts_on_windows() {
    let started = std::process::Command::new("code").arg("--version").output();
    assert!(
        started.is_ok(),
        "EDITOR=\"code --wait\" cannot start: {:?}",
        started.err()
    );
}

/// Random single keys, resizes and an agent deleting things under the
/// cursor through its own connection.
#[test]
fn random_keys_resizes_and_outside_deletes_never_panic() {
    const ALPHABET: &[char] = &[
        'j', 'k', 'h', 'l', 'g', 'G', 'd', 'u', 'p', 'P', 'J', 'K', 'v', 'o', 'O', 'i', 'a', 'e', 'E', 'y', 'c',
        'C', 't', 'z', 'c', 'o', 'a', 'M', 'R', 'm', '\'', '@', '?', '/', 'n', 'N', 's', 'L', ' ', '\n', '\t',
        '\x1b', '1', '2', '3', '0', '9', '-', '+', 'x', 'f', 'T',
    ];
    let mut rng: u64 = 0xdecafbad;
    let mut next = |below: usize| {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (rng >> 33) as usize % below
    };
    for seed_round in 0..4 {
        let mut session = Session::made(80, 24, rich);
        let mut agent = Story::open(&session.path).unwrap();
        for step in 0..1500 {
            let roll = next(100);
            if roll < 2 {
                let sizes = [(1, 1), (5, 3), (12, 4), (20, 5), (33, 9), (80, 24), (120, 40)];
                let (w, h) = sizes[next(sizes.len())];
                session.terminal.backend_mut().resize(w, h);
            } else if roll < 4 {
                // The agent deletes something at random.
                let world = agent.world().unwrap();
                let all: Vec<Id> = world
                    .all()
                    .iter()
                    .filter(|object| world.kind(&object.kind).is_some_and(|kind| !kind.single))
                    .map(|object| object.id.clone())
                    .collect();
                if !all.is_empty() {
                    let victim = all[next(all.len())].clone();
                    let _ = agent.delete_object(&victim);
                }
            } else if roll < 5 {
                let _ = agent.undo();
            } else {
                let c = ALPHABET[next(ALPHABET.len())];
                let event = match (c, next(12)) {
                    ('d' | 'u' | 'r' | 'o' | 'w', 0) => KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL),
                    _ => key(c),
                };
                session.app.on_input(&[Event::Key(event)]);
                if let Some(Request::Edit(request)) = session.app.take_request() {
                    let text = format!("{} more {step}", request.text);
                    session.app.edited(request, Ok(text));
                }
            }
            if let Err(panic) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| session.screen())) {
                panic!("round {seed_round} step {step}: {panic:?}");
            }
        }
        agent.close().unwrap();
    }
}

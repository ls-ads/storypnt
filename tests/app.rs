//! The terminal view, driven one key at a time against a screen held in
//! memory, so the checks cover what an author would press and see.
//!
//! A new story opens on the World view with the cursor on the story's own
//! line, under its kind:
//!
//! ```text
//! 0 ▾ Story            3 ▾ Relationships     ...
//! 1     tides          4 ▾ Places
//! 2 ▾ Characters       5 ▾ Groups
//! ```
//!
//! so `4G` is the first character, once there is one, and `Session::with_two_objects`
//! leaves the tree as Story, tides, Characters, Mira Castellan,
//! Relationships, Places, The Salt Stair, and on.

mod common;
mod standin;

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use common::Folder;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::CellWidth;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Color, Modifier};
use rusqlite::Connection;
use serde_json::json;
use standin::{Piece, Reply, Standin, answer, asks_for, data};
use storypnt::config;
use storypnt::harness::{self, Report, talk};
use storypnt::model::{Id, Side, Value};
use storypnt::policy::{Agent, Asked, Target, Trust};
use storypnt::tools::{AUTHOR, DefinitionTarget, Story};
use storypnt::tui::theme::{self, ColorDepth, Theme};
use storypnt::tui::{App, EditRequest, Request, TalkWork, Then, View, Work};
use storypnt::workcopy::Places;

/// One author at one terminal with one story.
struct Session {
    app: App,
    terminal: Terminal<TestBackend>,
    path: PathBuf,
    size: (u16, u16),
    // Kept so the story's folder lasts as long as the session.
    folder: Folder,
}

impl Session {
    /// A new, empty story on a terminal of the smallest size storypnt
    /// promises to be usable at.
    fn new() -> Session {
        Session::sized(80, 24)
    }

    fn sized(width: u16, height: u16) -> Session {
        Session::titled("tides", width, height)
    }

    /// A new, empty story shown under `title`.
    fn titled(title: &str, width: u16, height: u16) -> Session {
        let folder = Folder::new();
        let path = folder.file("tides.storypnt");
        let story = Story::create(&path).unwrap();
        Session::start(story, title, path, (width, height), folder)
    }

    /// A story made by `build`, through the calls an agent makes, then
    /// opened at 80×24.
    fn made(build: impl FnOnce(&mut Story)) -> Session {
        let folder = Folder::new();
        let path = folder.file("tides.storypnt");
        let mut story = Story::create(&path).unwrap();
        build(&mut story);
        Session::start(story, "tides", path, (80, 24), folder)
    }

    fn start(story: Story, title: &str, path: PathBuf, size: (u16, u16), folder: Folder) -> Session {
        // Direct writes are on for a story with nothing set (convention
        // A20); these tests start with agents proposing, as the person who
        // turned them off has it, and `:direct on` is tested as a choice.
        if !folder.file("state").join("allow.ini").exists() {
            let key = storypnt::policy::StoryKey::of(&story, &path).unwrap();
            Session::trust(&folder).set_direct(&key, false).unwrap();
        }
        let mut app = App::new(story, title.to_string(), Theme::catppuccin_mocha()).unwrap();
        app.trusting(Session::trust(&folder), &path);
        app.copying(Session::places(&folder), &path);
        let terminal = Terminal::new(TestBackend::new(size.0, size.1)).unwrap();
        Session {
            app,
            terminal,
            path,
            size,
            folder,
        }
    }

    /// What this machine remembers about letting agents write directly,
    /// kept in the test's folder so no test touches the real one.
    fn trust(folder: &Folder) -> Trust {
        Trust::at(folder.file("state"))
    }

    /// Where this machine remembers each story's working copy, kept in the
    /// test's folder so no test touches the real one.
    fn places(folder: &Folder) -> Places {
        Places::at(folder.file("state").join("copies"))
    }

    /// An agent called `name` on a connection of its own to the story, as
    /// `storypnt mcp` has.
    fn agent(&self, name: &str) -> Agent {
        let mut agent = Agent::open(
            &self.path,
            Session::trust(&self.folder),
            storypnt::policy::Powers::person(),
        )
        .unwrap();
        agent.call(name);
        agent
    }

    /// Quit, close the story, and start storypnt again on the same file.
    fn reopen(self) -> Session {
        self.reopen_after(|_| {})
    }

    /// Quit, let `edit` change the file as another program might, and start
    /// storypnt again on it.
    fn reopen_after(self, edit: impl FnOnce(&Connection)) -> Session {
        self.app.into_story().close().unwrap();
        edit(&Connection::open(&self.path).unwrap());
        let story = Story::open(&self.path).unwrap();
        Session::start(story, "tides", self.path, self.size, self.folder)
    }

    /// One key, arriving as the terminal sends it.
    fn press(&mut self, code: KeyCode, modifiers: KeyModifiers) {
        self.app.on_input(&[Event::Key(KeyEvent::new(code, modifiers))]);
        self.settle();
    }

    /// Draft measured against the briefs, as the loop's thread would have
    /// done by the time the next key comes.
    fn settle(&mut self) {
        while let Some(measure) = self.app.take_measure() {
            let lines = measure.work();
            self.app.measured(measure.n, lines);
        }
        while let Some(reading) = self.app.take_reading() {
            let shown = reading.work();
            self.app.read_over(shown);
        }
    }

    /// Type `text`, one key at a time. `\n` is Enter, `\t` is Tab and
    /// `\x1b` is Esc. A capital letter arrives with Shift, as from a keyboard.
    fn keys(&mut self, text: &str) {
        for c in text.chars() {
            self.app.on_input(&[Event::Key(key(c))]);
            self.settle();
        }
    }

    /// The keys of `text` all arriving at once, as a paste does from a
    /// terminal that does not mark pastes.
    fn burst(&mut self, text: &str) {
        let events: Vec<Event> = text.chars().map(|c| Event::Key(key(c))).collect();
        self.app.on_input(&events);
        self.settle();
    }

    /// `text` pasted into a terminal that marks pastes.
    fn paste(&mut self, text: &str) {
        self.app.on_input(&[Event::Paste(text.to_string())]);
        self.settle();
    }

    fn ctrl(&mut self, c: char) {
        self.press(KeyCode::Char(c), KeyModifiers::CONTROL);
    }

    fn alt(&mut self, c: char) {
        self.press(KeyCode::Char(c), KeyModifiers::ALT);
    }

    /// What the main loop was asked to hand to the editor: there must be one.
    fn take_edit(&mut self) -> EditRequest {
        match self.app.take_request() {
            Some(Request::Edit(request)) => request,
            Some(Request::Copy(text)) => panic!("asked to copy {text:?}, not to edit"),
            Some(Request::Work(work)) => panic!("asked to set run {} to work, not to edit", work.run),
            Some(Request::Talk(work)) => panic!("asked to set talk {} to work, not to edit", work.turn.run),
            Some(Request::Redraw) => panic!("asked to redraw, not to edit"),
            Some(Request::Export(_)) => panic!("asked to write the book, not to edit"),
            Some(Request::Measure(_)) => panic!("asked to measure Draft, not to edit"),
            Some(Request::Read(_)) => panic!("asked for a report, not to edit"),
            Some(Request::Ask(_)) => panic!("asked to ask the vendors, not to edit"),
            None => panic!("nothing was handed to the editor"),
        }
    }

    /// `:export`'s book written as the loop's thread would, and the view
    /// told how it ended.
    fn export_done(&mut self) {
        match self.app.take_request() {
            Some(Request::Export(work)) => {
                let outcome = work.work();
                self.app.export_over(outcome);
            }
            _ => panic!("asked for no export"),
        }
    }

    /// The editor opens, the author writes `text`, saves and quits.
    fn write_in_editor(&mut self, text: &str) {
        let request = self.take_edit();
        self.app.edited(request, Ok(text.to_string()));
    }

    /// What the main loop was asked to put on the clipboard, if anything.
    fn copied(&mut self) -> Option<String> {
        match self.app.take_request() {
            Some(Request::Copy(text)) => Some(text),
            Some(Request::Edit(_)) => panic!("asked to edit, not to copy"),
            Some(Request::Work(work)) => panic!("asked to set run {} to work, not to copy", work.run),
            Some(Request::Talk(work)) => panic!("asked to set talk {} to work, not to copy", work.turn.run),
            Some(Request::Redraw) => panic!("asked to redraw, not to copy"),
            Some(Request::Export(_)) => panic!("asked to write the book, not to copy"),
            Some(Request::Measure(_)) => panic!("asked to measure Draft, not to copy"),
            Some(Request::Read(_)) => panic!("asked for a report, not to copy"),
            Some(Request::Ask(_)) => panic!("asked to ask the vendors, not to copy"),
            None => None,
        }
    }

    /// Draw, and give back the screen as lines of text.
    fn screen(&mut self) -> Vec<String> {
        self.settle();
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
                // A character two columns wide owns the cell after it too.
                x += symbol.cell_width().max(1);
            }
            lines.push(line);
        }
        lines
    }

    /// Everything but the bottom line: the top line and the panes.
    fn panes(&mut self) -> Vec<String> {
        let mut screen = self.screen();
        screen.pop();
        screen
    }

    /// Whether `needle` is anywhere on the screen, bottom line included.
    fn shows(&mut self, needle: &str) -> bool {
        self.screen().iter().any(|line| line.contains(needle))
    }

    /// Whether `needle` is in a pane, as opposed to a message about it.
    fn lists(&mut self, needle: &str) -> bool {
        self.panes().iter().any(|line| line.contains(needle))
    }

    /// The lines inside the panes that contain `needle`, top to bottom. The
    /// lines a pane's border is drawn on, which carry its title, are left
    /// out.
    fn lines_with(&mut self, needle: &str) -> Vec<String> {
        self.panes()
            .into_iter()
            .skip(1)
            .filter(|line| !line.contains('┌') && !line.contains('└'))
            .filter(|line| line.contains(needle))
            .collect()
    }

    /// The lines inside the box opened over the panes whose title starts
    /// with `title`, each without its border or the spaces after its text.
    fn boxed(&mut self, title: &str) -> Vec<String> {
        let screen: Vec<Vec<char>> = self.screen().iter().map(|line| line.chars().collect()).collect();
        let opening: Vec<char> = format!("┌ {title}").chars().collect();
        let (top, left) = screen
            .iter()
            .enumerate()
            .find_map(|(y, line)| Some((y, line.windows(opening.len()).position(|run| run == opening)?)))
            .unwrap_or_else(|| panic!("no box titled {title:?}:\n{}", self.screen().join("\n")));
        let right = left + screen[top][left..].iter().position(|c| *c == '┐').unwrap();
        screen[top + 1..]
            .iter()
            .take_while(|line| line.get(left) == Some(&'│'))
            .map(|line| line[left + 1..right].iter().collect::<String>().trim_end().to_string())
            .collect()
    }

    /// The one line inside the panes that contains `needle`.
    fn line(&mut self, needle: &str) -> String {
        let found = self.lines_with(needle);
        let all = self.panes().join("\n");
        assert_eq!(found.len(), 1, "{} lines show {needle:?}:\n{all}", found.len());
        found[0].clone()
    }

    /// The bottom line, split into what it says on the left (the hint, the
    /// latest message, or the prompt) and what sits at its right: keys typed
    /// so far, and the redo badge.
    fn bottom(&mut self) -> (String, String) {
        let line = self.screen().last().unwrap().trim().to_string();
        match line.find("   ") {
            Some(at) => (line[..at].trim_end().to_string(), line[at..].trim().to_string()),
            None => (line, String::new()),
        }
    }

    fn status(&mut self) -> String {
        self.bottom().0
    }

    fn right(&mut self) -> String {
        self.bottom().1
    }

    /// A story with one character and one place, the cursor on the place.
    fn with_two_objects() -> Session {
        let mut session = Session::new();
        session.keys("jaMira Castellan\n");
        session.keys("2jaThe Salt Stair\n");
        session
    }
}

/// The key a keyboard sends for `c`. `\n` is Enter, `\t` is Tab and `\x1b`
/// is Esc; a capital letter comes with Shift.
fn key(c: char) -> KeyEvent {
    match c {
        '\n' => KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
        '\t' => KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE),
        '\x1b' => KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        c if c.is_uppercase() || "?@:".contains(c) => KeyEvent::new(KeyCode::Char(c), KeyModifiers::SHIFT),
        c => KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE),
    }
}

/// The ids an agent would need to build a story with events in chapters.
struct Outline {
    chapter_kind: Id,
    chapter: Id,
    magnitude: Id,
}

fn outline(story: &mut Story) -> Outline {
    let world = story.world().unwrap();
    let event = world.kind_by_key("event").unwrap().id.clone();
    Outline {
        chapter_kind: world.kind_by_key("chapter").unwrap().id.clone(),
        chapter: world.field_by_key(&event, "chapter").unwrap().id.clone(),
        magnitude: world.field_by_key(&event, "magnitude").unwrap().id.clone(),
    }
}

/// The id of the kind with this key.
fn kind(story: &mut Story, key: &str) -> Id {
    story.world().unwrap().kind_by_key(key).unwrap().id.clone()
}

/// The id of a field, by the keys of its kind and of itself.
fn field(story: &mut Story, kind_key: &str, key: &str) -> Id {
    let world = story.world().unwrap();
    let kind = world.kind_by_key(kind_key).unwrap().id.clone();
    world.field_by_key(&kind, key).unwrap().id.clone()
}

fn in_chapter(story: &mut Story, ids: &Outline, event: &Id, chapter: &Id) {
    story
        .set_value(event, &ids.chapter, Side::Both, Some(Value::Text(chapter.0.clone())))
        .unwrap();
}

// ---- first sight ----

#[test]
fn a_new_story_opens_on_its_own_sheet_and_lists_every_kind() {
    let mut session = Session::new();
    let screen = session.screen();
    assert!(screen[0].starts_with(" 1 World  2 Plot  3 Draft "), "{}", screen[0]);
    assert!(screen[0].trim_end().ends_with("tides"));
    assert!(session.shows("tides · story"));
    assert!(session.line("Story").contains(" 1 "));
    assert!(session.line("Characters").contains(" 0 "));
    assert!(session.line("Places").contains(" 0 "));
    // Topics come with the story, ready for content notes, folded away.
    assert!(session.line("Topics").contains("▸ Topics"));
    assert!(session.line("Topics").contains(" 11 "));
    assert_eq!(session.status(), "Enter its sheet · j k move · gt next view · ? keys");

    // On an empty kind, the sheet says how to begin.
    session.keys("j");
    assert!(session.shows("Press a to add"));
    assert_eq!(
        session.status(),
        "a add a character · Enter fold · gt next view · ? keys"
    );
}

/// The list on the left has a heading for each kind the story knows, the
/// built-in ones and one the author made, folded or not. The kinds are
/// read from the story itself, so a kind left out of the list fails here.
/// (WORLD-005)
#[test]
fn the_world_list_has_a_heading_for_every_kind_the_story_holds() {
    let mut plurals = Vec::new();
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = Story::create(&path).unwrap();
    story.add_kind("vessel").unwrap();
    for kind in story.world().unwrap().kinds() {
        plurals.push(kind.plural.clone());
    }
    assert!(plurals.len() > 20, "{plurals:?}");
    // Tall enough that every heading is on screen at once.
    let mut session = Session::start(story, "tides", path, (80, 60), folder);
    let list: Vec<String> = session
        .panes()
        .iter()
        .map(|line| line.chars().take(26).collect())
        .collect();
    for plural in &plurals {
        let open = format!("▾ {plural} ");
        let shut = format!("▸ {plural} ");
        assert!(
            list.iter().any(|line| line.contains(&open) || line.contains(&shut)),
            "no heading for {plural}:\n{}",
            list.join("\n")
        );
    }
}

// ---- the first session, start to finish ----

#[test]
fn an_author_fills_a_story_quits_reopens_and_undoes() {
    let mut session = Session::new();

    // A character, then a place.
    session.keys("ja");
    assert_eq!(session.status(), "new character:");
    session.keys("Mira Castellan\n");
    assert_eq!(session.status(), "added character Mira Castellan");
    assert!(session.shows("Mira Castellan · character"));
    session.keys("2ja");
    assert_eq!(session.status(), "new place:");
    session.keys("The Salt Stair\n");
    assert!(session.shows("The Salt Stair · place"));
    assert!(session.line("Characters").contains(" 1 "));

    // Back to the character, and into her sheet.
    session.keys("4G\n");
    assert!(session.status().starts_with("name: what the story calls them"));

    // A line.
    session.keys("10G");
    assert!(session.status().starts_with("want: "));
    session.keys("\nto find her brother\n");
    assert!(session.line("want").contains("to find her brother"));

    // A dial, by count and by single steps.
    session.keys("19G");
    assert!(session.status().starts_with("agency: "));
    session.keys("7l");
    assert!(session.line("agency").contains("███████░░░   7  makes things happen"));
    session.keys("h");
    assert!(session.line("agency").contains("██████░░░░   6  acts when pushed"));

    // A choice.
    session.keys("3G\n");
    assert!(session.shows("protagonist"));
    assert!(session.shows("(not set)"));
    session.keys("j\n");
    assert!(session.line("role").contains("protagonist"));

    // What is done in the viewer is the person's, recorded as the
    // viewer's and decided by the author. (Convention A16)
    let story = Story::open(&session.path).unwrap();
    let change = story.history_change(story.head().unwrap()).unwrap().unwrap();
    assert_eq!((change.who.as_str(), change.decided.as_str()), ("tui", "author"));

    // Quit. There is nothing to save.
    session.keys("q");
    assert!(session.app.quit);

    // Start again on the same file: everything is as it was left.
    let mut session = session.reopen();
    assert!(session.shows("Mira Castellan"));
    assert!(session.shows("The Salt Stair"));
    session.keys("4G");
    assert!(session.line("want").contains("to find her brother"));
    assert!(session.line("agency").contains("6  acts when pushed"));
    assert!(session.line("role").contains("protagonist"));

    // Undo walks back through the last session's changes, newest first,
    // and the badge counts what redo would bring back.
    session.keys("u");
    assert_eq!(session.status(), "undone: role on Mira Castellan");
    assert_eq!(session.right(), "↶1");
    assert!(session.line("role").contains("—"));
    session.keys("u");
    assert!(session.line("agency").contains("7  makes things happen"));
    session.keys("2u");
    assert_eq!(
        session.status(),
        "undone 2 changes; the last was want on Mira Castellan"
    );
    assert!(session.line("want").contains("—"));
    assert!(session.line("agency").contains("░░░░░░░░░░   —"));

    // And redo brings them back.
    session.keys("3");
    session.ctrl('r');
    assert!(session.line("want").contains("to find her brother"));
    assert!(session.line("agency").contains("6  acts when pushed"));
    assert_eq!(session.right(), "↶1");

    // All the way back, the story is empty again, and says when it is.
    session.keys("9u");
    assert!(!session.lists("Mira Castellan"));
    assert!(!session.lists("The Salt Stair"));
    session.keys("u");
    assert_eq!(session.status(), "nothing to undo");
}

/// `:history` lists the changes and moves, newest first, in the words
/// the `history` command uses: an undo is there with the change it took
/// back. (CLI-011)
#[test]
fn history_lists_an_undo_above_the_change_it_took_back() {
    let mut session = Session::sized(160, 30);
    session.keys("ja");
    session.keys("Mira Castellan\n");
    session.keys("u");
    session.keys(":history\n");
    assert!(session.shows("history, newest first"));
    let undo = session.line("move 1");
    assert!(
        undo.contains("tui · back from change 1 to change 0, 1 change"),
        "{undo}"
    );
    let added = session.line("change 1 · ");
    assert!(
        added.contains("add character Mira Castellan (not in the story now)"),
        "{added}"
    );
}

// ---- moving (NAV-002) ----

#[test]
fn vim_motions_move_the_cursor_in_the_list() {
    let mut session = Session::with_two_objects();
    session.keys("gg");
    assert!(session.status().starts_with("Enter fold · j k move"));
    // The last kind is the book's publishing details, of which there is
    // one, like the story's own sheet.
    session.keys("G");
    assert!(session.status().starts_with("Enter fold · j k move"));
    session.keys("k");
    assert!(session.status().starts_with("a add a content note"));
    session.keys("7G");
    assert!(session.shows("The Salt Stair · place"));
    session.keys("k");
    assert!(session.status().starts_with("a add a place"));
    session.keys("2k");
    assert!(session.shows("Mira Castellan · character"));
    session.keys("3j");
    assert!(session.shows("The Salt Stair · place"));
    // Half of the twenty lines that fit: up past the top, then down ten.
    session.ctrl('u');
    assert!(session.status().starts_with("Enter fold · j k move"));
    session.ctrl('d');
    assert!(session.status().starts_with("a add a scenario"));
    // The arrow keys work as j and k do.
    session.press(KeyCode::Up, KeyModifiers::NONE);
    assert!(session.status().starts_with("a add a lore"));
}

#[test]
fn a_kind_folds_and_unfolds() {
    let mut session = Session::with_two_objects();
    session.keys("3G");
    assert!(session.shows("▾ Characters"));
    session.keys("h");
    assert!(session.shows("▸ Characters"));
    assert!(!session.shows("Mira Castellan"));
    // The count still says what is inside.
    assert!(session.line("Characters").contains(" 1 "));
    session.keys("l");
    assert!(session.shows("▾ Characters"));
    session.keys("l");
    assert!(session.shows("Mira Castellan · character"));
    // From an object, h steps back out to its kind before folding it.
    session.keys("h");
    assert!(session.shows("▾ Characters"));
    assert!(session.status().starts_with("a add a character"));
    session.keys("\n");
    assert!(session.shows("▸ Characters"));
}

#[test]
fn tab_and_ctrl_w_move_between_the_panes() {
    let mut session = Session::with_two_objects();
    session.keys("\t");
    assert!(session.status().starts_with("name: "));
    session.keys("\t");
    assert!(session.status().starts_with("Enter its sheet"));
    session.ctrl('w');
    session.keys("l");
    assert!(session.status().starts_with("name: "));
    session.ctrl('w');
    session.keys("h");
    assert!(session.status().starts_with("Enter its sheet"));
    session.ctrl('w');
    session.keys("w");
    assert!(session.status().starts_with("name: "));
}

#[test]
fn a_sheet_with_nothing_on_it_cannot_take_the_focus() {
    let mut session = Session::new();
    session.keys("k\t");
    assert_eq!(
        session.status(),
        "move to an object first: its sheet opens on the right"
    );
    // Keys still go to the list.
    session.keys("j");
    assert!(session.shows("tides · story"));
}

#[test]
fn the_sheet_moves_by_field_with_the_same_motions() {
    let mut session = Session::with_two_objects();
    session.keys("\tG");
    assert!(session.status().starts_with("strangeness: "));
    session.keys("gg");
    assert!(session.status().starts_with("name: "));
    session.keys("2j");
    assert!(session.status().starts_with("sort: "));
    session.keys("k");
    assert!(session.status().starts_with("part of: "));
}

#[test]
fn a_half_typed_command_shows_and_esc_drops_it() {
    let mut session = Session::with_two_objects();
    session.keys("12");
    assert_eq!(session.right(), "12");
    session.keys("\x1b");
    assert_eq!(session.right(), "");
    session.keys("d");
    assert_eq!(session.right(), "d");
    // Any key but the second d cancels the delete.
    session.keys("j");
    assert!(session.shows("The Salt Stair"));
    session.keys("u");
    assert_eq!(session.status(), "undone: add place The Salt Stair");
}

#[test]
fn a_count_before_gg_goes_to_that_line() {
    let mut session = Session::with_two_objects();
    session.keys("7g");
    assert_eq!(session.right(), "7g");
    session.keys("g");
    assert!(session.shows("The Salt Stair · place"));
    session.keys("4gg");
    assert!(session.shows("Mira Castellan · character"));
    // In the sheet, a count counts fields.
    session.keys("\t19gg");
    assert!(session.status().starts_with("agency: "));
}

#[test]
fn ctrl_or_alt_with_a_letter_is_not_that_letter() {
    let mut session = Session::with_two_objects();
    // Neither adds anything.
    session.ctrl('a');
    session.alt('a');
    assert!(!session.shows("new place:"));
    // Ctrl-l, which redraws many terminals, does not turn a dial; nor does Alt-l.
    session.keys("\tG");
    session.ctrl('l');
    session.alt('l');
    assert!(session.line("strangeness").contains("░░░░░░░░░░   —"));
    session.alt('q');
    assert!(!session.app.quit);
    // AltGr, which Windows reports as Ctrl and Alt together, types.
    session.keys("gg\n");
    session.press(KeyCode::Char('@'), KeyModifiers::CONTROL | KeyModifiers::ALT);
    session.keys("\n");
    assert!(session.shows("The Salt Stair@ · place"));
}

// ---- pasting ----

#[test]
fn a_paste_goes_into_a_prompt_as_one_line() {
    let mut session = Session::new();
    session.keys("ja");
    session.paste("Mira\r\nCastellan\n");
    assert_eq!(session.status(), "new character: Mira Castellan");
    session.keys("\n");
    assert_eq!(session.status(), "added character Mira Castellan");
}

#[test]
fn a_paste_anywhere_but_a_prompt_runs_nothing() {
    let mut session = Session::with_two_objects();
    session.paste("dd\nq");
    assert!(!session.app.quit);
    assert!(session.lists("The Salt Stair"));
    assert_eq!(
        session.status(),
        "a paste goes only into a prompt: press a, or Enter on a field, first"
    );
}

#[test]
fn keys_that_come_with_an_enter_that_answers_a_prompt_are_not_run() {
    // A terminal that does not mark pastes sends one as keys, all at once.
    let mut session = Session::with_two_objects();
    session.burst("aThe Glass Yard\nddq");
    assert!(!session.app.quit);
    assert!(session.lists("The Glass Yard"));
    assert!(session.lists("The Salt Stair"));
    assert_eq!(
        session.status(),
        "added place The Glass Yard; ignored the 3 keys that came with Enter"
    );
    // The same after a choice from the picker.
    session.burst("4G\t3G\nj\nq");
    assert!(session.line("role").contains("protagonist"));
    assert_eq!(session.status(), "ignored the key that came with Enter");
    assert!(!session.app.quit);
    // And after a prompt whose answer was refused.
    session.keys("gg\n");
    session.ctrl('u');
    session.burst("\nqq");
    assert_eq!(
        session.status(),
        "the name cannot be empty; ignored the 2 keys that came with Enter"
    );
    assert!(!session.app.quit);
    // Keys that arrive together with no Enter among them all count.
    session.burst("3j");
    assert!(session.status().starts_with("pronouns: "));
}

#[test]
fn nothing_after_q_is_acted_on() {
    let mut session = Session::with_two_objects();
    session.burst("qdd");
    assert!(session.app.quit);
    assert!(session.lists("The Salt Stair"));
}

// ---- changing (WORLD-002, WORLD-006) ----

#[test]
fn dd_deletes_the_object_and_u_brings_it_back_with_its_values() {
    let mut session = Session::with_two_objects();
    session.keys("\t4j\ngrey, and listening\n\t");
    session.keys("dd");
    assert_eq!(session.status(), "deleted place The Salt Stair (u brings it back)");
    assert!(!session.lists("The Salt Stair"));
    assert!(session.line("Places").contains(" 0 "));

    session.keys("u");
    assert_eq!(session.status(), "undone: delete place The Salt Stair");
    assert!(session.shows("The Salt Stair · place"));
    assert!(session.line("mood").contains("grey, and listening"));
}

#[test]
fn dd_on_a_kind_or_on_the_story_itself_deletes_nothing() {
    let mut session = Session::with_two_objects();
    session.keys("3Gdd");
    assert_eq!(session.status(), "move to an object to delete it");
    assert!(session.lists("Mira Castellan"));
    session.keys("2Gdd");
    assert_eq!(
        session.status(),
        "the story sheet cannot be deleted: a story always has one"
    );
    assert!(session.shows("tides · story"));
    // Nor can a second story be added.
    session.keys("a");
    assert_eq!(
        session.status(),
        "a story has one story sheet, made with it: Enter opens it"
    );
}

#[test]
fn the_prompt_edits_in_the_middle_of_a_line_and_esc_leaves_it_alone() {
    let mut session = Session::with_two_objects();
    session.keys("\t\n");
    assert_eq!(session.status(), "name: The Salt Stair");
    // Go back over "Stair" and put a word in front of it.
    for _ in 0..5 {
        session.press(KeyCode::Left, KeyModifiers::NONE);
    }
    session.keys("Long \n");
    assert!(session.shows("The Salt Long Stair · place"));
    // The list on the left shows the new name too (cut to fit), and so does
    // the sheet.
    assert_eq!(session.lines_with("The Salt Long Sta").len(), 2);

    session.keys("\nsomething else entirely\x1b");
    assert!(session.shows("The Salt Long Stair · place"));
}

#[test]
fn a_name_cannot_be_emptied_and_a_new_object_needs_one() {
    let mut session = Session::with_two_objects();
    session.keys("\t\n");
    session.ctrl('u');
    session.keys("\n");
    assert_eq!(session.status(), "the name cannot be empty");
    assert!(session.shows("The Salt Stair · place"));

    session.keys("\ta\n");
    assert_eq!(session.status(), "a new place needs a name");
    assert!(session.line("Places").contains(" 1 "));
}

#[test]
fn a_dial_takes_a_typed_number_and_refuses_one_out_of_range() {
    let mut session = Session::with_two_objects();
    session.keys("\tG\n");
    assert_eq!(session.status(), "strangeness (0 to 10):");
    session.keys("9\n");
    assert!(
        session
            .line("strangeness")
            .contains("█████████░   9  has rules of its own")
    );

    session.keys("\n");
    assert_eq!(session.status(), "strangeness (0 to 10): 9");
    session.ctrl('u');
    session.keys("40\n");
    assert_eq!(session.status(), "strangeness goes from 0 to 10");
    assert!(session.line("strangeness").contains("9  has rules of its own"));

    session.keys("\n");
    session.ctrl('u');
    session.keys("lots\n");
    assert_eq!(session.status(), "strangeness takes a whole number from 0 to 10");

    // An empty answer clears the dial: not set is not the same as zero.
    session.keys("\n");
    session.ctrl('u');
    session.keys("\n");
    assert!(session.line("strangeness").contains("░░░░░░░░░░   —"));
}

#[test]
fn a_dial_stops_at_its_ends_and_h_on_an_unset_dial_sets_zero() {
    let mut session = Session::with_two_objects();
    session.keys("\tG");
    session.keys("h");
    assert!(
        session
            .line("strangeness")
            .contains("░░░░░░░░░░   0  entirely ordinary")
    );
    session.keys("99l");
    assert!(
        session
            .line("strangeness")
            .contains("██████████  10  has rules of its own")
    );
    session.keys("l");
    assert!(session.line("strangeness").contains("██████████  10"));
    // One keypress, however many steps, is one undo.
    session.keys("u");
    assert!(session.line("strangeness").contains("░░░░░░░░░░   0"));
}

#[test]
fn h_and_l_on_a_field_that_is_not_a_dial_change_nothing_and_say_why() {
    let mut session = Session::with_two_objects();
    session.keys("\tl");
    assert_eq!(session.status(), "name is not a dial: press Enter to change it");
    assert!(session.shows("The Salt Stair · place"));
    session.keys("u");
    assert_eq!(session.status(), "undone: add place The Salt Stair");
}

#[test]
fn tags_a_flag_a_time_and_references_each_change_with_their_own_control() {
    let mut session = Session::with_two_objects();
    // Tags: typed on one line, a label given twice kept once.
    session.keys("4G\t2G\n");
    session.ctrl('u');
    session.keys("Mira, the Castellan girl, mira\n");
    assert!(session.line("aliases").contains("Mira, the Castellan girl"));
    // A flag turns over with Space.
    session.keys("6G ");
    assert!(session.line("adult").contains("yes"));
    session.keys(" ");
    assert!(session.line("adult").contains("no"));

    // An event's time is a line; where is one place, who several people.
    session.keys("gtoThe stair gives way\n\n");
    assert!(session.shows("The stair gives way · event"));
    session.keys("3G\nthe night of the storm\n");
    assert!(session.line("when").contains("the night of the storm"));
    session.keys("4G\n");
    assert!(session.shows("(not set)"));
    session.keys("j\n");
    assert!(session.line("where").contains("The Salt Stair"));
    session.keys("5G\n");
    assert!(session.shows("Space tick · Enter take · Esc leave"));
    session.keys(" \n");
    assert!(session.line("who").contains("Mira Castellan"));
    // A reference is followed with gd, and Ctrl-o comes back.
    session.keys("4Ggd");
    assert!(session.shows("The Salt Stair · place"));
    session.ctrl('o');
    assert!(session.shows("The stair gives way · event"));
}

#[test]
fn the_picker_opens_on_what_is_held_and_can_clear_it() {
    let mut session = Session::with_two_objects();
    session.keys("4G\t3G\n");
    // G goes to the last choice; Esc leaves without choosing.
    session.keys("G\x1b");
    assert!(session.line("role").contains("—"));
    session.keys("\nG\n");
    assert!(session.line("role").contains("minor"));
    // Opening again starts on the held value, so k from there is the one above.
    session.keys("\nk\n");
    assert!(session.line("role").contains("foil"));
    session.keys("\ng\n");
    assert!(session.line("role").contains("—"));
    assert!(!session.shows("(not set)"));
}

#[test]
fn undo_goes_to_what_it_changed() {
    let mut session = Session::with_two_objects();
    // Change the character, then move away to the place.
    session.keys("4G\t10G\nto be believed\n\t7G");
    assert!(session.shows("The Salt Stair · place"));
    session.keys("u");
    assert_eq!(session.status(), "undone: want on Mira Castellan");
    assert!(session.shows("Mira Castellan · character"));
    // The sheet's cursor is on the field that changed.
    session.keys("\t");
    assert!(session.status().starts_with("want: "));
}

// ---- the history's branches (D-033) ----

#[test]
fn changing_with_something_undone_branches_and_g_minus_reaches_the_old_branch() {
    let mut session = Session::with_two_objects();
    session.keys("u");
    assert!(!session.lists("The Salt Stair"));
    assert_eq!(session.right(), "↶1");

    // The new change is made on a branch of its own, and the screen says so,
    // after what the change itself says.
    session.keys("6GaThe Glass Yard\n");
    assert_eq!(
        session.status(),
        "added place The Glass Yard · new branch · the change is kept · g- reaches them"
    );
    assert_eq!(session.right(), "");
    session.ctrl('r');
    assert_eq!(session.status(), "nothing to redo");

    // g- and g+ walk the states the story passed through, oldest first.
    session.keys("g-");
    assert_eq!(session.status(), "back in time: add place The Salt Stair");
    assert!(session.lists("The Salt Stair"));
    assert!(!session.lists("The Glass Yard"));
    session.keys("g+");
    assert!(session.lists("The Glass Yard"));
    assert!(!session.lists("The Salt Stair"));
    session.keys("g+");
    assert_eq!(session.status(), "that is the newest state");

    // :branches shows the end of every branch, and Enter goes to one.
    session.keys(":branches\n");
    assert!(session.shows("where each branch ends"));
    assert!(session.shows("add place The Salt Stair · 1 change of its own"));
    assert!(session.shows("add place The Glass Yard · here"));
    session.keys("g\n");
    assert!(session.status().starts_with("went to the end of that branch"));
    assert!(session.lists("The Salt Stair"));
}

// ---- help and quitting (NAV-005) ----

#[test]
fn question_mark_lists_the_keys_of_the_pane_in_focus() {
    let mut session = Session::with_two_objects();
    session.keys("?");
    for key in [
        "j  k",
        "gg  G",
        "Ctrl-d  Ctrl-u",
        "l  h",
        "Enter",
        "Tab",
        "dd",
        "u  Ctrl-r",
        "gt  gT  2gt",
    ] {
        assert!(session.shows(key), "the list's help does not show {key}");
    }
    assert!(session.shows("add one of the kind under the cursor"));
    // It is taller than the screen: j scrolls it, and any other key closes it.
    assert!(session.shows("j k scroll · any other key closes this"));
    assert!(!session.shows("quit; every change is already saved"));
    session.ctrl('d');
    session.ctrl('d');
    assert!(session.shows("quit; every change is already saved"));
    session.keys("\x1b");
    assert!(!session.shows("any other key closes this"));
    // The key that closed the help did nothing else.
    assert!(session.shows("The Salt Stair · place"));

    session.keys("\t?");
    assert!(session.shows("turn a dial up, down"));
    assert!(!session.shows("add one of the kind"));
    session.keys("\x1bgt?");
    assert!(session.shows("keys · plot"));
    assert!(session.shows("the content dials in place of magnitude and tension"));
    session.keys("\x1bgt?");
    assert!(session.shows("keys · draft"));
}

/// Ctrl-c with nothing at work quits, as q does; while typing, q is a
/// letter. (NAV-008)
#[test]
fn ctrl_c_quits_when_nothing_is_at_work_and_q_while_typing_is_a_letter() {
    let mut session = Session::with_two_objects();
    session.ctrl('c');
    assert!(session.app.quit);
    let mut session = Session::with_two_objects();
    // q while typing is a letter, not a command.
    session.keys("aqueen of the quay\n");
    assert!(!session.app.quit);
    assert!(session.shows("queen of the quay"));
    session.keys("q");
    assert!(session.app.quit);
}

// ---- the look (LOOK-001, LOOK-003) ----

#[test]
fn the_theme_is_catppuccin_mocha_and_no_background_is_painted() {
    let mut session = Session::with_two_objects();
    session.screen();
    let theme = Theme::catppuccin_mocha();
    assert_eq!(theme.mauve, Color::Rgb(0xcb, 0xa6, 0xf7));
    let buffer = session.terminal.backend().buffer().clone();
    let area = buffer.area;

    // The focused pane's border is the accent colour; the other's is quiet.
    assert_eq!(buffer[(0, 1)].fg, theme.mauve);
    assert_eq!(buffer[(area.width - 1, 1)].fg, theme.surface2);

    // Only two things may paint a background: the badge on the top line and
    // the cursor's row in each pane. Everywhere else the terminal's own
    // background shows through.
    let painted: Vec<u16> = (0..area.height)
        .filter(|y| (0..area.width).any(|x| buffer[(x, *y)].bg != Color::Reset))
        .collect();
    let cursor_rows: Vec<u16> = (1..area.height - 1)
        .filter(|y| {
            (0..area.width).any(|x| matches!(buffer[(x, *y)].bg, c if c == theme.surface2 || c == theme.surface0))
        })
        .collect();
    assert_eq!(cursor_rows.len(), 2, "one cursor row in each pane");
    let mut expected = vec![0];
    expected.extend(&cursor_rows);
    expected.sort_unstable();
    expected.dedup();
    assert_eq!(painted, expected);
    // Borders never carry a background, on a cursor row or off it.
    for y in 0..area.height {
        assert_eq!(buffer[(0, y)].bg, if y == 0 { buffer[(0, 0)].bg } else { Color::Reset });
    }
}

#[test]
fn text_from_the_story_cannot_break_out_of_its_row() {
    let mut session = Session::new();
    // A very long name, and one with wide characters and an escape in it.
    let long = "x".repeat(300);
    session.keys(&format!("ja{long}\n"));
    session.keys("a");
    session.keys("東京の港 ");
    session.press(KeyCode::Char('\u{1b}'), KeyModifiers::NONE);
    session.keys("[31m\n");
    let screen = session.screen();
    assert_eq!(screen.len(), 24);
    for line in &screen {
        assert!(!line.contains('\u{1b}'), "an escape reached the screen");
    }
    assert!(session.shows("…"));
    assert!(session.shows("東京の港"));
    // The frame is intact: the top right corner is still a corner.
    assert!(screen[1].trim_end().ends_with('┐'));
}

#[test]
fn text_made_of_several_code_points_is_measured_as_it_is_drawn() {
    // ❤️ is two code points and a family is five, and each is drawn two
    // columns wide. Counted one code point at a time, the name at the top
    // came out wider than its room and pushed the screen apart.
    let title = "❤️".repeat(20);
    for width in 1..=60 {
        let mut session = Session::titled(&title, width, 10);
        session.keys("ja");
        session.paste("👨‍👩‍👧 Fam\u{301}ily ❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️");
        session.screen();
        session.keys("\n");
        let top = session.screen()[0].clone();
        if width >= 9 {
            assert!(top.starts_with(" 1 World "), "{width} columns: {top}");
        }
    }

    // Backspace takes back a whole family, not one of its code points.
    let mut session = Session::new();
    session.keys("ja");
    session.paste("Nell 👨‍👩‍👧");
    session.press(KeyCode::Backspace, KeyModifiers::NONE);
    assert_eq!(session.status(), "new character: Nell");
}

#[test]
fn an_object_with_no_name_and_a_choice_no_longer_offered_still_show() {
    let mut session = Session::with_two_objects();
    session.keys("4G\t3G\nj\n");
    assert!(session.line("role").contains("protagonist"));

    // Places lose their name field, and roles lose protagonist. storypnt
    // itself does neither, but the file allows both.
    let mut session = session.reopen_after(|file| {
        file.execute_batch(
            "UPDATE field SET is_name = 0
             WHERE key = 'name' AND kind_id = (SELECT id FROM kind WHERE key = 'place');
             DELETE FROM choice WHERE label = 'protagonist';",
        )
        .unwrap();
    });
    assert!(session.lists("(unnamed)"));
    session.keys("4G");
    assert!(session.line("role").contains("(not one of the choices)"));
}

#[test]
fn a_place_fits_on_an_80_by_24_terminal_and_a_character_scrolls() {
    let mut session = Session::with_two_objects();
    for label in ["part of", "description", "mood", "rules", "danger", "strangeness"] {
        assert!(session.lists(label), "{label} is off the screen");
    }
    // A character has more fields than fit: the sheet follows the cursor.
    session.keys("4G\t");
    assert!(session.lists("pronouns"));
    assert!(!session.lists("notes"));
    session.keys("G");
    assert!(session.lists("notes"));
    assert!(!session.lists("pronouns"));
    session.keys("gg");
    assert!(session.lists("pronouns"));
}

#[test]
fn a_sheet_taller_than_the_pane_scrolls_to_keep_the_cursor_in_view() {
    let mut session = Session::sized(80, 12);
    session.keys("jaMira Castellan\n\t");
    assert!(!session.lists("notes"));
    // The last field brings the summary below it into view too.
    session.keys("G");
    assert!(session.lists("notes"));
    assert!(session.lists("knows 0 facts"));
    assert!(!session.lists("pronouns"));
    session.keys("gg");
    assert!(session.lists("pronouns"));
}

#[test]
fn no_terminal_size_makes_it_fall_over() {
    for (width, height) in [(1, 1), (3, 2), (10, 3), (20, 5), (40, 10), (200, 60)] {
        let mut session = Session::sized(width, height);
        session.keys("jaMira Castellan\n\tG7l?");
        session.screen();
        session.keys("\x1bj2G\n");
        session.screen();
        session.keys("\x1b\n");
        session.screen();
        // Every view, with something in it.
        session.keys("\x1bgtoThe stair gives way\n");
        session.screen();
        session.keys("ia\n2h\x1b\tC");
        session.screen();
        session.keys("gtjj\n");
        session.screen();
        session.keys("e");
        session.write_in_editor("She fell.\n\nShe did not fall far.");
        session.screen();
    }
}

// ---- the views (NAV-001) ----

#[test]
fn gt_and_a_count_reach_each_view_and_the_top_line_lights_the_one_shown() {
    let mut session = Session::new();
    assert_eq!(session.app.view(), View::World);
    session.keys("gt");
    assert_eq!(session.app.view(), View::Plot);
    assert!(session.shows("No events yet."));
    assert_eq!(session.status(), "o add the first event · ? keys");
    session.keys("gt");
    assert_eq!(session.app.view(), View::Draft);
    session.keys("gt");
    assert_eq!(session.app.view(), View::Run);
    assert!(session.shows("No runs yet."));
    session.keys("gt");
    assert_eq!(session.app.view(), View::Review);
    session.keys("gt");
    assert_eq!(session.app.view(), View::World);
    session.keys("gT");
    assert_eq!(session.app.view(), View::Review);
    session.keys("gT");
    assert_eq!(session.app.view(), View::Run);
    session.keys("5gt");
    assert_eq!(session.app.view(), View::Review);
    session.keys("4gt");
    assert_eq!(session.app.view(), View::Run);
    session.keys("6gt");
    assert_eq!(session.status(), "there is no view 6: the views are 1 to 5");
    assert_eq!(session.app.view(), View::Run);
    session.keys("2gt");
    assert_eq!(session.app.view(), View::Plot);

    // The view on screen is the one lit on the top line.
    session.screen();
    let theme = Theme::catppuccin_mocha();
    let buffer = session.terminal.backend().buffer().clone();
    let top: String = (0..20).map(|x| buffer[(x, 0)].symbol().to_string()).collect();
    let plot = top.find("Plot").unwrap() as u16;
    let world = top.find("World").unwrap() as u16;
    assert_eq!(buffer[(plot, 0)].bg, theme.mauve);
    assert_eq!(buffer[(world, 0)].bg, Color::Reset);

    // The views can be named on the : line too.
    session.keys(":world\n");
    assert_eq!(session.app.view(), View::World);
    session.keys(":3\n");
    assert_eq!(session.app.view(), View::Draft);
    session.keys(":review\n");
    assert_eq!(session.app.view(), View::Review);
    session.keys(":1\n:5\n");
    assert_eq!(session.app.view(), View::Review);
}

// ---- review: what agents ask to change (D-017, AGENT-005) ----

fn set(object: &str, field: &str, value: &str) -> Asked {
    Asked::Set {
        object: Target::Named(object.to_string()),
        field: field.to_string(),
        way: Side::Both,
        value: value.to_string(),
    }
}

fn add(kind: &str, name: &str) -> Asked {
    Asked::Add {
        kind: kind.to_string(),
        name: name.to_string(),
    }
}

/// Mira's warmth as the file has it, read on a connection of its own.
fn warmth_in(path: &Path) -> Option<i64> {
    let mut story = Story::open(path).unwrap();
    let world = story.world().unwrap();
    let mira = world
        .all()
        .iter()
        .find(|object| world.name(&object.id) == "Mira Castellan")
        .map(|object| object.id.clone())
        .unwrap();
    let warmth = world.number(&mira, "warmth");
    story.close().unwrap();
    warmth
}

/// A story with one character and one place, as `with_two_objects`
/// leaves it, on a screen wide enough for the longest messages.
fn wide_with_two_objects() -> Session {
    let mut session = Session::sized(200, 30);
    session.keys("jaMira Castellan\n");
    session.keys("2jaThe Salt Stair\n");
    session
}

#[test]
fn an_agents_change_waits_in_review_until_a_applies_it_and_u_takes_it_back() {
    let mut session = Session::with_two_objects();
    let mut agent = session.agent("claude-code");
    agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap();
    agent.close().unwrap();

    // Seen while the author is idle, with no key pressed.
    assert!(session.app.look_for_outside_changes());
    assert!(
        !session.app.look_for_outside_changes(),
        "nothing is new the second time"
    );
    assert_eq!(session.right(), "1 to review");
    assert_eq!(warmth_in(&session.path), None, "nothing has changed yet");

    session.keys("5gt");
    assert!(session.shows("review · agents propose"));
    assert!(session.line("claude-code").contains("1 waiting"));
    let lines = session.lines_with("warmth on Mira Castellan");
    assert_eq!(lines.len(), 2, "{lines:#?}");
    assert!(lines[0].contains("waiting  now"), "{}", lines[0]);
    assert!(lines[1].contains("warmth on Mira Castellan: — → 8"), "{}", lines[1]);
    // At 80 columns the hint runs up to the count at the right.
    let bottom = session.screen().pop().unwrap();
    assert!(
        bottom.contains("A applies everything waiting from claude-code · j k move · ? keys  1 to review"),
        "{bottom}"
    );

    session.keys("j");
    assert_eq!(
        session.status(),
        "a apply · x reject · A all from claude-code · gd go to it"
    );
    session.keys("a");
    assert_eq!(session.status(), "applied warmth on Mira Castellan · u takes it back");
    assert_eq!(session.right(), "");
    assert_eq!(warmth_in(&session.path), Some(8));
    assert!(session.line("applied").contains("warmth on Mira Castellan"));
    session.keys("a");
    assert_eq!(
        session.status(),
        "that one is decided already: u takes back the last decision"
    );

    // Undone as any change is, it waits again.
    session.keys("u");
    assert_eq!(session.status(), "undone: warmth on Mira Castellan");
    assert_eq!(warmth_in(&session.path), None);
    assert_eq!(session.right(), "1 to review  ↶1");
    assert_eq!(session.lines_with("waiting").len(), 2);
    session.ctrl('r');
    assert_eq!(warmth_in(&session.path), Some(8));
    assert_eq!(session.right(), "");
}

#[test]
fn x_rejects_a_change_and_u_or_x_again_brings_it_back() {
    let mut session = Session::with_two_objects();
    let mut agent = session.agent("claude-code");
    agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap();
    session.app.look_for_outside_changes();
    session.keys(":review\nj");

    session.keys("x");
    assert_eq!(session.status(), "rejected warmth on Mira Castellan · u brings it back");
    assert_eq!(session.right(), "");
    assert!(session.line("rejected").contains("warmth on Mira Castellan"));
    session.keys("kj");
    assert_eq!(session.status(), "rejected · x brings it back");

    session.keys("u");
    assert_eq!(session.status(), "waiting again");
    assert_eq!(session.right(), "1 to review");

    session.keys("dx");
    assert_eq!(session.status(), "waiting again: warmth on Mira Castellan");
    assert_eq!(session.right(), "1 to review");
    assert_eq!(warmth_in(&session.path), None, "neither changed the story");
    agent.close().unwrap();
}

#[test]
fn capital_a_applies_all_one_agent_asked_for_as_one_change() {
    let mut session = Session::with_two_objects();
    let mut other = session.agent("gemini-cli");
    other.propose(&[add("character", "Oren Vale")]).unwrap();
    let mut agent = session.agent("claude-code");
    agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap();
    agent.propose(&[add("place", "The Lantern House")]).unwrap();
    session.app.look_for_outside_changes();
    assert_eq!(session.right(), "3 to review");

    // The agent who asked last comes first, and its newest first.
    session.keys("5gt");
    let panes = session.panes();
    let order: Vec<usize> = [
        "claude-code",
        "add place The Lantern House",
        "warmth on Mira Castellan",
        "gemini-cli",
        "add character Oren Vale",
    ]
    .iter()
    .map(|needle| panes.iter().position(|line| line.contains(needle)).unwrap())
    .collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{panes:#?}");

    session.keys("A");
    assert_eq!(session.status(), "applied 2 changes from claude-code · u takes it back");
    assert_eq!(session.right(), "1 to review");
    assert_eq!(warmth_in(&session.path), Some(8));
    session.keys("A");
    assert_eq!(session.status(), "nothing from claude-code is waiting");

    // One change: one u takes both back.
    session.keys("u");
    assert_eq!(session.status(), "undone: 2 changes from claude-code");
    assert_eq!(session.right(), "3 to review  ↶1");
    assert_eq!(warmth_in(&session.path), None);
    session.keys("1gt");
    assert!(!session.lists("The Lantern House"));
    other.close().unwrap();
    agent.close().unwrap();
}

#[test]
fn e_changes_what_an_agent_asked_for_then_applies_it() {
    let mut session = Session::with_two_objects();
    let mut agent = session.agent("claude-code");
    agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap();
    session.app.look_for_outside_changes();
    session.keys("5gtj");

    session.keys("e");
    assert_eq!(session.status(), "e changes a value: move to one of the change's lines");
    session.keys("j");
    assert_eq!(
        session.status(),
        "a apply · e change then apply · x reject · gd go to it"
    );
    session.keys("e");
    assert_eq!(session.status(), "warmth on Mira Castellan: 8");
    // Esc leaves it waiting.
    session.keys("\x1b");
    assert_eq!(session.right(), "1 to review");

    session.keys("e");
    session.press(KeyCode::Backspace, KeyModifiers::NONE);
    session.keys("6\n");
    assert_eq!(
        session.status(),
        "applied the change, as you changed it · u takes it back"
    );
    assert_eq!(warmth_in(&session.path), Some(6));
    assert_eq!(session.right(), "");

    // A value that will not do is refused, and the change waits on.
    session.keys("u");
    assert_eq!(warmth_in(&session.path), None);
    session.keys("e");
    session.press(KeyCode::Backspace, KeyModifiers::NONE);
    session.keys("very\n");
    assert_eq!(warmth_in(&session.path), None);
    assert_eq!(session.right(), "1 to review  ↶1");
    agent.close().unwrap();
}

#[test]
fn gd_in_review_goes_to_what_a_change_would_change() {
    let mut session = Session::with_two_objects();
    let mut agent = session.agent("claude-code");
    agent.propose(&[add("place", "The Lantern House")]).unwrap();
    agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap();
    session.app.look_for_outside_changes();

    session.keys("5gtj");
    session.keys("gd");
    assert_eq!(session.app.view(), View::World);
    assert!(session.shows("Mira Castellan · character"));

    // What is not made yet has nowhere to go.
    session.keys("5gtjjgd");
    assert_eq!(session.app.view(), View::Review);
    assert_eq!(
        session.status(),
        "that is not in the story: it comes when the change is applied"
    );
    agent.close().unwrap();
}

#[test]
fn files_keeps_the_manuscript_on_disk_and_takes_in_what_is_saved_there() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = Story::create(&path).unwrap();
    let event = story.add_event_near(None, true, "The stair gives way").unwrap();
    story.save_prose(&event, "The stair gave way.", AUTHOR, "").unwrap();
    // Wide, so the whole of each message fits on the bottom line.
    let mut session = Session::start(story, "tides", path, (240, 24), folder);
    let manuscript = session.folder.file("tides-manuscript");
    let file = manuscript.join("01.01-the-stair-gives-way.md");
    let save = |text: &str| {
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&file, text).unwrap();
    };

    session.keys(":files\n");
    assert_eq!(
        session.status(),
        format!(
            "the manuscript is in {}, one file a scene, kept in step while storypnt runs",
            manuscript.display()
        )
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "The stair gave way.\n");
    session.keys(":files\n");
    assert!(session.status().ends_with("kept in step · :files off stops that"));

    // A save in another editor is taken in when storypnt next looks.
    save("The sixth landing gave way.\n");
    assert!(session.app.look_for_outside_changes());
    assert_eq!(
        session.status(),
        "took in 01.01-the-stair-gives-way.md as a new version"
    );
    assert!(!session.app.look_for_outside_changes(), "nothing more to do");
    session.keys("3gtjj");
    assert!(session.lists("The sixth landing gave way."));

    // Started again, storypnt takes the working copy up by itself, with
    // what was saved while it was closed.
    let session_file = file.clone();
    let mut session = session.reopen_after(move |_| {
        std::fs::write(&session_file, "Saved while storypnt was closed.\n").unwrap();
    });
    assert_eq!(
        session.status(),
        "took in 01.01-the-stair-gives-way.md as a new version"
    );
    session.keys("3gtjj");
    assert!(session.lists("Saved while storypnt was closed."));

    session.keys(":files off\n");
    assert_eq!(
        session.status(),
        format!(
            "the manuscript is no longer kept in step; its files stay in {}",
            manuscript.display()
        )
    );
    save("Not taken in.\n");
    assert!(!session.app.look_for_outside_changes());
    // Nor when storypnt starts again: the folder is forgotten.
    let mut session = session.reopen();
    assert!(!session.status().contains("took in"), "{}", session.status());
}

#[test]
fn export_writes_the_book_beside_the_story_and_says_which_draft() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = Story::create(&path).unwrap();
    let event = story.add_event_near(None, true, "The stair gives way").unwrap();
    story.save_prose(&event, "The stair gave way.", AUTHOR, "").unwrap();
    let mut session = Session::start(story, "tides", path, (240, 24), folder);
    let html = session.folder.file("tides-draft-1.html");

    session.keys(":export html\n");
    assert_eq!(session.status(), "writing the book · Ctrl-c stops it");
    session.export_done();
    assert_eq!(
        session.status(),
        format!("made draft 1 and wrote it as HTML to {}", html.display())
    );
    assert!(
        std::fs::read_to_string(&html)
            .unwrap()
            .contains("<p>The stair gave way.</p>")
    );
    session.keys(":drafts\n");
    assert!(session.shows("exported as HTML"));
    session.keys("\x1b");

    // A file named with its ending says the format; the draft serves again.
    session.keys(":export shelf/book.txt\n");
    assert_eq!(
        session.status(),
        format!(
            "there is no folder {} to write the book in",
            session.folder.file("shelf").display()
        )
    );
    std::fs::create_dir(session.folder.file("shelf")).unwrap();
    session.keys(":export shelf/book.txt\n");
    session.export_done();
    assert_eq!(
        session.status(),
        format!(
            "wrote draft 1 as plain text to {}",
            session.folder.file("shelf").join("book.txt").display()
        )
    );
    // A word that is not a format is not taken for a file's name.
    session.keys(":export rtf\n");
    assert_eq!(
        session.status(),
        "there is no format called rtf: say markdown, chapters, text, html, epub, kindle, docx, pdf or typst"
    );
    assert!(!session.folder.file("rtf").exists());
    // Nor is a trim size misnamed.
    session.keys(":export pdf:7x10\n");
    assert_eq!(
        session.status(),
        "there is no trim size called 7x10: say 5x8, 5.25x8, 5.5x8.5 (the usual), 6x9, a5 or b"
    );
}

#[test]
fn direct_on_lets_agents_write_at_once_on_this_machine_and_off_stops_them() {
    let mut session = wide_with_two_objects();
    session.keys(":direct\n");
    assert_eq!(
        session.status(),
        "agents propose: their changes wait in Review · :direct on NAME lets them write directly"
    );
    // Granting takes the story's name, typed. (SAFE-015)
    let name = story_name(&session);
    session.keys(":direct on\n");
    assert_eq!(
        session.status(),
        format!("type :direct on {name}, the story's name, to let agents change it without waiting in Review again")
    );
    session.keys(":direct on another\n");
    assert_eq!(session.status(), format!("not allowed: what was typed is not {name}"));
    assert!(!session.agent("claude-code").direct());
    session.keys(&format!(":direct on {}\n", story_name(&session)));
    assert_eq!(
        session.status(),
        "agents now write to this story directly, on this machine: each change is made at once, listed in Review, and taken back with u"
    );

    let mut agent = session.agent("claude-code");
    assert!(agent.direct());
    let proposed = agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap();
    assert!(proposed.applied);
    assert!(session.app.look_for_outside_changes());
    assert_eq!(warmth_in(&session.path), Some(8));
    assert_eq!(session.right(), "", "nothing waits");
    session.keys("5gt");
    assert!(session.shows("review · agents write directly"));
    assert!(session.line("applied").contains("warmth on Mira Castellan"));

    // u takes it back as any change; then it waits, as if proposed.
    session.keys("u");
    assert_eq!(session.status(), "undone: warmth on Mira Castellan");
    assert_eq!(warmth_in(&session.path), None);
    assert_eq!(session.right(), "1 to review  ↶1");

    session.keys(":direct off\n");
    assert_eq!(session.status(), "agents now propose: their changes wait in Review");
    assert!(session.shows("review · agents propose"));
    assert!(!agent.direct());
    assert!(!agent.propose(&[set("Mira Castellan", "warmth", "3")]).unwrap().applied);
    session.keys(":direct maybe\n");
    assert_eq!(session.status(), "say :direct on, or :direct off");
    agent.close().unwrap();
}

/// `u` in Review takes back the last decision made there, and never a
/// change an agent wrote directly after it in its place: while one sits on
/// top, `u` says so and keeps the decision, and takes it back once it is
/// the last change again. (interface: Review)
#[test]
fn u_in_review_takes_back_the_last_decision_not_a_later_agents_change() {
    let mut session = wide_with_two_objects();
    let mut agent = session.agent("claude-code");
    agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap();
    session.app.look_for_outside_changes();
    session.keys("5gtja");
    assert_eq!(warmth_in(&session.path), Some(8));

    // Agents may now write directly; one renames the place.
    session.keys(&format!(":direct on {}\n", story_name(&session)));
    agent
        .propose(&[set("The Salt Stair", "name", "The Salt Steps")])
        .unwrap();
    session.app.look_for_outside_changes();

    session.keys("u");
    assert_eq!(warmth_in(&session.path), Some(8), "{}", session.status());
    assert!(
        session
            .status()
            .starts_with("a later change sits on top of that decision: name on The Salt Stair by claude-code"),
        "{}",
        session.status()
    );
    session.keys("1gt");
    assert!(session.shows("The Salt Steps"), "the agent's change stands");

    // Once the agent's change is undone, the decision is the last change.
    session.keys("u5gtu");
    assert_eq!(warmth_in(&session.path), None, "{}", session.status());
    agent.close().unwrap();
}

/// The Draft view calls the author "you". An agent that calls itself
/// "you" must not have its prose shown as the author's. (AGENT-005, TEXT-003)
#[test]
fn an_agent_calling_itself_you_is_not_shown_as_the_author() {
    let mut stair = None;
    let mut session = Session::made(|story| {
        stair = Some(story.add_event_near(None, true, "The stair gives way").unwrap());
    });
    let stair = stair.unwrap();
    let mut agent = session.agent("you");
    agent.save_prose(&stair, "The stair gave way under her.").unwrap();
    agent.close().unwrap();
    session.app.look_for_outside_changes();
    session.keys("3gtjj");
    assert!(
        session.shows("The stair gave way under her."),
        "{:#?}",
        session.screen()
    );
    assert!(
        !session.shows("v1 · you · 6 words"),
        "an agent's version reads as the author's:\n{}",
        session.screen().join("\n")
    );
}

/// Review calls the author's versions "(author)". An agent whose name is
/// "author" behind a character that prints as nothing must not get the
/// same words for its own, where the author decides. (AGENT-005, SAFE-002)
#[test]
fn review_never_shows_an_agents_version_as_the_authors() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = Story::create(&path).unwrap();
    let stair = story.add_event_near(None, true, "The stair gives way").unwrap();
    story.save_prose(&stair, "The stair gave way.", AUTHOR, "").unwrap();
    let mut session = Session::start(story, "tides", path, (120, 24), folder);
    let mut agent = session.agent("\u{200B}author");
    let saved = agent.save_prose(&stair, "It fell.").unwrap().unwrap();
    assert!(!saved.current, "it waits behind the author's");
    agent.close().unwrap();
    session.app.look_for_outside_changes();
    session.keys("5gt");
    let screen = session.screen().join("\n");
    assert!(
        !screen.contains("version 1 (author) → version 2 (author)"),
        "the agent's version reads as the author's:\n{screen}"
    );
}

#[test]
fn review_says_what_it_is_for_when_nothing_waits_and_lists_its_keys() {
    let mut session = Session::new();
    session.keys(":5\n");
    assert_eq!(session.app.view(), View::Review);
    assert!(session.shows("Nothing to review."));
    assert_eq!(session.status(), "gt next view · ? keys");
    session.keys("a");
    assert_eq!(
        session.status(),
        "on a change, a applies it; on a name, A applies everything of theirs"
    );
    session.keys("x");
    assert_eq!(session.status(), "x rejects the change under the cursor");
    session.keys("?");
    for line in [
        "apply the change under the cursor",
        "apply everything waiting from this proposer",
        "take back the last decision made here",
        ":direct on NAME",
        ":direct off",
    ] {
        assert!(session.shows(line), "the help does not show {line:?}");
    }
}

// ---- the plot (PLOT-001 to PLOT-004) ----

#[test]
fn the_fortune_lines_of_a_character_and_an_arc_are_drawn_and_follow_a_change() {
    let mut session = Session::made(|story| {
        let (character, arc) = (kind(story, "character"), kind(story, "arc"));
        let mira = story.add_object(&character, "Mira Castellan").unwrap();
        let feud = story.add_object(&arc, "Feud").unwrap();
        let amount = field(story, "impact", "amount");
        let ring = story.add_event_near(None, true, "The bell rings").unwrap();
        let flood = story.add_event_near(Some(&ring), true, "The quay floods").unwrap();
        let fire = story.add_event_near(Some(&flood), true, "The ledger burns").unwrap();
        for (event, target, given) in [(&ring, &mira, "2"), (&flood, &feud, "3"), (&fire, &mira, "-3")] {
            let impact = story
                .add_joined("impact", &[("event", event), ("target", target)])
                .unwrap();
            story.set_text(&impact, &amount, Side::Both, given).unwrap();
        }
    });
    // In telling order Mira stands at 2, 2, -1 and the feud at 0, 3, 3:
    // each line is scaled from its own lowest to its own highest.
    session.keys("gtgg");
    let fortunes = session.line("fortune");
    assert!(fortunes.contains("Mira ██▁"), "{fortunes}");
    assert!(fortunes.contains("Feud ▁██"), "{fortunes}");

    // The flood now harms the feud: 0, -2, -2, and its line is drawn again.
    session.keys("ji5h");
    assert!(session.shows("Feud  −2"));
    session.keys("\x1b");
    let fortunes = session.line("fortune");
    assert!(fortunes.contains("Feud █▁▁"), "{fortunes}");
    assert!(fortunes.contains("Mira ██▁"), "{fortunes}");
}

/// Events are added, moved, tuned and given impacts in the Plot view.
#[test]
fn an_event_is_added_moved_tuned_and_given_an_impact_in_the_plot() {
    let mut session = Session::with_two_objects();
    session.keys("gto");
    assert_eq!(session.status(), "new event:");
    session.keys("The stair gives way\n");
    assert_eq!(session.status(), "added · h l magnitude · w tension · i impacts");
    assert!(session.shows("plot · telling order · 1 event"));

    // o adds after the event under the cursor, and J K move it.
    session.keys("o");
    assert_eq!(session.status(), "new event after The stair gives way:");
    session.keys("Mira finds the letter\n");
    assert!(
        session
            .line("Mira finds the letter")
            .contains(" 2  Mira finds the letter")
    );
    session.keys("K");
    assert!(
        session
            .line("Mira finds the letter")
            .contains(" 1  Mira finds the letter")
    );
    session.keys("u");
    assert_eq!(session.status(), "undone: move Mira finds the letter earlier");
    assert!(
        session
            .line("Mira finds the letter")
            .contains(" 2  Mira finds the letter")
    );

    // h l turn the dial lit in the heading; w moves to the next one.
    session.keys("3l");
    assert!(session.line("Mira finds the letter").contains("███░░░░░░░"));
    session.keys("w7l");
    assert!(session.line("Mira finds the letter").contains("▅ 7"));
    // The cell shows a number; the line at the bottom gives its words.
    assert_eq!(
        session.status(),
        "J K move · h l tension 7, gripping · w column · i impacts · ? keys"
    );

    // i: the impacts, in the pane below.
    session.keys("i");
    assert_eq!(session.status(), "no impacts yet: a adds one");
    session.keys("a");
    assert!(session.shows("an impact on"));
    assert!(session.shows("Mira Castellan · character"));
    session.keys("\n");
    assert_eq!(
        session.status(),
        "h l worse or better off · e what changes · f a field it changes"
    );
    session.keys("2h");
    assert!(session.shows("Mira Castellan  −2"));
    session.keys("eloses her footing\n");
    assert!(session.shows("Mira Castellan  −2  loses her footing"));
    // A static character's fields are not for events to change.
    session.keys("f");
    assert_eq!(
        session.status(),
        "Mira Castellan is static: set their over time to dynamic first"
    );
    session.keys("\x1b");
    assert!(session.status().starts_with("J K move"));

    // dd cuts the event, impacts and all; P puts it back before another.
    session.keys("dd");
    assert_eq!(
        session.status(),
        "cut the event · p puts after the cursor, P before · u undoes"
    );
    assert!(!session.lists("Mira finds the letter"));
    session.keys("j");
    assert_eq!(session.status(), "p put after · P before · Esc let go");
    session.keys("P");
    assert!(
        session
            .line("Mira finds the letter")
            .contains(" 1  Mira finds the letter")
    );
    assert!(session.shows("Mira Castellan  −2  loses her footing"));

    // t shows story time; C the content dials.
    session.keys("t");
    assert_eq!(
        session.status(),
        "story time: as it happens · J K now move events in time"
    );
    assert!(session.shows("plot · story time · 2 events"));
    session.keys("C");
    assert!(session.shows("viol"));
    assert!(!session.shows("magnitude"));

    // Enter: the event's whole sheet, in World.
    session.keys("\n");
    assert_eq!(session.app.view(), View::World);
    assert!(session.shows("Mira finds the letter · event"));
    // Its impacts are listed after its fields, below the fold at 80 by 24.
    session.keys("G");
    assert!(session.shows("impact: Mira Castellan  −2  loses her footing"));
}

#[test]
fn the_plot_shows_arcs_world_events_techniques_causes_time_and_dials() {
    let mut session = Session::made(|story| {
        let world = story.world().unwrap();
        let kind = |key: &str| world.kind_by_key(key).unwrap().id.clone();
        let field = |kind_key: &str, key: &str| world.field_by_key(&kind(kind_key), key).unwrap().id.clone();
        let mira = story.add_object(&kind("character"), "Mira Castellan").unwrap();
        story
            .set_text(&mira, &field("character", "over_time"), Side::Both, "dynamic")
            .unwrap();
        story.add_object(&kind("arc"), "Home").unwrap();
        let mut events = Vec::new();
        for summary in [
            "The stair gives way",
            "Mira climbs out",
            "The storm breaks",
            "Mira finds the letter",
        ] {
            events.push(story.add_event_near(None, true, summary).unwrap());
        }
        story
            .set_text(&events[2], &field("event", "scope"), Side::Both, "world")
            .unwrap();
        let irony = story.add_object(&kind("technique"), "The letter's secret").unwrap();
        for (key, value) in [
            ("sort", "dramatic irony"),
            ("starts", "Mira climbs out"),
            ("ends", "Mira finds the letter"),
        ] {
            story
                .set_text(&irony, &field("technique", key), Side::Both, value)
                .unwrap();
        }
    });
    session.keys("gt");
    assert!(session.shows("home"));

    // An arc is a lane: Space puts the event on it, and the lane runs on
    // between the first and the last.
    session.keys(" jj ");
    assert!(session.line("The stair gives way").contains("●"));
    assert!(session.line("Mira climbs out").contains("│"));
    // A world event says so; a technique shows on the events it spans.
    let storm = session.line("The storm breaks");
    assert!(
        storm.contains("●") && storm.contains("world") && storm.contains("irony"),
        "{storm}"
    );
    assert!(!session.line("The stair gives way").contains("irony"));

    // c: what caused this event, ticked from the others.
    session.keys("jc");
    assert!(session.shows("Mira finds the letter was caused by"));
    session.keys("j \n");
    session.keys("\n");
    assert_eq!(session.app.view(), View::World);
    assert!(session.line("caused by").contains("Mira climbs out"));

    // v takes a run of events, and J moves them together.
    session.keys("2gtggvjJ");
    assert!(session.line("The storm breaks").contains(" 1  The storm breaks"));
    assert!(session.line("Mira climbs out").contains(" 3  Mira climbs out"));
    session.keys("\x1b");

    // Put first in story time, the last event is told out of its time.
    session.keys("tG3K");
    assert!(session.line("Mira finds the letter").contains(" 1"));
    session.keys("t");
    assert!(session.line("Mira finds the letter").contains("↶"));

    // An impact that moves a dynamic character's dial draws that dial
    // across the book, under the fortune line.
    session.keys("3Gia\nf");
    session.keys(&"j".repeat(18));
    session.keys("\n+2\n\x1b");
    let dials = session.lines_with("Mira     warmth ");
    assert_eq!(dials.len(), 1, "{:?}", session.panes());
}

/// A technique is tuned on its own sheet like any object: its end moved
/// to an earlier event takes its label off the events past the new end in
/// the plot, a dial turned there is kept, and undo puts both back.
/// (KNOW-004)
#[test]
fn a_technique_tuned_on_its_sheet_changes_the_events_the_plot_shows_it_on() {
    let mut session = Session::made(|story| {
        let mut events = Vec::new();
        let mut last = None;
        for summary in ["The stair gives way", "Mira finds the key", "The storm breaks"] {
            let event = story.add_event_near(last.as_ref(), true, summary).unwrap();
            events.push(event.clone());
            last = Some(event);
        }
        let technique_kind = kind(story, "technique");
        let irony = story.add_object(&technique_kind, "The letter's secret").unwrap();
        let sort = field(story, "technique", "sort");
        story.set_text(&irony, &sort, Side::Both, "dramatic irony").unwrap();
        for (key, event) in [("starts", &events[0]), ("ends", &events[2])] {
            let field = field(story, "technique", key);
            story
                .set_value(&irony, &field, Side::Both, Some(Value::Text(event.0.clone())))
                .unwrap();
        }
    });
    session.keys("2gt");
    assert!(session.line("The storm breaks").contains("irony"));
    assert!(session.line("Mira finds the key").contains("irony"));

    // On its sheet: the end moved back one event, and the intensity up 3.
    session.keys("1gt/letter's\n\t/ends\ne");
    assert!(session.shows("┌ ends"));
    session.keys("k\n");
    assert!(session.line("ends ").contains("Mira finds the key"));
    session.keys("/intensity\n3l");
    assert!(session.line("intensity").contains("3  light"));

    session.keys("2gt");
    assert!(!session.line("The storm breaks").contains("irony"));
    assert!(session.line("Mira finds the key").contains("irony"));

    // Undo takes back the dial, then the end.
    session.keys("u");
    session.keys("1gt");
    assert!(session.line("intensity").contains("—"));
    session.keys("u");
    assert!(session.line("ends ").contains("The storm breaks"));
    session.keys("2gt");
    assert!(session.line("The storm breaks").contains("irony"));
}

/// From the plot, an event is given an impact on a relationship, a group
/// and a place, each with an amount above or below nothing and a few words
/// on what changes, and the impacts pane lists all three as set. (PLOT-004)
#[test]
fn the_plot_makes_impacts_on_relationships_groups_and_places_too() {
    let mut session = Session::made(|story| {
        let character = kind(story, "character");
        let mira = story.add_object(&character, "Mira Castellan").unwrap();
        let oswin = story.add_object(&character, "Oswin Hale").unwrap();
        story
            .add_joined("relationship", &[("a", &mira), ("b", &oswin)])
            .unwrap();
        let group = kind(story, "group");
        story.add_object(&group, "The Bellringers").unwrap();
        let place = kind(story, "place");
        story.add_object(&place, "The Salt Stair").unwrap();
        story.add_event_near(None, true, "The storm breaks").unwrap();
    });
    session.keys("2gtgg");
    assert!(session.shows("impacts  none yet"));
    // The picker lists characters, then relationships, groups and places:
    // Mira, Oswin, the two of them, the Bellringers, the Salt Stair.
    for (down, amount, words) in [
        ("jj", "2h", "they stop speaking"),
        ("jjj", "3l", "the bell is theirs again"),
        ("jjjj", "4h", "the steps crumble"),
    ] {
        session.keys("ia");
        assert!(session.shows("┌ an impact on"));
        session.keys(down);
        session.keys("\n");
        session.keys(amount);
        session.keys("e");
        session.keys(words);
        session.keys("\n\x1b");
    }
    assert!(session.shows("Mira Castellan ⇄ Oswin Hale  −2  they stop speaking"));
    assert!(session.shows("The Bellringers  +3  the bell is theirs again"));
    assert!(session.shows("The Salt Stair  −4  the steps crumble"));
}

/// An event of the world, not of the cast, takes an impact from the plot
/// as any other does: the impacts pane lists it, and the fortune line of
/// the one it touches rises from that event on. (PLOT-007)
#[test]
fn a_world_event_carries_an_impact_that_moves_a_fortune_line() {
    let mut session = Session::made(|story| {
        let character = kind(story, "character");
        let mira = story.add_object(&character, "Mira Castellan").unwrap();
        let amount = field(story, "impact", "amount");
        let scope = field(story, "event", "scope");
        let stair = story.add_event_near(None, true, "The stair gives way").unwrap();
        let storm = story.add_event_near(Some(&stair), true, "The storm breaks").unwrap();
        story.add_event_near(Some(&storm), true, "Mira finds the key").unwrap();
        story.set_text(&storm, &scope, Side::Both, "world").unwrap();
        let fall = story
            .add_joined("impact", &[("event", &stair), ("target", &mira)])
            .unwrap();
        story.set_text(&fall, &amount, Side::Both, "-2").unwrap();
    });
    session.keys("2gtgg");
    // Mira stands at −2 throughout, so her line is level.
    let before = session.line("fortune");
    assert!(!before.contains("Mira ▁██"), "{before}");

    session.keys("j");
    assert!(session.line("The storm breaks").contains("world"));
    session.keys("ia\n4l");
    session.keys("eswept off the quay\n\x1b");
    assert!(session.shows("Mira Castellan  +4  swept off the quay"));
    // −2, then +2 from the storm on.
    let after = session.line("fortune");
    assert!(after.contains("Mira ▁██"), "{after}");
}

#[test]
fn chapters_fold_in_the_plot_and_move_as_a_whole() {
    let mut session = Session::made(|story| {
        let ids = outline(story);
        let stair = story.add_object(&ids.chapter_kind, "The Stair").unwrap();
        let letter = story.add_object(&ids.chapter_kind, "The Letter").unwrap();
        for (summary, chapter) in [
            ("The stair gives way", &stair),
            ("Mira climbs out", &stair),
            ("Mira finds the letter", &letter),
        ] {
            let event = story.add_event_near(None, true, summary).unwrap();
            in_chapter(story, &ids, &event, chapter);
        }
    });
    session.keys("gt");
    assert!(session.shows("▾ 1  The Stair  2 events"));
    assert_eq!(
        session.status(),
        "J K move the chapter · zc zo fold · Enter fold · ? keys"
    );
    session.keys("zc");
    assert!(session.shows("▸ 1  The Stair  2 events"));
    assert!(!session.lists("Mira climbs out"));
    session.keys("zo");
    assert!(session.lists("Mira climbs out"));
    session.keys("zM");
    assert!(session.shows("▸ 2  The Letter  1 event"));
    assert!(!session.lists("Mira finds the letter"));
    session.keys("zR");
    assert!(session.lists("Mira finds the letter"));

    // J on a chapter's heading moves the chapter, its events with it.
    session.keys("J");
    assert!(session.shows("▾ 1  The Letter  1 event"));
    assert!(session.shows("▾ 2  The Stair  2 events"));
    session.keys("u");
    assert!(session.shows("▾ 1  The Stair  2 events"));

    // The Draft view shows the same chapters, numbered the same way.
    session.keys("gt");
    assert!(session.shows("1  The Stair"));
    assert!(session.lists("1.2 Mira climbs out"));
    // A name longer than the room beside it is cut to fit.
    assert!(session.lists("2.1 Mira finds"));
}

#[test]
fn three_hundred_events_in_thirty_chapters_are_worked_at_80_by_24() {
    let started = Instant::now();
    let mut session = Session::made(|story| {
        let ids = outline(story);
        for c in 1..=30 {
            let chapter = story.add_object(&ids.chapter_kind, &format!("Chapter {c}")).unwrap();
            let mut last: Option<Id> = None;
            for e in 1..=10 {
                let summary = format!("Event {c}.{e}");
                // After the event before it, in its chapter.
                let event = story.add_event_near(last.as_ref(), true, &summary).unwrap();
                if last.is_none() {
                    in_chapter(story, &ids, &event, &chapter);
                }
                if e % 3 == 0 {
                    let magnitude = Some(Value::Number((c + e) % 11));
                    story.set_value(&event, &ids.magnitude, Side::Both, magnitude).unwrap();
                }
                last = Some(event);
            }
        }
    });
    eprintln!("made 300 events in {:?}", started.elapsed());

    let started = Instant::now();
    session.keys("gt");
    assert!(session.shows("plot · telling order · 300 events"));
    assert!(session.shows("▾ 1  Chapter 1  10 events"));
    session.keys("G");
    assert!(session.lists("Event 30.10"));
    session.keys("gg");
    assert!(session.lists("Event 1.1"));
    // Folded, a chapter is one line; G then reaches the last chapter.
    session.keys("zMG");
    assert!(session.shows("▸ 30  Chapter 30  10 events · peak magnitude"));
    session.keys("zR/Event 17.4\n");
    assert!(session.line("Event 17.4").contains("164  Event 17.4"));
    // A move among 300 events, and its undo.
    session.keys("5J");
    assert!(session.line("Event 17.4").contains("169  Event 17.4"));
    session.keys("u");
    assert!(session.line("Event 17.4").contains("164  Event 17.4"));
    let screen = session.screen();
    assert_eq!(screen.len(), 24);
    assert!(screen[1].trim_end().ends_with('┐'));
    eprintln!("worked the plot of 300 events in {:?}", started.elapsed());

    // The Draft view lists the 300 scenes, in their chapters.
    session.keys("gtG");
    assert!(session.lists("30.10 Event 30.10"));
}

// ---- the draft and the editor (TEXT-001, EDIT-002) ----

#[test]
fn a_scene_reads_in_the_pane_as_prose_with_italics_a_quote_and_a_scene_break() {
    let mut session = Session::new();
    session.keys("gtoThe stair gives way\ngtjje");
    session.write_in_editor(
        "She had *never* run so far.\n\n***\n\n> Come to the quay\n> at noon.\n\n| The tide goes out,\n| the tide comes in.\n",
    );
    // TEXT-007: the marks are gone, and the words read as they should.
    let screen = session.screen();
    let row = |needle: &str| {
        let y = screen.iter().position(|line| line.contains(needle)).unwrap();
        let x = screen[y][..screen[y].find(needle).unwrap()].chars().count();
        (x as u16, y as u16)
    };
    assert!(
        !screen
            .iter()
            .any(|line| line.contains("*never*") || line.contains("> Come"))
    );
    let buffer = session.terminal.backend().buffer().clone();
    let (x, y) = row("never");
    assert!(buffer[(x, y)].modifier.contains(Modifier::ITALIC));
    let (x, y) = row("She had");
    assert!(!buffer[(x, y)].modifier.contains(Modifier::ITALIC));
    // The break is centred in the pane; the quote is set in; verse keeps
    // its lines.
    let (break_x, _) = row("*   *   *");
    let (prose_x, _) = row("She had");
    assert!(break_x > prose_x + 5, "{break_x} {prose_x}");
    let (quote_x, _) = row("Come to the quay at noon.");
    assert_eq!(quote_x, prose_x + 4);
    assert!(session.shows("The tide goes out,"));
    assert!(session.shows("the tide comes in."));
}

#[test]
fn a_scene_is_written_in_the_editor_read_in_the_pane_and_kept_as_versions() {
    let mut session = Session::new();
    session.keys("gtoThe stair gives way\noMira finds the letter\n");
    session.keys("gt");
    assert_eq!(session.app.view(), View::Draft);
    assert!(session.lists("scenes in no chapter"));
    session.keys("jj");
    assert_eq!(
        session.status(),
        "Enter read · r draft · e write · b brief · v versions · s final · ? keys"
    );
    assert!(session.shows("Not written yet."));
    assert!(session.line("1 The stair gives way").contains("planned"));

    // e hands the scene to the editor; what comes back is version 1.
    session.keys("e");
    let request = session.take_edit();
    assert_eq!((request.text.as_str(), request.suffix), ("", ".md"));
    session
        .app
        .edited(request, Ok("The stair gave way under her.\n".to_string()));
    assert_eq!(session.status(), "saved as version 1 · 6 words · u takes it back");
    assert!(session.shows("The stair gave way under her."));
    assert!(session.shows("v1 · you · 6 words · e edits it"));
    assert!(session.line("1 The stair gives way").contains("edited"));

    // Enter reads it on the right; e from there edits the same scene.
    session.keys("\n");
    assert_eq!(
        session.status(),
        "j k scroll · e edit in your editor · b brief · Tab back · ? keys"
    );
    session.keys("e");
    session.write_in_editor("The stair gave way under her, and she fell.\n");
    assert_eq!(session.status(), "saved as version 2 · 9 words · u takes it back");
    // The same words again are not a new version.
    session.keys("e");
    session.write_in_editor("The stair gave way under her, and she fell.\n");
    assert_eq!(session.status(), "unchanged: nothing to save");
    // An editor that cannot start changes nothing, and says why.
    session.keys("e");
    let request = session.take_edit();
    session
        .app
        .edited(request, Err("could not start the editor vi".to_string()));
    assert_eq!(session.status(), "could not start the editor vi");

    // v lists the versions; Enter makes one current again.
    session.keys("\tv");
    assert!(session.shows("v2 · you · 9 words · current"));
    session.keys("j\n");
    assert_eq!(session.status(), "v1 · you · 6 words is current now");
    assert!(session.shows("The stair gave way under her."));
    session.keys("u");
    assert!(session.shows("and she fell."));

    // s marks it final; y copies its prose. Coming after an undo, the
    // change starts a branch of the history, and the message says so.
    session.keys("s");
    assert_eq!(
        session.status(),
        "final: done with it · new branch · the change is kept · g- reaches them"
    );
    assert!(session.line("1 The stair gives way").contains("final"));
    session.keys("y");
    assert_eq!(
        session.copied().as_deref(),
        Some("The stair gave way under her, and she fell.")
    );

    // gs in the plot goes over to the event's scene.
    session.keys("gTjgs");
    assert_eq!(session.app.view(), View::Draft);
    assert!(session.shows("Not written yet."));
    assert!(session.lists("2 Mira finds the letter"));
}

#[test]
fn the_draft_shows_word_targets_shares_of_them_and_where_they_do_not_add_up() {
    let mut session = Session::made(|story| {
        let ids = outline(story);
        let world = story.world().unwrap();
        let book = world.story().unwrap().id.clone();
        let words_of = |kind: &str| {
            let kind = world.kind_by_key(kind).unwrap().id.clone();
            world.field_by_key(&kind, "words").unwrap().id.clone()
        };
        let (book_words, chapter_words, scene_words) = (words_of("story"), words_of("chapter"), words_of("scene"));
        let stair = story.add_object(&ids.chapter_kind, "The Stair").unwrap();
        let letter = story.add_object(&ids.chapter_kind, "The Letter").unwrap();
        let mut events = Vec::new();
        for (summary, chapter, magnitude) in [
            ("The stair gives way", &stair, 5),
            ("Mira climbs out", &letter, 2),
            ("Mira finds the letter", &letter, 8),
        ] {
            let event = story.add_event_near(None, true, summary).unwrap();
            in_chapter(story, &ids, &event, chapter);
            let magnitude = Some(Value::Number(magnitude));
            story.set_value(&event, &ids.magnitude, Side::Both, magnitude).unwrap();
            events.push(event);
        }
        let number = |n: i64| Some(Value::Number(n));
        story.set_value(&book, &book_words, Side::Both, number(10_000)).unwrap();
        story
            .set_value(&stair, &chapter_words, Side::Both, number(3_000))
            .unwrap();
        // The first scene is written, and given a target of its own that
        // leaves its chapter 1,000 short.
        let written = story
            .save_prose(&events[0], "The stair gave way.", AUTHOR, "")
            .unwrap()
            .unwrap();
        story
            .set_value(&written.scene, &scene_words, Side::Both, number(2_000))
            .unwrap();
    });
    session.keys("3gt");
    assert_eq!(session.app.view(), View::Draft);
    assert!(session.line("tides").contains("4 / 10,000"));
    assert!(session.line("1  The Stair").contains("4 / 3,000"));
    // The Letter has no target: it gets what the book has left, and its
    // scenes share that by magnitude (weights 3 and 9).
    assert!(session.line("2  The Letter").contains("0 / ~7,000"));
    // Names give way to the numbers at 80 columns.
    assert!(session.line("2.1 Mira climb").contains("0 / ~1,750"));
    assert!(session.line("2.2 Mira finds").contains("0 / ~5,250"));
    // Where the targets below do not add up, the bottom line says so.
    session.keys("j");
    assert_eq!(
        session.status(),
        "targets below: 1,000 words short · J K move · Enter fold · ? keys"
    );
    session.keys("j");
    assert_eq!(
        session.status(),
        "Enter read · r draft · e write · b brief · v versions · s final · ? keys"
    );
}

#[test]
fn a_prose_field_and_a_definition_are_written_in_the_editor() {
    let mut session = Session::with_two_objects();
    // A character's backstory.
    session.keys("4G\t9G");
    assert!(
        session
            .status()
            .starts_with("backstory: where they come from · e your editor")
    );
    session.keys("e");
    session.write_in_editor("Born on the quay.\nRaised by the tide.\n");
    assert_eq!(session.status(), "saved: u takes it back");
    assert!(session.line("backstory").contains("Born on the quay.  8 words"));

    // E: the field's definition, in the editor.
    session.keys("19GE");
    let request = session.take_edit();
    assert!(request.text.contains("label: agency"), "{}", request.text);
    assert_eq!(request.suffix, ".txt");
    let renamed = request.text.replace("label: agency", "label: drive");
    session.app.edited(request, Ok(renamed));
    assert_eq!(session.status(), "definition saved: u takes it back");
    assert!(session.lists("drive"));
    session.keys("u");
    assert!(session.lists("agency"));

    // A kind's definition, from the list.
    session.keys("\t6GE");
    let request = session.take_edit();
    assert!(request.text.contains("plural: Places"), "{}", request.text);
    let renamed = request.text.replace("plural: Places", "plural: Locations");
    session.app.edited(request, Ok(renamed));
    assert!(session.line("Locations").contains(" 1 "));
}

/// `x` shows what the checks find in the scene under the cursor, and
/// changes nothing. (CHECK-011, CHECK-006)
#[test]
fn x_shows_what_the_checks_find_in_a_scene() {
    let mut session = Session::made(|story| {
        let world = story.world().unwrap();
        let character = world.kind_by_key("character").unwrap().id.clone();
        let event = world.kind_by_key("event").unwrap().id.clone();
        let who = world.field_by_key(&event, "who").unwrap().id.clone();
        story.add_object(&character, "Mira Castellan").unwrap();
        let fall = story.add_event_near(None, true, "The stair gives way").unwrap();
        story.set_text(&fall, &who, Side::Both, "Mira Castellan").unwrap();
        story
            .save_prose(
                &fall,
                "The stair gave way under Mira. She called for Tobias.",
                AUTHOR,
                "",
            )
            .unwrap();
    });
    let head = Story::open(&session.path).unwrap().head().unwrap();
    session.keys("gtgtjj");
    assert!(session.line("1 The stair gives way").contains("edited"));
    session.keys("x");
    assert!(
        session.lists("\"Tobias\" is not a name the story"),
        "{:#?}",
        session.screen()
    );
    assert!(session.shows("1 finding · Enter goes to it"));
    assert_eq!(
        session.status(),
        "Enter read · x the prose · e write · v versions · ? keys"
    );
    session.keys("x");
    assert!(session.shows("The stair gave way under Mira."));
    assert_eq!(Story::open(&session.path).unwrap().head().unwrap(), head);
}

#[test]
fn b_shows_the_brief_and_a_stale_scene_says_what_changed() {
    let mut session = Session::made(|story| {
        let world = story.world().unwrap();
        let character = world.kind_by_key("character").unwrap().id.clone();
        let event = world.kind_by_key("event").unwrap().id.clone();
        let who = world.field_by_key(&event, "who").unwrap().id.clone();
        story.add_object(&character, "Mira Castellan").unwrap();
        let fall = story.add_event_near(None, true, "The stair gives way").unwrap();
        story.set_text(&fall, &who, Side::Both, "Mira Castellan").unwrap();
        story
            .save_prose(&fall, "The stair gave way under her.", AUTHOR, "")
            .unwrap();
    });
    session.keys("gtgtjj");
    assert!(session.line("1 The stair gives way").contains("edited"));
    assert_eq!(
        session.status(),
        "Enter read · r draft · e write · b brief · v versions · s final · ? keys"
    );

    // b: the brief, line by line, headings without their marks.
    session.keys("b");
    assert!(session.lists("HOW TO WRITE IT"));
    assert!(session.shows("the brief · "));
    // Read on the right, it scrolls to its end like prose.
    session.keys("	G");
    assert!(session.lists("THE EVENTS, IN ORDER"), "{:#?}", session.screen());
    session.keys("	");
    assert!(!session.shows("The stair gave way under her."));
    session.keys("b");
    assert!(session.shows("The stair gave way under her."));

    // An agent changes what Mira wants, which her scene's brief reads.
    let mut agent = Story::open(&session.path).unwrap();
    let world = agent.world().unwrap();
    let character = world.kind_by_key("character").unwrap().id.clone();
    let want = world.field_by_key(&character, "want").unwrap().id.clone();
    let mira = world.objects_of(&character).next().unwrap().id.clone();
    agent.set_text(&mira, &want, Side::Both, "to keep the light").unwrap();
    agent.close().unwrap();
    session.keys("k");
    session.keys("j");
    assert!(session.line("1 The stair gives way").contains("STALE"));
    // Why, under the prose, wrapped to the pane.
    let screen = session.screen().join(
        "
",
    );
    assert!(screen.contains("stale: people in this scene:"), "{screen}");
    assert!(screen.contains("Mira Castellan: want: to keep"), "{screen}");

    // Undo takes the change back, and the scene is fresh again.
    session.keys("u");
    assert!(session.line("1 The stair gives way").contains("edited"));
    assert!(!session.shows("stale:"));
}

/// `:stale` lists every stale scene in the order the book tells them, each
/// under its number in the Draft view, with every line of its brief that
/// reads differently now: what it said, and what it says. (GEN-013)
#[test]
fn stale_lists_every_stale_scene_with_all_that_changed() {
    let mut session = Session::made(|story| {
        let world = story.world().unwrap();
        let character = world.kind_by_key("character").unwrap().id.clone();
        let want = world.field_by_key(&character, "want").unwrap().id.clone();
        let event = world.kind_by_key("event").unwrap().id.clone();
        let who = world.field_by_key(&event, "who").unwrap().id.clone();
        let mira = story.add_object(&character, "Mira Castellan").unwrap();
        story.set_text(&mira, &want, Side::Both, "to be left alone").unwrap();
        let fall = story.add_event_near(None, true, "The stair gives way").unwrap();
        let ledger = story
            .add_event_near(Some(&fall), true, "Oswin keeps the ledger")
            .unwrap();
        let after = story.add_event_near(Some(&ledger), true, "Mira climbs again").unwrap();
        for (event, prose) in [
            (&fall, "The stair gave way under her."),
            (&ledger, "He kept it."),
            (&after, "She climbed."),
        ] {
            if event != &ledger {
                story.set_text(event, &who, Side::Both, "Mira Castellan").unwrap();
            }
            story.save_prose(event, prose, AUTHOR, "").unwrap();
        }
    });
    session.keys(":stale\n");
    assert_eq!(
        session.status(),
        "no scene is stale: all the prose was written from the briefs as they read now"
    );

    // An agent changes what Mira wants: the two scenes she is in go stale,
    // and the one between them, which does not read it, does not.
    let mut agent = Story::open(&session.path).unwrap();
    let world = agent.world().unwrap();
    let character = world.kind_by_key("character").unwrap().id.clone();
    let want = world.field_by_key(&character, "want").unwrap().id.clone();
    let mira = world.objects_of(&character).next().unwrap().id.clone();
    agent.set_text(&mira, &want, Side::Both, "to keep the light").unwrap();
    agent.close().unwrap();
    session.keys(":stale\n");
    assert!(session.shows("2 stale scenes, in the order the book tells them"));
    // The top line, which names the views, is left out.
    let listed: Vec<String> = session
        .panes()
        .iter()
        .skip(1)
        .filter_map(|line| {
            let inside = line.trim().trim_matches('│').trim();
            (inside.starts_with("1 ")
                || inside.starts_with("2 ")
                || inside.starts_with("3 ")
                || inside.starts_with("people")
                || inside.starts_with("was")
                || inside.starts_with("now"))
            .then(|| inside.to_string())
        })
        .collect();
    assert_eq!(
        listed,
        [
            "1 The stair gives way",
            "people in this scene",
            "was  Mira Castellan: want: to be left alone",
            "now  Mira Castellan: want: to keep the light",
            "3 Mira climbs again",
            "people in this scene",
            "was  Mira Castellan: want: to be left alone",
            "now  Mira Castellan: want: to keep the light",
        ],
        "{:#?}",
        session.screen()
    );
    // Any key closes it.
    session.keys("\x1b");
    assert!(!session.shows("stale scenes"));
}

/// `c` compares a scene's current version with the newest of its others,
/// on the right, and names who wrote each; `c` in the versions compares
/// the one under the cursor, and `:compare v1 v2` any two. (TEXT-006,
/// TEXT-003)
#[test]
fn c_compares_two_versions_of_a_scene_word_by_word() {
    let mut session = Session::made(|story| {
        let fall = story.add_event_near(None, true, "The stair gives way").unwrap();
        story
            .save_prose(&fall, "The stair gave way under her.", AUTHOR, "")
            .unwrap();
        story
            .save_prose(&fall, "The old stair gave way under Mira.", "agent", "claude-code")
            .unwrap();
        story.save_prose(&fall, "The stair held.", AUTHOR, "").unwrap();
    });
    session.keys(":compare v1 v2\n");
    assert_eq!(
        session.status(),
        ":compare v2 v3 compares two versions of the scene under the cursor in Draft"
    );
    session.keys("gtgtjj");
    assert!(session.shows("The stair held."));

    // The current version, v3, against the agent's before it: the two
    // named as the versions list names them, then the words, wrapped to
    // the pane, then how many went and came.
    session.keys("c");
    let pane = |session: &mut Session| -> Vec<String> {
        session
            .panes()
            .iter()
            .skip(2)
            .filter_map(|line| Some(line.rsplit_once("││")?.1.trim_end_matches('│').trim_end().to_string()))
            .filter(|line| !line.is_empty())
            .collect()
    };
    assert_eq!(
        pane(&mut session),
        [
            " v2 · claude-code · 7 words",
            " → v3 · you · 3 words · current",
            " The old stair gave way under",
            " Mira. held.",
            " 5 words out, 1 in · c the prose",
        ],
        "{:#?}",
        session.screen()
    );
    assert_eq!(
        session.status(),
        "Enter read · c the prose · e write · v versions · ? keys"
    );
    session.keys("c");
    assert!(session.lists("v3 · you · 3 words · e edits it"));

    // The versions name who wrote each; c there compares the one under
    // the cursor with the current one.
    session.keys("v");
    assert!(session.shows("v2 · claude-code · 7 words"));
    assert!(session.shows("v3 · you · 3 words · current"));
    session.keys("jjc");
    assert_eq!(
        pane(&mut session),
        [
            " v1 · you · 6 words",
            " → v3 · you · 3 words · current",
            " The stair gave way under her.",
            " held.",
            " 4 words out, 1 in · c the prose",
        ]
    );

    // Any two by number; one moves on to its prose when the cursor leaves.
    session.keys(":compare v1 v2\n");
    assert!(session.lists("→ v2 · claude-code · 7 words"));
    assert!(session.lists("1 word out, 2 in · c the prose"));
    session.keys(":compare v9\n");
    assert_eq!(session.status(), "this scene has no v9: v lists its versions");
    session.keys("kj");
    assert!(session.lists("v3 · you · 3 words · e edits it"));
}

/// `:compare d1 d2` lists the scenes two drafts hold another version of,
/// and what changed in the story between the states they were made in;
/// `:compare d1` is against the book as it stands, and `c` in the list of
/// drafts is too. (TEXT-008)
#[test]
fn drafts_are_compared_scene_by_scene_with_the_story_behind_them() {
    let mut session = Session::made(|story| {
        let world = story.world().unwrap();
        let character = world.kind_by_key("character").unwrap().id.clone();
        let want = world.field_by_key(&character, "want").unwrap().id.clone();
        let event = world.kind_by_key("event").unwrap().id.clone();
        let who = world.field_by_key(&event, "who").unwrap().id.clone();
        let mira = story.add_object(&character, "Mira Castellan").unwrap();
        let fall = story.add_event_near(None, true, "The stair gives way").unwrap();
        let after = story.add_event_near(Some(&fall), true, "Mira climbs again").unwrap();
        story.set_text(&fall, &who, Side::Both, "Mira Castellan").unwrap();
        story
            .save_prose(&fall, "The stair gave way under her.", AUTHOR, "")
            .unwrap();
        story.make_state_version("the cast").unwrap();
        story.make_draft("first").unwrap();
        story.set_text(&mira, &want, Side::Both, "to keep the light").unwrap();
        story
            .save_prose(&fall, "The stair gave way under Mira.", AUTHOR, "")
            .unwrap();
        story.save_prose(&after, "She climbed.", AUTHOR, "").unwrap();
        story.make_state_version("").unwrap();
        story.make_draft("").unwrap();
    });
    session.keys(":compare d1 d2\n");
    assert_eq!(
        session.boxed("draft 1 against draft 2"),
        [
            " draft 1 · first · 6 words",
            " draft 2 · 8 words",
            "",
            " 2 scenes hold another version:",
            "   1 The stair gives way: v1 (you) → v2 (you)",
            "   2 Mira climbs again: no prose → v1 (you)",
            "",
            " the story, state 1 → state 2:",
            "   Mira Castellan · want: — → to keep the light",
        ],
        "{:#?}",
        session.screen()
    );

    session.keys("\x1b:compare d1\n");
    assert!(session.shows("draft 1 against the book as it stands"));
    assert!(session.shows("the book as it stands · 8 words"));
    assert!(session.shows("the story, state 1 → now:"));

    // From the list of drafts: the newest holds the book as it stands.
    session.keys("\x1b:drafts\nc");
    assert!(session.shows("draft 2 against the book as it stands"));
    assert!(session.shows("every scene holds the same version in both"));
    assert!(session.shows("the story has not changed since state 2"));
    session.keys("\x1b:compare d7\n");
    assert_eq!(session.status(), "there is no draft 7");
}

// ---- runs of a model (GEN-001, GEN-005, GEN-013, SAFE-015, SAFE-005) ----

/// A story of two events, each told in a scene of its own, with storypnt
/// given one model to run: the stand-in, never a vendor's (ENG-012).
fn with_a_model(standin: &Standin) -> Session {
    let mut session = Session::made(|story| {
        story.add_event_near(None, true, "The stair gives way").unwrap();
        story.add_event_near(None, true, "Mira climbs out").unwrap();
    });
    let ini = format!(
        "[local]\napi = compatible\nmodel = llama3.3\nurl = {}/v1\n",
        standin.url
    );
    session.app.using_models(config::models(&config::parse(&ini)).unwrap());
    session
}

/// The run the app asked the main loop to set to work.
fn run_asked_for(session: &mut Session) -> Work {
    match session.app.take_request() {
        Some(Request::Work(work)) => work,
        _ => panic!("no run was set to work"),
    }
}

/// Do `work` here, as the main loop's thread would, and hand the app all
/// it says, then its end.
fn do_work(session: &mut Session, work: &Work) {
    let mut reports = Vec::new();
    let outcome = harness::work(
        &work.path,
        work.run,
        &work.models,
        &work.stop,
        Duration::from_secs(5),
        &mut |report| reports.push(report),
    );
    for report in reports {
        session.app.on_report(report);
    }
    session.app.run_over(work.run, outcome);
}

/// A vendor to be asked for its price is asked on a thread of the main
/// loop's, never while a key waits: `r` comes back at once, says the
/// vendors are being asked, and asks them only once however often it is
/// pressed. The plan opens when they answer. (PERF-002, MODEL-004)
#[test]
fn a_plan_that_waits_on_a_vendors_price_never_holds_a_key() {
    let mut session = Session::made(|story| {
        story.add_event_near(None, true, "The stair gives way").unwrap();
    });
    // A hosted model with no price set: its vendor is to be asked. The
    // address never resolves, and nothing here asks it.
    let ini = "[far]\napi = compatible\nmodel = novelist-9\nurl = https://vendor.invalid/v1\n";
    session
        .app
        .using_models_to_ask(config::models(&config::parse(ini)).unwrap());
    session.keys("gtgtjj");
    assert!(session.line("1 The stair gives way").contains("1 The stair gives way"));
    let began = Instant::now();
    session.keys("r");
    assert!(began.elapsed() < Duration::from_millis(250), "{:?}", began.elapsed());
    assert!(
        session.status().starts_with("asking the vendors for their prices"),
        "{}",
        session.status()
    );
    assert!(!session.shows("start this run?"));
    let (models, then) = match session.app.take_request() {
        Some(Request::Ask(work)) => (work.models, work.then),
        _ => panic!("the vendors were not handed to the loop to ask"),
    };
    assert!(matches!(then, Then::Plan(..)), "{then:?}");
    session.keys("r");
    assert!(session.app.take_request().is_none(), "the vendors were asked twice");

    // No vendor answered in time: the plan opens on what is known.
    session.app.vendors_answered(models, then);
    assert!(session.shows("start this run?"), "{:#?}", session.screen());
    assert!(
        session.shows("\"The stair gives way\" with far"),
        "{:#?}",
        session.screen()
    );
    // Asked once: the next plan does not ask again.
    session.keys("\x1br");
    assert!(session.shows("start this run?"));
    assert!(session.app.take_request().is_none());
}

#[test]
fn r_shows_the_plan_and_only_a_y_pressed_by_itself_starts_the_run() {
    let standin = Standin::start(vec![
        answer(&["The stair gave way ", "under her."], "stop"),
        answer(&[r#"{"changes": []}"#], "stop"),
        answer(&[r#"{"violence": 1, "sex": 0, "against": []}"#], "stop"),
    ]);
    let mut session = with_a_model(&standin);
    session.keys("gtgtjj");
    assert!(session.line("1 The stair gives way").contains("1 The stair gives way"));

    // r: the plan, open over the screen. Nothing has gone anywhere.
    session.keys("r");
    assert!(session.shows("start this run?"), "{:#?}", session.screen());
    assert!(session.shows("which stay on this machine"));
    assert!(session.shows("1  draft    \"The stair gives way\" with local"));
    assert!(session.shows("2  extract  \"The stair gives way\" with local"));
    assert!(session.shows("3  check    \"The stair gives way\" with local"));
    assert!(session.app.take_request().is_none());
    session.keys("\x1b");
    assert_eq!(session.status(), "not started: nothing was sent");
    assert!(!session.shows("start this run?"));

    // A y that arrives with other keys is pasted text, not an answer, and
    // the keys with it are set aside.
    session.keys("r");
    session.burst("yes");
    assert_eq!(
        session.status(),
        "a run starts only on a y pressed by itself; ignored the 2 keys that came with y"
    );
    assert!(session.shows("start this run?"));
    assert!(session.app.take_request().is_none());
    assert!(standin.requests().is_empty());

    // y: the run starts, and the Run view shows it.
    session.keys("y");
    assert_eq!(session.app.view(), View::Run);
    assert_eq!(session.status(), "run 1 started · Ctrl-c stops it");
    let work = run_asked_for(&mut session);
    assert_eq!(work.run, 1);
    assert!(session.shows("run 1 · at work"), "{:#?}", session.screen());
    do_work(&mut session, &work);
    assert_eq!(standin.requests().len(), 3, "the draft, then its two readings");
    assert!(
        session.status().starts_with("run 1 done · spent"),
        "{}",
        session.status()
    );
    assert!(session.shows("run 1 · done"));
    assert!(session.shows("Run 1: done."), "{:#?}", session.screen());

    // Enter on its step: the scene, in Draft, with the model's words.
    session.keys("\n");
    assert_eq!(session.app.view(), View::Draft);
    assert!(
        session.shows("The stair gave way under her."),
        "{:#?}",
        session.screen()
    );
}

#[test]
fn ctrl_c_stops_a_run_at_once_and_keeps_none_of_the_answer() {
    // The first words, then silence: a model that has not finished.
    let words = r#"{"id":"c1","choices":[{"index":0,"delta":{"content":"She held the rail"},"finish_reason":null}]}"#;
    let standin = Standin::start(vec![Reply::Stream(vec![
        Piece::Pause(Duration::from_millis(60)),
        data(words),
        Piece::Silent,
    ])]);
    let mut session = with_a_model(&standin);
    session.keys("gtgtjjry");
    // On a thread of its own, as the main loop sets it to work.
    let work = run_asked_for(&mut session);
    let run = work.run;
    let (tell, told) = mpsc::channel();
    let worker = thread::spawn(move || {
        harness::work(
            &work.path,
            work.run,
            &work.models,
            &work.stop,
            Duration::from_secs(5),
            &mut |report| {
                let _ = tell.send(report);
            },
        )
    });
    // The answer shows as it arrives.
    loop {
        let report = told.recv_timeout(Duration::from_secs(5)).expect("the run reports");
        let words_came = matches!(report, Report::Text(_));
        session.app.on_report(report);
        if words_came {
            break;
        }
    }
    assert!(session.shows("She held the rail"), "{:#?}", session.screen());

    // Ctrl-c stops it whatever else is open: here, the keys.
    session.keys("?");
    assert!(session.shows("keys · run"));
    session.ctrl('c');
    assert_eq!(session.status(), "stopping run 1: the call in flight ends now");
    assert!(session.shows("keys · run"));
    session.keys("\x1b");
    assert!(standin.let_go_within(Duration::from_secs(2)).is_some());
    let outcome = worker.join().unwrap();
    for report in told.try_iter() {
        session.app.on_report(report);
    }
    session.app.run_over(run, outcome);
    assert!(session.status().starts_with("run 1 stopped"), "{}", session.status());
    assert!(session.shows("run 1 · stopped"));
    assert!(session.shows("you stopped it"));
    assert!(!session.shows("She held the rail"));
    // The vendor worked on it before the stop, though it sent no count:
    // what it is thought to have used counts toward the run's limits.
    let step = &Story::open(&session.path).unwrap().run_steps(run).unwrap()[0];
    assert!(step.tokens_in > 0 && step.tokens_out > 0, "{step:?}");

    // r carries it on: the step that was stopped, planned again.
    session.keys("r");
    assert!(session.shows("carry on run 1?"), "{:#?}", session.screen());
    session.keys("\x1b");
    assert_eq!(session.status(), "not started: nothing was sent");

    // Nothing of the answer was kept: the scene is still to write, and it
    // says why. (MODEL-007)
    session.keys("\n");
    assert_eq!(session.app.view(), View::Draft);
    assert!(session.shows("Not written yet."), "{:#?}", session.screen());
    assert!(session.line("The stair gives way").contains("stopped"));
    assert!(
        session.shows("run 1: stopped: you stopped it"),
        "{:#?}",
        session.screen()
    );
}

#[test]
fn m_plans_the_run_again_with_the_next_model_and_its_readings_follow() {
    let standin = Standin::start(Vec::new());
    let mut session = with_a_model(&standin);
    session.keys("gtgtjjr");
    assert!(session.shows("1  draft    \"The stair gives way\" with local"));
    session.keys("m");
    assert_eq!(
        session.status(),
        "there is no other model to choose: storypnt config set sets one up"
    );
    session.keys("\x1b");

    let ini = format!(
        "[local]\napi = compatible\nmodel = llama3.3\nurl = {0}/v1\n\n[other]\napi = compatible\nmodel = qwen3\nurl = {0}/v1\n",
        standin.url
    );
    session.app.using_models(config::models(&config::parse(&ini)).unwrap());
    session.keys("r");
    session.keys("m");
    assert_eq!(session.status(), "planned again with other");
    for step in [
        "1  draft    \"The stair gives way\" with other",
        "2  extract  \"The stair gives way\" with other",
        "3  check    \"The stair gives way\" with other",
    ] {
        assert!(session.shows(step), "{step}: {:#?}", session.screen());
    }
    session.keys("m");
    assert!(session.shows("3  check    \"The stair gives way\" with local"));
    assert!(standin.requests().is_empty());
}

#[test]
fn a_step_can_be_changed_or_left_out_before_y_and_the_estimate_follows() {
    let standin = Standin::start(vec![answer(&["The tide came in."], "stop")]);
    let mut session = with_a_model(&standin);
    // On the book's line: each of its scenes.
    session.keys("gtgt");
    session.keys("r");
    assert!(session.shows("2 scenes: 2 to draft."), "{:#?}", session.screen());
    assert!(session.shows("Then read: 2 for what is new, 2 against limits and records."));
    let estimate = session.line("tokens in all");

    // Space leaves the step under the cursor out, and again puts it back.
    // The readings of a scene go with its writing.
    let mira = |session: &mut Session| session.lines_with("\"Mira climbs out\"");
    session.keys("jjj ");
    let lines = mira(&mut session);
    assert!(lines[0].contains("left out of this run"), "{lines:#?}");
    assert!(lines[1].contains("left out with its writing") && lines[2].contains("left out with its writing"));
    assert!(session.shows("1 scene: 1 to draft."));
    assert!(session.shows("Then read: 1 for what is new, 1 against limits and records."));
    assert_ne!(session.line("tokens in all"), estimate);
    session.keys(" ");
    assert_eq!(session.line("tokens in all"), estimate);
    // A scene with no prose yet can only be drafted, or left out.
    session.keys("l");
    assert!(mira(&mut session)[0].contains("left out of this run"));
    session.keys("l");
    assert!(mira(&mut session)[0].contains("draft"));
    // A reading is in or out.
    session.keys("jl");
    assert!(mira(&mut session)[1].contains("left out of this run"));
    session.keys("l");
    assert!(mira(&mut session)[1].contains("extract"));
    session.keys("kh");
    assert!(mira(&mut session)[0].contains("left out of this run"));

    // e and c leave out every reading of their kind, and put them back.
    session.keys("e");
    assert!(session.shows("Then read: 1 against limits and records."));
    session.keys("c");
    assert!(!session.shows("Then read"));
    session.keys("c");

    // Only the steps kept run: the first scene's writing, and its check.
    session.keys("y");
    let work = run_asked_for(&mut session);
    do_work(&mut session, &work);
    assert_eq!(standin.requests().len(), 2);
    let story = Story::open(&session.path).unwrap();
    let jobs: Vec<String> = story
        .run_steps(work.run)
        .unwrap()
        .into_iter()
        .map(|step| step.job)
        .collect();
    assert_eq!(jobs, ["draft", "check"]);
}

#[test]
fn q_while_a_run_works_stops_it_first_and_quits_once_it_has() {
    let standin = Standin::start(vec![answer(&["The stair gave way."], "stop")]);
    let mut session = with_a_model(&standin);
    session.keys("gtgtjjry");
    let work = run_asked_for(&mut session);
    session.keys("q");
    assert!(!session.app.quit);
    assert_eq!(session.status(), "stopping run 1, then quitting · q again quits now");
    assert!(work.stop.pulled());

    // The run sees the stop before it sends anything, and records it.
    do_work(&mut session, &work);
    assert!(standin.requests().is_empty());
    assert!(session.app.quit);
    let story = Story::open(&session.path).unwrap();
    let run = &story.runs().unwrap()[0];
    assert_eq!((run.state.as_str(), run.note.as_str()), ("stopped", "you stopped it"));
}

// ---- the author's own fields and kinds (D-031) ----

#[test]
fn a_field_and_a_kind_of_the_authors_own_are_added_from_the_keyboard() {
    let mut session = Session::with_two_objects();
    session.keys("\ta");
    assert_eq!(session.status(), "new field of every place:");
    session.keys("swell\n");
    assert!(session.shows("swell: what it holds"));
    assert!(session.shows("a number on a scale, with words for each stretch"));
    session.keys("jj\n");
    assert_eq!(
        session.status(),
        "added the field swell · E sets its range or its options"
    );
    assert!(session.line("swell").contains("░░░░░░░░░░"));
    session.keys("5l");
    assert!(session.line("swell").contains("5"));
    // dd removes a field of the author's own, not a built-in one.
    session.keys("dd");
    assert_eq!(
        session.status(),
        "removed the field swell (u brings it back, values and all)"
    );
    session.keys("ggdd");
    assert_eq!(
        session.status(),
        "name is built in and stays; Enter and an empty value clears it"
    );

    session.keys(":kind ship\n");
    assert_eq!(
        session.status(),
        "added the kind ship: a adds one, and a on its sheet adds fields"
    );
    assert!(session.lists("Ships"));
}

// ---- relationships, change over time and locks (D-030, D-034, WORLD-007) ----

#[test]
fn a_relationship_is_made_from_two_characters_and_held_each_way() {
    let mut session = Session::with_two_objects();
    session.keys("5Ga");
    assert_eq!(session.status(), "a relationship needs two characters: add them first");
    session.keys("4GaOswin Hale\n");
    session.keys("6Ga");
    assert!(session.shows("relationship between"));
    session.keys("\n");
    assert!(session.shows("Mira Castellan and who?"));
    session.keys("\n");
    assert_eq!(
        session.status(),
        "Mira Castellan ⇄ Oswin Hale · h l set how each sees the other"
    );
    assert!(session.shows("Mira Castellan ⇄ Oswin Hale · relationship"));

    // Trust is held each way: one line for each direction.
    session.keys("8G8l");
    // At 80 columns the words for the stretch are cut; the number is not.
    let trust = session.line("trust");
    assert!(trust.contains("Mira → Oswin  ████████░░   8  a great …"), "{trust}");
    session.keys("j3l");
    let theirs = session.lines_with("Oswin → Mira")[0].clone();
    assert!(theirs.contains("███░░░░░░░   3  wary"), "{theirs}");
    session.keys("u");
    assert_eq!(
        session.status(),
        "undone: trust Oswin → Mira on Mira Castellan ⇄ Oswin Hale"
    );

    // Mira's sheet lists the relationship, and gd goes to it.
    session.keys("\t4G\tG");
    assert_eq!(session.status(), "⇄ Oswin Hale · Enter or gd go there · ? keys");
    session.keys("gd");
    assert!(session.shows("Mira Castellan ⇄ Oswin Hale · relationship"));
    session.ctrl('o');
    assert!(session.shows("Mira Castellan · character"));
}

#[test]
fn a_dynamic_characters_fields_can_be_held_static_and_an_object_locked() {
    let mut session = Session::with_two_objects();
    session.keys("4G\t19Gs");
    assert_eq!(
        session.status(),
        "Mira Castellan is static, so every field already is; make them dynamic first"
    );
    // over time: static to dynamic.
    session.keys("18G\nj\n");
    assert!(session.line("over time").contains("dynamic"));
    session.keys("19Gs");
    assert_eq!(
        session.status(),
        "agency is static now: no event changes it (s again lets it change)"
    );
    assert!(session.line("agency").contains("≡"));
    session.keys("j");
    session.keys("k");
    assert!(session.status().contains(" · static (s) · "));
    session.keys("s");
    assert_eq!(session.status(), "agency changes with events again");

    // L locks the object against models and agents.
    session.keys("L");
    assert_eq!(
        session.status(),
        "Mira Castellan is locked: models and agents must leave it alone"
    );
    assert!(session.shows("Mira Castellan · character · locked"));
    // The list marks it too, after its name.
    assert_eq!(session.lines_with("Mira Castellan ⊘").len(), 1);
    session.keys("L");
    assert_eq!(session.status(), "Mira Castellan is unlocked");
}

#[test]
fn a_dynamic_character_no_impact_touches_is_flagged_on_their_sheet() {
    let mut session = Session::with_two_objects();
    // Static, Mira's sheet says nothing of change.
    session.keys("4G\tG");
    assert!(session.shows("knows 0 facts · in 0 events"));
    assert!(!session.shows("no event changes them"));
    // Dynamic, and no impact on her: the sheet says so.
    session.keys("18G\nj\nG");
    assert!(session.shows("dynamic, yet no event changes them"));
    // An event that moves her warmth takes the note away.
    session.keys("gtoThe stair gives way\nia\nf");
    session.keys(&"j".repeat(18));
    session.keys("\n+2\n");
    assert!(session.shows("Mira Castellan  warmth +2"));
    session.keys("gTG");
    assert!(session.shows("Mira Castellan · character"));
    assert!(session.shows("knows 0 facts · in 0 events"));
    assert!(!session.shows("no event changes them"));
}

#[test]
fn at_sign_shows_values_as_they_stand_after_an_event() {
    let mut session = Session::with_two_objects();
    // Mira is dynamic, and an event raises her warmth by 2.
    session.keys("4G\t18G\nj\n");
    session.keys("gtoThe stair gives way\nia\n");
    session.keys("f");
    session.keys(&"j".repeat(18));
    session.keys("\n");
    assert!(session.status().starts_with("to (+2 or −1 moves a dial"));
    session.keys("+2\n");
    assert!(session.shows("Mira Castellan  warmth +2"));

    session.keys("gT");
    session.keys("@");
    assert!(session.shows("show values after"));
    session.keys("j\n");
    assert_eq!(
        session.status(),
        "edits still change the opening values · @@ goes back to them"
    );
    assert!(session.shows("Mira Castellan · after The stair gives way"));
    // warmth is below the fold of a character's sheet at 80 by 24. Its line
    // points at the event that moved it, and the status line names it.
    session.keys("20G");
    let warmth = session.line("warmth");
    assert!(warmth.contains("2  wary, lets few in  ←"), "{warmth}");
    assert!(
        session
            .status()
            .starts_with("warmth: last changed by The stair gives way · h l change")
    );
    session.keys("@@");
    assert_eq!(session.status(), "the opening values");
    assert!(session.line("warmth").contains("░░░░░░░░░░   —"));
}

/// `@` works on an item and on a relationship as on a character: after
/// the event that hands over the key, the key is held, and after the
/// event that moves trust, trust has moved; each line names its event, and
/// before those events neither value is set. (WORLD-009)
#[test]
fn at_sign_shows_who_holds_an_item_and_a_relationships_trust_after_an_event() {
    let mut session = Session::made(|story| {
        let (character, item) = (kind(story, "character"), kind(story, "item"));
        let (moved, change) = (field(story, "impact", "field"), field(story, "impact", "change"));
        let (holder, trust, over_time) = (
            field(story, "item", "holder"),
            field(story, "relationship", "trust"),
            field(story, "relationship", "over_time"),
        );
        let mira = story.add_object(&character, "Mira Castellan").unwrap();
        let oswin = story.add_object(&character, "Oswin Hale").unwrap();
        let key = story.add_object(&item, "The brass key").unwrap();
        let pair = story
            .add_joined("relationship", &[("a", &mira), ("b", &oswin)])
            .unwrap();
        story.set_text(&pair, &over_time, Side::Both, "dynamic").unwrap();
        let stair = story.add_event_near(None, true, "The stair gives way").unwrap();
        let found = story.add_event_near(Some(&stair), true, "Mira finds the key").unwrap();
        let storm = story.add_event_near(Some(&found), true, "The storm breaks").unwrap();
        for (event, target, field, to) in [(&found, &key, &holder, "Mira Castellan"), (&storm, &pair, &trust, "+3")] {
            let impact = story
                .add_joined("impact", &[("event", event), ("target", target)])
                .unwrap();
            story
                .set_value(&impact, &moved, Side::Both, Some(Value::Text(field.0.clone())))
                .unwrap();
            story.set_text(&impact, &change, Side::Both, to).unwrap();
        }
    });
    // The key: no one holds it at first, nor after the first event.
    session.keys("/brass\n");
    assert!(session.line("held by").contains("—"));
    session.keys("@j\n");
    assert!(session.shows("The brass key · after The stair gives way"));
    assert!(session.line("held by").contains("—"));
    // @@ goes back to the opening, so the next pick counts from the top.
    session.keys("@@@jj\n");
    assert!(session.shows("The brass key · after Mira finds the key"));
    let held = session.line("held by");
    assert!(held.contains("Mira Castellan  ← Mira finds the key"), "{held}");

    // The relationship: trust each way, unset at first, 3 after the storm.
    session.keys("@@gg/⇄\n");
    assert!(session.line("trust").contains("Mira → Oswin  ░░░░░░░░░░   —"));
    assert!(session.lines_with("3  wary").is_empty());
    session.keys("@jjj\n");
    assert!(session.shows("Mira Castellan ⇄ Oswin Hale · after"));
    let after = session.lines_with("███░░░░░░░   3  wary  ←");
    assert_eq!(after.len(), 2, "{}", session.screen().join("\n"));
    // The line is cut at 80 columns; the bottom line names the event.
    session.keys("\t/trust\n");
    let said = session.status();
    assert!(said.contains("last changed by The storm breaks"), "{said}");
}

// ---- search, copying and the : line (NAV-003, NAV-006) ----

#[test]
fn slash_searches_the_pane_as_it_is_typed() {
    let mut session = Session::with_two_objects();
    session.keys("gg/salt");
    // The cursor moves while the search is typed.
    assert_eq!(session.status(), "/salt");
    assert!(session.shows("The Salt Stair · place"));
    session.keys("\n");
    assert!(session.shows("The Salt Stair · place"));
    session.keys("/mira\n");
    assert!(session.shows("Mira Castellan · character"));
    session.keys("nN");
    assert!(session.shows("Mira Castellan · character"));
    session.keys("/Nobody\n");
    assert_eq!(session.status(), "not found: Nobody");
    // Esc goes back to where the search started.
    session.keys("gg/salt\x1b");
    assert!(session.status().starts_with("Enter fold · j k move"));
    // A search finds what a folded kind holds, and opens it.
    session.keys("/self-harm\n");
    assert!(session.shows("self-harm · topic"));
    assert!(session.shows("▾ Topics"));
    // In the sheet it searches the fields.
    session.keys("7G\t/mood\n");
    assert!(session.status().starts_with("mood: "));
}

/// After `/`, `n` goes to the next match and `N` to the one before, round
/// the end either way. (NAV-003)
#[test]
fn n_and_capital_n_move_between_the_matches_of_a_search() {
    let mut session = Session::made(|story| {
        let character = kind(story, "character");
        for name in ["Ada Vex", "Bram Holt", "Cora Vexley", "Dov Vexin"] {
            story.add_object(&character, name).unwrap();
        }
    });
    session.keys("gg/vex\n");
    assert!(session.shows("Ada Vex · character"));
    session.keys("n");
    assert!(session.shows("Cora Vexley · character"));
    session.keys("n");
    assert!(session.shows("Dov Vexin · character"));
    // Past the last, round to the first.
    session.keys("n");
    assert!(session.shows("Ada Vex · character"));
    // Back before the first, round to the last.
    session.keys("N");
    assert!(session.shows("Dov Vexin · character"));
    session.keys("N");
    assert!(session.shows("Cora Vexley · character"));
}

/// `:find` looks through every name, value and scene's prose at once and
/// lists what holds it: names, then values, then scenes in the order the
/// book tells them. Enter goes there. (PERF-006)
#[test]
fn find_lists_every_name_value_and_scene_that_holds_it() {
    let mut session = Session::made(|story| {
        let (character, place) = (kind(story, "character"), kind(story, "place"));
        let want = field(story, "character", "want");
        let mira = story.add_object(&character, "Mira Castellan").unwrap();
        story
            .set_text(&mira, &want, Side::Both, "To learn who cast the bell")
            .unwrap();
        story.add_object(&place, "The Bell Tower").unwrap();
        let ring = story.add_event_near(None, true, "The bell rings").unwrap();
        let flood = story.add_event_near(Some(&ring), true, "The quay floods").unwrap();
        story
            .save_prose(&ring, "The bell rang twice. Then the bell rang again.", AUTHOR, "")
            .unwrap();
        // Long, so the reader must move to show the match; wrapped by an
        // editor, with emphasis inside the phrase looked for.
        let mut long = String::new();
        for n in 0..40 {
            long.push_str(&format!("Paragraph {n} of the flood, which goes on.\n\n"));
        }
        long.push_str("No one had\nrung the *bell* since\nthe storm.\n");
        story.save_prose(&flood, &long, AUTHOR, "").unwrap();
    });
    session.keys(":find bell\n");
    let listed: Vec<String> = session
        .boxed("\"bell\" in")
        .iter()
        .map(|line| line.trim().to_string())
        .collect();
    assert_eq!(
        listed,
        [
            "The Bell Tower · place",
            "The bell rings · event",
            "Mira Castellan · want: To learn who cast the bell",
            // Cut to fit the box.
            "The bell rings · prose, 2 times: The bell rang twice. Then the bell rang ag…",
            // The paragraph the match is in, with the lines an editor
            // wrapped run together.
            "The quay floods · prose: No one had rung the bell since the storm.",
            "",
            "j k move · Enter choose · Esc leave",
        ],
        "{}",
        session.screen().join("\n")
    );
    assert!(session.shows("\"bell\" in 2 names, 1 value and 2 scenes"));

    // Enter on a value: its sheet, with the cursor on the field.
    session.keys("jj\n");
    assert_eq!(session.app.view(), View::World);
    assert!(session.shows("Mira Castellan · character"));
    assert!(session.status().starts_with("want: "), "{}", session.status());

    // On prose: the scene read in Draft, at the match, found as it reads
    // across the line breaks and the emphasis.
    session.keys(":find rung the bell since\n");
    assert!(session.shows("\"rung the bell since\" in 1 scene"));
    session.keys("\n");
    assert_eq!(session.app.view(), View::Draft);
    assert!(session.shows("rung the bell since"));
    assert!(!session.shows("Paragraph 0 "));

    // A capital letter makes case count, as it does for `/`.
    session.keys(":find Bell\n");
    assert!(session.shows("\"Bell\" in 1 name"));
    session.keys("\x1b:find\n");
    assert_eq!(
        session.status(),
        "find what? :find TEXT looks through every name, value and scene"
    );
    session.keys(":find nowhere at all\n");
    assert_eq!(session.status(), "not in any name, value or scene: nowhere at all");
}

#[test]
fn y_copies_what_is_under_the_cursor() {
    let mut session = Session::with_two_objects();
    session.keys("y");
    assert_eq!(session.copied().as_deref(), Some("The Salt Stair"));
    assert_eq!(
        session.status(),
        "sent the name to the terminal's clipboard (tmux needs set-clipboard on)"
    );
    session.keys("\tjy");
    assert_eq!(session.copied(), None);
    assert_eq!(session.status(), "the value is empty: nothing to copy");
}

#[test]
fn state_versions_and_drafts_are_made_compared_and_gone_back_to_on_the_colon_line() {
    let mut session = Session::with_two_objects();
    session.keys(":state the cast\n");
    assert_eq!(session.status(), "made state 1: :states lists them");
    assert!(session.screen()[0].trim_end().ends_with("state 1 · tides"));
    session.keys(":state\n");
    assert_eq!(session.status(), "no new state: nothing changed since the last one");
    // The old words are refused, naming the new. (CLI-014)
    session.keys(":versions\n");
    assert_eq!(session.status(), ":versions is now :states");

    session.keys("\t4j\ngrey\n");
    assert!(session.screen()[0].trim_end().ends_with("state 1+ · tides"));
    session.keys(":compare 1\n");
    assert!(session.shows("state 1 against now"));
    assert!(session.shows("The Salt Stair · mood: — → grey"));
    session.keys("\x1b:states\n");
    assert!(session.shows("state 1 · the cast"));
    session.keys("\n");
    assert_eq!(session.status(), "back to state 1: 1 change (u undoes it)");
    assert!(session.line("mood").contains("—"));
    session.keys("u");
    assert!(session.line("mood").contains("grey"));

    session.keys(":draft first\n");
    assert_eq!(session.status(), "made draft 1: :drafts lists them");
    session.keys(":drafts\n");
    assert!(session.shows("draft 1 · first · 0 words"));
    session.keys("\x1b");

    session.keys(":knows\n");
    assert_eq!(session.status(), ":knows needs an event or a scene under the cursor");
    session.keys(":content\n");
    assert_eq!(
        session.status(),
        "no content notes yet: add them in World, under Content notes"
    );
    session.keys(":w\n");
    assert_eq!(session.status(), "every change is already saved as it is made");
    session.keys(":frobnicate\n");
    assert!(
        session
            .status()
            .starts_with("not a command: frobnicate · the commands are :find :state")
    );
    session.keys(":q\n");
    assert!(session.app.quit);
}

#[test]
fn a_mark_remembers_a_place_in_any_view_and_a_quote_goes_back_to_it() {
    let mut session = Session::with_two_objects();
    session.keys("4Gma");
    assert_eq!(session.status(), "mark a: Mira Castellan · 'a comes back to it");
    // Away from her, to the story's own sheet, then to the plot.
    session.keys("2G");
    session.keys("gtoThe stair gives way\noThe storm breaks\nmb");
    assert_eq!(session.status(), "mark b: The storm breaks · 'b comes back to it");
    session.keys("gtjjmc");
    assert_eq!(session.status(), "mark c: The stair gives way · 'c comes back to it");

    session.keys("'a");
    assert_eq!(session.app.view(), View::World);
    assert!(session.shows("Mira Castellan · character"));
    // As after gd, Ctrl-o goes back to where the mark was followed from.
    session.ctrl('o');
    assert!(session.shows("tides · story"));
    session.keys("`b");
    assert_eq!(session.app.view(), View::Plot);
    session.keys("md");
    assert_eq!(session.status(), "mark d: The storm breaks · 'd comes back to it");
    session.keys("'c");
    assert_eq!(session.app.view(), View::Draft);
    assert!(session.lists("The stair gives way"));

    session.keys("'e");
    assert_eq!(session.status(), "no mark e: me sets one");
    // A mark on something deleted says so; undo brings it back.
    session.keys("'a\tdd");
    assert!(!session.lists("Mira Castellan"));
    session.keys("'a");
    assert_eq!(session.status(), "mark a is on something deleted: u may bring it back");
}

#[test]
fn knows_lists_who_knows_what_at_an_event() {
    let mut session = Session::new();
    session.keys("gtoThe stair gives way\n:knows\n");
    assert!(session.shows("who knows what at The stair gives way"));
    assert!(session.shows("no one is named in this event: its who field"));
    assert!(session.shows("the reader knows: nothing recorded"));
}

#[test]
fn knows_shows_where_a_character_and_the_reader_know_different_things() {
    let mut session = Session::made(|story| {
        let world = story.world().unwrap();
        let kind = |key: &str| world.kind_by_key(key).unwrap().id.clone();
        let field = |kind_key: &str, key: &str| world.field_by_key(&kind(kind_key), key).unwrap().id.clone();
        let mira = story.add_object(&kind("character"), "Mira Castellan").unwrap();
        let event = story.add_event_near(None, true, "The stair gives way").unwrap();
        story
            .set_text(&event, &field("event", "who"), Side::Both, "Mira Castellan")
            .unwrap();
        let rotten = story.add_object(&kind("fact"), "The stair is rotten").unwrap();
        let forged = story.add_object(&kind("fact"), "The seal is false").unwrap();
        // Mira knows the stair is rotten, and the reader is never told; the
        // reader is told the seal is false, and Mira never learns it.
        story
            .add_joined("knowledge", &[("fact", &rotten), ("holder", &mira)])
            .unwrap();
        let told = story.add_joined("knowledge", &[("fact", &forged)]).unwrap();
        story
            .set_text(&told, &field("knowledge", "reader"), Side::Both, "yes")
            .unwrap();
    });
    session.keys("gt:knows\n");
    assert!(session.shows("who knows what at The stair gives way"));
    assert!(session.shows("Mira Castellan knows: The stair is rotten"));
    assert!(session.shows("the reader knows: The seal is false"));
    assert!(session.shows("gaps:"));
    assert!(session.shows("the reader knows, Mira Castellan does not: The seal is false"));
    assert!(session.shows("Mira Castellan knows, the reader does not: The stair is rotten"));
}

/// `:knows` works from a scene too, in Draft and on the scene's sheet in
/// World, and speaks of the event the scene tells. Only those in that
/// event are listed: Oswin knows something, but he is not there. (KNOW-002)
#[test]
fn knows_from_a_scene_lists_only_those_in_the_event_it_tells() {
    let mut session = Session::made(|story| {
        let character = kind(story, "character");
        let fact = kind(story, "fact");
        let scene = kind(story, "scene");
        let (who, tells, reader) = (
            field(story, "event", "who"),
            field(story, "scene", "tells"),
            field(story, "knowledge", "reader"),
        );
        let mira = story.add_object(&character, "Mira Castellan").unwrap();
        let oswin = story.add_object(&character, "Oswin Hale").unwrap();
        let event = story.add_event_near(None, true, "The stair gives way").unwrap();
        story.set_text(&event, &who, Side::Both, "Mira Castellan").unwrap();
        let night = story.add_object(&scene, "Night on the stair").unwrap();
        story
            .set_text(&night, &tells, Side::Both, "The stair gives way")
            .unwrap();
        let rotten = story.add_object(&fact, "The stair is rotten").unwrap();
        let ledger = story.add_object(&fact, "The ledger is burnt").unwrap();
        let forged = story.add_object(&fact, "The seal is false").unwrap();
        story
            .add_joined("knowledge", &[("fact", &rotten), ("holder", &mira)])
            .unwrap();
        story
            .add_joined("knowledge", &[("fact", &ledger), ("holder", &oswin)])
            .unwrap();
        let told = story.add_joined("knowledge", &[("fact", &forged)]).unwrap();
        story.set_text(&told, &reader, Side::Both, "yes").unwrap();
    });
    let check = |session: &mut Session| {
        let said = session.boxed("who knows what at The stair gives way").join("\n");
        for line in [
            "Mira Castellan knows: The stair is rotten",
            "the reader knows, Mira Castellan does not: The seal is false",
            "Mira Castellan knows, the reader does not: The stair is rotten",
        ] {
            assert!(said.contains(line), "{said}");
        }
        assert!(!said.contains("Oswin") && !said.contains("ledger"), "{said}");
    };
    // In Draft, on the scene.
    session.keys("3gt/Night\n");
    assert!(session.shows("┌ 1 Night on the stair"));
    session.keys(":knows\n");
    check(&mut session);
    // In World, on the scene's sheet.
    session.keys("\x1b1gt/Night on\n");
    assert!(session.shows("Night on the stair · scene"));
    session.keys(":knows\n");
    check(&mut session);
}

// ---- another program at work on the same file (FILE-005) ----

#[test]
fn a_change_made_by_another_program_shows_at_the_next_key() {
    let mut session = Session::with_two_objects();
    // An agent, through a connection of its own to the same file.
    let mut agent = Story::open(&session.path).unwrap();
    let character = agent.world().unwrap().kind_by_key("character").unwrap().id.clone();
    agent.add_object(&character, "Oswin Hale").unwrap();
    assert!(!session.lists("Oswin Hale"));
    session.keys("k");
    assert!(session.lists("Oswin Hale"));
    // The history is the story's, not the session's: undo takes back the
    // newest change, whoever made it.
    session.keys("u");
    assert_eq!(session.status(), "undone: add character Oswin Hale");
    agent.close().unwrap();
}

/// `Ctrl-l` reads the story again, so another program's change shows, and
/// asks for the whole screen to be drawn afresh. (NAV-008)
#[test]
fn ctrl_l_reads_the_story_again_and_redraws_the_screen() {
    let mut session = Session::with_two_objects();
    let mut agent = Story::open(&session.path).unwrap();
    let character = agent.world().unwrap().kind_by_key("character").unwrap().id.clone();
    agent.add_object(&character, "Oswin Hale").unwrap();
    session.ctrl('l');
    assert!(session.lists("Oswin Hale"));
    assert!(matches!(session.app.take_request(), Some(Request::Redraw)));
    agent.close().unwrap();
}

// ---- content: levels, ceilings and notes (D-035) ----

#[test]
fn a_capped_content_level_shows_its_cap_in_the_plot_and_names_the_ceiling() {
    let mut session = Session::made(|story| {
        let world = story.world().unwrap();
        let kind = |key: &str| world.kind_by_key(key).unwrap().id.clone();
        let field = |kind_key: &str, key: &str| world.field_by_key(&kind(kind_key), key).unwrap().id.clone();
        let night = story.add_event_near(None, true, "The night on the quay").unwrap();
        story
            .set_value(&night, &field("event", "sex"), Side::Both, Some(Value::Number(4)))
            .unwrap();
        let book = world.story().unwrap().id.clone();
        story
            .set_value(
                &book,
                &field("story", "sex_ceiling"),
                Side::Both,
                Some(Value::Number(2)),
            )
            .unwrap();
    });
    // C: the content dials, a column each; the cursor is on the first.
    session.keys("gtC");
    assert!(session.line("The night on the quay").contains("4→2"));
    assert_eq!(
        session.status(),
        "h l sex · 4 held to 2 by the story · w column · ? keys"
    );
    // h and l change the event's own level; the ceiling still holds it.
    session.keys("h");
    assert!(session.line("The night on the quay").contains("3→2"));
    session.keys("h");
    let line = session.line("The night on the quay");
    assert!(line.contains(" 2 ") && !line.contains('→'), "{line}");
}

#[test]
fn a_content_dial_of_the_authors_own_has_its_own_column_in_the_plot() {
    let mut session = Session::made(|story| {
        let event_kind = story.world().unwrap().kind_by_key("event").unwrap().id.clone();
        let drugs = story.add_field(&event_kind, "drug use", "dial").unwrap();
        let target = DefinitionTarget::Field(drugs.clone());
        let text = story.definition_text(&target).unwrap();
        let text = text.replace("\ncontent: \n", "\ncontent: drugs\n");
        story.define(&target, &text).unwrap();
        let party = story.add_event_near(None, true, "The party on the quay").unwrap();
        story.set_text(&party, &drugs, Side::Both, "3").unwrap();
    });
    session.keys("gtC");
    let heading = session.lines_with("viol");
    assert!(
        heading.iter().any(|line| line.contains("sex  viol lang pol  drug")),
        "{heading:?}"
    );
    // w past the four every story has, to the author's own.
    session.keys("wwww");
    assert_eq!(
        session.status(),
        "J K move · h l drug_use 3 · w column · i impacts · ? keys"
    );
    session.keys("l");
    // The four it has no level for are dots; its own column holds 4.
    let line = session.line("The party on the quay");
    assert!(line.contains("·    ·    ·    ·    4 "), "{line}");
}

#[test]
fn content_notes_list_each_topic_with_the_most_it_is_shown_and_go_to_its_chapter() {
    let mut session = Session::made(|story| {
        let world = story.world().unwrap();
        let kind = |key: &str| world.kind_by_key(key).unwrap().id.clone();
        let field = |kind_key: &str, key: &str| world.field_by_key(&kind(kind_key), key).unwrap().id.clone();
        let topic = |name: &str| {
            let found = world
                .objects_of(&kind("topic"))
                .find(|topic| world.name(&topic.id) == name);
            found.unwrap().id.clone()
        };
        let letter = story.add_object(&kind("chapter"), "The Letter").unwrap();
        let quay = story.add_object(&kind("chapter"), "The Quay").unwrap();
        let cut = story.add_event_near(None, true, "Mira cuts her hand").unwrap();
        let remembers = story.add_event_near(Some(&cut), true, "Oswin remembers").unwrap();
        for (event, chapter) in [(&cut, &letter), (&remembers, &quay)] {
            let value = Some(Value::Text(chapter.0.clone()));
            story
                .set_value(event, &field("event", "chapter"), Side::Both, value)
                .unwrap();
        }
        // One topic tagged twice, shown more in one place than the other.
        for (on, shown) in [(&remembers, "only mentioned"), (&cut, "in detail")] {
            let note = story
                .add_joined("content_note", &[("topic", &topic("self-harm")), ("on", on)])
                .unwrap();
            story
                .set_text(&note, &field("content_note", "shown"), Side::Both, shown)
                .unwrap();
        }
        let note = story
            .add_joined("content_note", &[("topic", &topic("addiction")), ("on", &remembers)])
            .unwrap();
        story
            .set_text(&note, &field("content_note", "shown"), Side::Both, "on the page")
            .unwrap();
    });
    session.keys(":content\n");
    assert!(session.shows("addiction · on the page · chapters 2"));
    // The chapters in the order of the book, whatever order they were tagged.
    assert!(session.shows("self-harm · in detail · chapters 1, 2"));
    // Enter on a topic goes to the first chapter it is in, in Draft.
    session.keys("j\n");
    assert_eq!(session.app.view(), View::Draft);
    assert!(session.shows("┌ 1  The Letter"));
}

/// A content note may be tagged on a scene rather than an event: `:content`
/// then lists its topic with how the scene shows it and the chapter the
/// scene is in. (WORLD-016)
#[test]
fn a_content_note_on_a_scene_is_listed_with_the_chapter_of_that_scene() {
    let mut session = Session::made(|story| {
        let ids = outline(story);
        let scene = kind(story, "scene");
        let (tells, shown) = (field(story, "scene", "tells"), field(story, "content_note", "shown"));
        let quay = story.add_object(&ids.chapter_kind, "The Quay").unwrap();
        let storm = story.add_object(&ids.chapter_kind, "The Storm").unwrap();
        let waits = story.add_event_near(None, true, "Oswin waits").unwrap();
        in_chapter(story, &ids, &waits, &quay);
        let drinks = story.add_event_near(Some(&waits), true, "Oswin drinks").unwrap();
        in_chapter(story, &ids, &drinks, &storm);
        let tavern = story.add_object(&scene, "In the tavern").unwrap();
        story.set_text(&tavern, &tells, Side::Both, "Oswin drinks").unwrap();
        let world = story.world().unwrap();
        let addiction = world
            .objects_of(&kind(story, "topic"))
            .find(|topic| world.name(&topic.id) == "addiction")
            .unwrap()
            .id
            .clone();
        let note = story
            .add_joined("content_note", &[("topic", &addiction), ("on", &tavern)])
            .unwrap();
        story.set_text(&note, &shown, Side::Both, "on the page").unwrap();
    });
    session.keys(":content\n");
    assert!(
        session.shows("addiction · on the page · chapters 2"),
        "{}",
        session.screen().join("\n")
    );
    assert!(!session.shows("chapters 1"));
}

// ---- what the M1 review found ----

/// An editor that ends with an error after saving: vim's `:cq` on purpose,
/// the `vi` of macOS after a mistyped command by accident. The author is
/// asked whether to keep what it saved, keeping first. A file storypnt
/// cannot read is named whole, in a box. (EDIT-002)
#[test]
fn text_an_editor_saved_before_failing_is_kept_if_the_author_says_so() {
    let mut session = Session::new();
    session.keys("gtoThe stair gives way\ngtjj");
    let failed = || "the editor vi ended with an error".to_string();
    session.keys("e");
    let request = session.take_edit();
    session
        .app
        .edited_then_failed(request, "She fell.\n".to_string(), failed());
    assert!(session.shows("the editor vi ended with an error · keep what it saved?"));
    session.keys("\n");
    assert_eq!(session.status(), "saved as version 1 · 2 words · u takes it back");
    // Left, it changes nothing.
    session.keys("e");
    let request = session.take_edit();
    session
        .app
        .edited_then_failed(request, "She flew.\n".to_string(), failed());
    session.keys("j\n");
    assert_eq!(session.status(), "left what the editor saved: nothing was changed");
    assert!(session.shows("She fell."));
    // A file kept because it cannot be read is named in full.
    session.keys("e");
    let request = session.take_edit();
    let kept = "/var/folders/xy/abcdefghijklmnopqrstuvwxyz0123/T/storypnt-4242-7.md";
    let said = format!(
        "cannot read what the editor saved:\nstream did not contain valid UTF-8\nso nothing was changed. The file is kept at\n{kept}"
    );
    session.app.edited(request, Err(said));
    assert!(session.shows(kept));
    assert!(session.shows("nothing was changed"));
}

/// While the sheet shows values after an event (`@`), an edit changes the
/// opening value, so it starts from the opening value: Enter twice changes
/// nothing.
#[test]
fn enter_at_a_point_in_the_story_starts_from_the_opening_value() {
    let mut session = Session::with_two_objects();
    // Mira is dynamic, and an event raises her warmth by 2.
    session.keys("4G\t18G\nj\n");
    session.keys("gtoThe stair gives way\nia\nf");
    session.keys(&"j".repeat(18));
    session.keys("\n+2\n");
    session.keys("gT20G");
    assert!(session.line("warmth").contains("—"), "the opening warmth is not set");
    session.keys("@j\n20G");
    assert!(session.line("warmth").contains("2  wary"));
    session.keys("\n");
    assert_eq!(session.status(), "warmth (0 to 10):");
    session.keys("\n");
    session.keys("@@");
    let warmth = session.line("warmth");
    assert!(warmth.contains("—"), "Enter twice set the opening warmth: {warmth}");
}

/// J and K move a chapter in Draft, and the cursor goes with it, so JJ
/// moves it twice rather than once and back.
#[test]
fn j_and_k_on_a_chapter_in_draft_keep_the_cursor_on_it() {
    let mut session = Session::made(|story| {
        let ids = outline(story);
        let stair = story.add_object(&ids.chapter_kind, "The Stair").unwrap();
        let letter = story.add_object(&ids.chapter_kind, "The Letter").unwrap();
        let quay = story.add_object(&ids.chapter_kind, "The Quay").unwrap();
        let mut last = None;
        for (summary, chapter) in [
            ("The stair gives way", &stair),
            ("Mira finds the letter", &letter),
            ("Oswin waits on the quay", &quay),
        ] {
            let event = story.add_event_near(last.as_ref(), true, summary).unwrap();
            in_chapter(story, &ids, &event, chapter);
            last = Some(event);
        }
    });
    session.keys("gtgtj");
    assert!(session.shows("┌ 1  The Stair"));
    session.keys("J");
    assert!(session.shows("┌ 2  The Stair"), "{}", session.screen().join("\n"));
    session.keys("J");
    assert!(session.shows("┌ 3  The Stair"), "{}", session.screen().join("\n"));
    session.keys("K");
    assert!(session.shows("┌ 2  The Stair"));
}

/// `:content` then Enter goes to the chapter the note is in, not to the
/// first line that ends with its name.
#[test]
fn content_enter_goes_to_the_chapter_the_note_is_in() {
    let mut session = Session::made(|story| {
        let ids = outline(story);
        story.add_object(&ids.chapter_kind, "Before the Storm").unwrap();
        let storm = story.add_object(&ids.chapter_kind, "Storm").unwrap();
        let cut = story.add_event_near(None, true, "Mira cuts her hand").unwrap();
        in_chapter(story, &ids, &cut, &storm);
        let world = story.world().unwrap();
        let topic = world
            .objects_of(&kind(story, "topic"))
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
    assert!(session.shows("┌ 2  Storm"), "{}", session.screen().join("\n"));
}

/// A `d` typed before another program changes the story and a `d` typed
/// after it are not a `dd`: what was under the cursor may have gone, and
/// the next thing deleted would be something the author never saw there.
#[test]
fn a_half_typed_dd_is_dropped_when_another_program_changes_the_story() {
    let mut session = Session::with_two_objects();
    session.keys("4GaOswin Hale\n4G");
    assert!(session.shows("Mira Castellan · character"));
    session.keys("d");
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
    session.keys("d");
    assert!(session.lists("Oswin Hale"), "{}", session.status());
    assert_eq!(
        session.status(),
        "another program changed the story, so the d typed before it was dropped"
    );
    // The second d is a first one now, waiting for its partner.
    assert_eq!(session.right(), "d");
}

/// Undoing `dd` in the Plot puts the events back, so nothing is cut any
/// more: `p` has nothing to put, rather than moving them.
#[test]
fn undoing_a_cut_in_the_plot_lets_go_of_it() {
    let mut session = Session::new();
    session.keys("gtoThe stair gives way\noThe storm breaks\n");
    session.keys("dd");
    assert!(session.status().starts_with("cut the event"));
    session.keys("u");
    let line = session.line("The storm breaks");
    assert!(!line.contains('✂'), "the event is back, yet still marked cut: {line}");
    session.keys("p");
    assert_eq!(session.status(), "nothing is cut: dd cuts an event first");
}

/// With the impacts pane in focus, G, gg and `/` move through the impacts,
/// not through the events behind them. (NAV-002, NAV-003)
#[test]
fn g_gg_and_slash_in_the_impacts_pane_move_through_the_impacts() {
    let mut session = Session::made(|story| {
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
        "{}",
        session.screen().join("\n")
    );
    session.keys("dd");
    assert!(!session.lists("Oswin Hale"), "G went to the last impact");
    assert!(session.lists("Mira Castellan"));
    session.keys("u");
    session.keys("\tgg/osw\n");
    assert!(session.shows("┌ 1  The stair gives way"));
    session.keys("dd");
    assert!(!session.lists("Oswin Hale"), "/ went to Oswin's impact");
}

/// A search pasted into the `/` prompt moves as one typed does, and Enter
/// goes to the match.
#[test]
fn a_search_pasted_into_the_slash_prompt_goes_to_the_match() {
    let mut session = Session::with_two_objects();
    session.keys("gg/");
    session.paste("salt");
    assert!(session.shows("The Salt Stair · place"));
    session.keys("\n");
    assert!(session.shows("The Salt Stair · place"), "{}", session.status());
}

/// `/` while reading a scene searches its prose, and leaves the scene
/// being read alone.
#[test]
fn slash_while_reading_searches_the_prose_being_read() {
    let mut session = Session::new();
    session.keys("gtoThe stair gives way\noMira finds the letter\ngtjje");
    let prose: Vec<String> = (1..=60).map(|n| format!("Paragraph {n}.")).collect();
    session.write_in_editor(&prose.join("\n\n"));
    session.keys("\n");
    assert!(session.shows("┌ 1 The stair gives way"));
    assert!(session.shows("Paragraph 1."));
    session.keys("/paragraph 45\n");
    assert!(
        session.shows("┌ 1 The stair gives way"),
        "{}",
        session.screen().join("\n")
    );
    assert!(session.shows("Paragraph 45."));
    assert!(!session.shows("Paragraph 1."));
    session.keys("G");
    assert!(session.shows("Paragraph 60."));
    session.keys("gg");
    assert!(session.shows("Paragraph 1."));
}

/// Keys that arrive together with `y` are acted on after the copy.
#[test]
fn a_key_that_comes_with_y_is_not_lost() {
    let mut session = Session::with_two_objects();
    session.keys("4G");
    session.burst("yj");
    assert_eq!(session.copied().as_deref(), Some("Mira Castellan"));
    assert_eq!(
        session.status(),
        "a add a relationship · Enter fold · gt next view · ? keys"
    );
}

/// Terminals drop a copy longer than they take, without a word, so
/// storypnt sends no more than it says it will, and says so.
#[test]
fn a_scene_too_long_for_the_terminal_to_copy_is_not_sent() {
    let mut session = Session::new();
    session.keys("gtoThe stair gives way\ngtjje");
    session.write_in_editor(&"The tide came in. ".repeat(5_000));
    session.keys("y");
    assert_eq!(session.copied(), None);
    assert_eq!(
        session.status(),
        "the scene is 90 KB, too long to copy through the terminal (75 KB at most)"
    );
}

/// Word targets as large as a number goes do not overflow the colours of
/// the Draft.
#[test]
fn a_big_word_target_does_not_overflow_the_draft() {
    let mut session = Session::made(|story| {
        let chapter_kind = kind(story, "chapter");
        let chapter = story.add_object(&chapter_kind, "The Stair").unwrap();
        let words = field(story, "chapter", "words");
        story
            .set_text(&chapter, &words, Side::Both, "9000000000000000000")
            .unwrap();
    });
    session.keys("gtgt");
    assert!(session.shows("The Stair"));
}

/// On a narrow screen the Plot leaves off the dial columns that do not fit
/// rather than drawing over its own border.
#[test]
fn the_plot_keeps_inside_its_border_on_a_narrow_screen() {
    let mut session = Session::sized(22, 12);
    session.keys("gtoThe stair gives way\n");
    let screen = session.screen();
    for line in &screen[2..6] {
        assert!(line.ends_with('│'), "the border is drawn over:\n{}", screen.join("\n"));
    }
    assert!(session.shows("The stair"));
}

// ---- never falling over ----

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
    let (amount, moved, change) = (
        field(story, "impact", "amount"),
        field(story, "impact", "field"),
        field(story, "impact", "change"),
    );
    let impact = story
        .add_joined("impact", &[("event", &events[0]), ("target", &mira)])
        .unwrap();
    story.set_text(&impact, &amount, Side::Both, "-2").unwrap();
    let moves = story
        .add_joined("impact", &[("event", &events[1]), ("target", &mira)])
        .unwrap();
    let warmth = field(story, "character", "warmth");
    story
        .set_value(&moves, &moved, Side::Both, Some(Value::Text(warmth.0.clone())))
        .unwrap();
    story.set_text(&moves, &change, Side::Both, "+2").unwrap();
    let technique_kind = kind(story, "technique");
    let technique = story.add_object(&technique_kind, "Foreshadowing the fall").unwrap();
    for (key, event) in [("starts", &events[0]), ("ends", &events[3])] {
        let field = field(story, "technique", key);
        story
            .set_value(&technique, &field, Side::Both, Some(Value::Text(event.0.clone())))
            .unwrap();
    }
    let prose: Vec<String> = (1..=40)
        .map(|n| format!("Paragraph {n}: 彼女は *走った* and kept running, a longwordwithoutanyspacesatallthatgoeson."))
        .collect();
    story.save_prose(&events[0], &prose.join("\n\n"), AUTHOR, "").unwrap();
}

/// A walk through keys that do something in every view, at sizes from
/// tiny to ordinary, on an empty story and a full one. Nothing panics.
#[test]
fn many_keys_at_small_sizes_never_fall_over() {
    const KEYS: &[&str] = &[
        "j",
        "k",
        "G",
        "gg",
        "l",
        "h",
        "\n",
        "\t",
        "\x1b",
        "?",
        "j",
        "\x1b",
        "@",
        "j",
        "\n",
        "y",
        "gd",
        "o",
        "ma",
        "'a",
        "gt",
        "J",
        "K",
        "v",
        "j",
        "J",
        "\t",
        "l",
        "h",
        " ",
        "i",
        "j",
        "\t",
        "C",
        "\t",
        "t",
        "zc",
        "zo",
        "zM",
        "zR",
        "c",
        " ",
        "\n",
        "u",
        "\x12",
        "g-",
        "g+",
        "dd",
        "p",
        "P",
        "/e",
        "\n",
        "n",
        "N",
        ":knows\n",
        "\x1b",
        ":content\n",
        "\x1b",
        ":states\n",
        "\x1b",
        ":branches\n",
        "\x1b",
        "5gt",
        "A",
        "x",
        "5j",
        "3k",
        "e",
        "v",
        "\x1b",
        "s",
        "\n",
        "G",
        "gg",
        "u",
        "u",
        "u",
        "b",
    ];
    let sizes = [(12, 4), (20, 5), (30, 7), (40, 10), (80, 24), (21, 6)];
    let builders: [fn(&mut Story); 2] = [rich, |_| {}];
    let mut rng: u64 = 0x5eed;
    for (width, height) in sizes {
        for build in builders {
            let folder = Folder::new();
            let path = folder.file("tides.storypnt");
            let mut story = Story::create(&path).unwrap();
            build(&mut story);
            let mut session = Session::start(story, "tides", path, (width, height), folder);
            for round in 0..120 {
                rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let keys = KEYS[(rng >> 33) as usize % KEYS.len()];
                for c in keys.chars() {
                    let event = match c {
                        '\x12' => KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL),
                        c => key(c),
                    };
                    session.app.on_input(&[Event::Key(event)]);
                    if let Some(Request::Edit(request)) = session.app.take_request() {
                        let text = format!("{}\n\nwritten again {round}", request.text);
                        session.app.edited(request, Ok(text));
                    }
                }
                session.screen();
            }
        }
    }
}

/// Random keys and resizes while an agent deletes and undoes through its
/// own connection to the same file. Nothing panics.
#[test]
fn random_keys_resizes_and_outside_deletes_never_fall_over() {
    const ALPHABET: &[char] = &[
        'j', 'k', 'h', 'l', 'g', 'G', 'd', 'u', 'p', 'P', 'J', 'K', 'v', 'o', 'O', 'i', 'a', 'e', 'E', 'y', 'c', 'C',
        't', 'z', 'c', 'o', 'a', 'M', 'R', 'm', '\'', '@', '?', '/', 'n', 'N', 's', 'L', ' ', '\n', '\t', '\x1b', '1',
        '2', '3', '0', '9', '-', '+', 'x', 'f', 'T', 'b', 'A', '5',
    ];
    let mut rng: u64 = 0xdecafbad;
    let mut next = |below: usize| {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (rng >> 33) as usize % below
    };
    for round in 0..2 {
        let mut session = Session::made(rich);
        let mut agent = Story::open(&session.path).unwrap();
        let mut proposer = session.agent("claude-code");
        for step in 0..1000 {
            let roll = next(100);
            if roll < 2 {
                let sizes = [(1, 1), (5, 3), (12, 4), (20, 5), (33, 9), (80, 24), (120, 40)];
                let (width, height) = sizes[next(sizes.len())];
                session.terminal.backend_mut().resize(width, height);
            } else if roll < 4 {
                let world = agent.world().unwrap();
                let all: Vec<Id> = world
                    .all()
                    .iter()
                    .filter(|object| world.kind(&object.kind).is_some_and(|kind| !kind.single))
                    .map(|object| object.id.clone())
                    .collect();
                if !all.is_empty() {
                    let _ = agent.delete_object(&all[next(all.len())]);
                }
            } else if roll < 5 {
                let _ = agent.undo();
            } else if roll < 7 {
                let world = proposer.world().unwrap();
                let names: Vec<String> = world
                    .all()
                    .iter()
                    .map(|object| world.name(&object.id).to_string())
                    .collect();
                let name = names[next(names.len())].clone();
                let asked = match next(3) {
                    0 => add("character", &format!("Walker {step}")),
                    1 => set(&name, "warmth", &next(11).to_string()),
                    _ => Asked::Delete {
                        object: Target::Named(name),
                    },
                };
                let _ = proposer.propose(&[asked]);
            } else if roll < 8 {
                session.app.look_for_outside_changes();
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
                panic!("round {round} step {step}: {panic:?}");
            }
        }
        agent.close().unwrap();
        proposer.close().unwrap();
    }
}

/// An agent writing directly while the author is a step back sets the
/// undone change aside on a branch of its own. The author is told, as
/// for a change of their own, or redo would seem to have lost it. (D-033)
#[test]
fn an_agents_write_that_starts_a_branch_is_announced() {
    let mut session = wide_with_two_objects();
    session.keys(&format!(":direct on {}\n", story_name(&session)));
    session.keys("u");
    let mut agent = session.agent("claude-code");
    agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap();
    agent.close().unwrap();
    assert!(session.app.look_for_outside_changes());
    assert!(
        session
            .status()
            .contains("another program's change started a new branch · the change is kept · g- reaches them"),
        "{}",
        session.status()
    );
}

// ---- review of M2: defects found, each shown by a test that fails ----

/// Two scenes tell one event, one from each side. `s` on the second marks
/// it final; the view is rebuilt after the change and must leave the cursor
/// on that scene, so a second `s` takes it out of final again and leaves
/// the first scene alone. (TEXT-001)
#[test]
fn review_a_change_in_draft_keeps_the_cursor_on_its_scene_not_another_telling_the_same_event() {
    let mut session = Session::made(|story| {
        let fall = story.add_event_near(None, true, "The stair gives way").unwrap();
        let scene = kind(story, "scene");
        let tells = field(story, "scene", "tells");
        for name in ["Mira sees it", "Oswin sees it"] {
            let made = story.add_object(&scene, name).unwrap();
            story
                .set_value(&made, &tells, Side::Both, Some(Value::Text(fall.0.clone())))
                .unwrap();
            story.save_prose(&made, &format!("{name}."), AUTHOR, "").unwrap();
        }
    });
    session.keys("gtgtjjj");
    assert!(session.line("2 Oswin sees it").contains("edited"));
    session.keys("s");
    assert!(session.line("2 Oswin sees it").contains("final"));
    session.keys("s");
    let screen = session.screen().join("\n");
    assert!(!session.line("2 Oswin sees it").contains("final"), "{screen}");
    assert!(!session.line("1 Mira sees it").contains("final"), "{screen}");
}

/// `:find` into prose brings the paragraph that holds the phrase into view
/// however the reading pane happens to wrap it. At 80 columns the pane is
/// about 32 wide, so this phrase cannot sit on one line of it.
#[test]
fn review_find_brings_a_phrase_into_view_when_the_pane_wraps_it() {
    let mut session = Session::made(|story| {
        let flood = story.add_event_near(None, true, "The quay floods").unwrap();
        let mut long = String::new();
        for n in 0..40 {
            long.push_str(&format!("Paragraph {n} of the flood, which goes on.\n\n"));
        }
        long.push_str("At last the whole town went down to the water to watch the ship come in.\n");
        story.save_prose(&flood, &long, AUTHOR, "").unwrap();
    });
    session.keys(":find the whole town went down to the water\n");
    assert!(session.shows("in 1 scene"), "{:#?}", session.screen());
    session.keys("\n");
    assert_eq!(session.app.view(), View::Draft);
    let screen = session.screen().join("\n");
    assert!(screen.contains("watch the ship"), "{screen}");
    assert!(!screen.contains("Paragraph 0 "), "{screen}");
}

/// `:checks` lists every finding about the book, the plan's first, and
/// Enter goes to one: a draft's into the scene's prose, at the words it
/// found; the plan's to the record it goes against. In Draft, Enter on a
/// scene's findings lists just those. (CHECK-004)
#[test]
fn checks_lists_every_finding_and_enter_goes_to_it() {
    let mut session = Session::made(|story| {
        let scene = kind(story, "scene");
        story.add_object(&scene, "An empty room").unwrap();
        let flood = story.add_event_near(None, true, "The quay floods").unwrap();
        // Long, so the reader must move to show what was found.
        let mut long = String::new();
        for n in 0..40 {
            long.push_str(&format!("Paragraph {n} of the flood.\n\n"));
        }
        long.push_str("At last Hollis Vane went down to the water.\n");
        story.save_prose(&flood, &long, AUTHOR, "").unwrap();
    });
    session.keys(":checks\n");
    let listed: Vec<String> = session
        .boxed("3 findings · 1 of 2 scenes drafted · Enter goes to one")
        .iter()
        .map(|line| line.trim().to_string())
        .collect();
    assert_eq!(
        listed,
        [
            // Cut to fit the box.
            "the plan · scene with no event: The scene \"An empty room\" tells no event, s…",
            "1 The quay floods · name not in the story: \"Hollis\" is not a name the story…",
            "1 The quay floods · name not in the story: \"Vane\" is not a name the story h…",
            "",
            "j k move · Enter choose · Esc leave",
        ],
        "{}",
        session.screen().join("\n")
    );

    // The plan's: the record it goes against, to put right there, with the
    // finding whole on the message line.
    session.keys("\n");
    assert_eq!(session.app.view(), View::World);
    assert!(session.shows("An empty room · scene"));
    assert!(
        session
            .status()
            .starts_with("scene with no event: The scene \"An empty room\""),
        "{}",
        session.status()
    );

    // A draft's: the scene read in Draft, at the words it found.
    session.keys(":checks\nj\n");
    assert_eq!(session.app.view(), View::Draft);
    assert!(session.shows("Hollis Vane went down"));
    assert!(!session.shows("Paragraph 0 "));
    assert!(session.status().starts_with("name not in the story: \"Hollis\""));

    // From the scene's own findings: just those, and Enter goes as well.
    session.keys("gg");
    assert!(session.shows("Paragraph 0 "));
    session.keys("x");
    assert!(session.shows("2 findings · Enter goes to one"));
    assert!(session.shows("j k scroll · Enter go to one · x the prose"));
    session.keys("\n");
    assert!(session.shows("2 findings · Enter goes to one"));
    session.keys("j\n");
    assert!(session.shows("Hollis Vane went down"));
    assert!(!session.shows("Paragraph 0 "));
    assert!(session.status().starts_with("name not in the story: \"Vane\""));

    let mut empty = Session::made(|_| {});
    empty.keys(":checks\n");
    assert_eq!(empty.status(), "the checks find nothing · 0 of 0 scenes drafted");
}

/// `:authorship` shows who wrote the book; `:authorship scene` the scene
/// under the cursor in Draft, or one by its name. (SAFE-009)
#[test]
fn authorship_shows_who_wrote_the_book_and_each_scene() {
    let mut session = Session::made(|story| {
        let stair = story.add_event_near(None, true, "The stair gives way").unwrap();
        story
            .save_prose(&stair, "The stair gave way under Pell.", AUTHOR, "")
            .unwrap();
    });
    // The lines inside a box, less the column left clear at its edge.
    let inside = |lines: Vec<String>| -> Vec<String> {
        lines
            .iter()
            .map(|line| line.strip_prefix(' ').unwrap_or(line).to_string())
            .collect()
    };
    session.keys(
        ":authorship
",
    );
    let shown = inside(session.boxed("who wrote the book"));
    assert_eq!(
        shown[0],
        "Who wrote \"tides\"",
        "{}",
        shown.join(
            "
"
        )
    );
    assert!(shown.contains(&"The book as it stands has 1 scene and 6 words.".to_string()));
    assert!(
        shown
            .iter()
            .any(|line| line.starts_with("  the author  ") && line.ends_with("100%"))
    );

    session.keys(
        ":authorship scene
",
    );
    assert_eq!(
        session.status(),
        "put the cursor on a scene in Draft, or say :authorship scene NAME"
    );
    session.keys(
        ":authorship scene the stair gives way
",
    );
    let shown = inside(session.boxed("who wrote the scene"));
    assert_eq!(shown[0], "Who wrote \"The stair gives way\"");
    assert!(
        shown.contains(&"  6 words: the author 100%".to_string()),
        "{}",
        shown.join(
            "
"
        )
    );

    session.keys(
        "3gtjj:authorship scene
",
    );
    let shown = inside(session.boxed("who wrote the scene"));
    assert_eq!(shown[0], "Who wrote \"The stair gives way\"");
    session.keys(
        ":authorship chapter One
",
    );
    assert_eq!(
        session.status(),
        ":authorship for the book, or :authorship scene [NAME] for one scene"
    );
}

// ---- review of M3: defects found, each shown by a test that fails ----

/// Ctrl-c stops a run at work whatever else is open, since it is what
/// stops the spending. Here the author has typed `:checks` while a run
/// works and presses Enter, then Ctrl-c; the loop was busy, so the two
/// arrive in one read. The keys after an Enter are set aside as a paste's
/// would be, and the Ctrl-c with them. (SAFE-005)
#[test]
fn review_ctrl_c_that_comes_with_an_enter_still_stops_the_run() {
    let standin = Standin::start(vec![answer(&["The stair gave way."], "stop")]);
    let mut session = with_a_model(&standin);
    session.keys("gtgtjjry");
    let work = run_asked_for(&mut session);
    session.keys(":checks");
    session.app.on_input(&[
        Event::Key(key('\n')),
        Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
    ]);
    assert!(work.stop.pulled(), "the run goes on: {}", session.status());
}

/// Enter on a finding goes to the scene it was found in, even when another
/// program (an agent, FILE-005) has put an event before that scene while
/// the list was open. The list keeps each finding's place in reading order,
/// not its scene. (CHECK-004)
#[test]
fn review_enter_on_a_finding_goes_to_its_scene_after_the_book_changes_under_the_list() {
    let mut session = Session::made(|story| {
        let flood = story.add_event_near(None, true, "The quay floods").unwrap();
        story
            .save_prose(&flood, "At last Hollis Vane went down to the water.", AUTHOR, "")
            .unwrap();
    });
    session.keys(":checks\n");
    assert!(session.shows("1 The quay floods · name not in the story"));
    let mut other = Story::open(&session.path).unwrap();
    let flood = other.world().unwrap().called("The quay floods")[0].clone();
    other.add_event_near(Some(&flood), false, "The storm breaks").unwrap();
    other.close().unwrap();

    session.keys("\n");
    assert_eq!(session.app.view(), View::Draft);
    let screen = session.screen().join("\n");
    assert!(screen.contains("Hollis Vane went down"), "{screen}");
}

/// The plan says how much text goes before anything is sent (SAFE-015). A
/// revision sends the scene as it stands along with its brief, so turning
/// a step from draft to revise must count that text too.
#[test]
fn review_the_plan_counts_the_scene_a_revision_sends() {
    let standin = Standin::start(vec![answer(&[""], "stop")]);
    let long: String = (0..60)
        .map(|n| format!("Paragraph {n}: the water rose along the quay and over the old stones, and nobody came.\n\n"))
        .collect();
    let mut session = Session::made(|story| {
        let fall = story.add_event_near(None, true, "The stair gives way").unwrap();
        story.save_prose(&fall, &long, AUTHOR, "").unwrap();
        story.add_event_near(None, true, "Mira climbs out").unwrap();
    });
    let ini = format!(
        "[local]\napi = compatible\nmodel = llama3.3\nurl = {}/v1\n",
        standin.url
    );
    session.app.using_models(config::models(&config::parse(&ini)).unwrap());
    session.keys("gtgtjj");
    assert!(session.line("1 The stair gives way").contains("1 The stair gives way"));
    // Revise it rather than draft it again, and leave out its readings.
    session.keys("rl");
    assert!(
        session.shows("1  revise   \"The stair gives way\""),
        "{:#?}",
        session.screen()
    );
    session.keys("ec");
    let said = session.line("Sends ");
    let planned: usize = said
        .split("Sends ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .map(|number| number.replace(',', ""))
        .and_then(|number| number.parse().ok())
        .unwrap_or_else(|| panic!("no count of characters in {said:?}"));

    session.keys("y");
    let work = run_asked_for(&mut session);
    do_work(&mut session, &work);
    let body = standin.requests()[0].json();
    let sent: usize = body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| message["content"].as_str().unwrap_or("").chars().count())
        .sum();
    assert!(
        sent <= planned + planned / 10,
        "the plan said {planned} characters go; the request held {sent}"
    );
}

/// What stops a run from starting is about the steps that would meet it.
/// The model set up for checks has no key; `c` leaves out every check, so
/// no step left uses that model, and the run can start. (GEN-013)
#[test]
fn review_leaving_out_the_steps_a_problem_is_about_lets_the_run_start() {
    let standin = Standin::start(vec![answer(&["The stair gave way."], "stop")]);
    let mut session = with_a_model(&standin);
    let ini = format!(
        "[local]\napi = compatible\nmodel = llama3.3\nurl = {0}/v1\n\n\
         [checker]\napi = compatible\nmodel = small\nurl = {0}/v1\nkey_env = STORYPNT_REVIEW_NO_SUCH_KEY\nfor = check\n",
        standin.url
    );
    session.app.using_models(config::models(&config::parse(&ini)).unwrap());
    session.keys("gtgtjjr");
    assert!(
        session.shows("Cannot start: checker: no key"),
        "{:#?}",
        session.screen()
    );
    session.keys("c");
    assert!(!session.shows("with checker"), "{:#?}", session.screen());
    session.keys("y");
    let screen = session.screen().join("\n");
    assert!(
        matches!(session.app.take_request(), Some(Request::Work(_))),
        "{}\n{screen}",
        session.status()
    );
}

/// The story bans "couldn't help but", and the draft writes it with a
/// curly apostrophe, as a model does: the check finds it, and Enter on the
/// finding must bring it into view, as it does a name. (CHECK-004)
#[test]
fn review_enter_on_a_banned_phrase_goes_to_it_whichever_apostrophe_the_draft_uses() {
    let mut session = Session::made(|story| {
        let world = story.world().unwrap();
        let me = world.story().unwrap().id.clone();
        let kind = world.kind_of(&me).unwrap().id.clone();
        let banned = world.field_by_key(&kind, "banned").unwrap().id.clone();
        story.set_text(&me, &banned, Side::Both, "couldn't help but").unwrap();
        let flood = story.add_event_near(None, true, "The quay floods").unwrap();
        let mut long = String::new();
        for n in 0..40 {
            long.push_str(&format!("Paragraph {n} of the flood.\n\n"));
        }
        long.push_str("At last she couldn’t help but laugh at the water.\n");
        story.save_prose(&flood, &long, AUTHOR, "").unwrap();
    });
    session.keys(":checks\n");
    assert!(session.shows("banned phrase"), "{:#?}", session.screen());
    session.keys("\n");
    assert_eq!(session.app.view(), View::Draft);
    // The pane is narrow: the line breaks after the phrase.
    let screen = session.screen().join("\n");
    assert!(screen.contains("couldn’t help but"), "{screen}");
    assert!(!screen.contains("Paragraph 0 "), "{screen}");
}

/// One run is worked by one storypnt. While another storypnt (`storypnt
/// write` in another terminal) is at work on run 1, `r` then `y` in the
/// Run view sets a second worker to the same steps: the scene goes to the
/// model twice at once, and is paid for twice. (GEN-005, SAFE-004)
#[test]
fn review_r_does_not_carry_on_a_run_another_storypnt_is_at_work_on() {
    let standin = Standin::start(vec![Reply::Stream(vec![Piece::Silent])]);
    let mut session = with_a_model(&standin);
    let ini = format!(
        "[local]\napi = compatible\nmodel = llama3.3\nurl = {}/v1\n",
        standin.url
    );
    let models = config::models(&config::parse(&ini)).unwrap();
    let calls = |n: usize| {
        let started = Instant::now();
        while standin.requests().len() < n && started.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(10));
        }
        standin.requests().len()
    };
    // The other storypnt starts run 1 and is at its first step.
    let mut other = Story::open(&session.path).unwrap();
    let plan = harness::plan(&mut other, harness::Scope::Book, &models, None).unwrap();
    let run = harness::start(&mut other, &plan).unwrap();
    other.close().unwrap();
    let theirs = storypnt::provider::Stop::new();
    let (path, held) = (session.path.clone(), theirs.clone());
    let worker = thread::spawn(move || harness::work(&path, run, &models, &held, Duration::from_secs(5), &mut |_| {}));
    assert_eq!(calls(1), 1);

    session.keys("gtgtgt");
    assert_eq!(session.app.view(), View::Run);
    session.keys("r");
    let screen = session.screen().join("\n");
    session.keys("y");
    let made = match session.app.take_request() {
        Some(Request::Work(work)) => {
            let ours = work.stop.clone();
            let second = thread::spawn(move || {
                harness::work(
                    &work.path,
                    work.run,
                    &work.models,
                    &work.stop,
                    Duration::from_secs(5),
                    &mut |_| {},
                )
            });
            let made = calls(2);
            ours.pull();
            let _ = second.join();
            made
        }
        _ => 1,
    };
    theirs.pull();
    let _ = worker.join();
    let drafted = standin
        .requests()
        .iter()
        .filter(|seen| seen.body.contains("The stair gives way"))
        .count();
    assert_eq!(
        made, 1,
        "{made} calls at once, {drafted} for \"The stair gives way\"\n{screen}"
    );
}

/// The author leaves "Mira climbs out" out of the run, then presses `m` to
/// use the other model. The scene stays out: `y` must run what the author
/// chose, not the plan as it first stood. (GEN-013, SAFE-015)
#[test]
fn review_m_keeps_the_steps_the_author_left_out() {
    let standin = Standin::start(vec![answer(&["The stair gave way."], "stop")]);
    let mut session = with_a_model(&standin);
    let ini = format!(
        "[local]\napi = compatible\nmodel = llama3.3\nurl = {0}/v1\n\n\
         [other]\napi = compatible\nmodel = qwen3\nurl = {0}/v1\n",
        standin.url
    );
    session.app.using_models(config::models(&config::parse(&ini)).unwrap());
    session.keys("gtgtr");
    session.keys("jjj ");
    assert!(
        session.shows("4  leave    \"Mira climbs out\""),
        "{:#?}",
        session.screen()
    );
    session.keys("m");
    assert!(session.shows("with other"), "{:#?}", session.screen());
    assert!(
        session.shows("4  leave    \"Mira climbs out\""),
        "{:#?}",
        session.screen()
    );
}

// ---- talks with a model (GEN-008, SAFE-015, SAFE-005) ----

/// The turn of a talk the app asked the main loop to set to work.
fn talk_asked_for(session: &mut Session) -> TalkWork {
    match session.app.take_request() {
        Some(Request::Talk(work)) => *work,
        _ => panic!("no turn of a talk was set to work"),
    }
}

/// The lines of the box that offers a talk.
fn offered(session: &mut Session) -> Vec<String> {
    let lines = session.boxed("talk about the story?");
    lines.iter().map(|line| line.trim().to_string()).collect()
}

/// Take `work`'s turn here, as the main loop's thread would, and hand the
/// app all it heard, then its end.
fn take_turn(session: &mut Session, work: TalkWork) {
    let mut said = work.said;
    let mut heard = Vec::new();
    let ended = talk::take_turn(&work.turn, &mut said, Duration::from_secs(5), &mut |told| {
        heard.push(told)
    });
    for told in heard {
        session.app.on_heard(told);
    }
    session.app.talk_over(work.turn.run, said, ended);
}

#[test]
fn t_offers_a_talk_and_only_a_y_pressed_by_itself_begins_it() {
    let standin = Standin::start(vec![
        asks_for("show", json!({"object": "The stair gives way"})),
        answer(&["Mira falls ", "six floors."], "stop"),
    ]);
    let mut session = with_a_model(&standin);
    session.keys("gtgtgt");
    assert_eq!(session.app.view(), View::Run);

    // t: what a talk sends and may cost, open over the screen. Nothing has
    // gone anywhere.
    session.keys("t");
    let offer = offered(&mut session);
    assert!(offer[0].starts_with("With local: llama3.3"), "{offer:#?}");
    assert!(offer.contains(&"It runs on this machine: nothing you say leaves it.".to_string()));
    assert!(offer.contains(&"What the model asks to change waits in Review.".to_string()));
    session.keys("\x1b");
    assert_eq!(session.status(), "no talk begun: nothing was sent");

    // A y that arrives with other keys is pasted text, not an answer.
    session.keys("t");
    session.burst("yes");
    assert_eq!(
        session.status(),
        "only a y pressed by itself begins a talk; ignored the 2 keys that came with y"
    );
    assert!(session.app.take_request().is_none());

    // y: the talk begins, as a run of its own, and asks what to say.
    session.keys("y");
    assert!(session.shows("say to local:"), "{:#?}", session.screen());
    assert!(session.line("1  talk with").contains("open"));
    assert!(standin.requests().is_empty());
    session.keys("What happens on the stair?\n");
    let work = talk_asked_for(&mut session);
    assert_eq!(work.turn.words, "What happens on the stair?");
    assert!(session.shows("talk with local · answering"));
    assert_eq!(session.right(), "talk 1");
    session.keys("t");
    assert_eq!(session.status(), "local is answering: Ctrl-c stops it");

    // The answer, under the talk's steps, with the tool the model used.
    take_turn(&mut session, work);
    assert_eq!(session.status(), "answered · t says more · T reads the whole talk");
    assert_eq!(standin.requests().len(), 2);
    for shown in [
        "you: What happens on the stair?",
        "· show The stair gives way",
        "Mira falls six floors.",
    ] {
        assert!(session.shows(shown), "{shown}: {:#?}", session.screen());
    }
    assert!(session.lists("used show"));
    assert!(session.lists("answered"));

    // T: the whole talk, to read back.
    session.keys("T");
    let read = session.boxed("talk 1 with local");
    assert!(
        read.iter().any(|line| line.contains("Mira falls six floors.")),
        "{read:#?}"
    );
    session.keys("\x1b");

    // t again says more in the same talk.
    session.keys("t");
    assert!(session.shows("say to local:"));
}

#[test]
fn ctrl_c_stops_the_model_answering_in_a_talk() {
    let standin = Standin::start(vec![Reply::Stream(vec![Piece::Silent])]);
    let mut session = with_a_model(&standin);
    session.keys("gtgtgtty");
    session.keys("Hello?\n");
    let work = talk_asked_for(&mut session);
    let stop = work.turn.stop.clone();
    session.ctrl('c');
    assert_eq!(session.status(), "stopping run 1: the call in flight ends now");
    assert!(stop.pulled());
    take_turn(&mut session, work);
    assert_eq!(session.status(), "talk 1 stopped: you stopped it");
    assert!(session.shows("(stopped: you stopped it)"), "{:#?}", session.screen());
    // The talk is still open: what was said stays said.
    session.keys("t");
    assert!(session.shows("say to local:"));
}

#[test]
fn an_agent_program_is_not_talked_with_in_the_run_view() {
    let standin = Standin::start(Vec::new());
    let mut session = with_a_model(&standin);
    let ini = "[sub]\napi = agent\ncommand = claude-agent-acp\n";
    session.app.using_models(config::models(&config::parse(ini)).unwrap());
    session.keys("gtgtgtt");
    assert!(session.status().contains("storypnt mcp"), "{}", session.status());
    assert!(!session.shows("talk about the story?"));
    session.keys(":talk sub\n");
    assert!(
        session.status().starts_with("sub is an agent program"),
        "{}",
        session.status()
    );
}

#[test]
fn talk_names_the_model_and_the_limit() {
    let standin = Standin::start(Vec::new());
    let mut session = with_a_model(&standin);
    let ini = format!(
        "[local]\napi = compatible\nmodel = llama3.3\nurl = {0}/v1\n\n[far]\napi = compatible\nmodel = qwen3\nurl = https://models.example.com/v1\nprice_in = 1\nprice_out = 2\n",
        standin.url
    );
    session.app.using_models(config::models(&config::parse(&ini)).unwrap());
    session.keys(":talk far $5\n");
    let offer = offered(&mut session);
    assert!(offer[0].starts_with("With far: qwen3"), "{offer:#?}");
    assert!(
        offer.contains(&"The talk stops at 1,000,000 tokens or $5.00, whichever comes first.".to_string()),
        "{offer:#?}"
    );
    // m: the next model that can be given tools.
    session.keys("m");
    assert!(offered(&mut session)[0].starts_with("With local: llama3.3"));
    session.keys("\x1b");
    session.keys(":talk far $five\n");
    assert_eq!(
        session.status(),
        "$five is not an amount of dollars: :talk MODEL $2 holds a talk to $2"
    );
    session.keys(":talk nobody\n");
    assert_eq!(session.status(), "providers.ini sets up no model called nobody");
    assert!(standin.requests().is_empty());
}

/// An upgraded story says where its old copy was kept, and a colors.ini
/// that cannot be used does not hide that: the calls are the ones the
/// terminal view makes on opening, in its order. (FILE-003, LOOK-005)
#[test]
fn an_upgrade_notice_stays_beside_a_colours_warning() {
    let folder = Folder::new();
    let path = folder.file("carried.storypnt");
    std::fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/format-3.storypnt"),
        &path,
    )
    .unwrap();
    let story = Story::open(&path).unwrap();
    let mut app = App::new(story, "carried".to_string(), Theme::catppuccin_mocha()).unwrap();
    let problem = theme::parse_colors("theme = dracula\n").unwrap_err();
    app.warn(format!("colors.ini: {problem}; the default colours are used"));
    let mut terminal = Terminal::new(TestBackend::new(400, 24)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    let bottom: String = (0..buffer.area.width)
        .map(|x| buffer[(x, buffer.area.height - 1)].symbol().to_string())
        .collect();
    assert!(
        bottom.contains("carried.format-3.storypnt"),
        "the bottom line: {}",
        bottom.trim()
    );
    assert!(bottom.contains("dracula"), "the bottom line: {}", bottom.trim());
}

/// The colors.ini message names the first thing wrong in the file, by
/// its line, whatever kind of wrong it is. (LOOK-005)
#[test]
fn the_colours_message_names_the_first_thing_wrong_by_its_line() {
    let problem = theme::parse_colors("accent #8aadf4\ntheme = dracula\n").unwrap_err();
    assert!(
        problem.starts_with("line 1:") && problem.contains("accent #8aadf4"),
        "{problem}"
    );
    let problem = theme::parse_colors("theme = dracula\naccent #8aadf4\n").unwrap_err();
    assert!(
        problem.starts_with("line 1:") && problem.contains("dracula"),
        "{problem}"
    );
}

/// An empty NO_COLOR leaves colour on, as no-color.org has it and the
/// install and colour pages say. (LOOK-005)
#[test]
fn an_empty_no_color_leaves_colour_on() {
    let depth = theme::detect_depth(&|name| (name == "NO_COLOR").then(String::new));
    assert_ne!(depth, ColorDepth::None);
    let depth = theme::detect_depth(&|name| (name == "NO_COLOR").then(|| "1".to_string()));
    assert_eq!(depth, ColorDepth::None);
}

/// Another program asks the running view, through `storypnt send`, to show
/// a scene, plan its draft, and list its checks; each is done as the
/// author's own keys in Draft would do it, and a draft waits for the yes.
/// (EDIT-008)
#[test]
fn storypnt_send_shows_a_scene_plans_its_draft_and_lists_its_checks() {
    use storypnt::send::{self, Asked};
    let standin = Standin::start(Vec::new());
    let mut session = with_a_model(&standin);
    let run = session.folder.file("run");
    session.app.receiving(&run, &session.path.clone());

    // Sent from another thread, as `send` is from another process; the
    // view takes requests as its loop turns.
    let ask = |session: &mut Session, asked: Asked| -> Result<String, String> {
        let run = run.clone();
        let sender = thread::spawn(move || send::send_in(&run, &asked, None));
        while !sender.is_finished() {
            session.app.serve_sent();
            thread::sleep(Duration::from_millis(20));
        }
        sender.join().unwrap()
    };

    let shown = ask(&mut session, Asked::Show("Mira climbs out".to_string()));
    assert_eq!(shown.as_deref(), Ok("showing Mira climbs out"));
    assert_eq!(session.app.view(), View::Draft);

    let unknown = ask(&mut session, Asked::Check("Nobody".to_string()));
    assert_eq!(unknown, Err("nothing in the story is called Nobody".to_string()));

    let planned = ask(&mut session, Asked::Draft("The stair gives way".to_string())).unwrap();
    assert!(planned.contains("waits for your yes"), "{planned}");
    assert!(session.shows("draft    \"The stair gives way\" with local"));
    // Nothing was sent to the model: the plan waits.
    assert!(standin.requests().iter().all(|seen| seen.method != "POST"));
    session.keys("\x1b");

    let checked = ask(&mut session, Asked::Check("The stair gives way".to_string()));
    assert!(checked.is_ok(), "{checked:?}");
}

/// `:beats NAME` adds a template's events and shows them in Plot; an
/// unknown name lists the templates; `u` takes the beats back at once.
/// (PLOT-010)
#[test]
fn beats_adds_a_templates_events_and_u_takes_them_back() {
    let mut session = Session::new();
    session.keys(":beats\n");
    assert!(
        session.status().contains("three-act, five-act, mystery, romance"),
        "{}",
        session.status()
    );
    session.keys(":beats sonnet\n");
    assert!(session.status().starts_with("there is no beat template called sonnet"));
    session.keys(":beats romance\n");
    assert_eq!(session.app.view(), View::Plot);
    assert!(
        session.status().starts_with("added 8 romance beats"),
        "{}",
        session.status()
    );
    assert!(session.lists("The meeting"));
    session.keys("u");
    assert!(!session.lists("The meeting"));
}

/// The book is written away from the loop: the view answers keys while it
/// is set out, a second export waits for the first, and Ctrl-c before it
/// is written leaves no file and no draft. (PERF-002)
#[test]
fn export_works_aside_and_ctrl_c_stops_it_before_anything_is_written() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = Story::create(&path).unwrap();
    let event = story.add_event_near(None, true, "The stair gives way").unwrap();
    story.save_prose(&event, "The stair gave way.", AUTHOR, "").unwrap();
    let mut session = Session::start(story, "tides", path, (240, 24), folder);

    session.keys(":export html\n");
    session.keys("j");
    session.keys(":export html\n");
    assert_eq!(session.status(), "the book is being written already: Ctrl-c stops it");
    session.ctrl('c');
    assert_eq!(session.status(), "stopping: the book will not be written");
    assert!(!session.app.quit);
    session.export_done();
    assert_eq!(
        session.status(),
        "stopped: the book was not written, and no draft was made"
    );
    assert!(!session.folder.file("tides-draft-1.html").exists());
    session.keys(":drafts\n");
    assert!(!session.shows("exported as HTML"));
    session.keys("\x1b");

    // Once it has ended, another may begin.
    session.keys(":export html\n");
    session.export_done();
    assert!(
        session.folder.file("tides-draft-1.html").exists(),
        "{}",
        session.status()
    );
}

/// Draft is shown at once after a change, its stale marks kept where a
/// scene is at the same version, and measured afresh away from the loop;
/// a measurement overtaken by a newer change is passed by. (PERF-002)
#[test]
fn draft_is_measured_against_the_briefs_aside_and_only_the_newest_counts() {
    let mut session = Session::made(|story| {
        let world = story.world().unwrap();
        let character = world.kind_by_key("character").unwrap().id.clone();
        let event = world.kind_by_key("event").unwrap().id.clone();
        let who = world.field_by_key(&event, "who").unwrap().id.clone();
        let want = world.field_by_key(&character, "want").unwrap().id.clone();
        let mira = story.add_object(&character, "Mira Castellan").unwrap();
        let fall = story.add_event_near(None, true, "The stair gives way").unwrap();
        story.set_text(&fall, &who, Side::Both, "Mira Castellan").unwrap();
        story
            .save_prose(&fall, "The stair gave way under her.", AUTHOR, "")
            .unwrap();
        story.set_text(&mira, &want, Side::Both, "to keep the light").unwrap();
    });
    session.keys("gtgtjj");
    assert!(session.line("1 The stair gives way").contains("STALE"));

    // Undo makes it fresh, but until it is measured the mark it had stays.
    session.app.on_input(&[Event::Key(key('u'))]);
    let older = session.app.take_measure().expect("Draft asks to be measured");
    assert!(session.app.take_measure().is_none());
    session.terminal.draw(|frame| session.app.draw(frame)).unwrap();
    let fresh = older.work();
    // Redo makes it stale again before that measurement comes back.
    session.ctrl('r');
    session.app.measured(older.n, fresh);
    assert!(session.line("1 The stair gives way").contains("STALE"));
    session.keys("u");
    assert!(session.line("1 The stair gives way").contains("edited"));
}

/// A report on the whole book is worked out away from the loop: the view
/// says it is reading, and opens the report when it comes back. (PERF-002)
#[test]
fn authorship_is_worked_out_aside_and_opens_when_it_comes_back() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = Story::create(&path).unwrap();
    let event = story.add_event_near(None, true, "The stair gives way").unwrap();
    story.save_prose(&event, "The stair gave way.", AUTHOR, "").unwrap();
    let mut session = Session::start(story, "tides", path, (240, 24), folder);
    for c in ":authorship\n".chars() {
        session.app.on_input(&[Event::Key(key(c))]);
    }
    let reading = session.app.take_reading().expect("a report to work out aside");
    assert_eq!(session.status(), "reading the book…");
    assert!(!session.shows("who wrote the book"));
    session.app.read_over(reading.work());
    assert!(session.shows("who wrote the book"), "{:#?}", session.screen());
}

/// The name a person types to grant a power for the session's story.
fn story_name(session: &Session) -> String {
    session.path.file_stem().unwrap().to_string_lossy().into_owned()
}

/// Tab, and Shift-Tab, go to the other pane in every view, as across the
/// family's viewers: in the Plot, to the impacts and back. (NAV-008,
/// convention 11.4)
#[test]
fn tab_moves_between_the_panes_in_the_plot_as_everywhere() {
    let mut session = Session::made(|story| {
        story.add_event_near(None, true, "The party on the quay").unwrap();
    });
    session.keys("gt\t");
    assert_eq!(session.status(), "no impacts yet: a adds one");
    session.keys("\t");
    assert!(session.status().contains("w column"), "{}", session.status());
    session.keys("i");
    assert_eq!(session.status(), "no impacts yet: a adds one");
    // 0 is a motion, to the first column, never the start of a count.
    session.keys("i0");
    let first = session.status();
    session.keys("w");
    assert_ne!(session.status(), first);
    session.keys("0");
    assert_eq!(session.status(), first);
}

/// A grade a model gives with its reading, asked or not, is shown on no
/// surface: not in what the tools answer over MCP when a caller gives the
/// reading back, nor in what `check` gives, nor in the viewer's checks.
/// The command line and the file are held in tests/run.rs. (CHECK-006)
#[test]
fn a_models_grade_is_shown_neither_over_mcp_nor_in_the_viewer() {
    let mut session = Session::made(|story| {
        let fall = story.add_event_near(None, true, "The stair gives way").unwrap();
        story
            .save_prose(&fall, "The stair gave way under her.", AUTHOR, "")
            .unwrap();
    });
    let scene = {
        let mut story = Story::open(&session.path).unwrap();
        let world = story.world().unwrap();
        storypnt::plot::telling(&world)[0].clone()
    };
    let mut agent = session.agent("claude-code");
    let run = |agent: &mut Agent, tool: &str, args: serde_json::Value| -> String {
        let answer = storypnt::toolbox::run(agent, tool, &args).unwrap();
        answer
            .map(|answer| format!("{} {}", answer.json, answer.text))
            .unwrap_or_else(|why| why)
    };
    let prepared = storypnt::toolbox::run(
        &mut agent,
        "check_scene",
        &json!({ "scene": scene.as_str(), "model": "caller" }),
    )
    .unwrap()
    .unwrap();
    let mut said = run(
        &mut agent,
        "submit_task",
        json!({ "scene": scene.as_str(), "task": "check_scene", "revision": prepared.json["revision"],
                "model": "qwen3",
                "result": { "violence": 0, "sex": 0, "against": [],
                            "score": "8.5/10", "grade": "B-plus", "rating": "four stars", "quality": "strong" } }),
    );
    // A reading given back with a grade is refused whole, by the field's
    // name and none of its values; a model on a profile has its grade
    // dropped instead, which tests/run.rs holds.
    assert!(said.contains("has no field"), "{said}");
    said.push_str(&run(&mut agent, "check", json!({ "scene": scene.as_str() })));
    said.push_str(&run(&mut agent, "check", json!({})));
    agent.close().unwrap();
    session.keys(":checks\n");
    said.push_str(&session.screen().join("\n"));
    session.keys("\u{1b}gtgtjx");
    said.push_str(&session.screen().join("\n"));
    for grade in ["8.5/10", "B-plus", "four stars", "strong"] {
        assert!(!said.contains(grade), "{grade} shown:\n{said}");
    }
}

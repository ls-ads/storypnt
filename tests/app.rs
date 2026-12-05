//! The terminal view, driven one key at a time against a screen held in
//! memory, so the checks cover what an author would press and see.

mod common;

use std::path::PathBuf;

use common::Folder;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::CellWidth;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Color;
use rusqlite::Connection;
use storypnt::tools::Story;
use storypnt::tui::App;
use storypnt::tui::theme::Theme;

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

    fn start(story: Story, title: &str, path: PathBuf, size: (u16, u16), folder: Folder) -> Session {
        let app = App::new(story, title.to_string(), Theme::catppuccin_mocha()).unwrap();
        let terminal = Terminal::new(TestBackend::new(size.0, size.1)).unwrap();
        Session {
            app,
            terminal,
            path,
            size,
            folder,
        }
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

    fn press(&mut self, code: KeyCode, modifiers: KeyModifiers) {
        self.app.on_key(KeyEvent::new(code, modifiers));
    }

    /// Type `text`, one key per character. `\n` is Enter, `\t` is Tab and
    /// `\x1b` is Esc. A capital letter arrives with Shift, as from a keyboard.
    fn keys(&mut self, text: &str) {
        for c in text.chars() {
            self.app.on_key(key(c));
        }
    }

    /// The keys of `text` all arriving at once, as a paste does from a
    /// terminal that does not mark pastes.
    fn burst(&mut self, text: &str) {
        let events: Vec<Event> = text.chars().map(|c| Event::Key(key(c))).collect();
        self.app.on_input(&events);
    }

    /// `text` pasted into a terminal that marks pastes.
    fn paste(&mut self, text: &str) {
        self.app.on_input(&[Event::Paste(text.to_string())]);
    }

    fn ctrl(&mut self, c: char) {
        self.press(KeyCode::Char(c), KeyModifiers::CONTROL);
    }

    fn alt(&mut self, c: char) {
        self.press(KeyCode::Char(c), KeyModifiers::ALT);
    }

    /// Draw, and give back the screen as lines of text.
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
                // A character two columns wide owns the cell after it too.
                x += symbol.cell_width().max(1);
            }
            lines.push(line);
        }
        lines
    }

    /// Everything but the bottom line: the top line and the two panes.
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

    /// The one line of the panes that contains `needle`.
    fn line(&mut self, needle: &str) -> String {
        let panes = self.panes();
        let all = panes.join("\n");
        let mut found = panes.iter().filter(|line| line.contains(needle));
        let line = found
            .next()
            .unwrap_or_else(|| panic!("no line shows {needle:?}:\n{all}"));
        assert!(found.next().is_none(), "more than one line shows {needle:?}:\n{all}");
        line.clone()
    }

    /// The bottom line: the hint, the latest message, or the prompt.
    fn status(&mut self) -> String {
        self.screen().last().unwrap().trim().to_string()
    }

    /// Add a character and a place, leaving the cursor on the place.
    fn with_two_objects() -> Session {
        let mut session = Session::new();
        session.keys("aMira Castellan\n");
        session.keys("ja");
        session.keys("The Salt Stair\n");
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
        c if c.is_uppercase() || c == '?' => KeyEvent::new(KeyCode::Char(c), KeyModifiers::SHIFT),
        c => KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE),
    }
}

// ---- first sight ----

#[test]
fn a_new_story_shows_its_kinds_and_says_how_to_begin() {
    let mut session = Session::new();
    let screen = session.screen();
    assert!(screen[0].contains("1 World"));
    assert!(screen[0].trim_end().ends_with("tides"));
    assert!(session.line("Characters").contains(" 0 "));
    assert!(session.line("Places").contains(" 0 "));
    assert!(session.shows("Press a to add"));
    assert_eq!(session.status(), "a add a character · Enter fold · j k move · ? keys");
}

// ---- the first session, start to finish ----

#[test]
fn an_author_fills_a_story_quits_reopens_and_undoes() {
    let mut session = Session::new();

    // A character, then a place.
    session.keys("a");
    assert_eq!(session.status(), "new character:");
    session.keys("Mira Castellan\n");
    assert_eq!(session.status(), "added character Mira Castellan");
    assert!(session.shows("Mira Castellan · character"));
    session.keys("ja");
    assert_eq!(session.status(), "new place:");
    session.keys("The Salt Stair\n");
    assert!(session.shows("The Salt Stair · place"));
    assert!(session.line("Characters").contains(" 1 "));

    // Back to the character, and into her sheet.
    session.keys("ggj\n");
    assert!(session.status().starts_with("name: what the story calls them"));

    // A line.
    session.keys("6G");
    assert!(session.status().starts_with("want: "));
    session.keys("\nto find her brother\n");
    assert!(session.line("want").contains("to find her brother"));

    // A dial, by count and by single steps.
    session.keys("12G");
    assert!(session.status().starts_with("agency: "));
    session.keys("7l");
    assert!(session.line("agency").contains("███████░░░   7  makes things happen"));
    session.keys("h");
    assert!(session.line("agency").contains("██████░░░░   6  acts when pushed"));

    // A choice.
    session.keys("2G\n");
    assert!(session.shows("protagonist"));
    assert!(session.shows("(not set)"));
    session.keys("j\n");
    assert!(session.line("role").contains("protagonist"));

    // Quit. There is nothing to save.
    session.keys("q");
    assert!(session.app.quit);

    // Start again on the same file: everything is as it was left.
    let mut session = session.reopen();
    assert!(session.shows("Mira Castellan"));
    assert!(session.shows("The Salt Stair"));
    session.keys("j");
    assert!(session.line("want").contains("to find her brother"));
    assert!(session.line("agency").contains("6  acts when pushed"));
    assert!(session.line("role").contains("protagonist"));

    // Undo walks back through the last session's changes, newest first.
    session.keys("u");
    assert_eq!(session.status(), "undone: role on Mira Castellan");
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

    // All the way back, the story is empty again, and says when it is.
    session.keys("9u");
    assert!(!session.lists("Mira Castellan"));
    assert!(!session.lists("The Salt Stair"));
    session.keys("u");
    assert_eq!(session.status(), "nothing to undo");
}

// ---- moving (NAV-002) ----

#[test]
fn vim_motions_move_the_cursor_in_the_list() {
    let mut session = Session::with_two_objects();
    session.keys("gg");
    assert!(session.status().starts_with("a add a character"));
    session.keys("G");
    assert!(session.shows("The Salt Stair · place"));
    session.keys("k");
    assert!(session.status().starts_with("a add a place"));
    session.keys("2k");
    assert!(session.status().starts_with("a add a character"));
    session.keys("2G");
    assert!(session.shows("Mira Castellan · character"));
    session.keys("3j");
    assert!(session.shows("The Salt Stair · place"));
    session.ctrl('u');
    assert!(session.status().starts_with("a add a character"));
    session.ctrl('d');
    assert!(session.shows("The Salt Stair · place"));
    // The arrow keys work as j and k do.
    session.press(KeyCode::Up, KeyModifiers::NONE);
    assert!(session.status().starts_with("a add a place"));
}

#[test]
fn a_kind_folds_and_unfolds() {
    let mut session = Session::with_two_objects();
    session.keys("gg");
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
    session.keys("\t");
    assert_eq!(
        session.status(),
        "move to an object first: its sheet opens on the right"
    );
    // Keys still go to the list.
    session.keys("j");
    assert!(session.status().starts_with("a add a place"));
}

#[test]
fn the_sheet_moves_by_field_with_the_same_motions() {
    let mut session = Session::with_two_objects();
    session.keys("\t");
    session.keys("G");
    assert!(session.status().starts_with("strangeness: "));
    session.keys("gg");
    assert!(session.status().starts_with("name: "));
    session.keys("2j");
    assert!(session.status().starts_with("mood: "));
    session.keys("k");
    assert!(session.status().starts_with("sort: "));
}

#[test]
fn a_half_typed_command_shows_and_esc_drops_it() {
    let mut session = Session::with_two_objects();
    session.keys("12");
    assert!(session.status().ends_with("12"));
    session.keys("\x1b");
    assert!(!session.status().ends_with("12"));
    session.keys("d");
    assert!(session.status().ends_with("d"));
    // Any key but the second d cancels the delete.
    session.keys("j");
    assert!(session.shows("The Salt Stair"));
    session.keys("u");
    assert_eq!(session.status(), "undone: add place The Salt Stair");
}

#[test]
fn a_count_before_gg_goes_to_that_line() {
    let mut session = Session::with_two_objects();
    session.keys("4g");
    assert!(session.status().ends_with("4g"));
    session.keys("g");
    assert!(session.shows("The Salt Stair · place"));
    session.keys("2gg");
    assert!(session.shows("Mira Castellan · character"));
    // In the sheet, a count counts fields.
    session.keys("\t12gg");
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
    session.keys("a");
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
    session.burst("ggj\t2G\nj\nq");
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
    assert!(session.status().starts_with("age: "));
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
    session.keys("\t2j\ngrey, and listening\n\t");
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
fn dd_on_a_kind_deletes_nothing() {
    let mut session = Session::with_two_objects();
    session.keys("ggdd");
    assert_eq!(session.status(), "move to an object to delete it");
    assert!(session.lists("Mira Castellan"));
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
    // The list on the left shows the new name too.
    let shown = session
        .panes()
        .iter()
        .filter(|line| line.contains("The Salt Long Stair"))
        .count();
    assert_eq!(shown, 2);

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
    assert_eq!(session.status(), "the name cannot be empty");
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
fn the_picker_opens_on_what_is_held_and_can_clear_it() {
    let mut session = Session::with_two_objects();
    session.keys("ggj\tj\n");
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
    session.keys("ggj\t6G\nto be believed\n\tG");
    assert!(session.shows("The Salt Stair · place"));
    session.keys("u");
    assert_eq!(session.status(), "undone: want on Mira Castellan");
    assert!(session.shows("Mira Castellan · character"));
    // The sheet's cursor is on the field that changed.
    session.keys("\t");
    assert!(session.status().starts_with("want: "));
}

#[test]
fn redo_is_out_of_reach_once_something_else_has_changed() {
    let mut session = Session::with_two_objects();
    session.keys("u");
    assert!(!session.lists("The Salt Stair"));
    session.keys("aThe Glass Yard\n");
    session.ctrl('r');
    assert_eq!(session.status(), "nothing to redo");
    assert!(!session.lists("The Salt Stair"));
    assert!(session.lists("The Glass Yard"));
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
        "?",
        "q ",
    ] {
        assert!(session.shows(key), "the list's help does not show {key}");
    }
    assert!(session.shows("add one of the kind under the cursor"));
    assert!(session.shows("Any key closes this."));
    session.keys("j");
    assert!(!session.shows("Any key closes this."));
    // The key that closed the help did nothing else.
    assert!(session.shows("The Salt Stair · place"));

    session.keys("\t?");
    assert!(session.shows("turn a dial up, down"));
    assert!(session.shows("Any key closes this."));
    assert!(!session.shows("add one of the kind"));
}

#[test]
fn only_q_quits_and_ctrl_c_says_so() {
    let mut session = Session::with_two_objects();
    session.ctrl('c');
    assert_eq!(session.status(), "press q to quit");
    assert!(!session.app.quit);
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
    session.keys(&format!("a{long}\n"));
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
        session.keys("a");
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
    session.keys("a");
    session.paste("Nell 👨‍👩‍👧");
    session.press(KeyCode::Backspace, KeyModifiers::NONE);
    assert_eq!(session.status(), "new character: Nell");
}

#[test]
fn an_object_with_no_name_and_a_choice_no_longer_offered_still_show() {
    let mut session = Session::with_two_objects();
    session.keys("ggj\t2G\nj\n");
    assert!(session.line("role").contains("protagonist"));

    // Places lose their name field, and roles lose protagonist. storypnt
    // itself does neither yet, but the file allows both.
    let mut session = session.reopen_after(|file| {
        file.execute_batch(
            "UPDATE field SET is_name = 0
             WHERE key = 'name' AND kind_id = (SELECT id FROM kind WHERE key = 'place');
             DELETE FROM choice WHERE label = 'protagonist';",
        )
        .unwrap();
    });
    assert!(session.lists("(no name)"));
    session.keys("j");
    assert!(session.line("role").contains("(not one of the choices)"));
}

#[test]
fn every_field_of_a_character_fits_on_an_80_by_24_terminal() {
    let mut session = Session::with_two_objects();
    session.keys("ggj");
    for label in ["name", "role", "want", "fear", "arc", "agency", "humour"] {
        assert!(session.shows(label), "{label} is off the screen");
    }
}

#[test]
fn a_sheet_taller_than_the_pane_scrolls_to_keep_the_cursor_in_view() {
    let mut session = Session::sized(80, 12);
    session.keys("aMira Castellan\n\t");
    assert!(!session.shows("humour"));
    session.keys("G");
    assert!(session.shows("humour"));
    assert!(!session.shows("pronouns"));
    session.keys("gg");
    assert!(session.shows("pronouns"));
}

#[test]
fn no_terminal_size_makes_it_fall_over() {
    for (width, height) in [(1, 1), (3, 2), (10, 3), (20, 5), (40, 10), (200, 60)] {
        let mut session = Session::sized(width, height);
        session.keys("aMira Castellan\n\tG7l?");
        session.screen();
        session.keys("j2G\n");
        session.screen();
        session.keys("\x1b\n");
        session.screen();
    }
}

//! The World view: what each key does.
//!
//! `App` holds no story data of its own beyond what is on screen. Every
//! change is a call on `Story`, after which the screen is read afresh, so
//! what the author sees is always what the file holds. (WORLD-006)
//!
//! How it looks is in `draw`.

mod draw;

use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind};

use super::chord::Chord;
use super::line::Line;
use super::sheet::SheetPane;
use super::text;
use super::theme::Theme;
use super::tree::{Group, Row, Tree};
use crate::history::Receipt;
use crate::model::{Id, Kind, Shape, Value};
use crate::tools::Story;

/// Shown by `?` while the list on the left has focus. Kept in step with
/// `on_key` by hand: a key added there is added here. (NAV-005)
const HELP_TREE: &str = "\
The list on the left: every kind of thing, and the things themselves.

  j  k             down, up            (5j moves five lines)
  gg  G            first line, last    (12G or 12gg: line 12)
  Ctrl-d  Ctrl-u   half a page down, up
  l  h             open a kind, or step into it; step out, or fold it
  Enter            fold or unfold a kind; on an object, go to its sheet
  Tab              the other pane      (also Ctrl-w h and Ctrl-w l)
  a                add one of the kind under the cursor
  dd               delete the object under the cursor
  u  Ctrl-r        undo, redo          (earlier sessions too)
  ?                this list
  q                quit; every change is already saved

Any key closes this.";

/// Shown by `?` while the sheet on the right has focus.
const HELP_SHEET: &str = "\
The sheet on the right: the object's fields, one to a line.

  j  k             down, up            (5j moves five fields)
  gg  G            first field, last
  Ctrl-d  Ctrl-u   half a page down, up
  l  h             turn a dial up, down  (5l turns it up five)
  Enter  e         edit: type a line or a number, or pick from a list
  Tab              the other pane      (also Ctrl-w h and Ctrl-w l)
  u  Ctrl-r        undo, redo          (earlier sessions too)
  ?                this list
  q                quit; every change is already saved

Any key closes this.";

/// The most digits a count may have. Five is already more lines than fit.
const COUNT_DIGITS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Focus {
    Tree,
    Sheet,
}

/// The first key of a two-key command, waiting for the second.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pending {
    /// `g`, waiting for the second `g`, with the count typed before it: the
    /// 12 of `12gg`.
    G(Option<usize>),
    /// `d`, waiting for the second `d`.
    D,
    /// `Ctrl-w`, waiting for a direction.
    Window,
}

/// What the one-line prompt is collecting text for.
enum Goal {
    /// The name of a new object of this kind.
    Add(Kind),
    /// A new value for one field of one object.
    Set { object: Id, field: Id },
}

struct Prompt {
    label: String,
    line: Line,
    goal: Goal,
}

/// The list a choice field is picked from.
struct Picker {
    title: String,
    object: Id,
    field: Id,
    /// Each option's id and label. The first is always "not set".
    options: Vec<(Option<Id>, String)>,
    cursor: usize,
}

pub struct App {
    story: Story,
    /// The story's name, shown at the top right.
    title: String,
    theme: Theme,
    tree: Tree,
    sheet: SheetPane,
    focus: Focus,
    prompt: Option<Prompt>,
    picker: Option<Picker>,
    help: bool,
    /// The latest thing to tell the author, and whether it is an error.
    message: Option<(String, bool)>,
    /// Digits typed so far for a count, as in `5j`.
    count: String,
    pending: Option<Pending>,
    /// Set when Enter closes the prompt or the picker, so that `on_input`
    /// can set aside whatever arrived together with that Enter.
    answered: bool,
    pub quit: bool,
}

impl App {
    pub fn new(story: Story, title: String, theme: Theme) -> Result<App, String> {
        let mut app = App {
            story,
            title,
            theme,
            tree: Tree::new(Vec::new()),
            sheet: SheetPane::default(),
            focus: Focus::Tree,
            prompt: None,
            picker: None,
            help: false,
            message: None,
            count: String::new(),
            pending: None,
            answered: false,
            quit: false,
        };
        app.reload()?;
        Ok(app)
    }

    /// Hand the story back so the caller can close it.
    pub fn into_story(self) -> Story {
        self.story
    }

    // ---- keeping the screen in step with the story ----

    /// Read the lists and the selected sheet again from the story.
    fn reload(&mut self) -> Result<(), String> {
        let mut groups = Vec::new();
        for kind in self.story.kinds()? {
            let entries = self.story.entries(&kind.id)?;
            groups.push(Group { kind, entries });
        }
        self.tree.load(groups);
        self.show_selected()
    }

    /// Show the sheet of whatever the cursor in the tree is on.
    fn show_selected(&mut self) -> Result<(), String> {
        let sheet = match self.tree.object() {
            Some(entry) => self.story.sheet(&entry.id)?,
            None => None,
        };
        self.sheet.load(sheet);
        // A sheet with nothing on it cannot hold the focus.
        if self.sheet.sheet().is_none() {
            self.focus = Focus::Tree;
        }
        Ok(())
    }

    fn say(&mut self, message: impl Into<String>) {
        self.message = Some((message.into(), false));
    }

    /// Show an error on the status line. Nothing here is worth stopping for:
    /// a refused change leaves the story exactly as it was.
    fn check(&mut self, result: Result<(), String>) {
        if let Err(error) = result {
            self.message = Some((error, true));
        }
    }

    // ---- input ----

    /// Act on input that arrived together, in order.
    ///
    /// A terminal that does not mark pastes (Windows, and a few others)
    /// delivers a paste as keys, all at once, and a line break in it as
    /// Enter. So once Enter has closed the prompt or the picker, whatever
    /// came with it is set aside rather than run as commands. A person does
    /// not type faster than the screen answers, so nothing typed is lost.
    pub fn on_input(&mut self, events: &[Event]) {
        for (at, event) in events.iter().enumerate() {
            self.answered = false;
            match event {
                Event::Key(key) if key.kind != KeyEventKind::Release => self.on_key(*key),
                Event::Paste(pasted) => self.on_paste(pasted),
                // A resize needs nothing beyond the redraw that follows.
                _ => {}
            }
            if self.quit {
                return;
            }
            let rest = events[at + 1..].iter().filter(|event| is_input(event)).count();
            if self.answered && rest > 0 {
                self.note_ignored(rest);
                return;
            }
        }
    }

    /// Text pasted into a terminal that marks pastes, as most do outside
    /// Windows. It goes into an open prompt as typed text, on one line.
    /// Anywhere else it is not read at all: as keys, it would run as commands.
    fn on_paste(&mut self, pasted: &str) {
        self.message = None;
        self.count.clear();
        self.pending = None;
        self.help = false;
        match &mut self.prompt {
            Some(prompt) => prompt.line.insert(&text::one_line(pasted)),
            None => self.say("a paste goes only into a prompt: press a, or Enter on a field, first"),
        }
    }

    /// Add to the message that `count` keys that arrived with Enter were
    /// not acted on.
    fn note_ignored(&mut self, count: usize) {
        let keys = if count == 1 {
            "the key".to_string()
        } else {
            format!("the {count} keys")
        };
        let note = format!("ignored {keys} that came with Enter");
        self.message = Some(match self.message.take() {
            Some((said, error)) => (format!("{said}; {note}"), error),
            None => (note, false),
        });
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        self.message = None;
        if self.prompt.is_some() {
            return self.on_prompt_key(key);
        }
        if self.picker.is_some() {
            return self.on_picker_key(key);
        }
        if self.help {
            self.help = false;
            return;
        }

        let chord = Chord::of(key.modifiers);
        let pending = self.pending.take();

        // Digits build a count. A leading 0 is not a count.
        if let (KeyCode::Char(c), Chord::Plain, None) = (key.code, chord, pending)
            && c.is_ascii_digit()
            && (c != '0' || !self.count.is_empty())
        {
            if self.count.len() < COUNT_DIGITS {
                self.count.push(c);
            }
            return;
        }
        let count: Option<usize> = self.count.parse().ok();
        self.count.clear();
        let times = count.unwrap_or(1) as isize;

        // The second key of a two-key command. Any other key drops it.
        match pending {
            Some(Pending::G(line)) => {
                if (key.code, chord) == (KeyCode::Char('g'), Chord::Plain) {
                    self.go_to(line.map_or(0, |line| line.saturating_sub(1)));
                }
                return;
            }
            Some(Pending::D) => {
                if (key.code, chord) == (KeyCode::Char('d'), Chord::Plain) {
                    self.delete_selected();
                }
                return;
            }
            Some(Pending::Window) => {
                match key.code {
                    KeyCode::Char('h') | KeyCode::Left => self.focus = Focus::Tree,
                    KeyCode::Char('l') | KeyCode::Right => self.focus_sheet(),
                    KeyCode::Char('w') => self.switch_focus(),
                    _ => {}
                }
                return;
            }
            None => {}
        }

        match (key.code, chord) {
            (KeyCode::Char('q'), Chord::Plain) => self.quit = true,
            (KeyCode::Char('c'), Chord::Ctrl) => self.say("press q to quit"),
            (KeyCode::Char('?'), Chord::Plain) => self.help = true,
            (KeyCode::Tab | KeyCode::BackTab, _) => self.switch_focus(),
            (KeyCode::Char('w'), Chord::Ctrl) => self.pending = Some(Pending::Window),
            (KeyCode::Char('j'), Chord::Plain) | (KeyCode::Down, _) => self.move_by(times),
            (KeyCode::Char('k'), Chord::Plain) | (KeyCode::Up, _) => self.move_by(-times),
            (KeyCode::Char('d'), Chord::Ctrl) => self.move_by(self.half_page() * times),
            (KeyCode::Char('u'), Chord::Ctrl) => self.move_by(-self.half_page() * times),
            (KeyCode::Char('g'), Chord::Plain) => self.pending = Some(Pending::G(count)),
            (KeyCode::Char('G'), Chord::Plain) => self.go_to(count.map_or(usize::MAX, |line| line.saturating_sub(1))),
            (KeyCode::Char('u'), Chord::Plain) => self.walk_history(times, false),
            (KeyCode::Char('r'), Chord::Ctrl) => self.walk_history(times, true),
            // Esc drops a half-typed count or command, which has happened above.
            (KeyCode::Esc, _) => {}
            // The panes act on plain keys only. Ctrl-l, which many people
            // press to redraw a terminal, must not turn a dial.
            (code, Chord::Plain) => match self.focus {
                Focus::Tree => self.on_tree_key(code),
                Focus::Sheet => self.on_sheet_key(code, times),
            },
            _ => {}
        }
    }

    fn on_tree_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('l') | KeyCode::Right => {
                self.tree.open();
                let shown = self.show_selected();
                self.check(shown);
            }
            KeyCode::Char('h') | KeyCode::Left => {
                self.tree.close();
                let shown = self.show_selected();
                self.check(shown);
            }
            KeyCode::Enter => match self.tree.row() {
                Some(Row::Kind(_)) => self.tree.toggle(),
                Some(Row::Object(..)) => self.focus_sheet(),
                None => {}
            },
            KeyCode::Char('a') => self.start_add(),
            KeyCode::Char('d') => self.pending = Some(Pending::D),
            _ => {}
        }
    }

    fn on_sheet_key(&mut self, code: KeyCode, times: isize) {
        match code {
            KeyCode::Char('l') | KeyCode::Right => self.turn_dial(times),
            KeyCode::Char('h') | KeyCode::Left => self.turn_dial(-times),
            KeyCode::Enter | KeyCode::Char('e') => self.start_edit(),
            _ => {}
        }
    }

    fn on_prompt_key(&mut self, key: KeyEvent) {
        match (key.code, Chord::of(key.modifiers)) {
            (KeyCode::Enter, _) => self.finish_prompt(),
            (KeyCode::Esc, _) | (KeyCode::Char('c'), Chord::Ctrl) => self.prompt = None,
            _ => {
                if let Some(prompt) = &mut self.prompt {
                    prompt.line.on_key(key);
                }
            }
        }
    }

    fn on_picker_key(&mut self, key: KeyEvent) {
        let Some(picker) = &mut self.picker else { return };
        let last = picker.options.len().saturating_sub(1);
        match (key.code, Chord::of(key.modifiers)) {
            (KeyCode::Char('j'), Chord::Plain) | (KeyCode::Down, _) => picker.cursor = (picker.cursor + 1).min(last),
            (KeyCode::Char('k'), Chord::Plain) | (KeyCode::Up, _) => picker.cursor = picker.cursor.saturating_sub(1),
            (KeyCode::Char('g'), Chord::Plain) | (KeyCode::Home, _) => picker.cursor = 0,
            (KeyCode::Char('G'), Chord::Plain) | (KeyCode::End, _) => picker.cursor = last,
            (KeyCode::Enter, _) => self.finish_picker(),
            (KeyCode::Esc, _) | (KeyCode::Char('q'), Chord::Plain) | (KeyCode::Char('c'), Chord::Ctrl) => {
                self.picker = None;
            }
            _ => {}
        }
    }

    // ---- moving ----

    fn half_page(&self) -> isize {
        match self.focus {
            Focus::Tree => self.tree.half_page(),
            Focus::Sheet => self.sheet.half_page(),
        }
    }

    fn move_by(&mut self, delta: isize) {
        match self.focus {
            Focus::Tree => {
                self.tree.move_by(delta);
                let shown = self.show_selected();
                self.check(shown);
            }
            Focus::Sheet => self.sheet.move_by(delta),
        }
    }

    fn go_to(&mut self, index: usize) {
        match self.focus {
            Focus::Tree => {
                self.tree.go_to(index);
                let shown = self.show_selected();
                self.check(shown);
            }
            Focus::Sheet => self.sheet.go_to(index),
        }
    }

    fn switch_focus(&mut self) {
        match self.focus {
            Focus::Tree => self.focus_sheet(),
            Focus::Sheet => self.focus = Focus::Tree,
        }
    }

    fn focus_sheet(&mut self) {
        if self.sheet.sheet().is_some() {
            self.focus = Focus::Sheet;
        } else {
            self.say("move to an object first: its sheet opens on the right");
        }
    }

    // ---- changing the story ----

    fn start_add(&mut self) {
        let Some(kind) = self.tree.kind().cloned() else { return };
        self.prompt = Some(Prompt {
            label: format!("new {}: ", kind.label),
            line: Line::default(),
            goal: Goal::Add(kind),
        });
    }

    fn start_edit(&mut self) {
        let (Some(sheet), Some(row)) = (self.sheet.sheet(), self.sheet.row()) else {
            return;
        };
        let (object, field) = (sheet.object.clone(), row.field.id.clone());
        match &row.field.shape {
            Shape::Line => {
                self.prompt = Some(Prompt {
                    label: format!("{}: ", row.field.label),
                    line: Line::new(&row.text()),
                    goal: Goal::Set { object, field },
                });
            }
            Shape::Dial(dial) => {
                self.prompt = Some(Prompt {
                    label: format!("{} ({} to {}): ", row.field.label, dial.low, dial.high),
                    line: Line::new(&row.text()),
                    goal: Goal::Set { object, field },
                });
            }
            Shape::Choice(choices) => {
                let mut options = vec![(None, "(not set)".to_string())];
                options.extend(
                    choices
                        .iter()
                        .map(|choice| (Some(choice.id.clone()), choice.label.clone())),
                );
                let held = match &row.value {
                    Some(Value::Text(id)) => options
                        .iter()
                        .position(|(option, _)| option.as_ref().is_some_and(|o| o.0 == *id)),
                    _ => None,
                };
                self.picker = Some(Picker {
                    title: row.field.label.clone(),
                    object,
                    field,
                    options,
                    cursor: held.unwrap_or(0),
                });
            }
        }
    }

    fn finish_prompt(&mut self) {
        let Some(prompt) = self.prompt.take() else { return };
        self.answered = true;
        let typed = prompt.line.text();
        match prompt.goal {
            Goal::Add(kind) => match self.story.add_object(&kind.id, typed) {
                Ok(object) => {
                    let reloaded = self.reload();
                    self.check(reloaded);
                    self.tree.select(&object);
                    let shown = self.show_selected();
                    self.check(shown);
                    let name = self.sheet.sheet().map_or(String::new(), |sheet| sheet.name.clone());
                    self.say(format!("added {} {name}", kind.label));
                }
                Err(error) => self.message = Some((error, true)),
            },
            Goal::Set { object, field } => {
                let changed = self.story.set_text(&object, &field, typed);
                self.after_change(changed);
            }
        }
    }

    fn finish_picker(&mut self) {
        let Some(picker) = self.picker.take() else { return };
        self.answered = true;
        let Some((option, _)) = picker.options.get(picker.cursor) else {
            return;
        };
        let value = option.as_ref().map(|id| Value::Text(id.0.clone()));
        let changed = self.story.set_value(&picker.object, &picker.field, value);
        self.after_change(changed);
    }

    fn turn_dial(&mut self, steps: isize) {
        let (Some(sheet), Some(row)) = (self.sheet.sheet(), self.sheet.row()) else {
            return;
        };
        if !matches!(row.field.shape, Shape::Dial(_)) {
            let label = row.field.label.clone();
            self.say(format!("{label} is not a dial: press Enter to change it"));
            return;
        }
        let (object, field) = (sheet.object.clone(), row.field.id.clone());
        let changed = self.story.step_dial(&object, &field, steps as i64);
        self.after_change(changed);
    }

    /// Read the screen again after a change, or show why it was refused.
    fn after_change(&mut self, changed: Result<bool, String>) {
        match changed {
            Ok(true) => {
                let reloaded = self.reload();
                self.check(reloaded);
            }
            Ok(false) => {}
            Err(error) => self.message = Some((error, true)),
        }
    }

    fn delete_selected(&mut self) {
        let (Some(entry), Some(kind)) = (self.tree.object().cloned(), self.tree.kind().cloned()) else {
            self.say("move to an object to delete it");
            return;
        };
        match self.story.delete_object(&entry.id) {
            Ok(()) => {
                let reloaded = self.reload();
                self.check(reloaded);
                self.say(format!("deleted {} {} (u brings it back)", kind.label, entry.name));
            }
            Err(error) => self.message = Some((error, true)),
        }
    }

    /// Undo (`forwards` false) or redo `times` changes, then show the last
    /// one touched, so the author sees what moved.
    fn walk_history(&mut self, times: isize, forwards: bool) {
        let mut last: Option<Receipt> = None;
        let mut done = 0;
        for _ in 0..times.max(1) {
            let step = if forwards { self.story.redo() } else { self.story.undo() };
            match step {
                Ok(Some(receipt)) => {
                    last = Some(receipt);
                    done += 1;
                }
                Ok(None) => break,
                Err(error) => {
                    self.message = Some((error, true));
                    break;
                }
            }
        }
        let reloaded = self.reload();
        self.check(reloaded);

        let word = if forwards { "redone" } else { "undone" };
        let Some(receipt) = last else {
            if self.message.is_none() {
                self.say(format!("nothing to {}", if forwards { "redo" } else { "undo" }));
            }
            return;
        };
        if self.tree.select(&receipt.object) {
            let shown = self.show_selected();
            self.check(shown);
            if let Some(field) = &receipt.field {
                self.sheet.select(field);
            }
        }
        if self.message.is_none() {
            let text = text::clean(&receipt.text, 200);
            if done > 1 {
                self.say(format!("{word} {done} changes; the last was {text}"));
            } else {
                self.say(format!("{word}: {text}"));
            }
        }
    }
}

/// Whether `event` is something the author did: a key going down, or a
/// paste. Windows reports keys coming back up too, which count for nothing.
fn is_input(event: &Event) -> bool {
    match event {
        Event::Key(key) => key.kind != KeyEventKind::Release,
        Event::Paste(_) => true,
        _ => false,
    }
}

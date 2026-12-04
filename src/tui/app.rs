//! The World view: what each key does, and what is drawn.
//!
//! `App` holds no story data of its own beyond what is on screen. Every
//! change is a call on `Story`, after which the screen is read afresh, so
//! what the author sees is always what the file holds. (WORLD-006)

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::widgets::{Block, Clear, Paragraph};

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
  gg  G            first line, last    (12G goes to line 12)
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
    /// `g`, waiting for the second `g`.
    G,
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

    // ---- keys ----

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

        // AltGr arrives as Ctrl+Alt on Windows and types a character, so it
        // must not be read as a Ctrl command.
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT);
        let pending = self.pending.take();

        // Digits build a count. A leading 0 is not a count.
        if let (KeyCode::Char(c), false, None) = (key.code, ctrl, pending)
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

        match pending {
            Some(Pending::G) => {
                if key.code == KeyCode::Char('g') && !ctrl {
                    self.go_to(count.map_or(0, |line| line.saturating_sub(1)));
                }
                return;
            }
            Some(Pending::D) => {
                if key.code == KeyCode::Char('d') && !ctrl {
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

        match (key.code, ctrl) {
            (KeyCode::Char('q'), false) => self.quit = true,
            (KeyCode::Char('c'), true) => self.say("press q to quit"),
            (KeyCode::Char('?'), false) => self.help = true,
            (KeyCode::Tab | KeyCode::BackTab, _) => self.switch_focus(),
            (KeyCode::Char('w'), true) => self.pending = Some(Pending::Window),
            (KeyCode::Char('j'), false) | (KeyCode::Down, _) => self.move_by(times),
            (KeyCode::Char('k'), false) | (KeyCode::Up, _) => self.move_by(-times),
            (KeyCode::Char('d'), true) => self.move_by(self.half_page() * times),
            (KeyCode::Char('u'), true) => self.move_by(-self.half_page() * times),
            (KeyCode::Char('g'), false) => self.pending = Some(Pending::G),
            (KeyCode::Char('G'), false) => self.go_to(count.map_or(usize::MAX, |line| line.saturating_sub(1))),
            (KeyCode::Char('u'), false) => self.walk_history(times, false),
            (KeyCode::Char('r'), true) => self.walk_history(times, true),
            // Esc drops a half-typed count or command, which has happened above.
            (KeyCode::Esc, _) => {}
            _ => match self.focus {
                Focus::Tree => self.on_tree_key(key),
                Focus::Sheet => self.on_sheet_key(key, times),
            },
        }
    }

    fn on_tree_key(&mut self, key: KeyEvent) {
        match key.code {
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

    fn on_sheet_key(&mut self, key: KeyEvent, times: isize) {
        match key.code {
            KeyCode::Char('l') | KeyCode::Right => self.turn_dial(times),
            KeyCode::Char('h') | KeyCode::Left => self.turn_dial(-times),
            KeyCode::Enter | KeyCode::Char('e') => self.start_edit(),
            _ => {}
        }
    }

    fn on_prompt_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT);
        match (key.code, ctrl) {
            (KeyCode::Enter, _) => self.finish_prompt(),
            (KeyCode::Esc, _) | (KeyCode::Char('c'), true) => self.prompt = None,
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
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => picker.cursor = (picker.cursor + 1).min(last),
            KeyCode::Char('k') | KeyCode::Up => picker.cursor = picker.cursor.saturating_sub(1),
            KeyCode::Char('g') | KeyCode::Home => picker.cursor = 0,
            KeyCode::Char('G') | KeyCode::End => picker.cursor = last,
            KeyCode::Enter => self.finish_picker(),
            KeyCode::Esc | KeyCode::Char('q') => self.picker = None,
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
        let typed = prompt.line.text();
        match prompt.goal {
            Goal::Add(kind) => match self.story.add_object(&kind.id, &typed) {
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
                let changed = self.story.set_text(&object, &field, &typed);
                self.after_change(changed);
            }
        }
    }

    fn finish_picker(&mut self) {
        let Some(picker) = self.picker.take() else { return };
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

    // ---- drawing ----

    pub fn draw(&mut self, frame: &mut Frame) {
        let [top, panes, bottom] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(1), Constraint::Length(1)]).areas(frame.area());
        let tree_width = (panes.width / 3).clamp(22, 34).min(panes.width);
        let [tree_area, sheet_area] =
            Layout::horizontal([Constraint::Length(tree_width), Constraint::Min(1)]).areas(panes);

        self.draw_top(frame, top);

        let in_tree = self.focus == Focus::Tree;
        let inner = draw_frame(frame, tree_area, "world", in_tree, &self.theme);
        self.tree.draw(inner, frame.buffer_mut(), in_tree, &self.theme);

        let title = self.sheet.title();
        let inner = draw_frame(frame, sheet_area, &title, !in_tree, &self.theme);
        self.sheet.draw(inner, frame.buffer_mut(), !in_tree, &self.theme);

        if self.help {
            let content = if in_tree { HELP_TREE } else { HELP_SHEET };
            draw_overlay(frame, panes, "keys", content, &self.theme);
        }
        if let Some(picker) = &self.picker {
            draw_picker(frame, panes, picker, &self.theme);
        }
        match &self.prompt {
            Some(prompt) => draw_prompt(frame, bottom, prompt, &self.theme),
            None => self.draw_status(frame, bottom),
        }
    }

    /// The top line: which view this is, and which story.
    fn draw_top(&self, frame: &mut Frame, area: Rect) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let buf = frame.buffer_mut();
        let width = area.width as usize;
        let (x, _) = buf.set_stringn(area.x, area.y, " 1 World ", width, self.theme.badge(self.theme.mauve));
        let title = text::clean(&self.title, 200);
        let room = (area.right().saturating_sub(x) as usize).saturating_sub(2);
        let title = text::fit(&title, room);
        let title_width = text::width(&title) as u16;
        if title_width > 0 && room > 0 {
            let title_x = area.right() - 1 - title_width;
            buf.set_stringn(title_x, area.y, title, room, Style::new().fg(self.theme.subtext));
        }
    }

    /// The bottom line: the latest message, or a hint for what the cursor is
    /// on. Keys typed so far for a count or a two-key command show at the
    /// right, as vim shows them.
    fn draw_status(&self, frame: &mut Frame, area: Rect) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let typed = format!(
            "{}{}",
            self.count,
            match self.pending {
                Some(Pending::G) => "g",
                Some(Pending::D) => "d",
                Some(Pending::Window) => "^W",
                None => "",
            }
        );
        let typed_width = text::width(&typed) + 2;
        let room = (area.width as usize).saturating_sub(1 + typed_width);

        let (note, colour) = match &self.message {
            Some((message, true)) => (text::clean(message, 400), self.theme.red),
            Some((message, false)) => (text::clean(message, 400), self.theme.subtext),
            None => (self.hint(), self.theme.overlay),
        };
        let buf = frame.buffer_mut();
        buf.set_stringn(
            area.x + 1,
            area.y,
            text::fit(&note, room),
            room,
            Style::new().fg(colour),
        );
        if !typed.is_empty() && (area.width as usize) > typed_width {
            let x = area.right() - typed_width as u16 + 1;
            buf.set_stringn(x, area.y, typed, typed_width, Style::new().fg(self.theme.text));
        }
    }

    /// One line saying what the thing under the cursor is and which keys act
    /// on it, so the screen itself teaches the keys. (NAV-007)
    fn hint(&self) -> String {
        match self.focus {
            Focus::Tree => match self.tree.row() {
                Some(Row::Kind(_)) => {
                    let label = self.tree.kind().map_or("", |kind| kind.label.as_str());
                    format!("a add a {label} · Enter fold · j k move · ? keys")
                }
                Some(Row::Object(..)) => "Enter its sheet · a add · dd delete · u undo · ? keys".to_string(),
                None => "? keys".to_string(),
            },
            Focus::Sheet => match self.sheet.row() {
                Some(row) => {
                    let keys = match row.field.shape {
                        Shape::Line => "Enter edit",
                        Shape::Dial(_) => "h l change · Enter type a number",
                        Shape::Choice(_) => "Enter choose",
                    };
                    let about = if row.field.hint.is_empty() {
                        row.field.label.clone()
                    } else {
                        format!("{}: {}", row.field.label, row.field.hint)
                    };
                    format!("{} · {keys} · Tab list · ? keys", text::clean(&about, 200))
                }
                None => "? keys".to_string(),
            },
        }
    }
}

/// Draw a pane's border and title, and return the area inside it.
fn draw_frame(frame: &mut Frame, area: Rect, title: &str, focused: bool, theme: &Theme) -> Rect {
    let colour = if focused { theme.mauve } else { theme.surface2 };
    let room = (area.width as usize).saturating_sub(4);
    let block = Block::bordered()
        .title(format!(" {} ", text::fit(title, room)))
        .border_style(Style::new().fg(colour));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

/// Draw a box of text over the middle of `area`.
fn draw_overlay(frame: &mut Frame, area: Rect, title: &str, content: &str, theme: &Theme) {
    let lines = content.lines().count() as u16;
    let widest = content.lines().map(text::width).max().unwrap_or(0) as u16;
    let boxed = centred(area, widest + 4, lines + 2);
    if boxed.width == 0 || boxed.height == 0 {
        return;
    }
    let block = Block::bordered()
        .title(format!(" {title} "))
        .border_style(Style::new().fg(theme.mauve))
        .padding(ratatui::widgets::Padding::horizontal(1));
    let paragraph = Paragraph::new(content).style(Style::new().fg(theme.text)).block(block);
    frame.render_widget(Clear, boxed);
    frame.render_widget(paragraph, boxed);
}

/// Draw the list a choice is picked from, over the middle of `area`.
fn draw_picker(frame: &mut Frame, area: Rect, picker: &Picker, theme: &Theme) {
    let widest = picker
        .options
        .iter()
        .map(|(_, label)| text::width(label))
        .max()
        .unwrap_or(0);
    let footer = "j k move · Enter choose · Esc leave";
    let width = widest.max(text::width(footer)).max(text::width(&picker.title)) as u16 + 4;
    let boxed = centred(area, width, picker.options.len() as u16 + 4);
    if boxed.width < 3 || boxed.height < 3 {
        return;
    }
    let block = Block::bordered()
        .title(format!(" {} ", text::clean(&picker.title, 200)))
        .border_style(Style::new().fg(theme.mauve));
    let inner = block.inner(boxed);
    frame.render_widget(Clear, boxed);
    frame.render_widget(block, boxed);

    let buf = frame.buffer_mut();
    let room = inner.width.saturating_sub(2) as usize;
    // The last two lines inside the box are a gap and the footer.
    let rows = inner.height.saturating_sub(2) as usize;
    // Keep the cursor in view when the list is taller than the screen.
    let top = picker.cursor.saturating_sub(rows.saturating_sub(1));
    for (line, (option, label)) in picker.options.iter().enumerate().skip(top).take(rows) {
        let y = inner.y + (line - top) as u16;
        if line == picker.cursor {
            buf.set_style(Rect::new(inner.x, y, inner.width, 1), theme.cursor_style(true));
        }
        let colour = if option.is_some() { theme.text } else { theme.overlay };
        buf.set_stringn(
            inner.x + 1,
            y,
            text::fit(&text::clean(label, 200), room),
            room,
            Style::new().fg(colour),
        );
    }
    if inner.height >= 2 {
        let y = inner.bottom() - 1;
        buf.set_stringn(
            inner.x + 1,
            y,
            text::fit(footer, room),
            room,
            Style::new().fg(theme.overlay),
        );
    }
}

/// A box of the given size in the middle of `area`, shrunk to fit inside it.
fn centred(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

fn draw_prompt(frame: &mut Frame, area: Rect, prompt: &Prompt, theme: &Theme) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let width = area.width as usize;
    // On a narrow screen the label gives way so the typing stays visible.
    let label = text::fit(&prompt.label, width / 2);
    let label_width = text::width(&label);
    let (shown, cursor) = prompt.line.window(width.saturating_sub(1 + label_width));

    let buf = frame.buffer_mut();
    let (x, _) = buf.set_stringn(area.x + 1, area.y, label, width - 1, Style::new().fg(theme.mauve));
    let room = area.right().saturating_sub(x) as usize;
    buf.set_stringn(x, area.y, shown, room, Style::new().fg(theme.text));
    let cursor_x = x.saturating_add(cursor as u16).min(area.right().saturating_sub(1));
    frame.set_cursor_position((cursor_x, area.y));
}

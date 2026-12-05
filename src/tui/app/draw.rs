//! How the World view looks: the top line, the two panes, the line at the
//! bottom, and whatever is open over them.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::widgets::{Block, Clear, Padding, Paragraph};

use super::{App, Focus, HELP_SHEET, HELP_TREE, Pending, Picker, Prompt};
use crate::model::Shape;
use crate::tui::text;
use crate::tui::theme::Theme;
use crate::tui::tree::Row;

impl App {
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
            let title_x = area.right().saturating_sub(1).saturating_sub(title_width);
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
        let typed = match self.pending {
            Some(Pending::G(Some(line))) => format!("{line}g"),
            Some(Pending::G(None)) => "g".to_string(),
            Some(Pending::D) => "d".to_string(),
            Some(Pending::Window) => "^W".to_string(),
            None => self.count.clone(),
        };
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
        .padding(Padding::horizontal(1));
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

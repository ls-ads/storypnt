//! What opens over the middle of the screen: a box of text to read (the
//! keys, a list of differences), and a list to pick from (the options of a
//! choice, the objects a reference may point at, the branches of the
//! history).

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::widgets::{Block, Clear};

use super::text;
use super::theme::Theme;

/// A box of text, scrolled with `j` and `k` when it is taller than the
/// screen. Any other key closes it.
pub struct Overlay {
    pub title: String,
    pub lines: Vec<String>,
    pub top: usize,
    /// How many lines fitted when last drawn.
    height: usize,
}

impl Overlay {
    pub fn from_lines(title: impl Into<String>, lines: Vec<String>) -> Overlay {
        Overlay {
            title: title.into(),
            lines,
            top: 0,
            height: 0,
        }
    }

    /// Scroll by `delta` lines. Gives back false when there was nowhere to
    /// scroll, so the key can close the box instead.
    pub fn scroll(&mut self, delta: isize) -> bool {
        let last = self.lines.len().saturating_sub(self.height.max(1));
        if last == 0 {
            return false;
        }
        self.top = self.top.saturating_add_signed(delta).min(last);
        true
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect, theme: &Theme) {
        let widest = self.lines.iter().map(|line| text::width(line)).max().unwrap_or(0);
        let footer = if self.lines.len() + 2 > area.height as usize {
            "j k scroll · any other key closes this"
        } else {
            ""
        };
        let width = cells(widest.max(text::width(&self.title) + 2).max(text::width(footer))).saturating_add(4);
        let boxed = centred(area, width, cells(self.lines.len()).saturating_add(2));
        if boxed.width < 3 || boxed.height < 3 {
            return;
        }
        let inner = open_box(frame, boxed, &self.title, theme);
        let room = inner.width.saturating_sub(2) as usize;
        let mut rows = inner.height as usize;
        if !footer.is_empty() {
            rows = rows.saturating_sub(1);
        }
        self.height = rows;
        self.top = self.top.min(self.lines.len().saturating_sub(rows));
        let buf = frame.buffer_mut();
        for (at, line) in self.lines.iter().skip(self.top).take(rows).enumerate() {
            let shown = text::fit(&text::clean(line, 400), room);
            buf.set_stringn(
                inner.x + 1,
                inner.y + at as u16,
                shown,
                room,
                Style::new().fg(theme.text),
            );
        }
        if !footer.is_empty() && inner.height > 0 {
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
}

/// A count of columns or lines as the screen counts them, held at the
/// largest a screen can be rather than wrapped round past it.
fn cells(count: usize) -> u16 {
    u16::try_from(count).unwrap_or(u16::MAX)
}

/// One line of a picker: what it shows, and what picking it gives back.
/// `None` is the "not set" line, or a line that is only there to be read.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub label: String,
    pub value: Option<String>,
}

impl Pick {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Pick {
        Pick {
            label: label.into(),
            value: Some(value.into()),
        }
    }

    pub fn none(label: impl Into<String>) -> Pick {
        Pick {
            label: label.into(),
            value: None,
        }
    }
}

/// A list to pick one line from, or to tick several.
pub struct Picker {
    pub title: String,
    pub options: Vec<Pick>,
    pub cursor: usize,
    /// For a list of several (a refs field): which lines are ticked.
    pub ticks: Option<Vec<bool>>,
}

impl Picker {
    pub fn one(title: impl Into<String>, options: Vec<Pick>) -> Picker {
        Picker {
            title: title.into(),
            options,
            cursor: 0,
            ticks: None,
        }
    }

    /// A list where `Space` ticks lines and `Enter` takes every tick.
    pub fn several(title: impl Into<String>, options: Vec<Pick>, ticked: impl Fn(&Pick) -> bool) -> Picker {
        let ticks = options.iter().map(ticked).collect();
        Picker {
            title: title.into(),
            options,
            cursor: 0,
            ticks: Some(ticks),
        }
    }

    /// Put the cursor on the line giving `value`, if there is one.
    pub fn point_at(mut self, value: Option<&str>) -> Picker {
        if let Some(at) = self.options.iter().position(|pick| pick.value.as_deref() == value) {
            self.cursor = at;
        }
        self
    }

    pub fn move_by(&mut self, delta: isize) {
        let last = self.options.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    pub fn go_to(&mut self, index: usize) {
        self.cursor = index.min(self.options.len().saturating_sub(1));
    }

    /// Tick or untick the line under the cursor, in a list of several.
    pub fn tick(&mut self) {
        if let Some(ticks) = &mut self.ticks
            && let Some(tick) = ticks.get_mut(self.cursor)
        {
            *tick = !*tick;
        }
    }

    /// The line under the cursor.
    pub fn picked(&self) -> Option<&Pick> {
        self.options.get(self.cursor)
    }

    /// The values of the ticked lines, in the list's order.
    pub fn ticked(&self) -> Vec<String> {
        let Some(ticks) = &self.ticks else { return Vec::new() };
        self.options
            .iter()
            .zip(ticks)
            .filter(|(_, ticked)| **ticked)
            .filter_map(|(pick, _)| pick.value.clone())
            .collect()
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect, theme: &Theme) {
        let footer = if self.ticks.is_some() {
            "Space tick · Enter take · Esc leave"
        } else {
            "j k move · Enter choose · Esc leave"
        };
        let tick_width = if self.ticks.is_some() { 4 } else { 0 };
        let widest = self
            .options
            .iter()
            .map(|pick| text::width(&pick.label) + tick_width)
            .max()
            .unwrap_or(0);
        let width = cells(widest.max(text::width(footer)).max(text::width(&self.title) + 2)).saturating_add(4);
        let boxed = centred(area, width, cells(self.options.len()).saturating_add(4));
        if boxed.width < 3 || boxed.height < 3 {
            return;
        }
        let inner = open_box(frame, boxed, &self.title, theme);
        let buf = frame.buffer_mut();
        let room = inner.width.saturating_sub(2) as usize;
        // The last two lines inside the box are a gap and the footer.
        let rows = inner.height.saturating_sub(2) as usize;
        // Keep the cursor in view when the list is taller than the screen.
        let top = self.cursor.saturating_sub(rows.saturating_sub(1));
        for (line, pick) in self.options.iter().enumerate().skip(top).take(rows) {
            let y = inner.y + (line - top) as u16;
            if line == self.cursor {
                buf.set_style(Rect::new(inner.x, y, inner.width, 1), theme.cursor_style(true));
            }
            let mut shown = text::clean(&pick.label, 200);
            if let Some(ticks) = &self.ticks {
                let mark = if ticks.get(line).copied().unwrap_or(false) {
                    "[x] "
                } else {
                    "[ ] "
                };
                shown = format!("{mark}{shown}");
            }
            let colour = if pick.value.is_some() {
                theme.text
            } else {
                theme.overlay
            };
            buf.set_stringn(inner.x + 1, y, text::fit(&shown, room), room, Style::new().fg(colour));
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
}

/// Clear `area`, draw a border titled `title` round it, and give back the
/// area inside.
fn open_box(frame: &mut Frame, area: Rect, title: &str, theme: &Theme) -> Rect {
    let room = (area.width as usize).saturating_sub(4);
    let block = Block::bordered()
        .title(format!(" {} ", text::fit(&text::clean(title, 200), room)))
        .border_style(Style::new().fg(theme.mauve));
    let inner = block.inner(area);
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);
    inner
}

/// A box of the given size in the middle of `area`, shrunk to fit inside it.
pub fn centred(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

/// Draw a pane's border and title, and give back the area inside it.
pub fn pane(frame: &mut Frame, area: Rect, title: &str, focused: bool, theme: &Theme) -> Rect {
    let colour = if focused { theme.mauve } else { theme.surface2 };
    let room = (area.width as usize).saturating_sub(4);
    let block = Block::bordered()
        .title(format!(" {} ", text::fit(&text::clean(title, 200), room)))
        .border_style(Style::new().fg(colour));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

/// Whether `line` holds `pattern`, as `/` matches: ignoring case unless the
/// pattern has a capital letter in it, as vim's `smartcase` does.
pub fn matches(line: &str, pattern: &str) -> bool {
    if pattern.is_empty() {
        return false;
    }
    if pattern.chars().any(char::is_uppercase) {
        line.contains(pattern)
    } else {
        line.to_lowercase().contains(&pattern.to_lowercase())
    }
}

/// The next line after `from` (or before it, going backwards) that holds
/// `pattern`, going round past the end. `from` itself is looked at last.
pub fn next_match(lines: &[String], from: usize, pattern: &str, forwards: bool) -> Option<usize> {
    let count = lines.len();
    if count == 0 {
        return None;
    }
    (1..=count)
        .map(|step| {
            if forwards {
                (from + step) % count
            } else {
                (from + count * 2 - step) % count
            }
        })
        .find(|at| matches(&lines[*at], pattern))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_ignores_case_unless_it_has_a_capital() {
        assert!(matches("Ada Voss", "ada"));
        assert!(matches("Ada Voss", "Ada"));
        assert!(!matches("ada voss", "Ada"));
        assert!(!matches("anything", ""));
    }

    #[test]
    fn a_search_goes_round_the_end_and_finds_its_own_line_last() {
        let lines: Vec<String> = ["Ada", "Bram", "Ada again"].iter().map(|s| s.to_string()).collect();
        assert_eq!(next_match(&lines, 0, "ada", true), Some(2));
        assert_eq!(next_match(&lines, 2, "ada", true), Some(0));
        assert_eq!(next_match(&lines, 0, "ada", false), Some(2));
        assert_eq!(next_match(&lines, 1, "bram", true), Some(1));
        assert_eq!(next_match(&lines, 1, "nobody", true), None);
    }

    #[test]
    fn a_picker_gives_back_its_ticks_in_order() {
        let options = vec![Pick::new("Ada", "a"), Pick::new("Bram", "b"), Pick::new("Cass", "c")];
        let mut picker = Picker::several("who", options, |pick| pick.value.as_deref() == Some("c"));
        picker.tick();
        assert_eq!(picker.ticked(), vec!["a".to_string(), "c".to_string()]);
        let picker = Picker::one("who", vec![Pick::none("(not set)"), Pick::new("Ada", "a")]).point_at(Some("a"));
        assert_eq!(picker.cursor, 1);
    }
}

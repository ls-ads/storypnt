//! The right pane of the World view: one object's fields, one line each.
//!
//! Nothing here knows what a character or a place is. The rows are built
//! from whatever fields the kind declares, which is why one sheet and one set
//! of keys serve them all. (WORLD-005)

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use super::text;
use super::theme::Theme;
use crate::model::{Dial, Id, Shape, Sheet, SheetRow, Value};

/// How many cells a dial's bar is drawn with.
const BAR: usize = 10;
/// Shown where a field has never been set.
const UNSET: &str = "—";

#[derive(Default)]
pub struct SheetPane {
    sheet: Option<Sheet>,
    /// Which field the cursor is on.
    cursor: usize,
    /// The first line drawn, when the sheet is taller than the pane.
    top: usize,
    /// How many lines fitted when last drawn.
    height: usize,
}

impl SheetPane {
    /// Show `sheet`. The cursor keeps its field while the object is the same
    /// one, and starts at the top for a different object.
    pub fn load(&mut self, sheet: Option<Sheet>) {
        let same_object = match (&self.sheet, &sheet) {
            (Some(old), Some(new)) => old.object == new.object,
            _ => false,
        };
        if !same_object {
            self.cursor = 0;
            self.top = 0;
        }
        self.sheet = sheet;
        let last = self
            .sheet
            .as_ref()
            .map_or(0, |sheet| sheet.rows.len().saturating_sub(1));
        self.cursor = self.cursor.min(last);
    }

    pub fn sheet(&self) -> Option<&Sheet> {
        self.sheet.as_ref()
    }

    /// The field under the cursor.
    pub fn row(&self) -> Option<&SheetRow> {
        self.sheet.as_ref()?.rows.get(self.cursor)
    }

    /// Put the cursor on `field`, if this sheet has it.
    pub fn select(&mut self, field: &Id) {
        let found = self
            .sheet
            .as_ref()
            .and_then(|sheet| sheet.rows.iter().position(|row| row.field.id == *field));
        if let Some(index) = found {
            self.cursor = index;
        }
    }

    fn last(&self) -> usize {
        self.sheet
            .as_ref()
            .map_or(0, |sheet| sheet.rows.len().saturating_sub(1))
    }

    pub fn move_by(&mut self, delta: isize) {
        self.cursor = self.cursor.saturating_add_signed(delta).min(self.last());
    }

    /// Go to field `index`, counting from 0; past the end means the last.
    pub fn go_to(&mut self, index: usize) {
        self.cursor = index.min(self.last());
    }

    pub fn half_page(&self) -> isize {
        (self.height / 2).max(1) as isize
    }

    /// The pane's title: whose sheet this is.
    pub fn title(&self) -> String {
        match &self.sheet {
            Some(sheet) if sheet.name.is_empty() => sheet.kind.label.clone(),
            Some(sheet) => format!("{} · {}", text::clean(&sheet.name, 200), sheet.kind.label),
            None => "sheet".to_string(),
        }
    }

    pub fn draw(&mut self, area: Rect, buf: &mut Buffer, focused: bool, theme: &Theme) {
        self.height = area.height as usize;
        if area.width == 0 || area.height == 0 {
            return;
        }
        let Some(sheet) = &self.sheet else {
            // Two short lines, so the way in is readable on a narrow screen.
            let hints = [
                "Nothing is selected yet.",
                "Press a to add to the story, or j to move down the list.",
            ];
            let room = area.width.saturating_sub(2) as usize;
            for (line, hint) in hints.iter().enumerate().take(area.height as usize) {
                let y = area.y + line as u16;
                buf.set_stringn(
                    area.x + 1,
                    y,
                    text::fit(hint, room),
                    room,
                    Style::new().fg(theme.overlay),
                );
            }
            return;
        };

        let lines = layout(sheet);
        let cursor_line = lines.iter().position(|line| *line == Some(self.cursor)).unwrap_or(0);
        if cursor_line < self.top {
            self.top = cursor_line;
        } else if cursor_line >= self.top + self.height {
            self.top = cursor_line + 1 - self.height;
        }
        // Scrolling back to the first field also shows anything above it.
        if self.cursor == 0 {
            self.top = 0;
        }

        // Labels share one column, as wide as the longest of them.
        let label_width = sheet
            .rows
            .iter()
            .map(|row| text::width(&row.field.label))
            .max()
            .unwrap_or(0)
            .min(area.width as usize / 3);

        for (line, entry) in lines.iter().enumerate().skip(self.top).take(self.height) {
            let Some(index) = *entry else { continue };
            let row = &sheet.rows[index];
            let y = area.y + (line - self.top) as u16;
            if index == self.cursor {
                buf.set_style(Rect::new(area.x, y, area.width, 1), theme.cursor_style(focused));
            }
            let label = text::fit(&text::clean(&row.field.label, 200), label_width);
            buf.set_stringn(area.x + 1, y, label, label_width, Style::new().fg(theme.subtext));

            let value_x = area.x + 1 + label_width as u16 + 2;
            if value_x >= area.right() {
                continue;
            }
            let room = (area.right() - value_x) as usize;
            draw_value(buf, value_x, y, room, row, theme);
        }
    }
}

/// The lines of a sheet, top to bottom: a field's index, or `None` for the
/// blank line that sets the dials apart from the text above them.
fn layout(sheet: &Sheet) -> Vec<Option<usize>> {
    let mut lines = Vec::with_capacity(sheet.rows.len() + 2);
    let mut last_was_dial = None;
    for (index, row) in sheet.rows.iter().enumerate() {
        let is_dial = matches!(row.field.shape, Shape::Dial(_));
        if last_was_dial.is_some_and(|last| last != is_dial) {
            lines.push(None);
        }
        lines.push(Some(index));
        last_was_dial = Some(is_dial);
    }
    lines
}

fn draw_value(buf: &mut Buffer, x: u16, y: u16, room: usize, row: &SheetRow, theme: &Theme) {
    match (&row.field.shape, &row.value) {
        (Shape::Dial(dial), value) => {
            let number = match value {
                Some(Value::Number(number)) => Some(*number),
                _ => None,
            };
            draw_dial(buf, x, y, room, dial, number, theme);
        }
        (_, None) => {
            buf.set_stringn(x, y, UNSET, room, Style::new().fg(theme.overlay));
        }
        (_, Some(_)) => {
            let shown = text::fit(&text::clean(&row.text(), 2000), room);
            buf.set_stringn(x, y, shown, room, Style::new().fg(theme.text));
        }
    }
}

/// A dial reads `████████░░  8  makes things happen`: how full, the number,
/// and the words for where it stands, which is what its number means.
fn draw_dial(buf: &mut Buffer, x: u16, y: u16, room: usize, dial: &Dial, value: Option<i64>, theme: &Theme) {
    // Capped, so that no fraction, however it was reached, overruns the bar.
    let filled = value
        .map_or(0, |value| (dial.fraction(value) * BAR as f64).round() as usize)
        .min(BAR);
    let end = x + room as u16;
    let (x, _) = buf.set_stringn(x, y, "█".repeat(filled), room, Style::new().fg(theme.mauve));
    let left = (end - x) as usize;
    let (x, _) = buf.set_stringn(x, y, "░".repeat(BAR - filled), left, Style::new().fg(theme.surface2));

    // Numbers line up on the right, whatever the dial's range.
    let digits = dial.low.to_string().len().max(dial.high.to_string().len());
    let Some(value) = value else {
        let left = (end - x) as usize;
        let unset = format!("  {UNSET:>digits$}");
        buf.set_stringn(x, y, unset, left, Style::new().fg(theme.overlay));
        return;
    };
    let left = (end - x) as usize;
    let (x, _) = buf.set_stringn(x, y, format!("  {value:>digits$}"), left, Style::new().fg(theme.text));
    let left = (end - x) as usize;
    if left > 2 {
        let words = text::fit(&text::clean(dial.words(value), 200), left - 2);
        buf.set_stringn(x + 2, y, words, left - 2, Style::new().fg(theme.subtext));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Field, Kind};

    fn row(key: &str, shape: Shape) -> SheetRow {
        SheetRow {
            field: Field {
                id: Id(format!("f-{key}")),
                key: key.to_string(),
                label: key.to_string(),
                hint: String::new(),
                is_name: key == "name",
                shape,
            },
            value: None,
        }
    }

    fn sheet(object: &str) -> Sheet {
        let dial = || {
            Shape::Dial(Dial {
                low: 0,
                high: 10,
                step: 1,
                bands: vec![],
            })
        };
        Sheet {
            object: Id(object.to_string()),
            kind: Kind {
                id: Id("k".into()),
                key: "character".into(),
                label: "character".into(),
                plural: "Characters".into(),
            },
            name: "Mira".into(),
            rows: vec![
                row("name", Shape::Line),
                row("want", Shape::Line),
                row("agency", dial()),
                row("warmth", dial()),
            ],
        }
    }

    #[test]
    fn a_blank_line_sets_the_dials_apart() {
        assert_eq!(layout(&sheet("a")), vec![Some(0), Some(1), None, Some(2), Some(3)]);
    }

    #[test]
    fn the_cursor_keeps_its_field_for_the_same_object_and_resets_for_another() {
        let mut pane = SheetPane::default();
        pane.load(Some(sheet("a")));
        pane.move_by(2);
        pane.load(Some(sheet("a")));
        assert_eq!(pane.row().unwrap().field.key, "agency");
        pane.load(Some(sheet("b")));
        assert_eq!(pane.row().unwrap().field.key, "name");
    }

    #[test]
    fn the_cursor_stops_at_the_first_and_last_field() {
        let mut pane = SheetPane::default();
        pane.load(Some(sheet("a")));
        pane.move_by(-3);
        assert_eq!(pane.row().unwrap().field.key, "name");
        pane.move_by(99);
        assert_eq!(pane.row().unwrap().field.key, "warmth");
        pane.select(&Id("f-want".into()));
        assert_eq!(pane.row().unwrap().field.key, "want");
    }
}

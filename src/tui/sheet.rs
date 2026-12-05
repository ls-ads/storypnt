//! The right pane of the World view: one object's fields, one line each,
//! then the things that point at it (a character's relationships, an
//! event's impacts), which `gd` follows.
//!
//! Nothing here knows what a character or a place is. The rows are built
//! from whatever fields the kind declares, which is why one sheet and one set
//! of keys serve them all. (WORLD-005)

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use super::text;
use super::theme::Theme;
use crate::model::{Dial, Id, Shape, Sheet, SheetRow, Side, Value};
use crate::world::thousands;

/// How many cells a dial's bar is drawn with.
const BAR: usize = 10;
/// Shown where a field has never been set.
const UNSET: &str = "—";

/// Something that points at the object on the sheet, listed under its
/// fields: `gd` or `Enter` goes to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub label: String,
    pub target: Id,
}

/// What a sheet shows besides the fields themselves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Around {
    /// For a relationship: how its two directions read, A to B and B to A.
    pub sides: [String; 2],
    pub links: Vec<Link>,
    /// A line under the fields: "knows 3 facts · in 14 events".
    pub summary: Option<String>,
    /// The event the values are shown after (`@`), if one is chosen.
    pub at: Option<String>,
    /// For each content dial a ceiling caps: the field, the cap, and
    /// which ceiling it is. (D-035)
    pub held_down: Vec<(Id, i64, String)>,
}

#[derive(Default)]
pub struct SheetPane {
    sheet: Option<Sheet>,
    around: Around,
    /// Which line the cursor is on: a field, then a link.
    cursor: usize,
    /// The first line drawn, when the sheet is taller than the pane.
    top: usize,
    /// How many lines fitted when last drawn.
    height: usize,
}

impl SheetPane {
    /// Show `sheet`. The cursor keeps its line while the object is the same
    /// one, and starts at the top for a different object.
    pub fn load(&mut self, sheet: Option<Sheet>, around: Around) {
        let same_object = match (&self.sheet, &sheet) {
            (Some(old), Some(new)) => old.object == new.object,
            _ => false,
        };
        if !same_object {
            self.cursor = 0;
            self.top = 0;
        }
        self.sheet = sheet;
        self.around = around;
        self.cursor = self.cursor.min(self.last());
    }

    pub fn sheet(&self) -> Option<&Sheet> {
        self.sheet.as_ref()
    }

    fn field_count(&self) -> usize {
        self.sheet.as_ref().map_or(0, |sheet| sheet.rows.len())
    }

    /// The field under the cursor, if it is on a field.
    pub fn row(&self) -> Option<&SheetRow> {
        self.sheet.as_ref()?.rows.get(self.cursor)
    }

    /// The link under the cursor, if it is on one.
    pub fn link(&self) -> Option<&Link> {
        self.around.links.get(self.cursor.checked_sub(self.field_count())?)
    }

    /// Put the cursor on `field` (on `side`, for one held each way), if
    /// this sheet has it.
    pub fn select(&mut self, field: &Id, side: Side) {
        let found = self.sheet.as_ref().and_then(|sheet| {
            sheet
                .rows
                .iter()
                .position(|row| row.field.id == *field && row.side == side)
                .or_else(|| sheet.rows.iter().position(|row| row.field.id == *field))
        });
        if let Some(index) = found {
            self.cursor = index;
        }
    }

    fn last(&self) -> usize {
        (self.field_count() + self.around.links.len()).saturating_sub(1)
    }

    pub fn move_by(&mut self, delta: isize) {
        self.cursor = self.cursor.saturating_add_signed(delta).min(self.last());
    }

    /// Go to line `index`, counting from 0; past the end means the last.
    pub fn go_to(&mut self, index: usize) {
        self.cursor = index.min(self.last());
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn half_page(&self) -> isize {
        (self.height / 2).max(1) as isize
    }

    /// Every line's words, fields then links: what `/` searches.
    pub fn lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self.sheet.as_ref().map_or_else(Vec::new, |sheet| {
            sheet
                .rows
                .iter()
                .map(|row| format!("{} {}", row.field.label, row.shown))
                .collect()
        });
        lines.extend(self.around.links.iter().map(|link| link.label.clone()));
        lines
    }

    /// The pane's title: whose sheet this is, and from where in the story.
    pub fn title(&self) -> String {
        let Some(sheet) = &self.sheet else {
            return "sheet".to_string();
        };
        let name = text::clean(&sheet.name, 200);
        let lock = if sheet.locked { " · locked" } else { "" };
        match &self.around.at {
            // Seen from a point in the story, the event takes the place of
            // the kind: it is what the author needs to see, and both rarely
            // fit beside a name at 80 columns.
            Some(event) => format!("{name}{lock} · after {}", text::clean(event, 60)),
            None => format!("{name} · {}{lock}", sheet.kind.label),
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

        let lines = layout(sheet, &self.around);
        let cursor_line = lines
            .iter()
            .position(|line| *line == Line::Item(self.cursor))
            .unwrap_or(0);
        if cursor_line < self.top {
            self.top = cursor_line;
        } else if cursor_line >= self.top + self.height {
            self.top = cursor_line + 1 - self.height;
        }
        // Scrolling back to the first field also shows anything above it,
        // and going to the last item anything below it: the summary, on a
        // sheet with no links.
        if self.cursor == 0 {
            self.top = 0;
        } else if lines.iter().rposition(|line| matches!(line, Line::Item(_))) == Some(cursor_line) {
            self.top = lines.len().saturating_sub(self.height);
        }

        // Labels share one column, as wide as the longest of them; a mark
        // for a field held static sits just after it.
        let label_width = sheet
            .rows
            .iter()
            .map(|row| text::width(&row.field.label))
            .max()
            .unwrap_or(0)
            .min(area.width as usize / 3);
        let side_width = self
            .around
            .sides
            .iter()
            .map(|side| text::width(side))
            .max()
            .unwrap_or(0);

        for (line, entry) in lines.iter().enumerate().skip(self.top).take(self.height) {
            let y = area.y + (line - self.top) as u16;
            let room = area.width.saturating_sub(1) as usize;
            match *entry {
                Line::Gap => {}
                Line::Summary => {
                    if let Some(summary) = &self.around.summary {
                        let shown = text::fit(&text::clean(summary, 400), room);
                        buf.set_stringn(area.x + 1, y, shown, room, Style::new().fg(theme.overlay));
                    }
                }
                Line::Item(index) if index >= sheet.rows.len() => {
                    let link = &self.around.links[index - sheet.rows.len()];
                    if index == self.cursor {
                        buf.set_style(Rect::new(area.x, y, area.width, 1), theme.cursor_style(focused));
                    }
                    let shown = text::fit(&text::clean(&link.label, 400), room);
                    buf.set_stringn(area.x + 1, y, shown, room, Style::new().fg(theme.subtext));
                }
                Line::Item(index) => {
                    let row = &sheet.rows[index];
                    if index == self.cursor {
                        buf.set_style(Rect::new(area.x, y, area.width, 1), theme.cursor_style(focused));
                    }
                    // The second line of a field held each way shows only
                    // its direction, under the first line's label.
                    let second = row.side == Side::BA && row.field.each_way;
                    if !second {
                        let label = text::fit(&text::clean(&row.field.label, 200), label_width);
                        buf.set_stringn(area.x + 1, y, label, label_width, Style::new().fg(theme.subtext));
                    }
                    if row.held {
                        let x = area.x + 1 + label_width as u16;
                        if x < area.right() {
                            buf.set_stringn(x, y, "≡", 1, Style::new().fg(theme.peach));
                        }
                    }
                    let mut x = area.x + 1 + label_width as u16 + 2;
                    if x >= area.right() {
                        continue;
                    }
                    if row.field.each_way {
                        let side = match row.side {
                            Side::BA => &self.around.sides[1],
                            _ => &self.around.sides[0],
                        };
                        let room = (area.right() - x) as usize;
                        let shown = text::fit(&text::clean(side, 80), side_width.min(room));
                        buf.set_stringn(x, y, shown, room, Style::new().fg(theme.overlay));
                        x = x.saturating_add(side_width as u16 + 2);
                        if x >= area.right() {
                            continue;
                        }
                    }
                    let room = (area.right() - x) as usize;
                    let held_down = self
                        .around
                        .held_down
                        .iter()
                        .find(|(field, _, _)| *field == row.field.id)
                        .map(|(_, value, by)| (*value, by.as_str()));
                    draw_value(buf, x, y, room, row, held_down, theme);
                }
            }
        }
    }
}

/// One line of a drawn sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Line {
    /// A field (by its index among the rows) or a link (after the rows).
    Item(usize),
    /// A blank line, setting groups apart.
    Gap,
    /// The line under the fields that sums the object up.
    Summary,
}

/// The lines of a sheet, top to bottom: fields, with a blank line between
/// the dials and the text around them, then the summary and the links.
fn layout(sheet: &Sheet, around: &Around) -> Vec<Line> {
    let mut lines = Vec::with_capacity(sheet.rows.len() + around.links.len() + 4);
    let mut last_was_dial = None;
    for (index, row) in sheet.rows.iter().enumerate() {
        let is_dial = matches!(row.field.shape, Shape::Dial(_));
        if last_was_dial.is_some_and(|last| last != is_dial) {
            lines.push(Line::Gap);
        }
        lines.push(Line::Item(index));
        last_was_dial = Some(is_dial);
    }
    if around.summary.is_some() || !around.links.is_empty() {
        lines.push(Line::Gap);
    }
    if around.summary.is_some() {
        lines.push(Line::Summary);
    }
    for at in 0..around.links.len() {
        lines.push(Line::Item(sheet.rows.len() + at));
    }
    lines
}

fn draw_value(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    room: usize,
    row: &SheetRow,
    held_down: Option<(i64, &str)>,
    theme: &Theme,
) {
    let end = x.saturating_add(room as u16);
    let x = match (&row.field.shape, &row.value) {
        (Shape::Dial(dial), value) => {
            let number = value.as_ref().and_then(Value::number);
            draw_dial(buf, x, y, room, dial, number, held_down, theme)
        }
        (_, None) => buf.set_stringn(x, y, UNSET, room, Style::new().fg(theme.overlay)).0,
        (Shape::Prose, Some(Value::Text(prose))) => {
            // The first line, and how long the whole is: the rest is for
            // the editor.
            let words = prose.split_whitespace().count() as i64;
            let note = format!("  {} words", thousands(words));
            let first = prose.lines().find(|line| !line.trim().is_empty()).unwrap_or("");
            let first_room = room.saturating_sub(text::width(&note));
            let (x, _) = buf.set_stringn(
                x,
                y,
                text::fit(&text::clean(first, 400), first_room),
                first_room,
                Style::new().fg(theme.text),
            );
            let left = (end.saturating_sub(x)) as usize;
            buf.set_stringn(x, y, note, left, Style::new().fg(theme.overlay)).0
        }
        (_, Some(_)) => {
            let shown = text::fit(&text::clean(&row.shown, 2000), room);
            buf.set_stringn(x, y, shown, room, Style::new().fg(theme.text)).0
        }
    };
    // At a point in the story, a value an event moved names the event.
    if let Some(event) = &row.moved_by {
        let left = end.saturating_sub(x) as usize;
        if left > 4 {
            let note = text::fit(&format!("  ← {}", text::clean(event, 80)), left);
            buf.set_stringn(x, y, note, left, Style::new().fg(theme.teal));
        }
    }
}

/// A dial reads `████████░░  8  makes things happen`: how full, the number,
/// and the words for where it stands, which is what its number means. A
/// capped one reads `██░░  4 → 2  held by the story`.
#[allow(clippy::too_many_arguments)]
fn draw_dial(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    room: usize,
    dial: &Dial,
    value: Option<i64>,
    held_down: Option<(i64, &str)>,
    theme: &Theme,
) -> u16 {
    let shown = held_down.map(|(to, _)| to).or(value);
    // Capped, so that no fraction, however it was reached, overruns the bar.
    let filled = shown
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
        return buf.set_stringn(x, y, unset, left, Style::new().fg(theme.overlay)).0;
    };
    let left = (end - x) as usize;
    let (x, _) = buf.set_stringn(x, y, format!("  {value:>digits$}"), left, Style::new().fg(theme.text));
    if let Some((to, by)) = held_down {
        let left = (end - x) as usize;
        let note = format!(" → {to}  held by {by}");
        return buf
            .set_stringn(x, y, text::fit(&note, left), left, Style::new().fg(theme.peach))
            .0;
    }
    let left = (end - x) as usize;
    if left > 2 {
        let words = text::fit(&text::clean(dial.words(value), 200), left - 2);
        return buf
            .set_stringn(x + 2, y, words, left - 2, Style::new().fg(theme.subtext))
            .0;
    }
    x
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
                each_way: false,
                content: None,
                ceiling: false,
                hidden: false,
                built_in: true,
                start: None,
            },
            side: Side::Both,
            value: None,
            shown: String::new(),
            held: false,
            moved_by: None,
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
                built_in: true,
                folded: false,
                single: false,
            },
            name: "Mira".into(),
            rows: vec![
                row("name", Shape::Line),
                row("want", Shape::Line),
                row("agency", dial()),
                row("warmth", dial()),
            ],
            locked: false,
        }
    }

    fn links() -> Around {
        Around {
            links: vec![Link {
                label: "⇄ Oswin".into(),
                target: Id("o".into()),
            }],
            summary: Some("in 2 events".into()),
            ..Around::default()
        }
    }

    #[test]
    fn a_blank_line_sets_the_dials_apart_and_the_links_follow_the_summary() {
        use Line::*;
        assert_eq!(
            layout(&sheet("a"), &Around::default()),
            vec![Item(0), Item(1), Gap, Item(2), Item(3)]
        );
        assert_eq!(
            layout(&sheet("a"), &links()),
            vec![Item(0), Item(1), Gap, Item(2), Item(3), Gap, Summary, Item(4)]
        );
    }

    #[test]
    fn the_cursor_keeps_its_field_for_the_same_object_and_resets_for_another() {
        let mut pane = SheetPane::default();
        pane.load(Some(sheet("a")), Around::default());
        pane.move_by(2);
        pane.load(Some(sheet("a")), Around::default());
        assert_eq!(pane.row().unwrap().field.key, "agency");
        pane.load(Some(sheet("b")), Around::default());
        assert_eq!(pane.row().unwrap().field.key, "name");
    }

    #[test]
    fn the_cursor_stops_at_the_first_and_last_line() {
        let mut pane = SheetPane::default();
        pane.load(Some(sheet("a")), links());
        pane.move_by(-3);
        assert_eq!(pane.row().unwrap().field.key, "name");
        pane.move_by(99);
        assert!(pane.row().is_none());
        assert_eq!(pane.link().unwrap().label, "⇄ Oswin");
        pane.select(&Id("f-want".into()), Side::Both);
        assert_eq!(pane.row().unwrap().field.key, "want");
    }
}

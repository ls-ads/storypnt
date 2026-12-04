//! The left pane of the World view: every kind, and under each its objects.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use super::text;
use super::theme::Theme;
use crate::model::{Entry, Id, Kind};

/// A kind and the objects of that kind.
pub struct Group {
    pub kind: Kind,
    pub entries: Vec<Entry>,
}

/// One line of the tree: a kind, or an object under a kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    Kind(usize),
    Object(usize, usize),
}

pub struct Tree {
    groups: Vec<Group>,
    /// Kinds the author has folded shut. Everything starts open.
    closed: Vec<Id>,
    /// The line the cursor is on, counting only lines that are showing.
    cursor: usize,
    /// The first line drawn, when the tree is taller than the pane.
    top: usize,
    /// How many lines fitted when last drawn; half a page is measured from it.
    height: usize,
}

impl Tree {
    pub fn new(groups: Vec<Group>) -> Tree {
        Tree {
            groups,
            closed: Vec::new(),
            cursor: 0,
            top: 0,
            height: 0,
        }
    }

    fn is_open(&self, kind: &Id) -> bool {
        !self.closed.contains(kind)
    }

    /// The lines that are showing, top to bottom.
    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for (k, group) in self.groups.iter().enumerate() {
            rows.push(Row::Kind(k));
            if self.is_open(&group.kind.id) {
                rows.extend((0..group.entries.len()).map(|o| Row::Object(k, o)));
            }
        }
        rows
    }

    pub fn row(&self) -> Option<Row> {
        self.rows().get(self.cursor).copied()
    }

    /// The kind under the cursor, or the kind of the object under it.
    pub fn kind(&self) -> Option<&Kind> {
        match self.row()? {
            Row::Kind(k) | Row::Object(k, _) => Some(&self.groups[k].kind),
        }
    }

    /// The object under the cursor, if the cursor is on one.
    pub fn object(&self) -> Option<&Entry> {
        match self.row()? {
            Row::Kind(_) => None,
            Row::Object(k, o) => Some(&self.groups[k].entries[o]),
        }
    }

    /// Replace what the tree shows, after the story changed. The cursor stays
    /// on the same kind or object if it is still there; if it has gone (it
    /// was deleted), the cursor keeps its line, which is now the next thing.
    pub fn load(&mut self, groups: Vec<Group>) {
        let was_on = self.object().map(|entry| entry.id.clone());
        let was_kind = self.kind().map(|kind| kind.id.clone());
        self.groups = groups;
        let rows = self.rows();
        let same = rows.iter().position(|row| match (row, &was_on) {
            (Row::Object(k, o), Some(id)) => self.groups[*k].entries[*o].id == *id,
            (Row::Kind(k), None) => Some(&self.groups[*k].kind.id) == was_kind.as_ref(),
            _ => false,
        });
        self.cursor = same.unwrap_or(self.cursor).min(rows.len().saturating_sub(1));
    }

    /// Put the cursor on `object`, opening its kind if it was folded shut.
    /// Gives back false if no such object is showing in the story.
    pub fn select(&mut self, object: &Id) -> bool {
        let Some(k) = self
            .groups
            .iter()
            .position(|group| group.entries.iter().any(|entry| entry.id == *object))
        else {
            return false;
        };
        let kind = self.groups[k].kind.id.clone();
        self.closed.retain(|closed| *closed != kind);
        let found = self
            .rows()
            .iter()
            .position(|row| matches!(row, Row::Object(rk, o) if *rk == k && self.groups[k].entries[*o].id == *object));
        if let Some(index) = found {
            self.cursor = index;
        }
        found.is_some()
    }

    pub fn move_by(&mut self, delta: isize) {
        let last = self.rows().len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    /// Go to line `index`, counting from 0; past the end means the last line.
    pub fn go_to(&mut self, index: usize) {
        self.cursor = index.min(self.rows().len().saturating_sub(1));
    }

    pub fn half_page(&self) -> isize {
        (self.height / 2).max(1) as isize
    }

    /// `l`: open a folded kind; on an open one, step into its first object.
    pub fn open(&mut self) {
        let Some(Row::Kind(k)) = self.row() else { return };
        let kind = self.groups[k].kind.id.clone();
        if self.is_open(&kind) {
            if !self.groups[k].entries.is_empty() {
                self.cursor += 1;
            }
        } else {
            self.closed.retain(|closed| *closed != kind);
        }
    }

    /// `h`: on an object, go up to its kind; on an open kind, fold it shut.
    pub fn close(&mut self) {
        match self.row() {
            Some(Row::Object(k, _)) => {
                self.cursor = self.rows().iter().position(|row| *row == Row::Kind(k)).unwrap_or(0);
            }
            Some(Row::Kind(k)) => {
                let kind = self.groups[k].kind.id.clone();
                if self.is_open(&kind) {
                    self.closed.push(kind);
                }
            }
            None => {}
        }
    }

    /// Enter on a kind: open it if shut, shut it if open.
    pub fn toggle(&mut self) {
        let Some(Row::Kind(k)) = self.row() else { return };
        let kind = self.groups[k].kind.id.clone();
        if self.is_open(&kind) {
            self.closed.push(kind);
        } else {
            self.closed.retain(|closed| *closed != kind);
        }
    }

    pub fn draw(&mut self, area: Rect, buf: &mut Buffer, focused: bool, theme: &Theme) {
        self.height = area.height as usize;
        if area.width == 0 || area.height == 0 {
            return;
        }
        let rows = self.rows();
        // Scroll just far enough to keep the cursor on screen.
        if self.cursor < self.top {
            self.top = self.cursor;
        } else if self.cursor >= self.top + self.height {
            self.top = self.cursor + 1 - self.height;
        }

        let width = area.width as usize;
        for (line, row) in rows.iter().enumerate().skip(self.top).take(self.height) {
            let y = area.y + (line - self.top) as u16;
            if line == self.cursor {
                buf.set_style(Rect::new(area.x, y, area.width, 1), theme.cursor_style(focused));
            }
            match *row {
                Row::Kind(k) => {
                    let group = &self.groups[k];
                    let arrow = if self.is_open(&group.kind.id) { "▾ " } else { "▸ " };
                    let count = group.entries.len().to_string();
                    // The count sits at the right edge; the name gets the rest.
                    let room = width.saturating_sub(3 + count.len() + 1);
                    let name = text::fit(&text::clean(&group.kind.plural, 200), room);
                    let (x, _) = buf.set_stringn(area.x + 1, y, arrow, width - 1, Style::new().fg(theme.overlay));
                    let bold = Style::new().fg(theme.text).add_modifier(Modifier::BOLD);
                    buf.set_stringn(x, y, name, room, bold);
                    if width > count.len() + 4 {
                        let count_x = area.right() - 1 - count.len() as u16;
                        buf.set_stringn(count_x, y, &count, count.len(), Style::new().fg(theme.overlay));
                    }
                }
                Row::Object(k, o) => {
                    let entry = &self.groups[k].entries[o];
                    let room = width.saturating_sub(6);
                    let (name, colour) = if entry.name.is_empty() {
                        ("(no name)".to_string(), theme.overlay)
                    } else {
                        (text::clean(&entry.name, 400), theme.text)
                    };
                    if width > 5 {
                        buf.set_stringn(area.x + 5, y, text::fit(&name, room), room, Style::new().fg(colour));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(name: &str) -> Kind {
        Kind {
            id: Id(format!("k-{name}")),
            key: name.to_string(),
            label: name.to_string(),
            plural: format!("{name}s"),
        }
    }

    fn entry(name: &str) -> Entry {
        Entry {
            id: Id(format!("o-{name}")),
            name: name.to_string(),
        }
    }

    fn tree() -> Tree {
        Tree::new(vec![
            Group {
                kind: kind("character"),
                entries: vec![entry("Mira"), entry("Oswin")],
            },
            Group {
                kind: kind("place"),
                entries: vec![entry("The Salt Stair")],
            },
        ])
    }

    #[test]
    fn the_cursor_walks_kinds_and_objects_and_stops_at_the_ends() {
        let mut tree = tree();
        assert_eq!(tree.row(), Some(Row::Kind(0)));
        tree.move_by(1);
        assert_eq!(tree.object().unwrap().name, "Mira");
        tree.move_by(100);
        assert_eq!(tree.object().unwrap().name, "The Salt Stair");
        tree.move_by(-100);
        assert_eq!(tree.row(), Some(Row::Kind(0)));
    }

    #[test]
    fn folding_a_kind_hides_its_objects() {
        let mut tree = tree();
        tree.close();
        tree.move_by(1);
        assert_eq!(tree.row(), Some(Row::Kind(1)));
        tree.move_by(-1);
        tree.open();
        tree.open();
        assert_eq!(tree.object().unwrap().name, "Mira");
        // From an object, closing goes up to its kind first.
        tree.close();
        assert_eq!(tree.row(), Some(Row::Kind(0)));
    }

    #[test]
    fn reloading_keeps_the_cursor_on_the_same_object() {
        let mut tree = tree();
        tree.select(&Id("o-Oswin".into()));
        let mut groups = tree_groups();
        groups[0].entries.insert(0, entry("Anselm"));
        tree.load(groups);
        assert_eq!(tree.object().unwrap().name, "Oswin");
    }

    #[test]
    fn when_the_object_under_the_cursor_goes_the_cursor_takes_the_next_line() {
        let mut tree = tree();
        tree.select(&Id("o-Mira".into()));
        let mut groups = tree_groups();
        groups[0].entries.remove(0);
        tree.load(groups);
        assert_eq!(tree.object().unwrap().name, "Oswin");
    }

    #[test]
    fn selecting_an_object_opens_its_kind() {
        let mut tree = tree();
        tree.move_by(3);
        tree.close();
        assert!(tree.select(&Id("o-The Salt Stair".into())));
        assert_eq!(tree.object().unwrap().name, "The Salt Stair");
        assert!(!tree.select(&Id("o-nobody".into())));
    }

    fn tree_groups() -> Vec<Group> {
        tree().groups
    }
}

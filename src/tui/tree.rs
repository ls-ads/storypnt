//! The left pane of the World view: every kind, and under each its objects.

use std::collections::HashSet;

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
    /// The objects locked against models and agents. (WORLD-007)
    pub locked: HashSet<Id>,
}

/// One line of the tree: a kind, or an object under a kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    Kind(usize),
    Object(usize, usize),
}

pub struct Tree {
    groups: Vec<Group>,
    /// Kinds folded shut. A kind mostly edited from elsewhere (impacts,
    /// who knows what) starts folded; the rest start open.
    closed: Vec<Id>,
    /// Kinds seen before, so a kind the author opened stays open.
    seen: HashSet<Id>,
    /// The line the cursor is on, counting only lines that are showing.
    cursor: usize,
    /// The first line drawn, when the tree is taller than the pane.
    top: usize,
    /// How many lines fitted when last drawn; half a page is measured from it.
    height: usize,
}

impl Tree {
    pub fn new(groups: Vec<Group>) -> Tree {
        let mut tree = Tree {
            groups: Vec::new(),
            closed: Vec::new(),
            seen: HashSet::new(),
            cursor: 0,
            top: 0,
            height: 0,
        };
        tree.load(groups);
        tree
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
        for group in &groups {
            if self.seen.insert(group.kind.id.clone()) && group.kind.folded {
                self.closed.push(group.kind.id.clone());
            }
        }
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

    /// Put the cursor on the heading of `kind`. Gives back false if there is
    /// no such kind.
    pub fn select_kind(&mut self, kind: &Id) -> bool {
        let Some(k) = self.groups.iter().position(|group| group.kind.id == *kind) else {
            return false;
        };
        self.reveal(Row::Kind(k));
        true
    }

    /// Every line the tree could show, folded or not, top to bottom, with
    /// its words: what `/` searches. The cursor's line is given too.
    pub fn every_line(&self) -> (Vec<Row>, Vec<String>, usize) {
        let mut rows = Vec::new();
        let mut words = Vec::new();
        for (k, group) in self.groups.iter().enumerate() {
            rows.push(Row::Kind(k));
            words.push(group.kind.plural.clone());
            for (o, entry) in group.entries.iter().enumerate() {
                rows.push(Row::Object(k, o));
                words.push(entry.name.clone());
            }
        }
        let current = self
            .row()
            .and_then(|row| rows.iter().position(|r| *r == row))
            .unwrap_or(0);
        (rows, words, current)
    }

    /// Put the cursor on `row`, opening its kind if need be.
    pub fn reveal(&mut self, row: Row) {
        match row {
            Row::Object(k, o) => {
                if let Some(entry) = self.groups.get(k).and_then(|group| group.entries.get(o)) {
                    let id = entry.id.clone();
                    self.select(&id);
                }
            }
            Row::Kind(k) => {
                if let Some(at) = self.rows().iter().position(|r| *r == Row::Kind(k)) {
                    self.cursor = at;
                }
            }
        }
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
                    let group = &self.groups[k];
                    let entry = &group.entries[o];
                    let locked = group.locked.contains(&entry.id);
                    let room = width.saturating_sub(if locked { 8 } else { 6 });
                    // An object with nothing in its name field is shown dim,
                    // so it does not pass for one really called that.
                    let (name, colour) = if entry.name.is_empty() || entry.name == crate::world::UNNAMED {
                        (crate::world::UNNAMED.to_string(), theme.overlay)
                    } else {
                        (text::clean(&entry.name, 400), theme.text)
                    };
                    if width > 5 {
                        let (x, _) =
                            buf.set_stringn(area.x + 5, y, text::fit(&name, room), room, Style::new().fg(colour));
                        // A locked object says so after its name.
                        if locked && x + 2 < area.right() {
                            buf.set_stringn(x + 1, y, "⊘", 1, Style::new().fg(theme.peach));
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(name: &str, folded: bool) -> Kind {
        Kind {
            id: Id(format!("k-{name}")),
            key: name.to_string(),
            label: name.to_string(),
            plural: format!("{name}s"),
            built_in: true,
            folded,
            single: false,
        }
    }

    fn entry(name: &str) -> Entry {
        Entry {
            id: Id(format!("o-{name}")),
            name: name.to_string(),
        }
    }

    fn groups() -> Vec<Group> {
        vec![
            Group {
                kind: kind("character", false),
                entries: vec![entry("Mira"), entry("Oswin")],
                locked: HashSet::new(),
            },
            Group {
                kind: kind("place", false),
                entries: vec![entry("The Salt Stair")],
                locked: HashSet::new(),
            },
            Group {
                kind: kind("impact", true),
                entries: vec![entry("storm: Mira −2")],
                locked: HashSet::new(),
            },
        ]
    }

    fn tree() -> Tree {
        Tree::new(groups())
    }

    #[test]
    fn the_cursor_walks_kinds_and_objects_and_stops_at_the_ends() {
        let mut tree = tree();
        assert_eq!(tree.row(), Some(Row::Kind(0)));
        tree.move_by(1);
        assert_eq!(tree.object().unwrap().name, "Mira");
        tree.move_by(3);
        assert_eq!(tree.object().unwrap().name, "The Salt Stair");
        // The impacts start folded: the last line is their kind.
        tree.move_by(100);
        assert_eq!(tree.row(), Some(Row::Kind(2)));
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
    fn a_kind_opened_by_the_author_stays_open_when_the_tree_is_read_again() {
        let mut tree = tree();
        tree.go_to(5);
        tree.open();
        tree.load(groups());
        tree.go_to(6);
        assert_eq!(tree.object().unwrap().name, "storm: Mira −2");
    }

    #[test]
    fn reloading_keeps_the_cursor_on_the_same_object() {
        let mut tree = tree();
        tree.select(&Id("o-Oswin".into()));
        let mut groups = groups();
        groups[0].entries.insert(0, entry("Anselm"));
        tree.load(groups);
        assert_eq!(tree.object().unwrap().name, "Oswin");
    }

    #[test]
    fn when_the_object_under_the_cursor_goes_the_cursor_takes_the_next_line() {
        let mut tree = tree();
        tree.select(&Id("o-Mira".into()));
        let mut groups = groups();
        groups[0].entries.remove(0);
        tree.load(groups);
        assert_eq!(tree.object().unwrap().name, "Oswin");
    }

    #[test]
    fn selecting_an_object_opens_its_kind() {
        let mut tree = tree();
        assert!(tree.select(&Id("o-storm: Mira −2".into())));
        assert_eq!(tree.object().unwrap().name, "storm: Mira −2");
        assert!(!tree.select(&Id("o-nobody".into())));
    }

    #[test]
    fn every_line_includes_the_folded_ones() {
        let tree = tree();
        let (rows, words, current) = tree.every_line();
        assert_eq!(rows.len(), 7);
        assert_eq!(words[6], "storm: Mira −2");
        assert_eq!(current, 0);
    }
}

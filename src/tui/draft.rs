//! The Draft view: the manuscript's parts, chapters and scenes, folded
//! like a tree, each with its words against its target, and the scene under the cursor
//! to read on the right. (TEXT-001, TEXT-005, D-032)

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use super::pager::Pager;
use super::text;
use super::theme::Theme;
use crate::compile::Change;
use crate::content;
use crate::model::Id;
use crate::plot;
use crate::targets::{self, Level, Target, Targets};
use crate::tools::{SceneLine, VersionRow};
use crate::world::{World, thousands};

/// One line of the manuscript tree.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// The whole book.
    Book,
    /// A part; `None` heads the chapters in no part.
    Part(Option<Id>),
    /// A chapter, with its number in the book; `None` heads the scenes in
    /// no chapter.
    Chapter(Option<Id>, usize),
    /// A scene: its index among the book's scenes, and its label: `3.2`.
    Scene(usize, String),
}

/// Whether two lines are the same place in the book. A chapter is matched
/// by what it is: its number changes when chapters move.
fn same_place(row: &Row, was: &Row) -> bool {
    match (row, was) {
        (Row::Chapter(chapter, _), Row::Chapter(was, _)) => chapter == was,
        _ => row == was,
    }
}

/// A part or chapter the author folded.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Fold {
    Part(Option<Id>),
    Chapter(Option<Id>),
}

pub struct DraftPane {
    world: Arc<World>,
    scenes: Vec<SceneLine>,
    /// Every level's word target, the author's or a share, worked out
    /// again whenever the book changes.
    targets: Targets,
    rows: Vec<Row>,
    closed: HashSet<Fold>,
    cursor: usize,
    top: usize,
    height: usize,
    /// The cursor is in the pane on the right, reading.
    pub reading: bool,
    /// What the pane on the right shows for a scene.
    pub shows: Shows,
    pub pager: Pager,
    /// What the pager was last loaded for, so it is read again only when
    /// the cursor moves to something else or the story changes.
    pub paged: Option<Row>,
}

/// What the pane on the right shows for a scene.
#[derive(Clone, Debug, PartialEq)]
pub enum Shows {
    Prose,
    /// What a writer is told for it. (GEN-002)
    Brief,
    /// What the checks find in it. (CHECK-001, CHECK-002)
    Findings,
    /// Two of its versions compared. (TEXT-006)
    Compared(Box<Compared>),
}

/// Two versions of one scene, the older first.
#[derive(Clone, Debug, PartialEq)]
pub struct Compared {
    pub scene: Id,
    pub older: VersionRow,
    pub newer: VersionRow,
}

impl DraftPane {
    pub fn new(world: Arc<World>, scenes: Vec<SceneLine>) -> DraftPane {
        let targets = targets::targets(&world, scenes.iter().map(|line| &line.slot));
        let mut pane = DraftPane {
            world,
            scenes,
            targets,
            rows: Vec::new(),
            closed: HashSet::new(),
            cursor: 0,
            top: 0,
            height: 0,
            reading: false,
            shows: Shows::Prose,
            pager: Pager::default(),
            paged: None,
        };
        pane.build();
        pane
    }

    /// Show the book as it now stands, keeping the cursor where it was.
    /// What each scene shown was last found to be stale by, by its
    /// current version: kept over a reload until it is measured again.
    pub fn stale_by_version(&self) -> HashMap<Id, Vec<Change>> {
        self.scenes
            .iter()
            .filter(|line| !line.stale.is_empty())
            .filter_map(|line| Some((line.version.as_ref()?.id.clone(), line.stale.clone())))
            .collect()
    }

    /// Take the stale marks of `measured`, the same scenes measured against
    /// their briefs, leaving the cursor and the page shown where they are.
    /// Gives back false, taking nothing, if they are not the same scenes.
    pub fn take_measured(&mut self, measured: Vec<SceneLine>) -> bool {
        let same = measured.len() == self.scenes.len()
            && measured.iter().zip(&self.scenes).all(|(new, old)| {
                new.slot == old.slot && new.version.as_ref().map(|v| &v.id) == old.version.as_ref().map(|v| &v.id)
            });
        if !same {
            return false;
        }
        for (line, new) in self.scenes.iter_mut().zip(measured) {
            line.stale = new.stale;
        }
        let cursor = self.cursor;
        self.build();
        self.cursor = cursor.min(self.rows.len().saturating_sub(1));
        true
    }

    pub fn load(&mut self, world: Arc<World>, scenes: Vec<SceneLine>) {
        let was = self.row().cloned();
        // A scene is found again by what it is, its scene or the event it
        // tells: its place in the list and its label change when events
        // move, and saving prose for an event makes it a scene.
        let was_scene = self
            .scene()
            .map(|scene| (scene.slot.scene.clone(), scene.slot.events.first().cloned()));
        self.targets = targets::targets(&world, scenes.iter().map(|line| &line.slot));
        self.world = world;
        self.scenes = scenes;
        self.paged = None;
        self.build();
        let row_of = |wanted: &dyn Fn(&SceneLine) -> bool| {
            self.rows.iter().position(|row| match row {
                Row::Scene(at, _) => self.scenes.get(*at).is_some_and(wanted),
                _ => false,
            })
        };
        // By its scene first: two scenes can tell one event, one from each
        // side, and the event alone would find the first of them.
        let found = match (&was_scene, &was) {
            (Some((scene, event)), _) => scene
                .as_ref()
                .and_then(|scene| row_of(&|line| line.slot.scene.as_ref() == Some(scene)))
                .or_else(|| {
                    event
                        .as_ref()
                        .and_then(|event| row_of(&|line| line.slot.events.contains(event)))
                }),
            (None, Some(was)) => self.rows.iter().position(|row| same_place(row, was)),
            (None, None) => None,
        };
        if let Some(at) = found {
            self.cursor = at;
        }
    }

    /// Put the cursor on a chapter's line, found by what it is, opening its
    /// part if the part is folded.
    pub fn select_chapter(&mut self, chapter: &Id) -> bool {
        let part = plot::parts(&self.world)
            .into_iter()
            .find(|part| plot::chapters_of(&self.world, Some(part)).contains(chapter));
        if self.closed.remove(&Fold::Part(part)) {
            self.build();
        }
        let found = self
            .rows
            .iter()
            .position(|row| matches!(row, Row::Chapter(Some(id), _) if id == chapter));
        if let Some(at) = found {
            self.cursor = at;
        }
        found.is_some()
    }

    fn build(&mut self) {
        let world = &self.world;
        let parts = plot::parts(world);
        let chapters = plot::chapters(world);
        let number: HashMap<&Id, usize> = chapters.iter().enumerate().map(|(at, id)| (id, at + 1)).collect();
        let mut by_chapter: HashMap<Option<Id>, Vec<usize>> = HashMap::new();
        for (at, scene) in self.scenes.iter().enumerate() {
            let chapter = scene.slot.chapter.clone().filter(|id| world.contains(id));
            by_chapter.entry(chapter).or_default().push(at);
        }
        let mut rows = vec![Row::Book];
        let closed = &self.closed;
        let chapter_rows = |rows: &mut Vec<Row>, chapter: Option<Id>| {
            let number = chapter.as_ref().and_then(|id| number.get(id).copied()).unwrap_or(0);
            let open = !closed.contains(&Fold::Chapter(chapter.clone()));
            let scenes = by_chapter.get(&chapter).cloned().unwrap_or_default();
            rows.push(Row::Chapter(chapter, number));
            if open {
                for (n, at) in scenes.into_iter().enumerate() {
                    let label = if number > 0 {
                        format!("{number}.{}", n + 1)
                    } else {
                        format!("{}", n + 1)
                    };
                    rows.push(Row::Scene(at, label));
                }
            }
        };
        if parts.is_empty() {
            for chapter in &chapters {
                chapter_rows(&mut rows, Some(chapter.clone()));
            }
        } else {
            for part in &parts {
                rows.push(Row::Part(Some(part.clone())));
                if !closed.contains(&Fold::Part(Some(part.clone()))) {
                    for chapter in plot::chapters_of(world, Some(part)) {
                        chapter_rows(&mut rows, Some(chapter));
                    }
                }
            }
            let loose = plot::chapters_of(world, None);
            if !loose.is_empty() {
                rows.push(Row::Part(None));
                if !closed.contains(&Fold::Part(None)) {
                    for chapter in loose {
                        chapter_rows(&mut rows, Some(chapter));
                    }
                }
            }
        }
        if by_chapter.contains_key(&None) {
            chapter_rows(&mut rows, None);
        }
        self.rows = rows;
        self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
    }

    // ---- what the cursor is on ----

    pub fn row(&self) -> Option<&Row> {
        self.rows.get(self.cursor)
    }

    /// The scene under the cursor.
    pub fn scene(&self) -> Option<&SceneLine> {
        match self.row()? {
            Row::Scene(at, _) => self.scenes.get(*at),
            _ => None,
        }
    }

    /// The part or chapter object under the cursor.
    pub fn book_object(&self) -> Option<&Id> {
        match self.row()? {
            Row::Part(Some(id)) | Row::Chapter(Some(id), _) => Some(id),
            _ => None,
        }
    }

    /// Put the cursor on the scene that tells `event` (or is `event`),
    /// opening what holds it.
    pub fn select(&mut self, target: &Id) -> bool {
        let Some(at) = self
            .scenes
            .iter()
            .position(|scene| scene.slot.scene.as_ref() == Some(target) || scene.slot.events.contains(target))
        else {
            return false;
        };
        let chapter = self.scenes[at]
            .slot
            .chapter
            .clone()
            .filter(|id| self.world.contains(id));
        let part = chapter.as_ref().and_then(|id| self.world.reference(id, "part"));
        self.closed.remove(&Fold::Chapter(chapter));
        self.closed.remove(&Fold::Part(part));
        self.closed.remove(&Fold::Part(None));
        self.build();
        match self
            .rows
            .iter()
            .position(|row| matches!(row, Row::Scene(index, _) if *index == at))
        {
            Some(row) => {
                self.cursor = row;
                true
            }
            None => false,
        }
    }

    // ---- moving ----

    pub fn move_by(&mut self, delta: isize) {
        let last = self.rows.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    pub fn go_to(&mut self, index: usize) {
        self.cursor = index.min(self.rows.len().saturating_sub(1));
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn half_page(&self) -> isize {
        (self.height / 2).max(1) as isize
    }

    /// `l`: open a folded part or chapter; on an open one, step in.
    pub fn open(&mut self) {
        match self.fold_of() {
            Some(fold) if self.closed.contains(&fold) => {
                self.closed.remove(&fold);
                self.build();
            }
            Some(_) => self.move_by(1),
            None => {}
        }
    }

    /// `h`: on a scene, go up to its chapter; on an open part or chapter,
    /// fold it.
    pub fn close(&mut self) {
        match self.row() {
            Some(Row::Scene(..)) => {
                while self.cursor > 0 && matches!(self.row(), Some(Row::Scene(..))) {
                    self.cursor -= 1;
                }
            }
            Some(_) => {
                if let Some(fold) = self.fold_of() {
                    if self.closed.insert(fold) {
                        self.build();
                    } else {
                        // Already folded: go up to what holds it.
                        let depth = self.depth(self.cursor);
                        while self.cursor > 0 && self.depth(self.cursor) >= depth {
                            self.cursor -= 1;
                        }
                    }
                }
            }
            None => {}
        }
    }

    /// Enter on a part or chapter: fold it or open it.
    pub fn toggle(&mut self) {
        if let Some(fold) = self.fold_of() {
            if !self.closed.remove(&fold) {
                self.closed.insert(fold);
            }
            self.build();
        }
    }

    fn fold_of(&self) -> Option<Fold> {
        match self.row()? {
            Row::Part(id) => Some(Fold::Part(id.clone())),
            Row::Chapter(id, _) => Some(Fold::Chapter(id.clone())),
            _ => None,
        }
    }

    fn depth(&self, at: usize) -> usize {
        match self.rows.get(at) {
            Some(Row::Book) | None => 0,
            Some(Row::Part(_)) => 1,
            Some(Row::Chapter(..)) => 2,
            Some(Row::Scene(..)) => 3,
        }
    }

    /// Every row's words: what `/` searches.
    pub fn search_lines(&self) -> Vec<String> {
        self.rows.iter().map(|row| self.name(row)).collect()
    }

    // ---- what each row says ----

    /// What a row is called.
    pub fn name(&self, row: &Row) -> String {
        let world = &self.world;
        match row {
            Row::Book => world
                .story()
                .map_or_else(|| "the book".to_string(), |story| world.name(&story.id).to_string()),
            Row::Part(Some(id)) => world.name(id).to_string(),
            Row::Part(None) => "chapters in no part".to_string(),
            Row::Chapter(Some(id), number) => format!("{number}  {}", world.name(id)),
            Row::Chapter(None, _) => "scenes in no chapter".to_string(),
            Row::Scene(at, label) => {
                let name =
                    self.scenes
                        .get(*at)
                        .map_or("", |scene| match (&scene.slot.scene, scene.slot.events.first()) {
                            (Some(scene), _) => world.name(scene),
                            (None, Some(event)) => world.name(event),
                            (None, None) => "",
                        });
                format!("{label} {name}")
            }
        }
    }

    /// The level of the book a row stands for. The headings of the chapters
    /// in no part and of the scenes in no chapter are not levels.
    fn level(row: &Row) -> Option<Level> {
        match row {
            Row::Book => Some(Level::Book),
            Row::Part(Some(id)) => Some(Level::Part(id.clone())),
            Row::Chapter(Some(id), _) => Some(Level::Chapter(id.clone())),
            Row::Scene(at, _) => Some(Level::Scene(*at)),
            Row::Part(None) | Row::Chapter(None, _) => None,
        }
    }

    /// For the row under the cursor: how far the targets just below it fall
    /// short of its own (positive) or go past it (negative).
    pub fn gap(&self) -> Option<i64> {
        let level = Self::level(self.row()?)?;
        self.targets.gap(&level)
    }

    /// The words under a row, and its target if it has one.
    pub fn words(&self, row: &Row) -> (i64, Option<Target>) {
        let world = &self.world;
        let target = Self::level(row).and_then(|level| self.targets.target(&level));
        let scene_words = |at: usize| {
            self.scenes
                .get(at)
                .and_then(|scene| scene.version.as_ref())
                .map_or(0, |v| v.words)
        };
        let in_chapter = |chapter: Option<&Id>| -> i64 {
            self.scenes
                .iter()
                .enumerate()
                .filter(|(_, scene)| scene.slot.chapter.as_ref().filter(|id| world.contains(id)) == chapter)
                .map(|(at, _)| scene_words(at))
                .sum()
        };
        let words = match row {
            Row::Book => (0..self.scenes.len()).map(scene_words).sum(),
            Row::Part(part) => plot::chapters_of(world, part.as_ref())
                .iter()
                .map(|chapter| in_chapter(Some(chapter)))
                .sum(),
            Row::Chapter(chapter, _) => in_chapter(chapter.as_ref()),
            Row::Scene(at, _) => scene_words(*at),
        };
        (words, target)
    }

    /// Where a scene stands: `planned` (no prose yet), `drafted` (a model
    /// or agent wrote the current version), `edited` (the author did), or
    /// `final` (the author is done with it); and `STALE` over any of them
    /// when its brief has changed since its prose was written. (TEXT-004)
    /// Over all of them, how the last run to write it failed, while it has
    /// had no version since. (MODEL-007)
    pub fn status(&self, scene: &SceneLine) -> &'static str {
        if let Some(unwritten) = &scene.unwritten {
            return unwritten.word();
        }
        if !scene.stale.is_empty() {
            return "STALE";
        }
        if scene.slot.scene.as_ref().is_some_and(|id| self.world.flag(id, "final")) {
            return "final";
        }
        match &scene.version {
            None => "planned",
            Some(version) if version.writer == crate::tools::AUTHOR => "edited",
            Some(_) => "drafted",
        }
    }

    /// The content levels set on a scene, short: `s2 v1`.
    fn levels(&self, scene: &SceneLine) -> String {
        let Some(id) = &scene.slot.scene else {
            return String::new();
        };
        let Some(kind) = self.world.kind_of(id) else {
            return String::new();
        };
        content::levels_of(&self.world, &kind.id)
            .iter()
            .filter_map(|(key, _)| {
                let value = self.world.number(id, key)?;
                let initial = key.chars().next()?;
                (value > 0).then(|| format!("{initial}{value}"))
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    // ---- drawing ----

    pub fn draw(&mut self, area: Rect, buf: &mut Buffer, focused: bool, theme: &Theme) {
        self.height = area.height as usize;
        if area.width == 0 || area.height == 0 {
            return;
        }
        if self.cursor < self.top {
            self.top = self.cursor;
        } else if self.cursor >= self.top + self.height {
            self.top = self.cursor + 1 - self.height;
        }
        let width = area.width as usize;
        // Numbers sit at the right: `21,480 / 90,000`, and `/ ~2,400` for a
        // share of the level above. Their column is as wide as the widest
        // shown, so a book with no targets yet leaves the room to the names
        // and the status.
        let shown: Vec<((i64, Option<Target>), String)> = self
            .rows
            .iter()
            .skip(self.top)
            .take(self.height)
            .map(|row| {
                let words = self.words(row);
                let text = match words {
                    (0, None) => "—".to_string(),
                    (words, None) => thousands(words),
                    (words, Some(target)) => {
                        let share = if target.own { "" } else { "~" };
                        format!("{} / {share}{}", thousands(words), thousands(target.words))
                    }
                };
                (words, text)
            })
            .collect();
        let numbers = shown
            .iter()
            .map(|(_, text)| text::width(text))
            .max()
            .unwrap_or(1)
            .min(17)
            .min(width / 3);
        let status_width = if width >= 36 { 8 } else { 0 };
        let levels_width = if width >= 56 { 8 } else { 0 };
        for ((line, row), (words, shown)) in self.rows.iter().enumerate().skip(self.top).take(self.height).zip(shown) {
            let y = area.y + (line - self.top) as u16;
            if line == self.cursor {
                buf.set_style(
                    Rect::new(area.x, y, area.width, 1),
                    theme.cursor_style(focused && !self.reading),
                );
            }
            let depth = self.depth(line);
            let indent = 1 + 2 * depth.saturating_sub(1).min(2) + usize::from(depth == 3) * 2;
            let arrow = match row {
                Row::Book => "",
                Row::Part(id) => fold_arrow(!self.closed.contains(&Fold::Part(id.clone()))),
                Row::Chapter(id, _) => fold_arrow(!self.closed.contains(&Fold::Chapter(id.clone()))),
                Row::Scene(..) => "",
            };
            let mut x = area.x + indent as u16;
            if !arrow.is_empty() {
                x = buf.set_stringn(x, y, arrow, 2, Style::new().fg(theme.overlay)).0;
            }
            let right = area.right().saturating_sub(1 + numbers as u16);
            let (scene_extra, status) = match row {
                Row::Scene(at, _) => match self.scenes.get(*at) {
                    Some(scene) => (
                        status_width + levels_width,
                        Some((self.status(scene), self.levels(scene))),
                    ),
                    None => (0, None),
                },
                _ => (0, None),
            };
            let name_room = (right.saturating_sub(x) as usize).saturating_sub(scene_extra + 1);
            let style = match row {
                Row::Scene(..) => Style::new().fg(theme.text),
                _ => Style::new().fg(theme.text).add_modifier(Modifier::BOLD),
            };
            let name = text::fit(&text::clean(&self.name(row), 400), name_room);
            buf.set_stringn(x, y, name, name_room, style);
            if let Some((status, levels)) = status {
                let mut sx = right.saturating_sub(scene_extra as u16);
                if levels_width > 0 {
                    buf.set_stringn(
                        sx,
                        y,
                        text::fit(&levels, levels_width - 1),
                        levels_width - 1,
                        Style::new().fg(theme.peach),
                    );
                    sx += levels_width as u16;
                }
                if status_width > 0 {
                    let colour = match status {
                        "planned" => theme.overlay,
                        "final" => theme.green,
                        "STALE" | "stopped" => theme.peach,
                        "refused" | "cut off" | "failed" => theme.red,
                        _ => theme.subtext,
                    };
                    buf.set_stringn(sx, y, status, status_width, Style::new().fg(colour));
                }
            }
            let (words, target) = words;
            let shown = text::fit(&shown, numbers);
            let nx = area.right().saturating_sub(1 + text::width(&shown) as u16);
            let colour = match (words, target.map(|target| target.words)) {
                (words, Some(target)) if target > 0 && words > target.saturating_add(target / 10) => theme.peach,
                (0, _) => theme.overlay,
                _ => theme.subtext,
            };
            buf.set_stringn(nx, y, shown, numbers, Style::new().fg(colour));
        }
    }
}

fn fold_arrow(open: bool) -> &'static str {
    if open { "▾ " } else { "▸ " }
}

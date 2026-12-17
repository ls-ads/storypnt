#[path = "../src/tui/chord.rs"]
mod chord;
#[path = "../src/tui/draft.rs"]
mod draft;
#[path = "../src/tui/line.rs"]
mod line;
#[path = "../src/tui/overlay.rs"]
mod overlay;
#[path = "../src/tui/pager.rs"]
mod pager;
#[path = "../src/tui/plot.rs"]
mod plot;
#[path = "../src/tui/sheet.rs"]
mod sheet;
#[path = "../src/tui/text.rs"]
mod text;
#[path = "../src/tui/theme.rs"]
mod theme;
#[path = "../src/tui/tree.rs"]
mod tree;

use crate::book::{Book, event_id, scene_id};
use crate::{diff, measure, world::World};
use draft::{DraftPane, Row, Row as DraftRow, Shows};
use overlay::{Overlay, pane};
use plot::PlotPane;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::Style,
};
use serde_json::{Value, json};
use sheet::SheetPane;
use std::sync::Arc;
use theme::Theme;
use tree::{Group, Tree};

#[derive(PartialEq)]
enum Focus {
    Tree,
    Sheet,
}
struct WorldView {
    tree: Tree,
    sheet: SheetPane,
    focus: Focus,
}

fn groups(world: &World) -> Vec<Group> {
    world
        .kinds()
        .iter()
        .map(|kind| Group {
            entries: world.entries(&kind.id),
            kind: kind.clone(),
            locked: Default::default(),
        })
        .collect()
}

#[derive(PartialEq, Copy, Clone)]
enum View {
    World,
    Plot,
    Draft,
}

pub(crate) struct App {
    world: Arc<World>,
    book: Book,
    world_view: WorldView,
    plot: PlotPane,
    draft: DraftPane,
    view: View,
    theme: Theme,
    pending: Value,
    overlay: Option<Overlay>,
    status: String,
    editing: Option<usize>,
    count: Option<usize>,
    g: bool,
    prompt: Option<line::Line>,
    pattern: String,
    compare: bool,
}

include!("../src/tui/app/panes.rs");
include!("../src/tui/app/draft_keys.rs");

impl App {
    pub(crate) fn new(data: Value) -> Self {
        let book = Book::read(data);
        let (world, lines) = book.build();
        let mut app = Self {
            world_view: WorldView {
                tree: Tree::new(groups(&world)),
                sheet: SheetPane::default(),
                focus: Focus::Tree,
            },
            draft: DraftPane::new(world.clone(), lines),
            plot: PlotPane::new(world.clone()),
            world,
            book,
            view: View::Draft,
            theme: Theme::catppuccin_mocha(),
            pending: Value::Null,
            overlay: None,
            status: String::new(),
            editing: None,
            count: None,
            g: false,
            prompt: None,
            pattern: String::new(),
            compare: false,
        };
        app.draft.select(&scene_id(0));
        app.world_view.tree.select(&scene_id(0));
        app.load_pager();
        app
    }

    fn selected(&self) -> Option<usize> {
        match self.view {
            View::Draft => match self.draft.row()? {
                Row::Scene(i, _) => Some(*i),
                _ => None,
            },
            View::Plot => self.plot.event()?.as_str().strip_prefix("event-")?.parse().ok(),
            View::World => self
                .world_view
                .tree
                .object()?
                .id
                .as_str()
                .split_once('-')?
                .1
                .parse()
                .ok(),
        }
    }
    fn switch(&mut self, view: View) {
        let selected = self.selected();
        self.view = view;
        if let Some(i) = selected {
            match view {
                View::World => {
                    self.world_view.tree.select(&scene_id(i));
                }
                View::Draft => {
                    self.draft.select(&scene_id(i));
                    self.load_pager();
                }
                View::Plot => {
                    self.plot.select(&event_id(i));
                }
            }
        }
    }

    fn say(&mut self, text: &str) {
        self.status = text.to_string();
    }
    fn edit_scene(&mut self) {
        let Some(i) = self.selected() else {
            return self.say("Choose a scene to edit");
        };
        self.editing = Some(i);
        let scene = &self.book.scenes[i];
        self.pending = json!({"type":"edit","text":scene.text,"title":scene.title});
    }
    fn save(&mut self) {
        let (world, lines) = self.book.build();
        self.world_view.tree.load(groups(&world));
        self.plot.load(world.clone());
        self.draft.load(world.clone(), lines);
        self.world = world;
        self.draft.shows = Shows::Prose;
        self.compare = false;
        self.load_pager();
        self.pending = json!({"type":"save","title":self.book.title,"scenes":self.book.scenes});
    }
    pub(crate) fn update(&mut self, data: Value) {
        if let (Some(i), Some(text)) = (self.editing.take(), data["text"].as_str()) {
            let scene = &mut self.book.scenes[i];
            if text != scene.text {
                scene.previous = Some(std::mem::replace(&mut scene.text, text.to_owned()));
                scene.edits += 1;
                scene.finished = false;
                self.save();
            }
        } else if data["scenes"].is_array() {
            *self = Self::new(data);
        }
    }
    pub(crate) fn effect(&mut self) -> Value {
        self.pending.take()
    }

    fn toggle_final(&mut self) {
        if let Some(i) = self.selected() {
            let scene = &mut self.book.scenes[i];
            scene.finished = !scene.finished;
            self.save();
        }
    }
    fn undo(&mut self) {
        if let Some(i) = self.selected() {
            let scene = &mut self.book.scenes[i];
            if let Some(old) = &mut scene.previous {
                std::mem::swap(old, &mut scene.text);
                scene.edits += 1;
                scene.finished = false;
                return self.save();
            }
        }
        self.say("No previous edit in this tab");
    }
    fn compare_newest(&mut self) {
        if let Some(i) = self.selected() {
            let s = &self.book.scenes[i];
            if let Some(previous) = &s.previous {
                if self.compare {
                    self.compare = false;
                    self.draft.paged = None;
                    return self.load_pager();
                }
                self.draft.pager.load_compared(
                    "Previous edit",
                    diff::compare(previous, &s.text),
                    s.text.clone(),
                    "c  return".to_string(),
                );
                self.compare = true;
                return;
            }
        }
        self.say("Edit a scene first to compare revisions");
    }
    fn scene_versions(&mut self) {
        self.compare_newest()
    }
    fn move_book_object(&mut self, _: i64) {
        self.say("Part and chapter ordering requires the desktop app")
    }
    fn plan_from_draft(&mut self, _: bool) {
        self.say("Model runs require the desktop app")
    }
    fn copy_scene(&mut self) {
        self.pending = json!({"type":"copy","text":self.draft.pager.text()})
    }
    fn list_scene_checks(&mut self) {
        self.toggle_shows(Shows::Findings)
    }
    fn toggle_shows(&mut self, shows: Shows) {
        self.draft.shows = if self.draft.shows == shows { Shows::Prose } else { shows };
        self.draft.paged = None;
        self.load_pager();
    }
    fn load_pager(&mut self) {
        let row = self.draft.row().cloned();
        if row == self.draft.paged {
            return;
        }
        self.compare = false;
        self.draft.paged = row.clone();
        let Some(Row::Scene(i, _)) = row else {
            self.draft
                .pager
                .load_plain("Choose a scene below to read its prose.".into(), String::new());
            return;
        };
        let s = &self.book.scenes[i];
        match self.draft.shows {
            Shows::Findings => {
                let m = measure::measure(&s.text);
                let median = measure::median(&m.sentences)
                    .map(|v| v.to_string())
                    .unwrap_or("—".into());
                let rhythm = m
                    .sentences
                    .iter()
                    .take(32)
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(" · ");
                self.draft.pager.load_plain(format!("Words in draft  {}\n\nNarration\nSentences  {}\nParagraphs  {}\nMedian words per sentence  {median}\n\nSentence lengths (first 32)\n{rhythm}",m.words,m.sentences.len(),m.paragraphs.len()),"x  return".into());
            }
            Shows::Brief => self.draft.pager.load(
                if s.brief.is_empty() {
                    "No brief supplied.".into()
                } else {
                    s.brief.clone()
                },
                "b  return".into(),
            ),
            _ => {
                let footer = self
                    .draft
                    .scene()
                    .and_then(|line| line.version.as_ref())
                    .map(|v| {
                        format!(
                            "v{} · you · {} words · e edits it",
                            s.edits + 1,
                            crate::world::thousands(v.words)
                        )
                    })
                    .unwrap_or_default();
                self.draft.pager.load(s.text.clone(), footer);
            }
        }
    }

    fn motion(&mut self, n: isize) {
        match self.view {
            View::World if self.world_view.focus == Focus::Sheet => self.world_view.sheet.move_by(n),
            View::World => self.world_view.tree.move_by(n),
            View::Plot if self.plot.on_impacts => self.plot.move_impact(n),
            View::Plot => self.plot.move_by(n),
            View::Draft if self.draft.reading => self.draft.pager.scroll(n),
            View::Draft => {
                self.draft.move_by(n);
                self.load_pager();
            }
        }
    }
    fn search(&mut self, forwards: bool) {
        if self.pattern.is_empty() {
            return;
        }
        let found = match self.view {
            View::World => {
                let (rows, lines, cursor) = self.world_view.tree.every_line();
                overlay::next_match(&lines, cursor, &self.pattern, forwards)
                    .map(|i| self.world_view.tree.reveal(rows[i]))
            }
            View::Plot => overlay::next_match(&self.plot.search_lines(), self.plot.cursor(), &self.pattern, forwards)
                .map(|i| self.plot.go_to(i)),
            View::Draft if self.draft.reading => {
                let pager = &mut self.draft.pager;
                overlay::next_holding(&pager.lines_holding(&self.pattern), pager.top(), forwards)
                    .map(|i| pager.go_to(i))
            }
            View::Draft => {
                overlay::next_match(&self.draft.search_lines(), self.draft.cursor(), &self.pattern, forwards).map(|i| {
                    self.draft.go_to(i);
                    self.load_pager()
                })
            }
        };
        if found.is_none() {
            self.say("No matches")
        }
    }

    pub(crate) fn key(&mut self, key: KeyEvent, height: u16) -> bool {
        use KeyCode::*;
        self.status.clear();
        if let Some(help) = &mut self.overlay {
            match key.code {
                Char('j') | Down => {
                    help.scroll(1);
                }
                Char('k') | Up => {
                    help.scroll(-1);
                }
                _ => self.overlay = None,
            }
            return false;
        }
        if let Some(input) = &mut self.prompt {
            match key.code {
                Esc => self.prompt = None,
                Enter => {
                    self.pattern = input.text().to_owned();
                    self.prompt = None;
                    self.search(true);
                }
                _ => {
                    input.on_key(key);
                }
            }
            return false;
        }
        if !self.g
            && let Char(c @ '0'..='9') = key.code
            && (c != '0' || self.count.is_some())
        {
            self.count = Some((self.count.unwrap_or(0) * 10 + c as usize - '0' as usize).min(99999));
            return false;
        }
        let count = self.count.take();
        let n = count.unwrap_or(1) as isize;
        if std::mem::take(&mut self.g) {
            match key.code {
                Char('t') | Char('T') => {
                    let views = [View::World, View::Plot, View::Draft];
                    let i = count
                        .map(|n| n.saturating_sub(1))
                        .unwrap_or_else(|| (self.view as usize + if key.code == Char('T') { 2 } else { 1 }) % 3);
                    if let Some(v) = views.get(i) {
                        self.switch(*v)
                    } else {
                        self.say("Run and Review require the desktop app")
                    }
                }
                Char('g') => {
                    self.motion(-1_000_000);
                    self.motion(n - 1)
                }
                Char('s') => self.switch(View::Draft),
                _ => {}
            }
            return false;
        }
        let half = (height / 2) as isize;
        match key.code {
            Char('q') => return true,
            Char('g') => {
                self.g = true;
                self.count = count;
            }
            Char('?') => {
                self.overlay = Some(Overlay::from_lines(
                    "Storypnt · manuscript",
                    [
                        "gt / gT   next / previous view",
                        "1gt World   2gt Plot   3gt Draft",
                        "j k  move    gg G  first / last",
                        "Tab  other pane   /  search   n N  repeat",
                        "Draft · e edit   x measure   b brief",
                        "u undo / redo    c compare    s final",
                        "y copy   Enter read    h return",
                        "Plot · w b columns    t switch order",
                        "One event per scene in the browser.",
                        "Run and Review need the desktop app.",
                        "Esc close help    q quit",
                    ]
                    .map(String::from)
                    .to_vec(),
                ))
            }
            Char('/') => self.prompt = Some(line::Line::new("")),
            Char('n') | Char('N') => self.search(key.code == Char('n')),
            Char('j') | Down => self.motion(n),
            Char('k') | Up => self.motion(-n),
            Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => self.motion(half),
            Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => self.motion(-half),
            PageDown => self.motion(half * 2),
            PageUp => self.motion(-half * 2),
            Home => self.motion(-1_000_000),
            End | Char('G') => {
                if count.is_some() {
                    self.motion(-1_000_000);
                    self.motion(n - 1)
                } else {
                    self.motion(1_000_000)
                }
            }
            Char('u') => self.undo(),
            Esc => {
                self.draft.reading = false;
                self.plot.on_impacts = false;
                self.world_view.focus = Focus::Tree;
            }
            code => match self.view {
                View::Draft => self.on_draft_key(code, n),
                View::Plot => match code {
                    Char('w') | Right => self.plot.next_column(true),
                    Char('b') | Left => self.plot.next_column(false),
                    Char('0') => self.plot.first_column(),
                    Char('t') => self.plot.switch_order(),
                    Char('i') | Tab | BackTab => self.plot.on_impacts = !self.plot.on_impacts,
                    Enter => self.switch(View::World),
                    _ => {}
                },
                View::World => match code {
                    Char('h') | Left => self.world_view.tree.close(),
                    Char('l') | Right => self.world_view.tree.open(),
                    Enter if self.world_view.tree.object().is_none() => self.world_view.tree.toggle(),
                    Enter | Tab | BackTab => {
                        self.world_view.focus = if self.world_view.focus == Focus::Tree {
                            Focus::Sheet
                        } else {
                            Focus::Tree
                        }
                    }
                    Char('e') => self.edit_scene(),
                    _ => {}
                },
            },
        }
        false
    }

    pub(crate) fn draw(&mut self, frame: &mut Frame) {
        let [top, main, bottom] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(1), Constraint::Length(1)]).areas(frame.area());
        let mut x = 0;
        for (i, label) in ["1 World ", "2 Plot ", "3 Draft "].iter().enumerate() {
            let style = if i == self.view as usize {
                self.theme.badge(self.theme.mauve)
            } else {
                Style::new().fg(self.theme.subtext)
            };
            frame.buffer_mut().set_string(x, top.y, label, style);
            x += label.len() as u16;
        }
        frame.buffer_mut().set_stringn(
            x + 1,
            top.y,
            text::clean(&self.book.title, 160),
            top.width.saturating_sub(x + 1) as usize,
            Style::new().fg(self.theme.text),
        );
        match self.view {
            View::World => {
                let sheet = self.world_view.tree.object().and_then(|o| self.world.sheet(&o.id));
                self.world_view.sheet.load(sheet, Default::default());
                self.draw_world(frame, main);
            }
            View::Plot => self.draw_plot(frame, main),
            View::Draft => self.draw_draft(frame, main),
        }
        if let Some(help) = &mut self.overlay {
            help.draw(frame, main, &self.theme);
        }
        let info = if let Some(prompt) = &self.prompt {
            format!("/{}", prompt.window(bottom.width.saturating_sub(1) as usize).0)
        } else if !self.status.is_empty() {
            self.status.clone()
        } else if self.g || self.count.is_some() {
            format!(
                "{}{}",
                self.count.map(|n| n.to_string()).unwrap_or_default(),
                if self.g { "g" } else { "" }
            )
        } else {
            match self.view {
                View::Draft => {
                    "e Edit · x Measure · ? Help · gt Views · j/k Move · / Search · Tab Read · y Copy · q Quit"
                }
                View::World => "gt Views · ? Help · j/k Move · h/l Fold · Tab Fields · gs Draft · q Quit",
                View::Plot => "gt Views · ? Help · j/k Move · w/b Columns · t Order · gs Draft · q Quit",
            }
            .to_string()
        };
        frame.buffer_mut().set_stringn(
            0,
            bottom.y,
            info,
            bottom.width as usize,
            Style::new().fg(self.theme.mauve),
        );
    }
}

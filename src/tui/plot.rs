//! The Plot view: events down the screen, in telling order or in story
//! time, each arc a lane marked where the event is on it, their magnitude
//! and tension, and the techniques that cover them; below, what the
//! selected event does to whom, and the fortune lines. Everything is worked out from
//! the world each time it changes, so moving an event redraws it all.
//! (PLOT-001, PLOT-005, PLOT-006, PLOT-007, PLOT-009, PLOT-011, KNOW-004)

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use super::text;
use super::theme::Theme;
use crate::content;
use crate::model::{Id, Shape, Side, Value};
use crate::plot;
use crate::tools::Order;
use crate::world::{World, first_name, signed};

/// The dials shown when the content columns are not. The content dials
/// follow them in an event line's dials, as many as the story has. (D-035)
const PLOT_KEYS: [&str; 2] = ["magnitude", "tension"];
/// How wide one arc's lane is.
const LANE: usize = 5;
/// How wide the magnitude bar is.
const BAR: usize = 10;
/// The fewest columns an event's name keeps before dial columns give way.
const LEAST_NAME: usize = 10;
/// Spark characters, lowest to highest.
const SPARKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// A column the cursor can be on, besides the event's name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Column {
    /// An arc's lane: `Space` puts the event on the arc or takes it off.
    Lane(usize),
    /// A dial of the event, by its place among the pane's dials: `h` and `l`
    /// change it.
    Dial(usize),
}

/// A dial an event line carries: its field's key and, for a content level,
/// the content dial it is a level of.
struct DialKey {
    key: String,
    content: Option<String>,
}

/// How an event stands to an arc's lane.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mark {
    /// The event belongs to the arc.
    On,
    /// It does not, but it has an impact on the arc.
    Touched,
    /// The arc is under way: it has events before and after this one.
    Running,
    Off,
}

/// A chapter's heading in telling order, or the heading of the events in
/// no chapter.
pub struct ChapterLine {
    pub id: Option<Id>,
    pub title: String,
    pub events: usize,
    /// The highest magnitude and tension of its events, with their words.
    pub peak_magnitude: Option<String>,
    pub peak_tension: Option<String>,
    pub open: bool,
}

pub struct EventLine {
    pub id: Id,
    /// Its place in the order shown, from 1.
    pub number: usize,
    pub name: String,
    /// Told early or late against story time: a flashback, or a flash
    /// forward.
    pub late: bool,
    /// What happens to the cast rather than what they do.
    pub world: bool,
    marks: Vec<Mark>,
    /// What the event holds for each of the pane's dials, in their order.
    dials: Vec<Option<i64>>,
    /// For each content level set above the ceiling over the event: the
    /// level it is held to, and the words naming the ceiling. (D-035)
    held: Vec<Option<(i64, String)>>,
    pub techniques: String,
}

impl EventLine {
    /// The event's own level on dial `at`, the level it is held to and what
    /// holds it, if its own is above a ceiling over it.
    pub fn held(&self, at: usize) -> Option<(i64, i64, &str)> {
        let (to, by) = self.held.get(at)?.as_ref()?;
        Some(((*self.dials.get(at)?)?, *to, by.as_str()))
    }
}

pub enum Line {
    Chapter(ChapterLine),
    Event(EventLine),
}

/// What the cursor was on, so it can be found again after a reload.
#[derive(Clone, Debug, PartialEq)]
enum Spot {
    Chapter(Option<Id>),
    Event(Id),
}

pub struct PlotPane {
    world: Arc<World>,
    pub order: Order,
    lines: Vec<Line>,
    /// The arcs, one lane each, with the short name heading the lane.
    lanes: Vec<(Id, String)>,
    /// How many lanes fitted when last drawn.
    lanes_shown: usize,
    /// How many dial columns fitted when last drawn.
    dials_fit: usize,
    cursor: usize,
    top: usize,
    height: usize,
    /// Where `v` was pressed: the selection runs from there to the cursor.
    pub anchor: Option<Id>,
    /// The events `dd` took out, for `p` and `P` to put back.
    pub cut: Vec<Id>,
    /// Which column `w` and `b` have reached.
    column: usize,
    /// Show the content dials in place of magnitude and tension (`C`).
    pub content: bool,
    /// Every dial an event line carries: magnitude and tension, then each
    /// content level events hold, the author's own included.
    dial_keys: Vec<DialKey>,
    folded: HashSet<Option<Id>>,
    /// The cursor is in the impact pane (`i`).
    pub on_impacts: bool,
    impact_cursor: usize,
    /// The dials of one dynamic object across the book, kept while the
    /// world stays the same: working them out walks every event.
    dial_lines: Option<(Id, Vec<DialLine>)>,
    /// The fortune lines, kept in the same way.
    fortunes: Option<Fortunes>,
    /// The events in telling order, as last worked out.
    told: Vec<Id>,
}

/// One dial across the book: its label, and where it stands after each
/// event in the telling.
type DialLine = (String, Vec<i64>);

/// The fortune lines of the lower pane, worked out once for each world, as
/// the dial lines are: walking every event for everyone moved is more than
/// a keystroke can wait for on a big story.
struct Fortunes {
    /// Each event's place in the telling.
    told: HashMap<Id, usize>,
    /// Who each event moves.
    moves: HashMap<Id, Vec<Id>>,
    /// Everyone an event moves, most moved first, with their fortune after
    /// each event in the telling. (PLOT-006)
    lines: Vec<(Id, Vec<i64>)>,
}

impl Fortunes {
    fn of(world: &World, told: &[Id]) -> Fortunes {
        let by_event = plot::impacts_by_event(world);
        let mut totals: HashMap<&Id, i64> = HashMap::new();
        for impacts in by_event.values() {
            for (target, amount) in impacts {
                *totals.entry(target).or_default() += amount.abs();
            }
        }
        let mut ranked: Vec<(i64, &Id)> = totals.into_iter().map(|(target, total)| (total, target)).collect();
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
        // Every line in one walk through the telling: a running sum each.
        let rank: HashMap<&Id, usize> = ranked
            .iter()
            .enumerate()
            .map(|(at, (_, target))| (*target, at))
            .collect();
        let mut sums = vec![0; ranked.len()];
        let mut lines: Vec<Vec<i64>> = vec![Vec::with_capacity(told.len()); ranked.len()];
        for event in told {
            for (target, amount) in by_event.get(event).into_iter().flatten() {
                if let Some(at) = rank.get(target) {
                    sums[*at] += amount;
                }
            }
            for (line, sum) in lines.iter_mut().zip(&sums) {
                line.push(*sum);
            }
        }
        let lines = ranked.iter().map(|(_, target)| (*target).clone()).zip(lines).collect();
        let moves = by_event
            .iter()
            .map(|(event, impacts)| {
                (
                    event.clone(),
                    impacts.iter().map(|(target, _)| target.clone()).collect(),
                )
            })
            .collect();
        Fortunes {
            told: told.iter().enumerate().map(|(at, event)| (event.clone(), at)).collect(),
            moves,
            lines,
        }
    }
}

/// A chapter's events (or, with no chapter, those in none), each with its
/// place in the telling.
type ChapterEvents<'a> = (Option<Id>, Vec<(usize, &'a Id)>);

impl PlotPane {
    pub fn new(world: Arc<World>) -> PlotPane {
        let mut pane = PlotPane {
            world,
            order: Order::Telling,
            lines: Vec::new(),
            lanes: Vec::new(),
            lanes_shown: usize::MAX,
            dials_fit: usize::MAX,
            cursor: 0,
            top: 0,
            height: 0,
            anchor: None,
            cut: Vec::new(),
            column: 0,
            content: false,
            dial_keys: Vec::new(),
            folded: HashSet::new(),
            on_impacts: false,
            impact_cursor: 0,
            dial_lines: None,
            fortunes: None,
            told: Vec::new(),
        };
        pane.build();
        pane
    }

    /// Show a changed world, keeping the cursor on what it was on.
    pub fn load(&mut self, world: Arc<World>) {
        let spot = self.spot();
        self.world = world;
        self.dial_lines = None;
        self.fortunes = None;
        self.build();
        if let Some(Spot::Event(id)) = &spot {
            self.select(id);
        } else if let Some(spot) = spot
            && let Some(at) = self.lines.iter().position(|line| line_spot(line) == spot)
        {
            self.cursor = at;
        }
        self.cursor = self.cursor.min(self.lines.len().saturating_sub(1));
        self.impact_cursor = self.impact_cursor.min(self.impacts().len().saturating_sub(1));
    }

    /// From telling order to story time, or back.
    pub fn switch_order(&mut self) {
        let spot = self.spot();
        self.order = match self.order {
            Order::Telling => Order::Time,
            Order::Time => Order::Telling,
        };
        self.build();
        if let Some(Spot::Event(id)) = spot {
            self.select(&id);
        }
    }

    fn spot(&self) -> Option<Spot> {
        self.lines.get(self.cursor).map(line_spot)
    }

    /// Work out every line from the world.
    fn build(&mut self) {
        let world = self.world.clone();
        let told = plot::telling(&world);
        let late = plot::out_of_time(&world, &told);
        let shown = match self.order {
            Order::Telling => told.clone(),
            Order::Time => plot::story_time(&world, &told),
        };

        self.lanes = world
            .objects_of_key("arc")
            .iter()
            .map(|arc| (arc.id.clone(), lane_name(world.name(&arc.id))))
            .collect();
        let rank: HashMap<&Id, usize> = shown.iter().enumerate().map(|(rank, id)| (id, rank)).collect();
        // Each arc runs from its first event to its last, in the order shown.
        let mut spans: Vec<Option<(usize, usize)>> = vec![None; self.lanes.len()];
        let lane_of: HashMap<&Id, usize> = self.lanes.iter().enumerate().map(|(at, (id, _))| (id, at)).collect();
        let mut on: HashMap<&Id, HashSet<usize>> = HashMap::new();
        for event in &shown {
            for arc in world.references(event, "arcs") {
                if let Some(lane) = lane_of.get(&arc) {
                    on.entry(event).or_default().insert(*lane);
                    let at = rank[event];
                    let span = spans[*lane].get_or_insert((at, at));
                    span.0 = span.0.min(at);
                    span.1 = span.1.max(at);
                }
            }
        }
        let mut touched: HashMap<Id, HashSet<usize>> = HashMap::new();
        for impact in world.objects_of_key("impact") {
            if let (Some(event), Some(target)) = (
                world.reference(&impact.id, "event"),
                world.reference(&impact.id, "target"),
            ) && let Some(lane) = lane_of.get(&target)
            {
                touched.entry(event).or_default().insert(*lane);
            }
        }
        let techniques = technique_spans(&world, &told);
        let tell_rank: HashMap<&Id, usize> = told.iter().enumerate().map(|(rank, id)| (id, rank)).collect();
        let event_kind = world.kind_by_key("event").map(|kind| kind.id.clone());
        let levels = event_kind.map_or_else(Vec::new, |kind| content::levels_of(&world, &kind));
        self.dial_keys = PLOT_KEYS
            .iter()
            .map(|key| DialKey {
                key: key.to_string(),
                content: None,
            })
            .chain(levels.into_iter().map(|(key, content)| DialKey {
                key,
                content: Some(content),
            }))
            .collect();
        let dial_keys = &self.dial_keys;

        let event_line = |event: &Id, number: usize| -> EventLine {
            let at = rank[event];
            let (on, touched) = (on.get(event), touched.get(event));
            let marks = (0..self.lanes.len())
                .map(|lane| {
                    if on.is_some_and(|lanes| lanes.contains(&lane)) {
                        Mark::On
                    } else if touched.is_some_and(|lanes| lanes.contains(&lane)) {
                        Mark::Touched
                    } else if spans[lane].is_some_and(|(first, last)| first < at && at < last) {
                        Mark::Running
                    } else {
                        Mark::Off
                    }
                })
                .collect();
            let dials: Vec<Option<i64>> = dial_keys.iter().map(|dial| world.number(event, &dial.key)).collect();
            let held = dial_keys
                .iter()
                .zip(&dials)
                .map(|(dial, own)| {
                    let (own, content) = ((*own)?, dial.content.as_ref()?);
                    let (ceiling, by) = content::ceiling(&world, event, content)?;
                    (own > ceiling).then_some((ceiling, by))
                })
                .collect();
            let told_at = tell_rank.get(event).copied().unwrap_or(usize::MAX);
            let covering: Vec<&str> = techniques
                .iter()
                .filter(|(first, last, _)| *first <= told_at && told_at <= *last)
                .map(|(_, _, label)| label.as_str())
                .collect();
            EventLine {
                id: event.clone(),
                number,
                name: world.name(event).to_string(),
                late: late.contains(event),
                world: world.choice(event, "scope") == Some("world"),
                marks,
                dials,
                held,
                techniques: covering.join(" "),
            }
        };

        let chapters = plot::chapters(&world);
        let mut lines = Vec::new();
        if self.order == Order::Time || chapters.is_empty() {
            for (at, event) in shown.iter().enumerate() {
                lines.push(Line::Event(event_line(event, at + 1)));
            }
        } else {
            let mut groups: Vec<ChapterEvents> = chapters.iter().map(|id| (Some(id.clone()), Vec::new())).collect();
            let chapter_rank: HashMap<&Id, usize> = chapters.iter().enumerate().map(|(rank, id)| (id, rank)).collect();
            let mut loose = Vec::new();
            for (at, event) in shown.iter().enumerate() {
                match world
                    .reference(event, "chapter")
                    .and_then(|chapter| chapter_rank.get(&chapter).copied())
                {
                    Some(group) => groups[group].1.push((at, event)),
                    None => loose.push((at, event)),
                }
            }
            if !loose.is_empty() {
                groups.push((None, loose));
            }
            for (number, (chapter, events)) in groups.into_iter().enumerate() {
                let open = !self.folded.contains(&chapter);
                let peak = |key: &str| {
                    let most = events.iter().filter_map(|(_, event)| world.number(event, key)).max()?;
                    Some(with_words(&world, "event", key, most))
                };
                let title = match &chapter {
                    Some(id) => format!("{}  {}", number + 1, world.name(id)),
                    None => "in no chapter".to_string(),
                };
                lines.push(Line::Chapter(ChapterLine {
                    id: chapter.clone(),
                    title,
                    events: events.len(),
                    peak_magnitude: peak("magnitude"),
                    peak_tension: peak("tension"),
                    open,
                }));
                if open {
                    for (at, event) in events {
                        lines.push(Line::Event(event_line(event, at + 1)));
                    }
                }
            }
        }
        self.lines = lines;
        self.told = told;
        self.cursor = self.cursor.min(self.lines.len().saturating_sub(1));
    }

    // ---- what the cursor is on ----

    pub fn line(&self) -> Option<&Line> {
        self.lines.get(self.cursor)
    }

    /// The event under the cursor.
    pub fn event(&self) -> Option<&Id> {
        match self.line()? {
            Line::Event(event) => Some(&event.id),
            Line::Chapter(_) => None,
        }
    }

    /// The chapter heading under the cursor: the chapter, or `None` for the
    /// heading of the events in no chapter.
    pub fn chapter(&self) -> Option<Option<&Id>> {
        match self.line()? {
            Line::Chapter(chapter) => Some(chapter.id.as_ref()),
            Line::Event(_) => None,
        }
    }

    /// The events selected with `v`, in the order shown; without `v`, the
    /// event under the cursor.
    pub fn selection(&self) -> Vec<Id> {
        let Some(here) = self.event() else { return Vec::new() };
        let Some(anchor) = &self.anchor else {
            return vec![here.clone()];
        };
        let index = |id: &Id| {
            self.lines
                .iter()
                .position(|line| matches!(line, Line::Event(event) if event.id == *id))
        };
        let (Some(a), Some(b)) = (index(anchor), Some(self.cursor)) else {
            return vec![here.clone()];
        };
        let (from, to) = (a.min(b), a.max(b));
        self.lines[from..=to]
            .iter()
            .filter_map(|line| match line {
                Line::Event(event) => Some(event.id.clone()),
                Line::Chapter(_) => None,
            })
            .collect()
    }

    /// The columns `w` and `b` step through: the lanes that fit, then the dials
    /// that fit.
    pub fn columns(&self) -> Vec<Column> {
        let lanes = self.lanes.len().min(self.lanes_shown);
        (0..lanes)
            .map(Column::Lane)
            .chain(self.dials_shown().take(self.dials_fit).map(Column::Dial))
            .collect()
    }

    /// The dials the columns show: magnitude and tension, or with `C` the
    /// content levels.
    fn dials_shown(&self) -> std::ops::Range<usize> {
        if self.content {
            PLOT_KEYS.len()..self.dial_keys.len().max(PLOT_KEYS.len())
        } else {
            0..PLOT_KEYS.len()
        }
    }

    /// The key of the field behind dial `at`.
    pub fn dial_key(&self, at: usize) -> &str {
        self.dial_keys.get(at).map_or("magnitude", |dial| dial.key.as_str())
    }

    pub fn column(&self) -> Column {
        let columns = self.columns();
        let first_dial = columns
            .iter()
            .position(|column| matches!(column, Column::Dial(_)))
            .unwrap_or(0);
        columns
            .get(self.column)
            .or(columns.get(first_dial))
            .copied()
            .unwrap_or(Column::Dial(0))
    }

    /// Step to the next column, or the one before.
    pub fn next_column(&mut self, forwards: bool) {
        let count = self.columns().len().max(1);
        let now = self
            .columns()
            .iter()
            .position(|column| *column == self.column())
            .unwrap_or(0);
        self.column = if forwards {
            (now + 1) % count
        } else {
            (now + count - 1) % count
        };
    }

    /// Put the column on the first of all, as `0` goes to the start of a
    /// line in vi.
    pub fn first_column(&mut self) {
        self.column = 0;
    }

    /// Put the column on the first dial: what `C` and a fresh view start on.
    pub fn first_dial(&mut self) {
        self.column = self
            .columns()
            .iter()
            .position(|column| matches!(column, Column::Dial(_)))
            .unwrap_or(0);
    }

    /// The arc of a lane.
    pub fn lane(&self, lane: usize) -> Option<&Id> {
        self.lanes.get(lane).map(|(id, _)| id)
    }

    /// The impacts of the event under the cursor, in the order made.
    pub fn impacts(&self) -> Vec<Id> {
        match self.event() {
            Some(event) => self.world.pointing_at("impact", "event", event),
            None => Vec::new(),
        }
    }

    /// The impact under the cursor in the impact pane.
    pub fn impact(&self) -> Option<Id> {
        self.impacts().get(self.impact_cursor).cloned()
    }

    pub fn select_impact(&mut self, impact: &Id) {
        if let Some(at) = self.impacts().iter().position(|id| id == impact) {
            self.impact_cursor = at;
        }
    }

    pub fn move_impact(&mut self, delta: isize) {
        let last = self.impacts().len().saturating_sub(1);
        self.impact_cursor = self.impact_cursor.saturating_add_signed(delta).min(last);
    }

    /// Put the impact cursor on line `index`, or the last line if it is past
    /// the end: `G` asks for the largest number there is.
    pub fn go_to_impact(&mut self, index: usize) {
        self.impact_cursor = index.min(self.impacts().len().saturating_sub(1));
    }

    pub fn impact_cursor(&self) -> usize {
        self.impact_cursor
    }

    /// Every impact's line in the impacts pane: what `/` searches there.
    pub fn impact_lines(&self) -> Vec<String> {
        self.impacts()
            .iter()
            .map(|impact| impact_line(&self.world, impact))
            .collect()
    }

    // ---- moving ----

    pub fn move_by(&mut self, delta: isize) {
        let last = self.lines.len().saturating_sub(1);
        let before = self.cursor;
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
        if before != self.cursor {
            self.impact_cursor = 0;
        }
    }

    pub fn go_to(&mut self, index: usize) {
        self.cursor = index.min(self.lines.len().saturating_sub(1));
        self.impact_cursor = 0;
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn half_page(&self) -> isize {
        (self.height / 2).max(1) as isize
    }

    /// Put the cursor on `event`, opening its chapter if it is folded.
    pub fn select(&mut self, event: &Id) -> bool {
        let find = |lines: &[Line]| {
            lines
                .iter()
                .position(|line| matches!(line, Line::Event(found) if found.id == *event))
        };
        if find(&self.lines).is_none() && self.world.contains(event) {
            let chapter = self.world.reference(event, "chapter");
            let chapter = chapter.filter(|id| self.world.contains(id));
            if self.folded.remove(&chapter) {
                self.build();
            }
        }
        match find(&self.lines) {
            Some(at) => {
                if at != self.cursor {
                    self.impact_cursor = 0;
                }
                self.cursor = at;
                true
            }
            None => false,
        }
    }

    /// Every line's words: what `/` searches.
    pub fn search_lines(&self) -> Vec<String> {
        self.lines
            .iter()
            .map(|line| match line {
                Line::Chapter(chapter) => chapter.title.clone(),
                Line::Event(event) => event.name.clone(),
            })
            .collect()
    }

    // ---- folds (PLOT-009) ----

    /// The chapter the cursor is in: its heading's, or its event's.
    fn chapter_here(&self) -> Option<Option<Id>> {
        let mut at = self.cursor.min(self.lines.len().checked_sub(1)?);
        loop {
            if let Line::Chapter(chapter) = &self.lines[at] {
                return Some(chapter.id.clone());
            }
            at = at.checked_sub(1)?;
        }
    }

    /// Fold (`Some(false)`), open (`Some(true)`) or turn over (`None`) the
    /// chapter the cursor is in. The cursor goes to its heading.
    pub fn fold(&mut self, open: Option<bool>) {
        let Some(chapter) = self.chapter_here() else { return };
        let is_open = !self.folded.contains(&chapter);
        let open = open.unwrap_or(!is_open);
        if open {
            self.folded.remove(&chapter);
        } else {
            self.folded.insert(chapter.clone());
        }
        self.build();
        if let Some(at) = self
            .lines
            .iter()
            .position(|line| line_spot(line) == Spot::Chapter(chapter.clone()))
        {
            self.cursor = at;
        }
    }

    /// Fold every chapter, or open every one.
    pub fn fold_all(&mut self, open: bool) {
        let chapter = self.chapter_here();
        if open {
            self.folded.clear();
        } else {
            for line in &self.lines {
                if let Line::Chapter(heading) = line {
                    self.folded.insert(heading.id.clone());
                }
            }
        }
        self.build();
        if let Some(chapter) = chapter
            && let Some(at) = self
                .lines
                .iter()
                .position(|line| line_spot(line) == Spot::Chapter(chapter.clone()))
        {
            self.cursor = at;
        }
    }

    pub fn has_chapters(&self) -> bool {
        self.lines.iter().any(|line| matches!(line, Line::Chapter(_)))
    }

    // ---- drawing ----

    pub fn title(&self) -> String {
        let order = match self.order {
            Order::Telling => "telling order",
            Order::Time => "story time",
        };
        let events = match self.world.objects_of_key("event").len() {
            1 => "1 event".to_string(),
            count => format!("{count} events"),
        };
        format!("plot · {order} · {events}")
    }

    /// The title of the lower pane: the event under the cursor.
    pub fn detail_title(&self) -> String {
        match self.line() {
            Some(Line::Event(event)) => format!("{}  {}", event.number, event.name),
            Some(Line::Chapter(chapter)) => chapter.title.clone(),
            None => "event".to_string(),
        }
    }

    pub fn draw(&mut self, area: Rect, buf: &mut Buffer, focused: bool, theme: &Theme) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let width = area.width as usize;
        if self.lines.is_empty() {
            let hints = ["No events yet.", "Press o to add the first: what happens, in a line."];
            for (at, hint) in hints.iter().enumerate().take(area.height as usize) {
                let room = width.saturating_sub(2);
                buf.set_stringn(
                    area.x + 1,
                    area.y + at as u16,
                    text::fit(hint, room),
                    room,
                    Style::new().fg(theme.overlay),
                );
            }
            return;
        }
        let layout = self.layout(width);
        self.lanes_shown = layout.lanes;
        self.dials_fit = layout.dials;
        self.height = (area.height as usize).saturating_sub(1);
        if self.cursor < self.top {
            self.top = self.cursor;
        } else if self.cursor >= self.top + self.height.max(1) {
            self.top = self.cursor + 1 - self.height.max(1);
        }

        // The heading line names the columns; the one `w` is on is lit.
        let column = self.column();
        let y = area.y;
        let mut x = area.x + layout.name_x as u16;
        buf.set_stringn(
            area.x,
            y,
            format!("{:>w$}", "#", w = layout.number),
            width,
            Style::new().fg(theme.overlay),
        );
        buf.set_stringn(x, y, "event", layout.name, Style::new().fg(theme.overlay));
        x += layout.name as u16 + 1;
        for (lane, (_, name)) in self.lanes.iter().enumerate().take(layout.lanes) {
            let lit = column == Column::Lane(lane);
            buf.set_stringn(x, y, text::fit(name, LANE - 1), LANE - 1, heading_style(lit, theme));
            x += LANE as u16;
        }
        for (at, width) in self.dial_columns().into_iter().take(layout.dials) {
            let lit = column == Column::Dial(at);
            buf.set_stringn(
                x,
                y,
                text::fit(dial_heading(self.dial_key(at)), width - 1),
                width - 1,
                heading_style(lit, theme),
            );
            x += width as u16;
        }
        if layout.techniques > 0 {
            buf.set_stringn(x, y, "technique", layout.techniques, Style::new().fg(theme.overlay));
        }

        let selected: HashSet<Id> = if self.anchor.is_some() {
            self.selection().into_iter().collect()
        } else {
            HashSet::new()
        };
        for (row, line) in self.lines.iter().enumerate().skip(self.top).take(self.height) {
            let y = area.y + 1 + (row - self.top) as u16;
            if row == self.cursor {
                buf.set_style(
                    Rect::new(area.x, y, area.width, 1),
                    theme.cursor_style(focused && !self.on_impacts),
                );
            }
            match line {
                Line::Chapter(chapter) => draw_chapter(buf, area, y, chapter, theme),
                Line::Event(event) => {
                    if selected.contains(&event.id) && row != self.cursor {
                        buf.set_style(Rect::new(area.x, y, area.width, 1), theme.cursor_style(false));
                    }
                    let cut = self.cut.contains(&event.id);
                    self.draw_event(buf, area, y, event, &layout, row == self.cursor, cut, theme);
                }
            }
        }
    }

    /// The dial columns shown, each with its width.
    fn dial_columns(&self) -> Vec<(usize, usize)> {
        self.dials_shown()
            .map(|at| match self.dial_key(at) {
                "magnitude" => (at, BAR + 1),
                "tension" => (at, 8),
                _ => (at, 5),
            })
            .collect()
    }

    fn layout(&self, width: usize) -> Layout {
        let count = self.lines.iter().filter(|line| matches!(line, Line::Event(_))).count();
        let number = count.max(1).to_string().len().max(2);
        let name_x = number + 2;
        // On a narrow screen the event's name keeps a few columns, and the
        // dial columns that would leave it less are not drawn, from the
        // right, rather than drawn over the border.
        let mut columns = self.dial_columns();
        let dials_width = |columns: &[(usize, usize)]| columns.iter().map(|(_, width)| width).sum::<usize>();
        while !columns.is_empty() && name_x + 1 + dials_width(&columns) + LEAST_NAME > width {
            columns.pop();
        }
        let fixed = name_x + 1 + dials_width(&columns);
        // The name keeps at least 16 columns; lanes take what is left.
        let lanes = self.lanes.len().min(width.saturating_sub(fixed + 16) / LANE);
        let mut name = width.saturating_sub(fixed + lanes * LANE);
        let techniques = if name >= 34 { 10.min(name - 24) } else { 0 };
        name -= techniques;
        Layout {
            number,
            name_x,
            name,
            lanes,
            dials: columns.len(),
            techniques,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_event(
        &self,
        buf: &mut Buffer,
        area: Rect,
        y: u16,
        event: &EventLine,
        layout: &Layout,
        here: bool,
        cut: bool,
        theme: &Theme,
    ) {
        let width = area.width as usize;
        let number = format!("{:>w$}", event.number, w = layout.number);
        buf.set_stringn(area.x, y, number, width, Style::new().fg(theme.overlay));
        let mark_x = area.x + layout.number as u16 + 1;
        if cut {
            buf.set_stringn(mark_x, y, "✂", 1, Style::new().fg(theme.peach));
        } else if event.late {
            buf.set_stringn(mark_x, y, "↶", 1, Style::new().fg(theme.peach));
        }
        let x = area.x + layout.name_x as u16;
        let tag = if event.world { " world" } else { "" };
        let room = layout.name.saturating_sub(text::width(tag) + 1);
        let colour = if cut { theme.overlay } else { theme.text };
        let (end, _) = buf.set_stringn(
            x,
            y,
            text::fit(&text::clean(&event.name, 400), room),
            room,
            Style::new().fg(colour),
        );
        if event.world {
            buf.set_stringn(end, y, tag, text::width(tag), Style::new().fg(theme.teal));
        }
        let column = self.column();
        let mut x = x + layout.name as u16 + 1;
        for (lane, mark) in event.marks.iter().enumerate().take(layout.lanes) {
            let (symbol, colour) = match mark {
                Mark::On => ("●", theme.mauve),
                Mark::Touched => ("○", theme.blue),
                Mark::Running => ("│", theme.surface2),
                Mark::Off => ("", theme.overlay),
            };
            if here && column == Column::Lane(lane) {
                let symbol = if symbol.is_empty() { "·" } else { symbol };
                buf.set_stringn(
                    x + 1,
                    y,
                    symbol,
                    1,
                    Style::new().fg(colour).add_modifier(Modifier::BOLD),
                );
                buf.set_stringn(x, y, "[", 1, Style::new().fg(theme.mauve));
                buf.set_stringn(x + 2, y, "]", 1, Style::new().fg(theme.mauve));
            } else {
                buf.set_stringn(x + 1, y, symbol, 1, Style::new().fg(colour));
            }
            x += LANE as u16;
        }
        for (at, cell) in self.dial_columns().into_iter().take(layout.dials) {
            let lit = here && column == Column::Dial(at);
            match event.held(at) {
                // Held down by a ceiling: both levels, in the colour of a
                // warning, and the hint below names the ceiling.
                Some((own, to, _)) => {
                    let style = Style::new().fg(theme.peach);
                    let style = if lit {
                        style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
                    } else {
                        style
                    };
                    buf.set_stringn(x + 1, y, format!("{own}→{to}"), cell - 1, style);
                }
                None => {
                    let value = event.dials.get(at).copied().flatten();
                    draw_dial_cell(buf, x, y, self.dial_key(at), value, cell, lit, theme);
                }
            }
            x += cell as u16;
        }
        if layout.techniques > 0 && !event.techniques.is_empty() {
            let shown = text::fit(&event.techniques, layout.techniques);
            buf.set_stringn(x, y, shown, layout.techniques, Style::new().fg(theme.green));
        }
    }

    /// The lower pane: what the event does to whom, the fortune lines,
    /// and the dials of a dynamic character over the whole book.
    pub fn draw_detail(&mut self, area: Rect, buf: &mut Buffer, focused: bool, theme: &Theme) {
        if area.width < 12 || area.height == 0 {
            return;
        }
        let width = area.width as usize;
        let label = 9usize;
        let room = width.saturating_sub(label + 2);
        let world = self.world.clone();
        let Some(event) = self.event().cloned() else {
            let hint = match self.line() {
                Some(Line::Chapter(_)) => "J K move the chapter · zc zo fold · Enter its events",
                _ => "",
            };
            buf.set_stringn(
                area.x + 1,
                area.y,
                text::fit(hint, width - 2),
                width - 2,
                Style::new().fg(theme.overlay),
            );
            return;
        };
        let impacts = self.impacts();
        let mut y = area.y;
        let bottom = area.bottom();
        // Leave room for the fortune line and one dynamic object's dials.
        let impact_rows = (area.height as usize).saturating_sub(2).max(1);
        buf.set_stringn(area.x + 1, y, "impacts", label, Style::new().fg(theme.subtext));
        if impacts.is_empty() {
            let hint = "none yet · i then a adds one";
            buf.set_stringn(
                area.x + 1 + label as u16,
                y,
                text::fit(hint, room),
                room,
                Style::new().fg(theme.overlay),
            );
            y += 1;
        } else {
            let first = self.impact_cursor.saturating_sub(impact_rows.saturating_sub(1));
            for (at, impact) in impacts.iter().enumerate().skip(first).take(impact_rows) {
                if y >= bottom {
                    break;
                }
                if at == self.impact_cursor && self.on_impacts {
                    buf.set_style(Rect::new(area.x, y, area.width, 1), theme.cursor_style(focused));
                }
                let line = impact_line(&world, impact);
                buf.set_stringn(
                    area.x + 1 + label as u16,
                    y,
                    text::fit(&line, room),
                    room,
                    Style::new().fg(theme.text),
                );
                y += 1;
            }
        }
        if y < bottom {
            self.draw_fortunes(buf, area, y, &event, label, theme);
            y += 1;
        }
        if y < bottom {
            let person = self
                .impact()
                .and_then(|impact| world.reference(&impact, "target"))
                .or_else(|| {
                    impacts
                        .iter()
                        .filter_map(|impact| world.reference(impact, "target"))
                        .find(|target| world.is_kind(target, "character") || world.is_kind(target, "relationship"))
                });
            if let Some(person) = person
                && world.is_dynamic(&person)
            {
                self.draw_dials(buf, area, y, &person, label, theme);
            }
        }
    }

    fn draw_fortunes(&mut self, buf: &mut Buffer, area: Rect, y: u16, event: &Id, label: usize, theme: &Theme) {
        let world = self.world.clone();
        let fortunes = self.fortunes.get_or_insert_with(|| Fortunes::of(&world, &self.told));
        // Those this event moves come first; then everyone else moved at all.
        let moved_here = fortunes.moves.get(event).map_or(&[][..], Vec::as_slice);
        let mut targets: Vec<&(Id, Vec<i64>)> = Vec::new();
        for target in moved_here {
            if let Some(found) = fortunes.lines.iter().find(|(id, _)| id == target)
                && !targets.iter().any(|(id, _)| id == target)
            {
                targets.push(found);
            }
        }
        for found in &fortunes.lines {
            if !moved_here.contains(&found.0) {
                targets.push(found);
            }
        }
        buf.set_stringn(area.x + 1, y, "fortune", label, Style::new().fg(theme.subtext));
        let mut x = area.x + 1 + label as u16;
        let here = fortunes.told.get(event).copied();
        for (target, line) in targets {
            let name = first_name(world.name(target));
            let spark_width = line.len().clamp(1, 12);
            let need = text::width(&name) + 1 + spark_width;
            if (x as usize) + need >= area.right() as usize {
                break;
            }
            let (after, _) = buf.set_stringn(x, y, &name, need, Style::new().fg(theme.subtext));
            let start = after + 1;
            let (after, _) = buf.set_stringn(
                start,
                y,
                spark(line, spark_width),
                spark_width,
                Style::new().fg(theme.mauve),
            );
            // The cell for the event under the cursor is lit.
            if let Some(here) = here {
                let cell = (here * spark_width / line.len().max(1)).min(spark_width - 1);
                buf.set_style(Rect::new(start + cell as u16, y, 1, 1), Style::new().fg(theme.peach));
            }
            x = after + 3;
        }
    }

    fn draw_dials(&mut self, buf: &mut Buffer, area: Rect, y: u16, person: &Id, label: usize, theme: &Theme) {
        let world = self.world.clone();
        if self.dial_lines.as_ref().is_none_or(|(id, _)| id != person) {
            self.dial_lines = Some((person.clone(), dials_over_time(&world, person)));
        }
        let Some((_, lines)) = &self.dial_lines else { return };
        let name = first_name(world.name(person));
        buf.set_stringn(
            area.x + 1,
            y,
            text::fit(&name, label - 1),
            label - 1,
            Style::new().fg(theme.subtext),
        );
        let mut x = area.x + 1 + label as u16;
        if lines.is_empty() {
            let hint = "no impact changes a field of theirs yet: f on an impact";
            let room = (area.right().saturating_sub(x)) as usize;
            buf.set_stringn(x, y, text::fit(hint, room), room, Style::new().fg(theme.overlay));
            return;
        }
        for (field, values) in lines {
            let spark_width = values.len().clamp(1, 10);
            let need = text::width(field) + 1 + spark_width;
            if (x as usize) + need >= area.right() as usize {
                break;
            }
            let (after, _) = buf.set_stringn(x, y, field, need, Style::new().fg(theme.subtext));
            let (after, _) = buf.set_stringn(
                after + 1,
                y,
                spark(values, spark_width),
                spark_width,
                Style::new().fg(theme.teal),
            );
            x = after + 3;
        }
    }
}

struct Layout {
    number: usize,
    name_x: usize,
    name: usize,
    lanes: usize,
    /// How many of the dial columns fit.
    dials: usize,
    techniques: usize,
}

fn line_spot(line: &Line) -> Spot {
    match line {
        Line::Chapter(chapter) => Spot::Chapter(chapter.id.clone()),
        Line::Event(event) => Spot::Event(event.id.clone()),
    }
}

fn heading_style(lit: bool, theme: &Theme) -> Style {
    if lit {
        Style::new()
            .fg(theme.mauve)
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    } else {
        Style::new().fg(theme.overlay)
    }
}

fn dial_heading(key: &str) -> &str {
    match key {
        "violence" => "viol",
        "language" => "lang",
        "politics" => "pol",
        // A dial of the author's own: the first word of it.
        other => other.split('_').next().unwrap_or(other),
    }
}

/// An arc's name, short enough to head a lane: its first word, as
/// `first_name` finds it.
fn lane_name(name: &str) -> String {
    text::fit(&first_name(name).to_lowercase(), LANE - 1)
}

fn draw_chapter(buf: &mut Buffer, area: Rect, y: u16, chapter: &ChapterLine, theme: &Theme) {
    let width = area.width as usize;
    let arrow = if chapter.open { "▾ " } else { "▸ " };
    let (x, _) = buf.set_stringn(area.x + 1, y, arrow, width, Style::new().fg(theme.overlay));
    let room = width.saturating_sub(4);
    let title = text::fit(&text::clean(&chapter.title, 200), room);
    let bold = Style::new().fg(theme.text).add_modifier(Modifier::BOLD);
    let (x, _) = buf.set_stringn(x, y, title, room, bold);
    let events = if chapter.events == 1 {
        "1 event".to_string()
    } else {
        format!("{} events", chapter.events)
    };
    let mut note = format!("  {events}");
    if !chapter.open {
        if let Some(peak) = &chapter.peak_magnitude {
            note.push_str(&format!(" · peak magnitude {peak}"));
        }
        if let Some(peak) = &chapter.peak_tension {
            note.push_str(&format!(" · peak tension {peak}"));
        }
    }
    let left = area.right().saturating_sub(x) as usize;
    buf.set_stringn(x, y, text::fit(&note, left), left, Style::new().fg(theme.overlay));
}

/// A dial's value with the words for it, `7, strained`, or the bare number
/// if the dial has none for it. (WORLD-004)
pub fn with_words(world: &World, kind_key: &str, key: &str, value: i64) -> String {
    let words = world
        .kind_by_key(kind_key)
        .and_then(|kind| world.field_by_key(&kind.id, key))
        .and_then(|field| match &field.shape {
            Shape::Dial(dial) => Some(dial.words(value)),
            _ => None,
        })
        .unwrap_or("");
    if words.is_empty() {
        value.to_string()
    } else {
        format!("{value}, {words}")
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_dial_cell(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    key: &str,
    value: Option<i64>,
    cell: usize,
    lit: bool,
    theme: &Theme,
) {
    let lit_style = |style: Style| {
        if lit {
            style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            style
        }
    };
    match (key, value) {
        ("magnitude", value) => {
            let filled = value.map_or(0, |value| value.clamp(0, BAR as i64) as usize);
            let (x, _) = buf.set_stringn(x, y, "█".repeat(filled), BAR, lit_style(Style::new().fg(theme.mauve)));
            buf.set_stringn(
                x,
                y,
                "░".repeat(BAR - filled),
                BAR - filled,
                lit_style(Style::new().fg(theme.surface2)),
            );
        }
        ("tension", Some(value)) => {
            let spark = SPARKS[(value.clamp(0, 10) as usize * 7) / 10];
            let shown = format!("{spark} {value}");
            buf.set_stringn(x, y, shown, cell - 1, lit_style(Style::new().fg(theme.peach)));
        }
        (_, Some(value)) => {
            buf.set_stringn(
                x + 1,
                y,
                value.to_string(),
                cell - 1,
                lit_style(Style::new().fg(theme.text)),
            );
        }
        (_, None) => {
            buf.set_stringn(x + 1, y, "·", 1, lit_style(Style::new().fg(theme.overlay)));
        }
    }
}

/// How an impact reads in the lower pane: `Bram  −2  crosses a line`, or
/// `Bram  warmth −1  …` for one that changes a field.
pub fn impact_line(world: &World, impact: &Id) -> String {
    let target = world
        .reference(impact, "target")
        .map_or_else(|| "(on nothing yet)".to_string(), |id| world.name(&id).to_string());
    let words = world.text(impact, "what").unwrap_or("");
    let mut line = match world.impact_field(impact) {
        Some(field) => {
            let change = world.change_words(impact).unwrap_or_else(|| "?".to_string());
            let mut moved = format!("{target}  {} {change}", field.label);
            if field.each_way {
                let side = match world.choice(impact, "direction") {
                    Some("first to second") => Side::AB,
                    Some("second to first") => Side::BA,
                    _ => Side::Both,
                };
                if let Some(target) = world.reference(impact, "target") {
                    moved = format!("{moved} ({})", world.direction(&target, side));
                }
            }
            moved
        }
        None => {
            let amount = world.number(impact, "amount").unwrap_or(0);
            format!("{target}  {}", signed(amount))
        }
    };
    if !words.is_empty() {
        line = format!("{line}  {words}");
    }
    line
}

/// The spans of the techniques, in telling order: (first, last, label).
fn technique_spans(world: &World, told: &[Id]) -> Vec<(usize, usize, String)> {
    let rank: HashMap<&Id, usize> = told.iter().enumerate().map(|(rank, id)| (id, rank)).collect();
    world
        .objects_of_key("technique")
        .into_iter()
        .filter_map(|technique| {
            let at = |key: &str| {
                world
                    .reference(&technique.id, key)
                    .and_then(|event| rank.get(&event).copied())
            };
            let (starts, turns, ends) = (at("starts"), at("turns"), at("ends"));
            let first = starts.or(turns).or(ends)?;
            let last = ends.or(turns).or(starts)?;
            let label = match world.choice(&technique.id, "sort") {
                Some(sort) => short_technique(sort).to_string(),
                None => first_name(world.name(&technique.id)).to_lowercase(),
            };
            Some((first.min(last), first.max(last), label))
        })
        .collect()
}

fn short_technique(sort: &str) -> &str {
    match sort {
        "dramatic irony" => "irony",
        "foreshadowing" => "foreshadow",
        "red herring" => "herring",
        "unreliable narrator" => "unreliable",
        "ticking clock" => "clock",
        other => other,
    }
}

/// A line of spark characters for `values`, scaled from their lowest to
/// their highest and squeezed into `width` cells.
pub fn spark(values: &[i64], width: usize) -> String {
    if values.is_empty() || width == 0 {
        return String::new();
    }
    let cells = width.min(values.len());
    let sampled: Vec<i64> = (0..cells)
        .map(|cell| values[((cell + 1) * values.len() / cells).saturating_sub(1)])
        .collect();
    // Scaled to the whole line, not to the samples, so squeezing a line
    // never makes its rises and falls look bigger than they are.
    let low = *values.iter().min().unwrap_or(&0);
    let high = *values.iter().max().unwrap_or(&0);
    sampled
        .iter()
        .map(|value| {
            if high == low {
                SPARKS[3]
            } else {
                let step = ((value - low) as i128 * 7 / (high - low) as i128) as usize;
                SPARKS[step.min(7)]
            }
        })
        .collect()
}

/// How each dial of a dynamic object that some impact changes stands after
/// every event, in story time: what the lower pane draws. (PLOT-011)
fn dials_over_time(world: &World, object: &Id) -> Vec<DialLine> {
    let Some(found) = world.object(object) else {
        return Vec::new();
    };
    let told = plot::telling(world);
    let order = plot::story_time(world, &told);
    let mut fields: Vec<(Id, String, Side, i64)> = Vec::new();
    for impact in world.pointing_at("impact", "target", object) {
        let Some(field) = world.impact_field(&impact) else {
            continue;
        };
        let Shape::Dial(dial) = &field.shape else { continue };
        let sides = if field.each_way {
            vec![Side::AB, Side::BA]
        } else {
            vec![Side::Both]
        };
        for side in sides {
            if !fields.iter().any(|(id, _, s, _)| *id == field.id && *s == side) {
                let label = match side {
                    Side::Both => field.label.clone(),
                    _ => format!("{} {}", field.label, world.direction(object, side)),
                };
                fields.push((field.id.clone(), label, side, dial.low));
            }
        }
    }
    let mut lines: Vec<DialLine> = fields
        .iter()
        .map(|(_, label, _, _)| (label.clone(), Vec::new()))
        .collect();
    for event in &order {
        let standing = plot::standing(world, object, event, &told);
        for (at, (field, _, side, low)) in fields.iter().enumerate() {
            let value = standing
                .get(&(field.clone(), *side))
                .and_then(|standing| standing.value.as_ref())
                .and_then(Value::number)
                .or_else(|| found.value(field, *side).and_then(Value::number))
                .unwrap_or(*low);
            lines[at].1.push(value);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spark_line_scales_to_its_own_range_and_squeezes() {
        assert_eq!(spark(&[0, 7], 2), "▁█");
        assert_eq!(spark(&[3, 3, 3], 3), "▄▄▄");
        assert_eq!(spark(&[0, 1, 2, 3, 4, 5, 6, 7], 4), "▂▄▆█");
        assert_eq!(spark(&[], 4), "");
    }

    #[test]
    fn a_lane_is_headed_by_the_first_word_of_its_arc() {
        assert_eq!(lane_name("Main plot"), "main");
        assert_eq!(lane_name("Bellringers"), "bel…");
    }
}

//! How the screen looks: the top line, the view, the line at the bottom,
//! and whatever is open over them.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;

use super::{App, Focus, Pending, Prompt, View};
use crate::model::{Id, Shape};
use crate::tui::draft::{Row as DraftRow, Shows};
use crate::tui::overlay::pane;
use crate::tui::plot::{Column, Line as PlotLine, with_words};
use crate::tui::text;
use crate::tui::theme::Theme;
use crate::tui::tree::Row;
use crate::world::thousands;

impl App {
    pub fn draw(&mut self, frame: &mut Frame) {
        let [top, main, bottom] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(1), Constraint::Length(1)]).areas(frame.area());
        self.draw_top(frame, top);
        match self.view {
            View::World => self.draw_world(frame, main),
            View::Plot => self.draw_plot(frame, main),
            View::Draft => self.draw_draft(frame, main),
            View::Run => self.draw_run(frame, main),
            View::Review => {
                let inner = pane(frame, main, &self.review.title(), true, &self.theme);
                self.review.draw(inner, frame.buffer_mut(), &self.theme);
            }
        }
        if let Some(overlay) = &mut self.overlay {
            overlay.draw(frame, main, &self.theme);
        }
        if let Some(plan_box) = &mut self.plan_box {
            plan_box.draw(frame, main, &self.theme);
        }
        if let Some(talk_box) = &self.talk_box {
            talk_box.draw(frame, main, &self.theme);
        }
        if let Some((picker, _)) = &self.picker {
            picker.draw(frame, main, &self.theme);
        }
        match &self.prompt {
            Some(prompt) => draw_prompt(frame, bottom, prompt, &self.theme),
            None => self.draw_status(frame, bottom),
        }
    }

    fn draw_world(&mut self, frame: &mut Frame, area: Rect) {
        let tree_width = (area.width / 3).clamp(22, 34).min(area.width);
        let [tree_area, sheet_area] =
            Layout::horizontal([Constraint::Length(tree_width), Constraint::Min(1)]).areas(area);
        let in_tree = self.world_view.focus == Focus::Tree;
        let inner = pane(frame, tree_area, "world", in_tree, &self.theme);
        self.world_view
            .tree
            .draw(inner, frame.buffer_mut(), in_tree, &self.theme);
        let title = self.world_view.sheet.title();
        let inner = pane(frame, sheet_area, &title, !in_tree, &self.theme);
        self.world_view
            .sheet
            .draw(inner, frame.buffer_mut(), !in_tree, &self.theme);
    }

    fn draw_plot(&mut self, frame: &mut Frame, area: Rect) {
        // The lower pane takes six lines inside its border, fewer on a
        // short screen, so the events keep most of the room.
        let lower = if area.height >= 20 { 8 } else { (area.height / 3).max(3) };
        let [upper_area, lower_area] = Layout::vertical([Constraint::Min(3), Constraint::Length(lower)]).areas(area);
        let on_events = !self.plot.on_impacts;
        let title = self.plot.title();
        let inner = pane(frame, upper_area, &title, on_events, &self.theme);
        self.plot.draw(inner, frame.buffer_mut(), true, &self.theme);
        let title = self.plot.detail_title();
        let inner = pane(frame, lower_area, &title, !on_events, &self.theme);
        self.plot
            .draw_detail(inner, frame.buffer_mut(), !on_events, &self.theme);
    }

    fn draw_draft(&mut self, frame: &mut Frame, area: Rect) {
        let tree_width = (area.width * 11 / 20).clamp(30.min(area.width), 70.max(area.width / 2));
        let [tree_area, page_area] =
            Layout::horizontal([Constraint::Length(tree_width.min(area.width)), Constraint::Min(1)]).areas(area);
        let reading = self.draft.reading;
        let inner = pane(frame, tree_area, "draft", !reading, &self.theme);
        self.draft.draw(inner, frame.buffer_mut(), !reading, &self.theme);
        let title = self.draft.row().map_or_else(String::new, |row| self.draft.name(row));
        let inner = pane(frame, page_area, &title, reading, &self.theme);
        let empty = match self.draft.row() {
            Some(DraftRow::Scene(..)) => "Not written yet. e writes it in your editor.",
            _ => "",
        };
        self.draft.pager.draw(inner, frame.buffer_mut(), empty, &self.theme);
    }

    /// The Run view: the runs on the left; on the right, the steps of the
    /// one under the cursor, and under them its answer arriving or what
    /// the step under the cursor came to.
    fn draw_run(&mut self, frame: &mut Frame, area: Rect) {
        let list_width = (area.width / 3).clamp(24.min(area.width), 44);
        let [list_area, right] = Layout::horizontal([Constraint::Length(list_width), Constraint::Min(1)]).areas(area);
        // The steps take what they need, up to two fifths of the height,
        // and the answer or the step's account takes the rest.
        let wanted = (self.run.step_count() as u16).saturating_add(2).max(4);
        let steps_height = wanted.min((right.height * 2 / 5).max(4)).min(right.height);
        let [steps_area, below_area] =
            Layout::vertical([Constraint::Length(steps_height), Constraint::Min(1)]).areas(right);
        let on_steps = self.run.on_steps;
        let inner = pane(frame, list_area, "runs", !on_steps, &self.theme);
        self.run.draw_runs(inner, frame.buffer_mut(), !on_steps, &self.theme);
        let title = self.run.steps_title();
        let inner = pane(frame, steps_area, &title, on_steps, &self.theme);
        self.run.draw_steps(inner, frame.buffer_mut(), on_steps, &self.theme);
        let title = self.run.below_title();
        let inner = pane(frame, below_area, &title, false, &self.theme);
        self.run.draw_below(inner, frame.buffer_mut(), &self.theme);
    }

    /// The top line: the views, the one on screen lit; at the right, the
    /// newest state version and the story's name.
    fn draw_top(&self, frame: &mut Frame, area: Rect) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let buf = frame.buffer_mut();
        let width = area.width as usize;
        let mut x = area.x;
        for view in View::ALL {
            let label = format!(" {} {} ", view.number(), view.label());
            let room = area.right().saturating_sub(x) as usize;
            if room == 0 {
                break;
            }
            let style = if view == self.view {
                self.theme.badge(self.theme.mauve)
            } else {
                Style::new().fg(self.theme.overlay)
            };
            x = buf.set_stringn(x, area.y, label, room.min(width), style).0;
        }
        let mut title = text::clean(&self.title, 200);
        if let Some(state) = &self.state_name {
            title = format!("{state} · {title}");
        }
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
    /// right, as vim shows them, and `↶3` while there is something to redo.
    fn draw_status(&self, frame: &mut Frame, area: Rect) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let typed = self.typed();
        let badge = if self.redoable > 0 {
            format!("↶{}", self.redoable)
        } else {
            String::new()
        };
        let waiting = if self.waiting > 0 {
            format!("{} to review", self.waiting)
        } else {
            String::new()
        };
        let running = self.run_badge();
        let right = [typed.as_str(), running.as_str(), waiting.as_str(), badge.as_str()]
            .iter()
            .filter(|part| !part.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("  ");
        let right_width = if right.is_empty() { 0 } else { text::width(&right) + 2 };
        let room = (area.width as usize).saturating_sub(1 + right_width);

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
        if !right.is_empty() && (area.width as usize) > right_width {
            let x = area.right() - right_width as u16 + 1;
            let colour = if typed.is_empty() {
                self.theme.peach
            } else {
                self.theme.text
            };
            buf.set_stringn(x, area.y, right, right_width, Style::new().fg(colour));
        }
    }

    /// The keys typed so far for a count or a two-key command, as vim
    /// shows them.
    pub(super) fn typed(&self) -> String {
        match self.pending {
            Some(Pending::G(Some(line))) => format!("{line}g"),
            Some(Pending::G(None)) => "g".to_string(),
            Some(Pending::D) => "d".to_string(),
            Some(Pending::Z) => "z".to_string(),
            Some(Pending::Window) => "^W".to_string(),
            Some(Pending::Mark) => "m".to_string(),
            Some(Pending::GoToMark) => "'".to_string(),
            None => self.count.clone(),
        }
    }

    /// One line saying what the thing under the cursor is and which keys act
    /// on it, so the screen itself teaches the keys. (NAV-007)
    fn hint(&self) -> String {
        match self.view {
            View::World => self.world_hint(),
            View::Plot => self.plot_hint(),
            View::Draft => self.draft_hint(),
            View::Run => self.run_hint(),
            View::Review => self.review_hint(),
        }
    }

    fn run_hint(&self) -> String {
        let stop = if self.run.live.is_some() { "Ctrl-c stop · " } else { "" };
        if self.run.on_steps {
            return format!("{stop}Enter its scene · Tab the runs · ? keys");
        }
        match self.run.run() {
            None => "In Draft, r drafts with a model · ? keys".to_string(),
            Some(run) if self.run.live.is_none() && run.state != "done" => {
                "r carry it on · Tab its steps · ? keys".to_string()
            }
            Some(_) => format!("{stop}Tab its steps · ? keys"),
        }
    }

    fn world_hint(&self) -> String {
        match self.world_view.focus {
            Focus::Tree => {
                // The story itself is one of a kind: nothing to add or delete.
                let single = self.world_view.tree.kind().is_some_and(|kind| kind.single);
                match self.world_view.tree.row() {
                    Some(Row::Kind(_)) if single => "Enter fold · j k move · gt next view · ? keys".to_string(),
                    Some(Row::Kind(_)) => {
                        let label = self.world_view.tree.kind().map_or("", |kind| kind.label.as_str());
                        format!("a add a {label} · Enter fold · gt next view · ? keys")
                    }
                    Some(Row::Object(..)) if single => "Enter its sheet · j k move · gt next view · ? keys".to_string(),
                    Some(Row::Object(..)) => {
                        "Enter its sheet · a add · dd delete · u undo · gt next view · ? keys".to_string()
                    }
                    None => "? keys".to_string(),
                }
            }
            Focus::Sheet => {
                if let Some(link) = self.world_view.sheet.link() {
                    return format!("{} · Enter or gd go there · ? keys", text::clean(&link.label, 100));
                }
                match self.world_view.sheet.row() {
                    Some(row) => {
                        let keys = match row.field.shape {
                            Shape::Line | Shape::When | Shape::Tags | Shape::Number => "Enter edit",
                            Shape::Prose => "e your editor",
                            Shape::Dial(_) => "h l change · Enter type a number",
                            Shape::Choice(_) | Shape::Field => "Enter choose",
                            Shape::Ref(_) => "Enter choose · gd go there",
                            Shape::Refs(_) => "Enter tick · gd go there",
                            Shape::Flag => "Space turn over",
                            Shape::Order => "",
                        };
                        let held = if row.held { " · static (s)" } else { "" };
                        // At a point in the story, the event that last moved
                        // the value comes first: on the sheet's line it is
                        // often cut at 80 columns.
                        let about = match (&row.moved_by, row.field.hint.is_empty()) {
                            (Some(event), _) => format!("{}: last changed by {event}", row.field.label),
                            (None, true) => row.field.label.clone(),
                            (None, false) => format!("{}: {}", row.field.label, row.field.hint),
                        };
                        format!("{}{held} · {keys} · ? keys", text::clean(&about, 200))
                    }
                    None => "? keys".to_string(),
                }
            }
        }
    }

    fn plot_hint(&self) -> String {
        if self.plot.on_impacts {
            return "a add · h l worse, better · e words · f a field it changes · dd remove · Esc back".to_string();
        }
        if !self.plot.cut.is_empty() {
            return "p put after · P before · Esc let go".to_string();
        }
        match self.plot.line() {
            Some(PlotLine::Event(event)) => {
                let selected = if self.plot.anchor.is_some() {
                    "selecting · "
                } else {
                    ""
                };
                let column = match self.plot.column() {
                    Column::Dial(at) => {
                        let key = self.plot.dial_key(at);
                        // A level a ceiling caps names that ceiling. (D-035)
                        if let Some((own, to, by)) = event.held(at) {
                            return format!("h l {key} · {own} held to {to} by {by} · Tab column · ? keys");
                        }
                        // The cells show bare numbers, so the words for the
                        // one lit are said here, and `o new` gives way to
                        // them. (WORLD-004)
                        if let Some(said) = self.dial_said(&event.id, key) {
                            return format!("{selected}J K move · h l {key} {said} · Tab column · i impacts · ? keys");
                        }
                        format!("h l {key}")
                    }
                    Column::Lane(lane) => {
                        let arc = self.plot.lane(lane).map_or("", |id| self.world.name(id));
                        format!("Space on or off {}", text::fit(arc, 20))
                    }
                };
                format!("{selected}J K move · {column} · Tab column · i impacts · o new · ? keys")
            }
            Some(PlotLine::Chapter(_)) => "J K move the chapter · zc zo fold · Enter fold · ? keys".to_string(),
            None => "o add the first event · ? keys".to_string(),
        }
    }

    /// An event's dial as it stands, with the words for it: `7, strained`.
    fn dial_said(&self, event: &Id, key: &str) -> Option<String> {
        let value = self.world.number(event, key)?;
        Some(with_words(&self.world, "event", key, value))
    }

    fn draft_hint(&self) -> String {
        if self.draft.reading && self.draft.shows == Shows::Brief {
            return "j k scroll · b the prose · Tab back · ? keys".to_string();
        }
        if self.draft.reading && self.draft.shows == Shows::Findings {
            return "j k scroll · Enter go to one · x the prose · Tab back · ? keys".to_string();
        }
        if self.draft.reading && matches!(self.draft.shows, Shows::Compared(_)) {
            return "j k scroll · c the prose · Tab back · ? keys".to_string();
        }
        if self.draft.reading {
            return "j k scroll · e edit in your editor · b brief · Tab back · ? keys".to_string();
        }
        let movable = matches!(
            self.draft.row(),
            Some(DraftRow::Chapter(Some(_), _)) | Some(DraftRow::Part(Some(_)))
        );
        // Where the targets just below a level sum to more or less than its own,
        // that comes first, as the author's numbers win and it is theirs to
        // fix; the keys shorten to leave it room at 80 columns.
        if let Some(gap) = self.draft.gap() {
            let (amount, way) = if gap > 0 { (gap, "short") } else { (-gap, "over") };
            let keys = if movable {
                "J K move · Enter fold · ? keys"
            } else {
                "j k move · ? keys"
            };
            return format!("targets below: {} words {way} · {keys}", thousands(amount));
        }
        match self.draft.row() {
            Some(DraftRow::Scene(..)) if self.draft.shows == Shows::Brief => {
                "Enter read · b the prose · e write · v versions · ? keys".to_string()
            }
            Some(DraftRow::Scene(..)) if self.draft.shows == Shows::Findings => {
                "Enter read · x the prose · e write · v versions · ? keys".to_string()
            }
            Some(DraftRow::Scene(..)) if matches!(self.draft.shows, Shows::Compared(_)) => {
                "Enter read · c the prose · e write · v versions · ? keys".to_string()
            }
            Some(DraftRow::Scene(..)) => {
                "Enter read · r draft · e write · b brief · v versions · s final · ? keys".to_string()
            }
            _ if movable => "J K move · Enter fold · l h open, close · ? keys".to_string(),
            _ => "j k move · ? keys".to_string(),
        }
    }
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

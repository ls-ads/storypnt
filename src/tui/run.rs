//! The Run view: every run of a model through the story, the newest
//! first; the steps of the run under the cursor, each with how it ended
//! and what it spent; and below them, while that run works, its answer as
//! it arrives, or else what the step under the cursor came to. A talk
//! open here shows under its steps instead, as it goes. (GEN-007, GEN-008,
//! MODEL-007, PERF-005)

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::pager::{Pager, lay_out_plain};
use super::talk::TalkPane;
use super::text;
use super::theme::Theme;
use crate::harness::{self, Scope};
use crate::model::Id;
use crate::provider::{Stop, prices};
use crate::tools::{RunRow, StepRow};
use crate::world::World;

/// A run at work in this storypnt.
pub struct Live {
    pub run: i64,
    /// Pulled to stop the run: the call in flight ends at once. (SAFE-005)
    pub stop: Stop,
    /// The step at work, by its number, and how far through the run it is.
    pub step: Option<i64>,
    pub progress: String,
    /// What the step at work is doing, in words.
    pub doing: String,
    /// Its answer so far.
    pub answer: Pager,
    /// Set once the author has asked the run to stop.
    pub stopping: bool,
}

impl Live {
    pub fn new(run: i64, stop: Stop) -> Live {
        let mut answer = Pager::default();
        answer.follow = true;
        Live {
            run,
            stop,
            step: None,
            progress: String::new(),
            doing: String::new(),
            answer,
            stopping: false,
        }
    }
}

#[derive(Default)]
pub struct RunPane {
    runs: Vec<RunRow>,
    /// What each run covers, in words, as the story names things now.
    scopes: Vec<String>,
    /// The steps of the run under the cursor, and each one's scene.
    steps: Vec<StepRow>,
    titles: Vec<String>,
    cursor: usize,
    step_cursor: usize,
    /// Whether the steps have the focus, rather than the runs.
    pub on_steps: bool,
    top: usize,
    step_top: usize,
    height: usize,
    step_height: usize,
    pub live: Option<Live>,
    /// The talk open in this storypnt, if one is. (GEN-008)
    pub talk: Option<TalkPane>,
}

impl RunPane {
    /// Show these runs, keeping the cursor on the run it was on.
    pub fn load_runs(&mut self, runs: Vec<RunRow>, world: &World) {
        let was = self.run().map(|run| run.seq);
        self.scopes = runs.iter().map(|run| scope_words(run, world)).collect();
        self.runs = runs;
        if let Some(seq) = was {
            self.select(seq);
        }
        self.cursor = self.cursor.min(self.runs.len().saturating_sub(1));
    }

    /// Show these steps, of the run under the cursor.
    pub fn load_steps(&mut self, steps: Vec<StepRow>, world: &World) {
        self.titles = steps
            .iter()
            .map(|step| match world.name(&Id::new(&step.scene)) {
                // A call in a talk is about no one scene: what it did says
                // more.
                _ if step.job == harness::talk::JOB => step.note.clone(),
                "" => "no longer in the book".to_string(),
                name => format!("\"{name}\""),
            })
            .collect();
        self.steps = steps;
        self.step_cursor = self.step_cursor.min(self.steps.len().saturating_sub(1));
    }

    /// Put the cursor on run `seq`, if there is one.
    pub fn select(&mut self, seq: i64) -> bool {
        match self.runs.iter().position(|run| run.seq == seq) {
            Some(at) => {
                if at != self.cursor {
                    self.step_cursor = 0;
                }
                self.cursor = at;
                true
            }
            None => false,
        }
    }

    pub fn run(&self) -> Option<&RunRow> {
        self.runs.get(self.cursor)
    }

    /// How many steps the run under the cursor has.
    pub fn step_count(&self) -> usize {
        self.steps.len()
    }

    /// The title of the steps' pane: the run, and how it stands.
    pub fn steps_title(&self) -> String {
        match self.run() {
            Some(run) => format!("run {} · {}", run.seq, self.run_state(run)),
            None => "steps".to_string(),
        }
    }

    pub fn step(&self) -> Option<&StepRow> {
        self.steps.get(self.step_cursor)
    }

    /// Whether the run under the cursor is the talk open here.
    pub fn showing_talk(&self) -> bool {
        match (&self.talk, self.run()) {
            (Some(talk), Some(run)) => talk.run == run.seq,
            _ => false,
        }
    }

    /// Whether the run under the cursor is the one at work here.
    pub fn showing_live(&self) -> bool {
        match (&self.live, self.run()) {
            (Some(live), Some(run)) => live.run == run.seq,
            _ => false,
        }
    }

    /// Move the cursor in the list with the focus. Gives back whether it
    /// moved to another run, whose steps are then to be read.
    pub fn move_by(&mut self, delta: isize) -> bool {
        if self.on_steps {
            let last = self.steps.len().saturating_sub(1);
            self.step_cursor = self.step_cursor.saturating_add_signed(delta).min(last);
            return false;
        }
        let last = self.runs.len().saturating_sub(1);
        let was = self.cursor;
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
        if self.cursor != was {
            self.step_cursor = 0;
        }
        self.cursor != was
    }

    pub fn go_to(&mut self, index: usize) -> bool {
        self.move_by(index as isize - self.cursor() as isize)
    }

    /// The line the cursor is on, in the list with the focus.
    pub fn cursor(&self) -> usize {
        if self.on_steps { self.step_cursor } else { self.cursor }
    }

    pub fn half_page(&self) -> isize {
        let height = if self.on_steps { self.step_height } else { self.height };
        (height / 2).max(1) as isize
    }

    /// Each line of the list with the focus, as `/` searches it.
    pub fn search_lines(&self) -> Vec<String> {
        if self.on_steps {
            (0..self.steps.len()).map(|at| self.step_words(at)).collect()
        } else {
            (0..self.runs.len()).map(|at| self.run_words(at)).collect()
        }
    }

    fn run_words(&self, at: usize) -> String {
        let run = &self.runs[at];
        format!("{:>3}  {}", run.seq, self.scopes[at])
    }

    fn step_words(&self, at: usize) -> String {
        let step = &self.steps[at];
        format!("{:>3}  {:<7}  {}", step.n, step.job, self.titles[at])
    }

    /// How a run stands, as the list says it: at work here, stopping, or
    /// as the story keeps it.
    fn run_state<'a>(&self, run: &'a RunRow) -> &'a str {
        match self.live.as_ref().filter(|live| live.run == run.seq) {
            Some(live) if live.stopping => "stopping",
            Some(_) => "at work",
            // The talk open here waits for the author between turns.
            None if self.talk.as_ref().is_some_and(|talk| talk.run == run.seq) => "open",
            None => &run.state,
        }
    }

    /// The runs, the newest first.
    pub fn draw_runs(&mut self, area: Rect, buf: &mut Buffer, focused: bool, theme: &Theme) {
        self.height = area.height as usize;
        if area.width == 0 || area.height == 0 {
            return;
        }
        if self.runs.is_empty() {
            let lines = [
                "No runs yet.",
                "",
                "In Draft, r drafts what is",
                "under the cursor, and R the",
                "scenes that have gone stale.",
            ];
            plain_lines(area, buf, &lines, theme.overlay);
            return;
        }
        self.top = in_view(self.cursor, self.top, self.height);
        for at in self.top..(self.top + self.height).min(self.runs.len()) {
            let y = area.y + (at - self.top) as u16;
            if at == self.cursor {
                buf.set_style(Rect::new(area.x, y, area.width, 1), theme.cursor_style(focused));
            }
            // What it spent is under its steps: the list is narrow, and
            // what each run covered says more.
            let state = self.run_state(&self.runs[at]);
            let colour = state_colour(state, theme);
            row(
                buf,
                area,
                y,
                &self.run_words(at),
                state,
                Style::new().fg(theme.text),
                Style::new().fg(colour),
            );
        }
    }

    /// The steps of the run under the cursor.
    pub fn draw_steps(&mut self, area: Rect, buf: &mut Buffer, focused: bool, theme: &Theme) {
        self.step_height = area.height as usize;
        if area.width == 0 || area.height == 0 || self.steps.is_empty() {
            return;
        }
        self.step_top = in_view(self.step_cursor, self.step_top, self.step_height);
        let showing_live = self.showing_live();
        let at_work = self.live.as_ref().filter(|_| showing_live).and_then(|live| live.step);
        for at in self.step_top..(self.step_top + self.step_height).min(self.steps.len()) {
            let y = area.y + (at - self.step_top) as u16;
            if at == self.step_cursor {
                buf.set_style(Rect::new(area.x, y, area.width, 1), theme.cursor_style(focused));
            }
            let step = &self.steps[at];
            // A talk's calls come one at a time, so the one waiting is the
            // one at work.
            let working = at_work == Some(step.n) || showing_live && step.job == harness::talk::JOB;
            let state = match working && step.state == "waiting" {
                true => "at work",
                false => step.state.as_str(),
            };
            let colour = state_colour(state, theme);
            let right = join(&[state, &spent(step.tokens_in + step.tokens_out, step.cost)]);
            let words_colour = if step.state == "skipped" {
                theme.overlay
            } else {
                theme.text
            };
            row(
                buf,
                area,
                y,
                &self.step_words(at),
                &right,
                Style::new().fg(words_colour),
                Style::new().fg(colour),
            );
        }
    }

    /// The title of the pane under the steps.
    pub fn below_title(&self) -> String {
        if let Some(talk) = self.talk.as_ref().filter(|_| self.showing_talk()) {
            let with = format!("talk with {}", talk.model.model.name);
            return match &self.live {
                Some(live) if live.run == talk.run && live.stopping => format!("{with} · stopping"),
                Some(live) if live.run == talk.run => format!("{with} · answering"),
                _ => with,
            };
        }
        match &self.live {
            Some(live) if self.showing_live() && !live.doing.is_empty() => live.doing.clone(),
            Some(_) if self.showing_live() => "starting".to_string(),
            _ => match self.step() {
                Some(step) => format!("step {}", step.n),
                None => String::new(),
            },
        }
    }

    /// Under the steps: the talk, when the run under the cursor is the one
    /// open here; the answer arriving, while the run under the cursor is at
    /// work here; else what the step under the cursor came to, and the run
    /// with it.
    pub fn draw_below(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        if area.width < 3 || area.height == 0 {
            return;
        }
        if self.showing_talk()
            && let Some(talk) = &mut self.talk
        {
            talk.shown.draw(area, buf, "", theme);
            return;
        }
        if self.showing_live()
            && let Some(live) = &mut self.live
        {
            let waiting = if live.stopping {
                "Stopping."
            } else {
                "Waiting for the first words."
            };
            live.answer.draw(area, buf, waiting, theme);
            return;
        }
        let room = area.width.saturating_sub(2) as usize;
        let mut lines: Vec<(String, Color)> = Vec::new();
        if let Some((step, title)) = self.step().zip(self.titles.get(self.step_cursor)) {
            let ended = match step.job == harness::talk::JOB {
                true => format!("call {} of the talk, with {}: {}", step.n, step.model, step.state),
                false => format!("{} {title} with {}: {}", step.job, step.model, step.state),
            };
            lines.push((ended, state_colour(&step.state, theme)));
            if !step.note.is_empty() {
                lines.push((step.note.clone(), theme.text));
            }
            if step.tokens_in + step.tokens_out > 0 {
                let mut used = format!(
                    "{} tokens in, {} out",
                    harness::counted(step.tokens_in.max(0) as u64),
                    harness::counted(step.tokens_out.max(0) as u64),
                );
                if step.cost > 0 {
                    used.push_str(&format!(", {}", prices::money(step.cost as u64)));
                }
                lines.push((used, theme.subtext));
            }
        }
        if let Some(run) = self.run() {
            lines.push((String::new(), theme.text));
            let state = match run.note.is_empty() {
                true => format!("Run {}: {}.", run.seq, run.state),
                false => format!("Run {}: {}: {}.", run.seq, run.state, run.note),
            };
            lines.push((state, theme.subtext));
            let tokens = (run.tokens_in + run.tokens_out).max(0) as u64;
            let mut spent = format!("Spent {}", spent_in_words(tokens, run.cost.max(0) as u64));
            if run.estimate > 0 {
                spent.push_str(&format!(
                    ", against an estimate of {}",
                    prices::money(run.estimate as u64)
                ));
            }
            lines.push((format!("{spent}."), theme.subtext));
            if run.scope == Scope::Talk.key() {
                let kept = "What was said lasted only while that storypnt was open: what came of it is \
                            in Review and Draft.";
                lines.push((kept.to_string(), theme.subtext));
            }
        }
        let mut y = area.y;
        for (line, colour) in lines {
            for shown in lay_out_plain(&line, room) {
                if y >= area.bottom() {
                    return;
                }
                let words: String = shown.runs.into_iter().map(|(words, _)| words).collect();
                buf.set_stringn(area.x + 1, y, text::clean(&words, 400), room, Style::new().fg(colour));
                y += 1;
            }
            if line.is_empty() {
                y += 1;
            }
        }
    }
}

/// What a run covers, in words: `the chapter "Low Water"`, or for a talk,
/// who it is with.
fn scope_words(run: &RunRow, world: &World) -> String {
    match Scope::from_key(&run.scope) {
        Some(Scope::Talk) => format!("talk with {}", run.model),
        Some(scope) => scope.described(world),
        None => run.scope.clone(),
    }
}

/// What a run spent, for a sentence: money only where it cost any.
pub fn spent_in_words(tokens: u64, cost: u64) -> String {
    match (tokens, cost) {
        (0, 0) => "nothing".to_string(),
        (tokens, 0) => format!("{} tokens", harness::counted(tokens)),
        (tokens, cost) => format!("{} and {} tokens", prices::money(cost), harness::counted(tokens)),
    }
}

/// What something spent, shortly: money where it cost any, else tokens.
fn spent(tokens: i64, cost: i64) -> String {
    match (tokens, cost) {
        (0, 0) => String::new(),
        (tokens, 0) => format!("{} tokens", harness::counted(tokens.max(0) as u64)),
        (_, cost) => prices::money(cost.max(0) as u64),
    }
}

fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("  ")
}

/// The colour a run's or a step's state is shown in, so a failure stands
/// out without being read. (MODEL-007)
fn state_colour(state: &str, theme: &Theme) -> Color {
    match state {
        "done" => theme.green,
        "failed" => theme.red,
        "stopped" | "stopping" => theme.peach,
        "running" | "at work" => theme.mauve,
        "open" => theme.blue,
        "skipped" => theme.overlay,
        _ => theme.subtext,
    }
}

/// The first line to draw so that `cursor` is in view.
fn in_view(cursor: usize, top: usize, height: usize) -> usize {
    if cursor < top {
        cursor
    } else if height > 0 && cursor >= top + height {
        cursor + 1 - height
    } else {
        top
    }
}

/// One line of a list: `left` from the left edge and `right` against the
/// right one, the left giving way when there is not room for both.
fn row(buf: &mut Buffer, area: Rect, y: u16, left: &str, right: &str, left_style: Style, right_style: Style) {
    let width = area.width as usize;
    let right_width = text::width(right).min(width.saturating_sub(4));
    let room = width.saturating_sub(right_width + 3);
    buf.set_stringn(
        area.x + 1,
        y,
        text::fit(&text::clean(left, 400), room),
        room,
        left_style,
    );
    if right_width > 0 {
        let x = area.right().saturating_sub(1 + right_width as u16);
        buf.set_stringn(x, y, text::fit(right, right_width), right_width, right_style);
    }
}

fn plain_lines(area: Rect, buf: &mut Buffer, lines: &[&str], colour: Color) {
    let room = area.width.saturating_sub(2) as usize;
    for (y, line) in lines.iter().enumerate().take(area.height as usize) {
        buf.set_stringn(
            area.x + 1,
            area.y + y as u16,
            text::fit(line, room),
            room,
            Style::new().fg(colour),
        );
    }
}

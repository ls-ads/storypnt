//! The plan of a run, open over the screen before anything is sent: what
//! the run covers, each model and who sells it, how much text goes, the
//! estimate and the limit, then each step and why. Nothing starts until
//! `y`. (SAFE-015, SAFE-004, GEN-013)
//!
//! The steps of a new run can be changed here, each one's action or
//! whether it runs at all, and the estimate follows. A run carried on
//! keeps the steps it was given.
//!
//! The readings of a scene follow its writing: left out with it, and when
//! it keeps the prose as it is, since there is then nothing new to read.
//! `e` and `c` leave out, or put back, every reading of one kind.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;

use super::overlay::{centred, open_box};
use super::text;
use super::theme::Theme;
use crate::config::Configured;
use crate::harness::{self, Action, Plan, Step};

pub struct PlanBox {
    /// Every step as it was planned.
    planned: Vec<Step>,
    /// What each planned step is to do: its action, or `None` for a step
    /// left out of the run.
    fates: Vec<Option<Action>>,
    /// The plan as it now stands: the steps kept, with the actions their
    /// fates give them. To be estimated again whenever a fate changes.
    pub plan: Plan,
    /// The models it was planned with.
    pub models: Vec<Configured>,
    cursor: usize,
    top: usize,
}

impl PlanBox {
    pub fn new(plan: Plan, models: Vec<Configured>) -> PlanBox {
        PlanBox {
            planned: plan.steps.clone(),
            fates: plan.steps.iter().map(|step| Some(step.action)).collect(),
            plan,
            models,
            cursor: 0,
            top: 0,
        }
    }

    /// Whether the steps can be changed: not those of a run carried on,
    /// which the story keeps already.
    pub fn changeable(&self) -> bool {
        self.plan.resumes.is_none()
    }

    pub fn move_by(&mut self, delta: isize) {
        let last = self.planned.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    /// Give the step under the cursor the next action its scene allows,
    /// `forwards` or back, with leaving it out after the last. Gives back
    /// whether it changed; the plan is to be estimated again if it did.
    pub fn turn(&mut self, forwards: bool) -> bool {
        if !self.changeable() {
            return false;
        }
        let Some(step) = self.planned.get(self.cursor) else {
            return false;
        };
        // A reading, or the outline from a premise, is in the run or out
        // of it. A scene with no prose yet can only be drafted.
        let mut fates = match step.action {
            Action::Draft | Action::Seam | Action::Revise | Action::Keep => vec![Some(Action::Draft)],
            other => vec![Some(other)],
        };
        if step.drafted && Action::ALL.contains(&step.action) {
            fates.extend([Some(Action::Revise), Some(Action::Seam), Some(Action::Keep)]);
        }
        fates.push(None);
        let count = fates.len();
        let at = fates
            .iter()
            .position(|fate| *fate == self.fates[self.cursor])
            .unwrap_or(0);
        let next = if forwards {
            (at + 1) % count
        } else {
            (at + count - 1) % count
        };
        self.fates[self.cursor] = fates[next];
        self.refit();
        true
    }

    /// Leave the step under the cursor out of the run, or put it back as
    /// it was planned. Gives back whether it changed.
    pub fn leave_out(&mut self) -> bool {
        if !self.changeable() || self.cursor >= self.planned.len() {
            return false;
        }
        self.fates[self.cursor] = match self.fates[self.cursor] {
            Some(_) => None,
            None => Some(self.planned[self.cursor].action),
        };
        self.refit();
        true
    }

    /// Leave every reading that does `action` out of the run, or, when
    /// they are all out already, put them back. Gives back whether there
    /// are any.
    pub fn readings(&mut self, action: Action) -> bool {
        if !self.changeable() {
            return false;
        }
        let of_it: Vec<usize> = (0..self.planned.len())
            .filter(|at| self.planned[*at].action == action)
            .collect();
        let back = of_it.iter().all(|at| self.fates[*at].is_none());
        for at in &of_it {
            self.fates[*at] = back.then_some(action);
        }
        self.refit();
        !of_it.is_empty()
    }

    /// Whether the plan has readings to leave out or put back.
    fn has_readings(&self) -> bool {
        self.planned.iter().any(|step| step.action.reads())
    }

    /// What step `at` does in the run as it now stands, if it runs: a
    /// reading runs only while the writing it follows does, and writes.
    fn runs(&self, at: usize) -> Option<Action> {
        let action = self.fates[at]?;
        let writing = (0..at)
            .rev()
            .find(|before| !self.planned[*before].action.reads())
            .filter(|before| self.planned[*before].target == self.planned[at].target);
        match writing {
            Some(writing) if action.reads() && matches!(self.fates[writing], None | Some(Action::Keep)) => None,
            _ => Some(action),
        }
    }

    /// The plan's steps as the fates now have them.
    fn refit(&mut self) {
        self.plan.steps = (0..self.planned.len())
            .filter_map(|at| {
                self.runs(at).map(|action| Step {
                    action,
                    ..self.planned[at].clone()
                })
            })
            .collect();
    }

    /// Make the choices the author made in `earlier`, a plan of the same
    /// run before it was planned again with another model: each step left
    /// out, or given another action, is so here too, matched by its scene
    /// and whether it writes or which reading it is. Gives back whether any
    /// was, and so whether the plan is to be estimated again. (GEN-013)
    pub fn keep_choices_of(&mut self, earlier: &PlanBox) -> bool {
        let mut changed = false;
        for at in 0..self.planned.len() {
            let step = &self.planned[at];
            let same = (0..earlier.planned.len()).find(|then| {
                let was = &earlier.planned[*then];
                was.target == step.target
                    && match step.action.reads() {
                        true => was.action == step.action,
                        false => !was.action.reads(),
                    }
            });
            if let Some(then) = same
                && earlier.fates[then] != Some(earlier.planned[then].action)
            {
                self.fates[at] = earlier.fates[then];
                changed = true;
            }
        }
        self.cursor = earlier.cursor.min(self.planned.len().saturating_sub(1));
        self.refit();
        changed
    }

    /// The next of the models set up, for the run to use where a scene
    /// names none; `None` when there is no other, or the run is carried on.
    pub fn next_model(&self) -> Option<String> {
        if !self.changeable() || self.models.len() < 2 {
            return None;
        }
        let at = self
            .models
            .iter()
            .position(|configured| configured.model.name == self.plan.model)
            .unwrap_or(0);
        Some(self.models[(at + 1) % self.models.len()].model.name.clone())
    }

    /// Every line the box shows, with whether each is to be read dimmed,
    /// and which line the cursor is on.
    fn lines(&self) -> (Vec<(String, bool)>, usize) {
        let mut lines: Vec<(String, bool)> = harness::summary(&self.plan, &self.models)
            .into_iter()
            .map(|line| (line, false))
            .collect();
        lines.push((String::new(), false));
        let mut kept = self.plan.steps.iter();
        let mut cursor = lines.len();
        for (n, step) in self.planned.iter().enumerate() {
            if n == self.cursor {
                cursor = lines.len();
            }
            let why = match self.fates[n] {
                Some(_) => "left out with its writing",
                None => "left out of this run",
            };
            lines.push(match self.runs(n).and_then(|_| kept.next()) {
                Some(step) => (harness::step_line(n + 1, step), false),
                None => (format!("{:>4}  leave    \"{}\": {why}", n + 1, step.title), true),
            });
        }
        for passed in &self.plan.passed {
            lines.push((format!("      left     \"{}\": {}", passed.title, passed.why), true));
        }
        (lines, cursor)
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect, theme: &Theme) {
        let footer = match (self.changeable(), self.has_readings(), self.models.len() > 1) {
            (true, true, true) => {
                "y start · h l change a step · Space leave it out · e c readings · m model · Esc leave"
            }
            (true, true, false) => "y start · h l change a step · Space leave it out · e c readings · Esc leave",
            (true, false, true) => "y start · h l change a step · Space leave it out · m model · Esc leave",
            (true, false, false) => "y start · h l change a step · Space leave it out · Esc leave",
            (false, _, _) => "y carry it on · Esc leave",
        };
        let (lines, cursor) = self.lines();
        let widest = lines
            .iter()
            .map(|(line, _)| text::width(line))
            .max()
            .unwrap_or(0)
            .max(text::width(footer));
        let width = u16::try_from(widest + 4).unwrap_or(u16::MAX);
        let height = u16::try_from(lines.len() + 4).unwrap_or(u16::MAX);
        let boxed = centred(area, width, height);
        if boxed.width < 3 || boxed.height < 3 {
            return;
        }
        let title = match self.plan.resumes {
            Some(run) => format!("carry on run {run}?"),
            None => "start this run?".to_string(),
        };
        let inner = open_box(frame, boxed, &title, theme);
        let buf = frame.buffer_mut();
        let room = inner.width.saturating_sub(2) as usize;
        // The last two lines inside the box are a gap and the footer.
        let rows = inner.height.saturating_sub(2) as usize;
        if cursor < self.top {
            self.top = cursor;
        } else if rows > 0 && cursor >= self.top + rows {
            self.top = cursor + 1 - rows;
        }
        for (at, (line, dimmed)) in lines.iter().enumerate().skip(self.top).take(rows) {
            let y = inner.y + (at - self.top) as u16;
            let on_step = at == cursor && !self.planned.is_empty();
            if on_step {
                buf.set_style(Rect::new(inner.x, y, inner.width, 1), theme.cursor_style(true));
            }
            let colour = if line.starts_with("  Cannot start") {
                theme.red
            } else if *dimmed {
                theme.overlay
            } else {
                theme.text
            };
            buf.set_stringn(
                inner.x + 1,
                y,
                text::fit(&text::clean(line, 400), room),
                room,
                Style::new().fg(colour),
            );
        }
        if inner.height >= 2 {
            buf.set_stringn(
                inner.x + 1,
                inner.bottom() - 1,
                text::fit(footer, room),
                room,
                Style::new().fg(theme.overlay),
            );
        }
    }
}

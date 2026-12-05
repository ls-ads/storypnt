//! The plan of a run, open over the screen before anything is sent: what
//! the run covers, each model and who sells it, how much text goes, the
//! estimate and the limit, then each step and why. Nothing starts until
//! `y`. (SAFE-003, SAFE-004, GEN-013)
//!
//! The steps of a new run can be changed here, each one's action or
//! whether it runs at all, and the estimate follows. A run carried on
//! keeps the steps it was given.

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
        // A scene with no prose yet can only be drafted.
        let mut fates = vec![Some(Action::Draft)];
        if step.drafted {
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

    /// The plan's steps as the fates now have them.
    fn refit(&mut self) {
        self.plan.steps = self
            .planned
            .iter()
            .zip(&self.fates)
            .filter_map(|(step, fate)| fate.map(|action| Step { action, ..step.clone() }))
            .collect();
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
        for (n, (step, fate)) in self.planned.iter().zip(&self.fates).enumerate() {
            if n == self.cursor {
                cursor = lines.len();
            }
            lines.push(match fate.and_then(|_| kept.next()) {
                Some(step) => (harness::step_line(n + 1, step), false),
                None => (
                    format!("{:>4}  leave   \"{}\": left out of this run", n + 1, step.title),
                    true,
                ),
            });
        }
        for passed in &self.plan.passed {
            lines.push((format!("      left  \"{}\": {}", passed.title, passed.why), true));
        }
        (lines, cursor)
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect, theme: &Theme) {
        let footer = match (self.changeable(), self.models.len() > 1) {
            (true, true) => "y start · h l change a step · Space leave it out · m model · Esc leave",
            (true, false) => "y start · h l change a step · Space leave it out · Esc leave",
            (false, _) => "y carry it on · Esc leave",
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

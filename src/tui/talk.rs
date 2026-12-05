//! A talk with a model, in the Run view: the box that offers one, with
//! what it will send and what it may cost (SAFE-003), and the talk as the
//! author reads it, in the pane under the steps. (GEN-008)

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;

use super::overlay::{centred, open_box};
use super::pager::{Pager, lay_out_plain};
use super::text;
use super::theme::Theme;
use crate::config::Configured;
use crate::harness::talk::{Ended, Heard, Offer};
use crate::provider::{Said, Wire};

/// How wide the offer's lines are set, at most.
const OFFER_WIDTH: usize = 72;

/// A talk offered, open for the author's yes.
pub struct TalkBox {
    pub offer: Offer,
    /// The models set up, for `m` to go through.
    pub models: Vec<Configured>,
    /// The limit the author named, in millionths of a dollar, if any.
    pub limit_cost: Option<u64>,
}

impl TalkBox {
    /// The next model set up that a talk can be had with, after the one
    /// offered: an agent program is given no tools, so it is passed over.
    pub fn next_model(&self) -> Option<Configured> {
        let talkers: Vec<&Configured> = self
            .models
            .iter()
            .filter(|model| model.model.wire != Wire::Agent)
            .collect();
        let at = talkers
            .iter()
            .position(|model| model.model.name == self.offer.model.model.name)?;
        let next = talkers[(at + 1) % talkers.len()];
        (next.model.name != self.offer.model.model.name).then(|| next.clone())
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect, theme: &Theme) {
        let footer = match self.next_model() {
            Some(_) => "y begin · m another model · Esc leave",
            None => "y begin · Esc leave",
        };
        let room = OFFER_WIDTH.min((area.width as usize).saturating_sub(6)).max(20);
        let mut lines: Vec<String> = Vec::new();
        for line in self.offer.lines() {
            lines.extend(
                lay_out_plain(&line, room)
                    .into_iter()
                    .map(|shown| shown.runs.into_iter().map(|(words, _)| words).collect()),
            );
        }
        let widest = lines
            .iter()
            .map(|line| text::width(line))
            .max()
            .unwrap_or(0)
            .max(text::width(footer));
        let width = u16::try_from(widest + 4).unwrap_or(u16::MAX);
        let height = u16::try_from(lines.len() + 4).unwrap_or(u16::MAX);
        let boxed = centred(area, width, height);
        if boxed.width < 3 || boxed.height < 3 {
            return;
        }
        let inner = open_box(frame, boxed, "talk about the story?", theme);
        let buf = frame.buffer_mut();
        let room = inner.width.saturating_sub(2) as usize;
        let rows = inner.height.saturating_sub(2) as usize;
        for (at, line) in lines.iter().take(rows).enumerate() {
            let y = inner.y + at as u16;
            buf.set_stringn(
                inner.x + 1,
                y,
                text::fit(&text::clean(line, 400), room),
                room,
                Style::new().fg(theme.text),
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

/// A talk open in this storypnt.
pub struct TalkPane {
    /// The run it is kept as.
    pub run: i64,
    pub model: Configured,
    /// Everything said, as the model's vendor is sent it. `None` while a
    /// turn is at work: the turn has it, and gives it back as it ends.
    pub said: Option<Vec<Said>>,
    /// The talk as the author reads it.
    pub shown: Pager,
}

impl TalkPane {
    pub fn new(run: i64, model: Configured) -> TalkPane {
        let mut shown = Pager::default();
        shown.follow = true;
        let opening = format!(
            "A talk with {}, run {run}. t says something to it; T reads the whole talk.\n",
            model.model.name
        );
        shown.load_plain(opening, String::new());
        TalkPane {
            run,
            model,
            said: Some(Vec::new()),
            shown,
        }
    }

    /// Whether a turn is at work.
    pub fn answering(&self) -> bool {
        self.said.is_none()
    }

    /// The author said `words`.
    pub fn said_by_author(&mut self, words: &str) {
        self.line_break();
        self.shown.append(&format!("\nyou: {words}\n\n"));
    }

    /// What the turn at work told.
    pub fn heard(&mut self, heard: Heard) {
        match heard {
            Heard::Words(words) => self.shown.append(&words),
            Heard::Used(line) => {
                self.line_break();
                self.shown.append(&format!("  · {line}\n"));
            }
        }
    }

    /// The turn ended: with `said` as it now stands, and how it ended, or
    /// why it could not go on.
    pub fn turn_over(&mut self, said: Vec<Said>, ended: &Result<Ended, String>) {
        self.said = Some(said);
        self.line_break();
        match ended {
            Ok(ended) if ended.state == "done" => {}
            Ok(ended) => self.shown.append(&format!("({}: {})\n", ended.state, ended.note)),
            Err(error) => self.shown.append(&format!("(it could not go on: {error})\n")),
        }
    }

    /// The whole talk, set out `width` columns wide, for reading back.
    pub fn lines(&self, width: usize) -> Vec<String> {
        lay_out_plain(self.shown.text(), width)
            .into_iter()
            .map(|shown| shown.runs.into_iter().map(|(words, _)| words).collect())
            .collect()
    }

    /// End what is shown with a line break, if it does not end with one.
    fn line_break(&mut self) {
        if !self.shown.text().ends_with('\n') {
            self.shown.append("\n");
        }
    }
}

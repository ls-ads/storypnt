//! The Review view: what agents and models want to change, grouped by who
//! asked, the waiting first and newest first, each edit with its object,
//! its field and the value before and after. (D-017, AGENT-005)

use std::time::{SystemTime, UNIX_EPOCH};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use super::text;
use super::theme::Theme;
use crate::model::Id;
use crate::tools::{EditLine, Proposal, Standing};

/// One line of the list.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// Who asked.
    Proposer(String),
    /// One proposal, by its place in the list as loaded.
    Proposal(usize),
    /// One of its edits: the proposal's place, and the edit's.
    Edit(usize, usize),
}

/// What a row stands for, in terms that last when the list is loaded
/// again and the rows move.
#[derive(PartialEq)]
enum Place {
    Proposer(String),
    Proposal(Id),
    Edit(Id, usize),
}

/// A decision made here, so `u` can take back the last one.
#[derive(Clone, Debug, PartialEq)]
pub enum Decision {
    /// Applied by this change in the history.
    Applied(i64),
    Rejected(Vec<Id>),
}

#[derive(Default)]
pub struct ReviewPane {
    proposals: Vec<Proposal>,
    rows: Vec<Row>,
    cursor: usize,
    top: usize,
    height: usize,
    /// Whether the author lets agents write to this story directly.
    pub direct: bool,
    /// Decisions made this session, the last one last.
    pub decisions: Vec<Decision>,
}

/// How long ago, in a few characters: `now`, `5m`, `3h`, `2d`.
fn ago(at: i64, now: i64) -> String {
    let seconds = now.saturating_sub(at).max(0);
    match seconds {
        0..60 => "now".to_string(),
        60..3_600 => format!("{}m", seconds / 60),
        3_600..86_400 => format!("{}h", seconds / 3_600),
        _ => format!("{}d", seconds / 86_400),
    }
}

fn standing_word(standing: Standing) -> &'static str {
    match standing {
        Standing::Waiting => "waiting",
        Standing::Applied => "applied",
        Standing::Rejected => "rejected",
    }
}

/// An edit in words: `set  warmth on Mira  — → 8`.
pub fn edit_words(line: &EditLine) -> String {
    match line.what {
        "set" => {
            let now = line
                .now
                .as_ref()
                .map_or_else(String::new, |now| format!("  (now {now})"));
            format!("{} on {}: {} → {}{now}", line.field, line.name, line.before, line.after)
        }
        what => format!("{what} {}", line.name),
    }
}

impl ReviewPane {
    /// Show these proposals, keeping the cursor on the line it was on:
    /// the same proposer, proposal or edit, wherever it has moved to, so a
    /// key pressed after an agent's change lands where the author meant.
    pub fn load(&mut self, proposals: Vec<Proposal>, direct: bool) {
        let was = self.row().map(|row| self.place(row));
        let was_row = self.cursor;
        self.proposals = proposals;
        self.direct = direct;
        self.build();
        let found = was.and_then(|was| self.rows.iter().position(|row| self.place(row) == was));
        self.cursor = found.unwrap_or(was_row).min(self.rows.len().saturating_sub(1));
    }

    fn place(&self, row: &Row) -> Place {
        match row {
            Row::Proposer(who) => Place::Proposer(who.clone()),
            Row::Proposal(at) => Place::Proposal(self.proposals[*at].id.clone()),
            Row::Edit(at, n) => Place::Edit(self.proposals[*at].id.clone(), *n),
        }
    }

    /// The rows: each proposer, theirs with the most recent proposal first;
    /// under each, the waiting then the decided, newest first; under each
    /// proposal, its edits.
    fn build(&mut self) {
        let mut proposers: Vec<(&str, i64)> = Vec::new();
        for (at, proposal) in self.proposals.iter().enumerate() {
            match proposers.iter_mut().find(|(who, _)| *who == proposal.who) {
                Some((_, newest)) => *newest = (*newest).max(at as i64),
                None => proposers.push((proposal.who.as_str(), at as i64)),
            }
        }
        proposers.sort_by_key(|(_, newest)| std::cmp::Reverse(*newest));
        let mut rows = Vec::new();
        for (who, _) in proposers {
            rows.push(Row::Proposer(who.to_string()));
            let mut theirs: Vec<usize> = (0..self.proposals.len())
                .filter(|at| self.proposals[*at].who == who)
                .collect();
            theirs.sort_by_key(|at| {
                (
                    self.proposals[*at].standing != Standing::Waiting,
                    std::cmp::Reverse(*at),
                )
            });
            for at in theirs {
                rows.push(Row::Proposal(at));
                for n in 0..self.proposals[at].lines.len() {
                    rows.push(Row::Edit(at, n));
                }
            }
        }
        self.rows = rows;
    }

    pub fn row(&self) -> Option<&Row> {
        self.rows.get(self.cursor)
    }

    /// The proposal the cursor is on, or on one of the edits of.
    pub fn proposal(&self) -> Option<&Proposal> {
        match self.row()? {
            Row::Proposal(at) | Row::Edit(at, _) => self.proposals.get(*at),
            Row::Proposer(_) => None,
        }
    }

    /// The edit the cursor is on, and its place in its proposal.
    pub fn edit(&self) -> Option<(&Proposal, usize, &EditLine)> {
        match self.row()? {
            Row::Edit(at, n) => {
                let proposal = self.proposals.get(*at)?;
                Some((proposal, *n, proposal.lines.get(*n)?))
            }
            _ => None,
        }
    }

    /// Who asked for what is under the cursor.
    pub fn proposer(&self) -> Option<&str> {
        match self.row()? {
            Row::Proposer(who) => Some(who),
            Row::Proposal(at) | Row::Edit(at, _) => self.proposals.get(*at).map(|proposal| proposal.who.as_str()),
        }
    }

    /// The ids of one proposer's waiting proposals, oldest first: the order
    /// they were asked for, which later ones may rely on.
    pub fn waiting_from(&self, who: &str) -> Vec<Id> {
        self.proposals
            .iter()
            .filter(|proposal| proposal.who == who && proposal.standing == Standing::Waiting)
            .map(|proposal| proposal.id.clone())
            .collect()
    }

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

    /// Each row as `/` searches it.
    pub fn search_lines(&self) -> Vec<String> {
        (0..self.rows.len()).map(|at| self.words(at)).collect()
    }

    fn words(&self, at: usize) -> String {
        match &self.rows[at] {
            Row::Proposer(who) => who.clone(),
            Row::Proposal(at) => self.proposals[*at].label.clone(),
            Row::Edit(at, n) => edit_words(&self.proposals[*at].lines[*n]),
        }
    }

    pub fn title(&self) -> String {
        if self.direct {
            "review · agents write directly".to_string()
        } else {
            "review · agents propose".to_string()
        }
    }

    pub fn draw(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        self.height = area.height as usize;
        if area.width == 0 || area.height == 0 {
            return;
        }
        if self.rows.is_empty() {
            let lines = [
                "Nothing to review.",
                "",
                "What an agent asks to change in the story waits here",
                "for you to apply (a) or reject (x).",
            ];
            for (y, line) in lines.iter().enumerate().take(area.height as usize) {
                let room = area.width.saturating_sub(2) as usize;
                buf.set_stringn(
                    area.x + 1,
                    area.y + y as u16,
                    text::fit(line, room),
                    room,
                    Style::new().fg(theme.overlay),
                );
            }
            return;
        }
        if self.cursor < self.top {
            self.top = self.cursor;
        } else if self.cursor >= self.top + self.height {
            self.top = self.cursor + 1 - self.height;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs() as i64);
        let width = area.width as usize;
        for line in self.top..(self.top + self.height).min(self.rows.len()) {
            let y = area.y + (line - self.top) as u16;
            if line == self.cursor {
                buf.set_style(Rect::new(area.x, y, area.width, 1), theme.cursor_style(true));
            }
            match &self.rows[line] {
                Row::Proposer(who) => {
                    let waiting = self.waiting_from(who).len();
                    let x = buf
                        .set_stringn(
                            area.x + 1,
                            y,
                            text::fit(&text::clean(who, 200), width.saturating_sub(14)),
                            width,
                            Style::new().fg(theme.mauve).add_modifier(Modifier::BOLD),
                        )
                        .0;
                    if waiting > 0 {
                        let room = area.right().saturating_sub(x + 2) as usize;
                        buf.set_stringn(
                            x + 2,
                            y,
                            format!("{waiting} waiting"),
                            room,
                            Style::new().fg(theme.peach),
                        );
                    }
                }
                Row::Proposal(at) => {
                    let proposal = &self.proposals[*at];
                    let right = format!("{}  {}", standing_word(proposal.standing), ago(proposal.at, now));
                    let right_width = text::width(&right).min(width.saturating_sub(4));
                    let room = width.saturating_sub(right_width + 5);
                    let colour = match proposal.standing {
                        Standing::Waiting => theme.text,
                        _ => theme.overlay,
                    };
                    buf.set_stringn(
                        area.x + 3,
                        y,
                        text::fit(&text::clean(&proposal.label, 400), room),
                        room,
                        Style::new().fg(colour).add_modifier(Modifier::BOLD),
                    );
                    let word_colour = match proposal.standing {
                        Standing::Waiting => theme.peach,
                        Standing::Applied => theme.green,
                        Standing::Rejected => theme.overlay,
                    };
                    let x = area.right().saturating_sub(1 + right_width as u16);
                    buf.set_stringn(
                        x,
                        y,
                        text::fit(&right, right_width),
                        right_width,
                        Style::new().fg(word_colour),
                    );
                }
                Row::Edit(at, n) => {
                    let proposal = &self.proposals[*at];
                    let edit = &proposal.lines[*n];
                    let colour = match proposal.standing {
                        Standing::Waiting => theme.subtext,
                        _ => theme.overlay,
                    };
                    let room = width.saturating_sub(6);
                    buf.set_stringn(
                        area.x + 5,
                        y,
                        text::fit(&text::clean(&edit_words(edit), 600), room),
                        room,
                        Style::new().fg(colour),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ago;

    #[test]
    fn ages_are_short() {
        assert_eq!(ago(100, 130), "now");
        assert_eq!(ago(0, 300), "5m");
        assert_eq!(ago(0, 7_200), "2h");
        assert_eq!(ago(0, 172_800), "2d");
        assert_eq!(ago(500, 100), "now", "a clock set back says now");
    }
}

//! The Review view's keys: apply, reject, change a value and apply, go to
//! the object, and take back the last decision. (D-017, AGENT-005)

use ratatui::crossterm::event::KeyCode;

use super::{App, Goal};
use crate::model::Id;
use crate::tools::{Applied, Standing};
use crate::tui::review::Decision;

pub(super) const HELP_REVIEW: &str = "\
Review
  j k  gg G        move
  Enter  a         apply the change under the cursor
  x  d             reject it; on a rejected one, bring it back
  A                apply everything waiting from this proposer
  e                on a value: change it, then apply
  gd               go to what it changes
  u                take back the last decision made here
  :direct on NAME  let agents write to this story directly, on
                   this machine only: NAME is the story's name
  :direct off      make them propose again";

impl App {
    pub(super) fn on_review_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter | KeyCode::Char('a') => self.apply_here(),
            KeyCode::Char('x' | 'd') => self.reject_here(),
            KeyCode::Char('A') => self.apply_all_here(),
            KeyCode::Char('e') => self.edit_then_apply(),
            _ => {}
        }
    }

    pub(super) fn review_hint(&self) -> String {
        let Some(proposal) = self.review.proposal() else {
            return match self.review.proposer() {
                Some(who) => format!("A applies everything waiting from {who} · j k move · ? keys"),
                None => "gt next view · ? keys".to_string(),
            };
        };
        match proposal.standing {
            Standing::Applied => "applied · u takes it back · gd goes to it".to_string(),
            Standing::Rejected => "rejected · x brings it back".to_string(),
            Standing::Waiting => match self.review.edit() {
                Some((_, _, line)) if line.what == "set" && !line.version => {
                    "a apply · e change then apply · x reject · gd go to it".to_string()
                }
                _ => format!("a apply · x reject · A all from {} · gd go to it", proposal.who),
            },
        }
    }

    fn apply_here(&mut self) {
        let Some(proposal) = self.review.proposal() else {
            return self.say("on a change, a applies it; on a name, A applies everything of theirs");
        };
        if proposal.standing != Standing::Waiting {
            return self.say("that one is decided already: u takes back the last decision");
        }
        let (id, label) = (proposal.id.clone(), proposal.label.clone());
        let applied = self.story.apply_proposals(std::slice::from_ref(&id));
        self.after_applying(applied, &label);
    }

    fn apply_all_here(&mut self) {
        let Some(who) = self.review.proposer().map(str::to_string) else {
            return;
        };
        let ids = self.review.waiting_from(&who);
        if ids.is_empty() {
            return self.say(format!("nothing from {who} is waiting"));
        }
        let applied = self.story.apply_proposals(&ids);
        let what = match ids.len() {
            1 => format!("1 change from {who}"),
            n => format!("{n} changes from {who}"),
        };
        self.after_applying(applied, &what);
    }

    fn after_applying(&mut self, applied: Result<Applied, String>, what: &str) {
        let Some(applied) = self.changed(applied) else { return };
        if let Some(change) = applied.change {
            self.review.decisions.push(Decision::Applied(change));
        }
        match (applied.applied.len(), applied.refused.first()) {
            (0, Some((_, why))) => self.message = Some((format!("not applied: {why}"), true)),
            (done, Some((_, why))) => {
                let refused = applied.refused.len();
                self.message = Some((format!("applied {done}; {refused} still waiting: {why}"), true));
            }
            _ => self.say(format!("applied {what} · u takes it back")),
        }
    }

    fn reject_here(&mut self) {
        let Some(proposal) = self.review.proposal() else {
            return self.say("x rejects the change under the cursor");
        };
        let (id, label, standing) = (proposal.id.clone(), proposal.label.clone(), proposal.standing);
        match standing {
            Standing::Waiting => {
                let rejected = self.story.reject_proposal(&id);
                if self.changed(rejected).is_some() {
                    self.review.decisions.push(Decision::Rejected(vec![id]));
                    self.say(format!("rejected {label} · u brings it back"));
                }
            }
            Standing::Rejected => {
                let reopened = self.story.reopen_proposal(&id);
                if self.changed(reopened).is_some() {
                    self.say(format!("waiting again: {label}"));
                }
            }
            Standing::Applied => self.say("that one is applied: u takes it back"),
        }
    }

    fn edit_then_apply(&mut self) {
        let Some((proposal, n, line)) = self.review.edit() else {
            return self.say("e changes a value: move to one of the change's lines");
        };
        if proposal.standing != Standing::Waiting {
            return self.say("only a waiting change can be changed");
        }
        if line.what != "set" {
            return self.say("an add or a delete is applied or rejected whole");
        }
        if line.version {
            return self.say("that one makes a version current: apply it, or reject it and pick one with v in Draft");
        }
        let start = if line.after == "—" { "" } else { line.after.as_str() }.to_string();
        let label = format!("{} on {}: ", line.field, line.name);
        let goal = Goal::ReviewEdit {
            proposal: proposal.id.clone(),
            n,
        };
        self.open_prompt(label, &start, goal);
    }

    pub(super) fn apply_retyped(&mut self, proposal: &Id, n: usize, typed: &str) {
        let applied = self.story.apply_edited(proposal, n, typed);
        self.after_applying(applied, "the change, as you changed it");
    }

    /// `gd`: to the object the edit under the cursor changes, or the first
    /// one its proposal changes.
    pub(super) fn review_go_to(&mut self) {
        let object = match self.review.edit() {
            Some((_, _, line)) => line.object.clone(),
            None => self
                .review
                .proposal()
                .and_then(|proposal| proposal.lines.iter().find_map(|line| line.object.clone())),
        };
        match object {
            Some(id) if self.world.contains(&id) => self.jump_to(id),
            _ => self.say("that is not in the story: it comes when the change is applied"),
        }
    }

    /// `u` in Review: take back the last decision made here. A rejection
    /// is lifted; an application is undone as any change is, while it is
    /// the last change. With no decision made here, `u` undoes as it does
    /// everywhere.
    pub(super) fn undo_decision(&mut self, times: isize) {
        match self.review.decisions.pop() {
            None => self.walk_history(times.max(1), false),
            Some(Decision::Applied(change)) => self.undo_application(change),
            Some(Decision::Rejected(ids)) => {
                let mut reopened = Ok(());
                for id in &ids {
                    reopened = reopened.and(self.story.reopen_proposal(id));
                }
                if self.changed(reopened).is_some() {
                    self.say("waiting again");
                }
            }
        }
    }

    /// Take back the change that applied a decision. Undo goes in order,
    /// so while a later change sits on top of it (an agent writing
    /// directly, a lock) `u` here would take that back instead: it says so
    /// and keeps the decision, to be taken back once it is the last change
    /// again.
    fn undo_application(&mut self, change: i64) {
        let head = match self.story.head() {
            Ok(head) => head,
            Err(error) => return self.message = Some((error, true)),
        };
        if head == change {
            return self.walk_history(1, false);
        }
        match (self.story.history_change(change), self.story.history_change(head)) {
            (Ok(Some(decided)), _) if !decided.applied => self.say("that decision has been undone already"),
            (Ok(_), Ok(Some(later))) => {
                self.review.decisions.push(Decision::Applied(change));
                self.message = Some((
                    format!(
                        "a later change sits on top of that decision: {} by {} · u in another view \
                         undoes changes in order",
                        later.label, later.who
                    ),
                    true,
                ));
            }
            (Err(error), _) | (_, Err(error)) => self.message = Some((error, true)),
            (Ok(_), Ok(None)) => self.say("there is nothing to undo"),
        }
    }

    /// `:direct on NAME` or `off`: let agents write to this story directly
    /// on this machine, or make them propose again. Kept outside the story,
    /// so a copy of the file never carries it. Granting takes the story's
    /// name typed, as `storypnt config set STORY --allow` does: a power is
    /// never granted by a keystroke made in passing. (D-017, SAFE-003)
    pub(super) fn set_direct(&mut self, rest: &str) {
        let Some((trust, key)) = &self.trust else {
            return self.message = Some((
                "storypnt cannot tell where this story is kept, so it cannot remember that".to_string(),
                true,
            ));
        };
        let name = self
            .story_path
            .as_deref()
            .map(crate::allow_cli::story_name)
            .unwrap_or_default();
        let (word, typed) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let on = match word {
            "on" if typed.trim().is_empty() => {
                return self.say(format!(
                    "type :direct on {name}, the story's name, to let agents started with --allow-direct change it without waiting in Review"
                ));
            }
            "on" if typed.trim() != name => {
                return self.message = Some((format!("not allowed: what was typed is not {name}"), true));
            }
            "on" => true,
            "off" if typed.trim().is_empty() => false,
            "" => {
                return self.say(if trust.is_direct(key) {
                    "agents started with --allow-direct write to this story directly on this machine · :direct off makes them propose"
                } else {
                    "agents propose: their changes wait in Review · :direct on NAME lets them write directly"
                });
            }
            _ => return self.message = Some(("say :direct on, or :direct off".to_string(), true)),
        };
        match trust.set_direct(key, on) {
            Ok(()) => {
                self.refresh();
                self.say(if on {
                    "agents started with --allow-direct now write to this story directly, on this machine: each change is made at once, listed in Review, and taken back with u"
                } else {
                    "agents now propose: their changes wait in Review"
                });
            }
            Err(error) => self.message = Some((error, true)),
        }
    }
}

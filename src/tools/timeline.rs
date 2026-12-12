//! The history as a list: every change, on every branch, and every move
//! through the history, newest first, as each face shows it. A revert is
//! a move, so it is listed where it happened, with who made it and why.
//! (CLI-011, convention 11.6)

use std::collections::HashMap;

use serde_json::{Value as Json, json};

use super::{AT_TERMINAL, AUTHOR, IN_VIEWER, SCRIPTED, Story};
use crate::store::{Change, Move};

/// One line of the history.
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Change(Change),
    Move(Move),
}

/// Which way a move went along the changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// To a change the story stood on: undo, or a revert.
    Back,
    /// To a change made on the one it left: redo.
    Forward,
    /// To another branch.
    Across,
}

impl Way {
    pub fn word(self) -> &'static str {
        match self {
            Way::Back => "back",
            Way::Forward => "forward",
            Way::Across => "across",
        }
    }
}

/// The history, newest first, with what is needed to say how far each
/// move went.
pub struct Timeline {
    pub entries: Vec<Entry>,
    /// Each change's parent; 0 is the story as made.
    parents: HashMap<i64, i64>,
}

/// What kind of actor made an entry, in storypnt's own words, so that an
/// agent without the content power learns no name: the author (at a
/// terminal or in the viewer, and the command line before it said which),
/// a script, an agent, or a model. (Convention A16, A10)
pub fn actor_class(who: &str) -> &'static str {
    match who {
        AUTHOR | AT_TERMINAL | IN_VIEWER | "storypnt cli" => "author",
        SCRIPTED => "script",
        _ if who.starts_with("mcp:") => "agent",
        _ => "model",
    }
}

impl Story {
    /// Every change and every move, newest first. A move comes after
    /// every change there was when it was made, and before the rest.
    pub fn timeline(&self) -> Result<Timeline, String> {
        let changes = self.store.changes()?;
        let moves = self.store.moves()?;
        let parents = changes.iter().map(|change| (change.seq, change.parent)).collect();
        let mut entries = Vec::with_capacity(changes.len() + moves.len());
        let mut changes = changes.into_iter().peekable();
        for made in moves {
            while let Some(change) = changes.next_if(|change| change.seq <= made.newest) {
                entries.push(Entry::Change(change));
            }
            entries.push(Entry::Move(made));
        }
        entries.extend(changes.map(Entry::Change));
        entries.reverse();
        Ok(Timeline { entries, parents })
    }
}

impl Timeline {
    /// How many changes lie between the story as made and `seq`.
    fn depth(&self, mut seq: i64) -> usize {
        let mut depth = 0;
        while seq != 0 {
            seq = self.parents.get(&seq).copied().unwrap_or(0);
            depth += 1;
        }
        depth
    }

    /// Whether `older` is `newer` or a change it stands on.
    fn stands_on(&self, newer: i64, older: i64) -> bool {
        let mut seq = newer;
        loop {
            if seq == older {
                return true;
            }
            if seq == 0 {
                return false;
            }
            seq = self.parents.get(&seq).copied().unwrap_or(0);
        }
    }

    /// Which way a move went, and over how many changes when it went
    /// along one line of them.
    pub fn way(&self, made: &Move) -> (Way, Option<usize>) {
        let (left, reached) = (self.depth(made.left), self.depth(made.reached));
        if self.stands_on(made.left, made.reached) {
            (Way::Back, Some(left - reached))
        } else if self.stands_on(made.reached, made.left) {
            (Way::Forward, Some(reached - left))
        } else {
            (Way::Across, None)
        }
    }

    /// An entry for a program. Without `content`, only ids, the kind of
    /// actor, the time and the kind of entry or move: no name, label or
    /// message. (Convention 8.2)
    pub fn json(&self, entry: &Entry, content: bool) -> Json {
        let mut item = match entry {
            Entry::Change(change) => json!({
                "entry": "change",
                "number": change.seq,
                "at": crate::dates::Civil::of(change.at).iso(),
                "actor_class": actor_class(&change.who),
                "in_story": change.applied,
            }),
            Entry::Move(made) => {
                let (way, over) = self.way(made);
                json!({
                    "entry": "move",
                    "number": made.seq,
                    "at": crate::dates::Civil::of(made.at).iso(),
                    "actor_class": actor_class(&made.actor),
                    "way": way.word(),
                    "left": made.left,
                    "reached": made.reached,
                    "count": over,
                })
            }
        };
        if content {
            match entry {
                Entry::Change(change) => {
                    item["actor"] = json!(change.who);
                    item["decided"] = json!(change.decided);
                    item["label"] = json!(change.label);
                }
                Entry::Move(made) => {
                    item["actor"] = json!(made.actor);
                    item["message"] = json!(made.message);
                }
            }
        }
        item
    }

    /// An entry as a line for a person to read: in the viewer, at the
    /// command line, and for an agent with the content power.
    pub fn line(&self, entry: &Entry) -> String {
        match entry {
            Entry::Change(change) => {
                let decided = match change.decided == change.who || change.decided.is_empty() {
                    true => String::new(),
                    false => format!(", decided by {}", change.decided),
                };
                let undone = match change.applied {
                    true => "",
                    false => " (not in the story now)",
                };
                format!(
                    "change {} · {} · {}{decided} · {}{undone}",
                    change.seq,
                    crate::dates::Civil::of(change.at).iso(),
                    change.who,
                    change.label
                )
            }
            Entry::Move(made) => {
                let (way, over) = self.way(made);
                let over = match over {
                    Some(1) => ", 1 change".to_string(),
                    Some(count) => format!(", {count} changes"),
                    None => String::new(),
                };
                let why = match made.message.is_empty() {
                    true => String::new(),
                    false => format!(" · \"{}\"", made.message),
                };
                format!(
                    "move {} · {} · {} · {} from change {} to change {}{over}{why}",
                    made.seq,
                    crate::dates::Civil::of(made.at).iso(),
                    made.actor,
                    way.word(),
                    made.left,
                    made.reached
                )
            }
        }
    }
}

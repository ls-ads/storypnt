//! Proposals: changes an agent or a run asks for, kept until the author
//! decides. (D-017, AGENT-003, AGENT-005)
//!
//! A proposal's edits are kept in the shape of the history's own edits, with
//! ids and stored values, so applying one later needs nothing from the agent.
//! Three sorts are allowed, as the table's check says:
//!
//! - `add`: `object` is the id the new object will have, chosen when it was
//!   proposed so the proposal's other edits can name it; `field` is its
//!   kind; `after` is its name, if it has one.
//! - `delete`: `object` is what goes.
//! - `set`: one value of `object`, from `before` (as it was when proposed)
//!   to `after`.

use rusqlite::params;

use super::Store;
use super::rows::{Edit, What, from_sql, now, to_sql};
use super::schema::NEW_ID;
use crate::model::{Id, Side};

/// Where a proposal stands, as the file has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProposalState {
    Waiting,
    /// Applied by the change `change_seq`; whether that change is still in
    /// effect is the history's to say.
    Applied,
    Rejected,
}

impl ProposalState {
    fn as_str(self) -> &'static str {
        match self {
            ProposalState::Waiting => "waiting",
            ProposalState::Applied => "applied",
            ProposalState::Rejected => "rejected",
        }
    }

    fn parse(text: &str) -> ProposalState {
        match text {
            "applied" => ProposalState::Applied,
            "rejected" => ProposalState::Rejected,
            _ => ProposalState::Waiting,
        }
    }
}

/// Who a proposal is by, kept apart. (AGENT-020)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct By {
    pub actor: String,
    pub model: String,
    pub profile: String,
    /// The scene whose prose a model read to offer it, as an extract
    /// does; empty for any other. What came of a scene that goes only to
    /// the author's models is kept from agents with it. (13.12)
    pub scene: String,
}

impl By {
    /// Asked for by `actor` alone, with no model of the author's.
    pub fn actor(actor: &str) -> By {
        By {
            actor: actor.to_string(),
            ..By::default()
        }
    }
}

/// One proposal as stored, with its edits.
#[derive(Clone, Debug, PartialEq)]
pub struct ProposalRow {
    pub seq: i64,
    pub id: Id,
    /// Seconds since 1970, UTC.
    pub at: i64,
    /// Who asked for it, in a line, as Review shows it.
    pub who: String,
    /// The same, kept apart: who asked (an agent, or whoever started the
    /// run), the model that made it as its vendor reported it, and the
    /// profile it came through (`caller` for the agent's own model).
    /// Empty where none applies, and for proposals before format 7.
    pub by: By,
    pub label: String,
    pub state: ProposalState,
    /// The change that applied it, once applied.
    pub change_seq: Option<i64>,
    pub edits: Vec<Edit>,
}

impl Store {
    /// A fresh random id, for an object a proposal will add.
    pub fn fresh_id(&self) -> Result<Id, String> {
        self.new_id().map(Id)
    }

    /// Keep a proposal and its edits. Gives back its id.
    pub fn insert_proposal(
        &self,
        (who, by): (&str, &By),
        label: &str,
        state: ProposalState,
        change_seq: Option<i64>,
        edits: &[Edit],
    ) -> Result<Id, String> {
        if let Some(edit) = edits
            .iter()
            .find(|edit| !matches!(edit.what, What::Add | What::Delete | What::Set))
        {
            return Err(format!("a proposal cannot {}", edit.what.as_str()));
        }
        let made = self.first(
            &format!(
                "INSERT INTO proposal (id, at, who, label, state, change_seq, actor, model, profile, scene)
                 VALUES ({NEW_ID}, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 RETURNING seq, id"
            ),
            params![
                now(),
                who,
                label,
                state.as_str(),
                change_seq,
                by.actor,
                by.model,
                by.profile,
                by.scene
            ],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )?;
        let (seq, id) = made.ok_or("the story file did not keep the proposal")?;
        for (n, edit) in edits.iter().enumerate() {
            self.run(
                "INSERT INTO proposal_edit (proposal_seq, n, what, object_id, field_id, side, before, after)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    seq,
                    n as i64,
                    edit.what.as_str(),
                    edit.object.as_str(),
                    edit.field.as_ref().map(Id::as_str),
                    edit.side.as_str(),
                    to_sql(edit.before.as_ref()),
                    to_sql(edit.after.as_ref()),
                ],
            )?;
        }
        Ok(Id(id))
    }

    /// Every proposal, oldest first, each with its edits.
    pub fn proposals(&self) -> Result<Vec<ProposalRow>, String> {
        let mut rows = self.list(
            "SELECT seq, id, at, who, label, state, change_seq, actor, model, profile, scene FROM proposal ORDER BY seq",
            [],
            |row| {
                Ok(ProposalRow {
                    seq: row.get(0)?,
                    id: Id(row.get(1)?),
                    at: row.get(2)?,
                    who: row.get(3)?,
                    label: row.get(4)?,
                    state: ProposalState::parse(&row.get::<_, String>(5)?),
                    change_seq: row.get(6)?,
                    by: By {
                        actor: row.get(7)?,
                        model: row.get(8)?,
                        profile: row.get(9)?,
                        scene: row.get(10)?,
                    },
                    edits: Vec::new(),
                })
            },
        )?;
        let edits = self.list(
            "SELECT proposal_seq, what, object_id, field_id, side, before, after
             FROM proposal_edit ORDER BY proposal_seq, n",
            [],
            |row| {
                let what: String = row.get(1)?;
                Ok((
                    row.get::<_, i64>(0)?,
                    Edit {
                        // The table's check allows only these three words.
                        what: What::parse(&what).unwrap_or(What::Set),
                        object: Id(row.get(2)?),
                        field: row.get::<_, Option<String>>(3)?.map(Id),
                        side: Side::parse(&row.get::<_, String>(4)?),
                        before: from_sql(row.get_ref(5)?),
                        after: from_sql(row.get_ref(6)?),
                    },
                ))
            },
        )?;
        let mut at = 0;
        for (seq, edit) in edits {
            // Both lists are in the order of `seq`, so one pass pairs them.
            while at < rows.len() && rows[at].seq < seq {
                at += 1;
            }
            if let Some(row) = rows.get_mut(at).filter(|row| row.seq == seq) {
                row.edits.push(edit);
            }
        }
        Ok(rows)
    }

    /// How many proposals wait for the author: those not yet decided, and
    /// those applied by a change that has since been undone.
    pub fn waiting_proposals(&self) -> Result<i64, String> {
        Ok(self
            .first(
                "SELECT COUNT(*) FROM proposal LEFT JOIN change ON change.seq = proposal.change_seq
                 WHERE proposal.state = 'waiting' OR (proposal.state = 'applied' AND change.state = 'undone')",
                [],
                |row| row.get::<_, i64>(0),
            )?
            .unwrap_or(0))
    }

    /// Record the author's decision on a proposal.
    pub fn decide_proposal(&self, id: &Id, state: ProposalState, change_seq: Option<i64>) -> Result<(), String> {
        let changed = self.run(
            "UPDATE proposal SET state = ?2, change_seq = ?3 WHERE id = ?1",
            params![id.as_str(), state.as_str(), change_seq],
        )?;
        if changed == 0 {
            return Err("there is no such proposal".to_string());
        }
        Ok(())
    }
}

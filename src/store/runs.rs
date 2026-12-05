//! Model runs as the story file keeps them: each run and its steps, saved
//! as they go, so a run can be stopped and resumed, and after a crash
//! carries on where it was. (GEN-005)
//!
//! A run's records are not part of the story's state, so they are written
//! straight away and are not in the history: undo does not reach them.

use rusqlite::params;

use super::Store;
use super::rows::now;
use super::schema::NEW_ID;

/// A run, as the file keeps it. Money in millionths of a dollar.
#[derive(Clone, Debug, PartialEq)]
pub struct RunRow {
    pub seq: i64,
    pub id: String,
    pub started: i64,
    /// The model it drafts with, by its name in `providers.ini`.
    pub model: String,
    /// What it covers, in words: `the book`, `chapter Arrival`.
    pub scope: String,
    /// `planned`, `running`, `stopped`, `done` or `failed`.
    pub state: String,
    pub limit_tokens: i64,
    pub limit_cost: i64,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub cost: i64,
    /// What it was expected to cost when it started.
    pub estimate: i64,
    pub note: String,
}

/// One step of a run.
#[derive(Clone, Debug, PartialEq)]
pub struct StepRow {
    pub run: i64,
    pub n: i64,
    /// `draft`, `seam`, `revise` or `keep`, or a reading of the prose
    /// after: `extract` or `check`.
    pub job: String,
    /// The scene, or the event a scene with no object of its own tells.
    pub scene: String,
    pub model: String,
    /// `waiting`, `done`, `failed`, `stopped` or `skipped`.
    pub state: String,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub cost: i64,
    pub version: Option<String>,
    pub note: String,
}

/// A new run's settings.
pub struct NewRun<'a> {
    pub model: &'a str,
    pub scope: &'a str,
    pub limit_tokens: i64,
    pub limit_cost: i64,
    pub estimate: i64,
    /// Each step: its job, its scene and its model.
    pub steps: &'a [(&'a str, &'a str, &'a str)],
}

/// How a step ended.
pub struct StepEnd<'a> {
    pub state: &'a str,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub cost: i64,
    pub version: Option<&'a str>,
    pub note: &'a str,
}

const RUN_COLUMNS: &str = "seq, id, started, model, scope, state, limit_tokens, limit_cost,
                           tokens_in, tokens_out, cost, estimate, note";

const STEP_COLUMNS: &str = "run_seq, n, job, scene_id, model, state, tokens_in, tokens_out, cost, version_id, note";

fn read_run(row: &rusqlite::Row<'_>) -> rusqlite::Result<RunRow> {
    Ok(RunRow {
        seq: row.get(0)?,
        id: row.get(1)?,
        started: row.get(2)?,
        model: row.get(3)?,
        scope: row.get(4)?,
        state: row.get(5)?,
        limit_tokens: row.get(6)?,
        limit_cost: row.get(7)?,
        tokens_in: row.get(8)?,
        tokens_out: row.get(9)?,
        cost: row.get(10)?,
        estimate: row.get(11)?,
        note: row.get(12)?,
    })
}

fn read_step(row: &rusqlite::Row<'_>) -> rusqlite::Result<StepRow> {
    Ok(StepRow {
        run: row.get(0)?,
        n: row.get(1)?,
        job: row.get(2)?,
        scene: row.get(3)?,
        model: row.get(4)?,
        state: row.get(5)?,
        tokens_in: row.get(6)?,
        tokens_out: row.get(7)?,
        cost: row.get(8)?,
        version: row.get(9)?,
        note: row.get(10)?,
    })
}

impl Store {
    /// Keep a new run and its steps, all waiting, and the run running.
    pub fn insert_run(&self, new: &NewRun<'_>) -> Result<RunRow, String> {
        let run = self
            .first(
                &format!(
                    "INSERT INTO run (id, started, model, scope, state, limit_tokens, limit_cost, estimate)
                     VALUES ({NEW_ID}, ?1, ?2, ?3, 'running', ?4, ?5, ?6)
                     RETURNING {RUN_COLUMNS}"
                ),
                params![
                    now(),
                    new.model,
                    new.scope,
                    new.limit_tokens,
                    new.limit_cost,
                    new.estimate
                ],
                read_run,
            )?
            .ok_or("the story file did not keep the new run")?;
        for (n, (job, scene, model)) in new.steps.iter().enumerate() {
            self.run(
                "INSERT INTO run_step (run_seq, n, job, scene_id, model, state) VALUES (?1, ?2, ?3, ?4, ?5, 'waiting')",
                params![run.seq, n as i64 + 1, job, scene, model],
            )?;
        }
        Ok(run)
    }

    /// Every run, the newest first.
    pub fn runs(&self) -> Result<Vec<RunRow>, String> {
        self.list(
            &format!("SELECT {RUN_COLUMNS} FROM run ORDER BY seq DESC"),
            [],
            read_run,
        )
    }

    pub fn run_row(&self, seq: i64) -> Result<Option<RunRow>, String> {
        self.first(
            &format!("SELECT {RUN_COLUMNS} FROM run WHERE seq = ?1"),
            [seq],
            read_run,
        )
    }

    /// A run's steps, in order.
    pub fn run_steps(&self, seq: i64) -> Result<Vec<StepRow>, String> {
        self.list(
            &format!("SELECT {STEP_COLUMNS} FROM run_step WHERE run_seq = ?1 ORDER BY n"),
            [seq],
            read_step,
        )
    }

    /// Every step that tried to write a scene's prose and did not finish,
    /// the newest first. (MODEL-007)
    pub fn unfinished_writing(&self) -> Result<Vec<StepRow>, String> {
        self.list(
            &format!(
                "SELECT {STEP_COLUMNS} FROM run_step WHERE job IN ('draft', 'seam', 'revise')
                 AND state IN ('failed', 'stopped') ORDER BY run_seq DESC, n DESC"
            ),
            [],
            read_step,
        )
    }

    /// The newest step doing `job` that read version `version` and ended
    /// done: what a model found reading it. (CHECK-008)
    pub fn reading_of(&self, job: &str, version: &str) -> Result<Option<StepRow>, String> {
        let rows = self.list(
            &format!(
                "SELECT {STEP_COLUMNS} FROM run_step WHERE job = ?1 AND version_id = ?2 AND state = 'done'
                 ORDER BY run_seq DESC, n DESC LIMIT 1"
            ),
            params![job, version],
            read_step,
        )?;
        Ok(rows.into_iter().next())
    }

    /// Record how a step ended, and add what it used to its own spending
    /// and the run's: a step tried twice has cost both tries.
    pub fn end_step(&self, run: i64, n: i64, end: &StepEnd<'_>) -> Result<(), String> {
        self.run(
            "UPDATE run_step SET state = ?3, tokens_in = tokens_in + ?4, tokens_out = tokens_out + ?5,
             cost = cost + ?6, version_id = ?7, note = ?8
             WHERE run_seq = ?1 AND n = ?2",
            params![
                run,
                n,
                end.state,
                end.tokens_in,
                end.tokens_out,
                end.cost,
                end.version,
                end.note
            ],
        )?;
        self.run(
            "UPDATE run SET tokens_in = tokens_in + ?2, tokens_out = tokens_out + ?3, cost = cost + ?4 WHERE seq = ?1",
            params![run, end.tokens_in, end.tokens_out, end.cost],
        )?;
        Ok(())
    }

    /// Set a run's state, with a note on why.
    pub fn set_run_state(&self, run: i64, state: &str, note: &str) -> Result<(), String> {
        self.run(
            "UPDATE run SET state = ?2, note = ?3 WHERE seq = ?1",
            params![run, state, note],
        )?;
        Ok(())
    }

    /// Start a stopped or failed run again: its steps that did not finish
    /// wait once more, with a new limit and estimate.
    pub fn reopen_run(&self, run: i64, limit_tokens: i64, limit_cost: i64, estimate: i64) -> Result<(), String> {
        self.run(
            "UPDATE run_step SET state = 'waiting', note = '' WHERE run_seq = ?1 AND state IN ('failed', 'stopped')",
            [run],
        )?;
        self.run(
            "UPDATE run SET state = 'running', note = '', limit_tokens = ?2, limit_cost = ?3, estimate = ?4 WHERE seq = ?1",
            params![run, limit_tokens, limit_cost, estimate],
        )?;
        Ok(())
    }
}

/// What one model's versions in this story came to: how many there are,
/// the words they hold and the tokens writing them took, thinking and
/// all. What an estimate learns from. (D-031)
#[derive(Clone, Debug, PartialEq)]
pub struct ModelUse {
    /// The model and its vendor, as each version records them.
    pub name: String,
    pub versions: i64,
    pub words: i64,
    pub tokens_out: i64,
}

impl Store {
    /// What each model's versions came to, from those that say.
    pub fn model_use(&self) -> Result<Vec<ModelUse>, String> {
        self.list(
            "SELECT name, COUNT(*), SUM(words), SUM(tokens_out) FROM version
             WHERE writer = 'model' AND words > 0 AND tokens_out > 0 GROUP BY name ORDER BY name",
            [],
            |row| {
                Ok(ModelUse {
                    name: row.get(0)?,
                    versions: row.get(1)?,
                    words: row.get(2)?,
                    tokens_out: row.get(3)?,
                })
            },
        )
    }
}

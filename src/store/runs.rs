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

/// The key in `meta` under which where run `run` began is noted.
fn began(run: i64) -> String {
    format!("run {run} began")
}

/// Where the story stood as a run first began.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunBegan {
    /// The last proposal made before it.
    pub proposal: i64,
    /// Each scene the run covers, by the id its steps name it by, and the
    /// version of its prose then current, if it had prose.
    pub scenes: Vec<(String, Option<String>)>,
}

/// A run, as the file keeps it. Money in millionths of a dollar.
#[derive(Clone, Debug, PartialEq)]
pub struct RunRow {
    pub seq: i64,
    pub id: String,
    pub started: i64,
    /// The model it drafts with, by its name in `providers.ini`.
    pub model: String,
    /// What it covers, as `Scope::key` writes it: `book`, `stale`,
    /// `premise`, or `scene`, `chapter` or `part` and an id.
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
    /// `model` is the profile in providers.ini; beside it, the model as
    /// its endpoint reports it, and the actor that started the run.
    /// (Convention 13.7)
    pub model_id: String,
    pub actor: String,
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
    /// `None` for a step asked on its own; `Some("")` for one to go in a
    /// vendor's batch, and the batch's id once it has gone. (MODEL-011)
    pub batch: Option<String>,
}

/// A new run's settings.
pub struct NewRun<'a> {
    /// The profile in providers.ini, and the model its endpoint reports.
    pub model: &'a str,
    pub model_id: &'a str,
    /// Who started it. (Convention 13.7)
    pub actor: &'a str,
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
                           tokens_in, tokens_out, cost, estimate, note, model_id, actor";

const STEP_COLUMNS: &str =
    "run_seq, n, job, scene_id, model, state, tokens_in, tokens_out, cost, version_id, note, batch";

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
        model_id: row.get(13)?,
        actor: row.get(14)?,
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
        batch: row.get(11)?,
    })
}

impl Store {
    /// Keep a new run and its steps, all waiting, and the run running.
    pub fn insert_run(&self, new: &NewRun<'_>) -> Result<RunRow, String> {
        let run = self
            .first(
                &format!(
                    "INSERT INTO run (id, started, model, scope, state, limit_tokens, limit_cost, estimate, model_id, actor)
                     VALUES ({NEW_ID}, ?1, ?2, ?3, 'running', ?4, ?5, ?6, ?7, ?8)
                     RETURNING {RUN_COLUMNS}"
                ),
                params![
                    now(),
                    new.model,
                    new.scope,
                    new.limit_tokens,
                    new.limit_cost,
                    new.estimate,
                    new.model_id,
                    new.actor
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

    /// Add a step, waiting, after the last of a run whose steps are not
    /// known at its start, as a talk's are not: a step for each call, made
    /// as it is made. Gives back its number.
    pub fn add_step(&self, run: i64, job: &str, scene: &str, model: &str) -> Result<i64, String> {
        let n: i64 = self
            .first(
                "SELECT COALESCE(MAX(n), 0) + 1 FROM run_step WHERE run_seq = ?1",
                [run],
                |row| row.get(0),
            )?
            .unwrap_or(1);
        self.run(
            "INSERT INTO run_step (run_seq, n, job, scene_id, model, state) VALUES (?1, ?2, ?3, ?4, ?5, 'waiting')",
            params![run, n, job, scene, model],
        )?;
        Ok(n)
    }

    /// Put steps `ns` of run `run` in a batch: `""` for one to be sent,
    /// the vendor's id once it has gone, `None` for none. (MODEL-011)
    pub fn set_step_batch(&self, run: i64, ns: &[i64], batch: Option<&str>) -> Result<(), String> {
        for n in ns {
            self.run(
                "UPDATE run_step SET batch = ?3 WHERE run_seq = ?1 AND n = ?2",
                params![run, n, batch],
            )?;
        }
        Ok(())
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

    /// Note where the story stood as run `run` first began: the version of
    /// each of its scenes' prose then current, by the id its steps name the
    /// scene by, and the last proposal made before it. What is newer is the
    /// run's own work, or came while it ran; the clock, which counts
    /// seconds, is too coarse to say. (GEN-005)
    pub fn mark_run_began(&self, run: i64, scenes: &[(String, Option<String>)]) -> Result<(), String> {
        let proposal: i64 = self
            .first("SELECT COALESCE(MAX(seq), 0) FROM proposal", [], |row| row.get(0))?
            .unwrap_or(0);
        let mut noted = format!("proposal {proposal}");
        for (scene, version) in scenes {
            noted.push_str(&format!("\nscene {scene} {}", version.as_deref().unwrap_or("-")));
        }
        self.set_meta(&began(run), &noted)
    }

    /// Where the story stood as run `run` first began, as `mark_run_began`
    /// noted it: the last proposal, and each scene's version.
    pub fn run_began(&self, run: i64) -> Result<Option<RunBegan>, String> {
        let Some(noted) = self.meta(&began(run))? else {
            return Ok(None);
        };
        let mut began = RunBegan::default();
        for line in noted.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["proposal", seq] => began.proposal = seq.parse().map_err(|_| format!("run {run}: {line}"))?,
                ["scene", scene, "-"] => began.scenes.push((scene.to_string(), None)),
                ["scene", scene, version] => began.scenes.push((scene.to_string(), Some(version.to_string()))),
                _ => return Err(format!("run {run}: what was noted as it began cannot be read: {line}")),
            }
        }
        Ok(Some(began))
    }

    /// The run one of whose steps kept version `version`, if any did.
    pub fn run_of_version(&self, version: &str) -> Result<Option<i64>, String> {
        self.first(
            "SELECT run_seq FROM run_step WHERE version_id = ?1 LIMIT 1",
            [version],
            |row| row.get(0),
        )
    }

    /// Whether `who` has proposed anything about `about` since proposal
    /// `after`.
    pub fn proposed_since(&self, after: i64, who: &str, about: &str) -> Result<bool, String> {
        let label = format!("{about}: ");
        let found = self.first(
            "SELECT seq FROM proposal WHERE seq > ?1 AND who = ?2 AND substr(label, 1, length(?3)) = ?3 LIMIT 1",
            params![after, who, label],
            |row| row.get::<_, i64>(0),
        )?;
        Ok(found.is_some())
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
        // Only drafts teach it: a revision writes a few passages, and the
        // version it makes holds the whole scene.
        self.list(
            "SELECT name, COUNT(*), SUM(words), SUM(tokens_out) FROM version
             WHERE writer = 'model' AND words > 0 AND tokens_out > 0
             AND id IN (SELECT version_id FROM run_step WHERE job = 'draft')
             GROUP BY name ORDER BY name",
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

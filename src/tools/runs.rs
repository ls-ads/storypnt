//! Model runs as the story keeps them: each run, its steps and what they
//! spent, written down the moment each step ends, which is what lets a run
//! pick up again after it was cut short (GEN-005). A run's records sit
//! outside the story's state: undo passes them by, and so does returning
//! the story to an earlier state version.

use super::Story;
use crate::model::Id;
use crate::store::{ModelUse, NewRun, RunBegan, RunRow, StepEnd, StepRow};

impl Story {
    /// Keep a reading of a scene that the caller's model made, as a run
    /// of one step that read it, as storypnt's own model's reading is
    /// kept: `check` shows it beside the checks' findings. (AGENT-020)
    /// `model` is the profile and the model it reported, kept apart, as for
    /// any run; the actor is whoever this `Story` acts as. (AGENT-020)
    pub fn keep_reading(
        &mut self,
        (profile, model_id): (&str, &str),
        scene: &Id,
        version: &Id,
        note: &str,
    ) -> Result<(), String> {
        let who = self.who.clone();
        self.store.transaction(|store| {
            let steps = [("check", scene.as_str(), profile)];
            let run = store.insert_run(&NewRun {
                model: profile,
                model_id,
                actor: &who,
                scope: "check_scene",
                limit_tokens: 0,
                limit_cost: 0,
                estimate: 0,
                steps: &steps,
            })?;
            store.end_step(
                run.seq,
                1,
                &StepEnd {
                    state: "done",
                    tokens_in: 0,
                    tokens_out: 0,
                    cost: 0,
                    version: Some(version.as_str()),
                    note,
                },
            )?;
            store.set_run_state(run.seq, "done", "")
        })
    }

    /// Keep what a model found reading the book for contradictions: a step
    /// of run `run` for each scene it names, against the scene's current
    /// prose, so `check` shows it beside the rules' findings. With no run,
    /// as for the caller's model, one is made to hold them. (CHECK-012)
    pub fn keep_found(
        &mut self,
        run: Option<i64>,
        (profile, model_id): (&str, &str),
        found: &[(Id, String)],
        note: &str,
    ) -> Result<i64, String> {
        let mut kept = Vec::new();
        for (scene, note) in found {
            if let Some((version, _)) = self.prose(scene)? {
                kept.push((scene.clone(), version.id, note.clone()));
            }
        }
        let who = self.who.clone();
        self.store.transaction(|store| {
            let run = match run {
                Some(run) => run,
                None => {
                    let made = store.insert_run(&NewRun {
                        model: profile,
                        model_id,
                        actor: &who,
                        scope: "inconsistencies",
                        limit_tokens: 0,
                        limit_cost: 0,
                        estimate: 0,
                        steps: &[],
                    })?;
                    store.set_run_state(made.seq, "done", note)?;
                    made.seq
                }
            };
            for (scene, version, note) in &kept {
                let n = store.add_step(run, "inconsistency", scene.as_str(), profile)?;
                store.end_step(
                    run,
                    n,
                    &StepEnd {
                        state: "done",
                        tokens_in: 0,
                        tokens_out: 0,
                        cost: 0,
                        version: Some(version.as_str()),
                        note,
                    },
                )?;
            }
            Ok(run)
        })
    }

    /// Keep a new run, its steps all waiting, and the run running: all of
    /// it, or nothing, should storypnt be stopped halfway.
    /// Keep a new run, started by whoever acts on the story now.
    pub fn start_run(&mut self, new: &NewRun<'_>) -> Result<RunRow, String> {
        let who = self.who.clone();
        let new = NewRun { actor: &who, ..*new };
        self.store.transaction(|store| store.insert_run(&new))
    }

    /// Note where the story stands as a run first begins, to know later
    /// what is the run's own work and what came since: the version of each
    /// scene's prose current now, for the scenes `targets` name. (GEN-005)
    pub fn mark_run_began(&mut self, run: i64, targets: &[Id]) -> Result<(), String> {
        let mut scenes: Vec<(String, Option<String>)> = Vec::new();
        for target in targets {
            if scenes.iter().any(|(scene, _)| scene == target.as_str()) {
                continue;
            }
            let current = self.prose(target)?.map(|(version, _)| version.id.0);
            scenes.push((target.0.clone(), current));
        }
        self.store.mark_run_began(run, &scenes)
    }

    /// Where the story stood as run `run` first began, if storypnt noted it.
    pub fn run_began(&self, run: i64) -> Result<Option<RunBegan>, String> {
        self.store.run_began(run)
    }

    /// The run one of whose steps kept a version, if any did.
    pub fn run_of_version(&self, version: &Id) -> Result<Option<i64>, String> {
        self.store.run_of_version(version.as_str())
    }

    /// Whether `who` has offered anything about `about` in Review since
    /// proposal `after`.
    pub fn offered_since(&self, after: i64, who: &str, about: &str) -> Result<bool, String> {
        self.store.proposed_since(after, who, about)
    }

    /// Every run, the newest first. (GEN-007)
    pub fn runs(&self) -> Result<Vec<RunRow>, String> {
        self.store.runs()
    }

    pub fn run_row(&self, seq: i64) -> Result<Option<RunRow>, String> {
        self.store.run_row(seq)
    }

    /// A run's steps, in order.
    pub fn run_steps(&self, seq: i64) -> Result<Vec<StepRow>, String> {
        self.store.run_steps(seq)
    }

    /// Add a step to a run that grows as it goes, as a talk does: one more
    /// call, waiting. Gives back its number. (GEN-008)
    pub fn add_step(&mut self, run: i64, job: &str, scene: &str, model: &str) -> Result<i64, String> {
        self.store.add_step(run, job, scene, model)
    }

    /// Record how a step ended and what it spent, in the step and the run
    /// together.
    pub fn end_step(&mut self, run: i64, n: i64, end: &StepEnd<'_>) -> Result<(), String> {
        self.store.transaction(|store| store.end_step(run, n, end))
    }

    /// Put steps `ns` of run `run` in a vendor's batch: `""` for steps to
    /// be sent, the batch's id once they have gone. (MODEL-011)
    pub fn set_step_batch(&mut self, run: i64, ns: &[i64], batch: Option<&str>) -> Result<(), String> {
        self.store.transaction(|store| store.set_step_batch(run, ns, batch))
    }

    /// Set a run's state, with a note on why.
    pub fn set_run_state(&self, run: i64, state: &str, note: &str) -> Result<(), String> {
        self.store.set_run_state(run, state, note)
    }

    /// Start a stopped or failed run again, with a new limit and estimate:
    /// its steps that did not finish wait once more.
    pub fn reopen_run(&mut self, run: i64, limit_tokens: i64, limit_cost: i64, estimate: i64) -> Result<(), String> {
        self.store
            .transaction(|store| store.reopen_run(run, limit_tokens, limit_cost, estimate))
    }

    /// What each model's versions in this story came to, for estimates
    /// that learn how much a model writes. (D-031)
    pub fn model_use(&self) -> Result<Vec<ModelUse>, String> {
        self.store.model_use()
    }
}

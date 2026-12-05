//! Model runs as the story keeps them: each run, its steps and what they
//! spent, written down the moment each step ends, which is what lets a run
//! pick up again after it was cut short (GEN-005). A run's records sit
//! outside the story's state: undo passes them by, and so does returning
//! the story to an earlier state version.

use super::Story;
use crate::store::{ModelUse, NewRun, RunRow, StepEnd, StepRow};

impl Story {
    /// Keep a new run, its steps all waiting, and the run running.
    pub fn start_run(&mut self, new: &NewRun<'_>) -> Result<RunRow, String> {
        self.store.insert_run(new)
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

    /// Record how a step ended and what it spent.
    pub fn end_step(&self, run: i64, n: i64, end: &StepEnd<'_>) -> Result<(), String> {
        self.store.end_step(run, n, end)
    }

    /// Set a run's state, with a note on why.
    pub fn set_run_state(&self, run: i64, state: &str, note: &str) -> Result<(), String> {
        self.store.set_run_state(run, state, note)
    }

    /// Start a stopped or failed run again, with a new limit and estimate:
    /// its steps that did not finish wait once more.
    pub fn reopen_run(&self, run: i64, limit_tokens: i64, limit_cost: i64, estimate: i64) -> Result<(), String> {
        self.store.reopen_run(run, limit_tokens, limit_cost, estimate)
    }

    /// What each model's versions in this story came to, for estimates
    /// that learn how much a model writes. (D-031)
    pub fn model_use(&self) -> Result<Vec<ModelUse>, String> {
        self.store.model_use()
    }
}

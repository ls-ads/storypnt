//! Checking the book: the plan and the current prose of every scene, read
//! together and handed to `check`, which only reports. (CHECK-001,
//! CHECK-002, CHECK-006)
//!
//! Beside what the checks find goes what a model found reading each
//! scene's current prose, where a run read it. (CHECK-008)

use super::Story;
use crate::check::{self, Finding, ModelReading};
use crate::compile;
use crate::model::Id;
use crate::plot::Slot;
use crate::world::World;

/// What checking the whole book found, and how much of it there was to read.
#[derive(Clone, Debug)]
pub struct Checked {
    pub findings: Vec<Finding>,
    /// The scenes with prose, which were checked as drafts.
    pub drafted: usize,
    /// Every scene of the book.
    pub scenes: usize,
    /// What models found reading the scenes' current prose, in book order.
    pub readings: Vec<ModelReading>,
}

impl Story {
    /// Check the plan and every scene's current prose. Changes nothing.
    pub fn check(&mut self) -> Result<Checked, String> {
        let world = self.world()?;
        let book = compile::Book::new(&world);
        let mut prose = Vec::new();
        let mut readings = Vec::new();
        for (at, slot) in book.scenes().iter().enumerate() {
            prose.push(self.current_text(&world, slot)?);
            readings.extend(self.reading_at(&world, at, slot)?);
        }
        Ok(Checked {
            findings: check::book(&world, &prose),
            drafted: prose.iter().flatten().count(),
            scenes: prose.len(),
            readings,
        })
    }

    /// Whether a model has read the version `version` for `job`, `check`
    /// or `extract`, and the run kept it.
    pub fn read_already(&self, job: &str, version: &str) -> Result<bool, String> {
        Ok(self.store.reading_of(job, version)?.is_some())
    }

    /// Each scene's current prose, in the order the book tells them, for
    /// the scenes that have any. (CHECK-012)
    pub fn written(&mut self) -> Result<Vec<(Id, String)>, String> {
        let world = self.world()?;
        let book = compile::Book::new(&world);
        let mut written = Vec::new();
        for slot in book.scenes() {
            if let Some(scene) = slot.id()
                && let Some((_, prose)) = self.prose(scene)?
            {
                written.push((scene.clone(), prose));
            }
        }
        Ok(written)
    }

    /// What models found reading the current prose of one scene, known by
    /// itself or an event it tells: a run's reading of the scene, and the
    /// newest reading of the whole book that names it. (CHECK-008, CHECK-012)
    pub fn model_reading(&mut self, target: &Id) -> Result<Vec<ModelReading>, String> {
        let world = self.world()?;
        let book = compile::Book::new(&world);
        match book.position(target) {
            Some(at) => self.reading_at(&world, at, &book.scenes()[at]),
            None => Ok(Vec::new()),
        }
    }

    /// The newest readings of the scene at `at`, of each sort, against the
    /// version of its prose that is current: one of an older version no
    /// longer holds.
    fn reading_at(&self, world: &World, at: usize, slot: &Slot) -> Result<Vec<ModelReading>, String> {
        let Some(current) = slot.scene.as_ref().and_then(|scene| world.text(scene, "current")) else {
            return Ok(Vec::new());
        };
        let mut readings = Vec::new();
        for job in ["check", "inconsistency"] {
            let Some(step) = self.store.reading_of(job, current)? else {
                continue;
            };
            // An agent's own model is named as it named it, with the agent
            // apart; one of the author's by its profile. (AGENT-020)
            let model = match self.store.run_row(step.run)? {
                Some(run) if run.model == super::CALLER_PROFILE => {
                    format!("{}, from {}", run.model_id, run.actor)
                }
                _ => step.model,
            };
            readings.push(ModelReading {
                scene: at,
                model,
                run: step.run,
                note: step.note,
            });
        }
        Ok(readings)
    }

    /// Check one scene, known by itself or an event it tells: its prose, if
    /// it has any, and the plan where it touches the scene. `None` when it
    /// is not in the book.
    pub fn check_scene(&mut self, target: &Id) -> Result<Option<Vec<Finding>>, String> {
        let world = self.world()?;
        let book = compile::Book::new(&world);
        let Some(at) = book.position(target) else {
            return Ok(None);
        };
        let text = self.current_text(&world, &book.scenes()[at])?;
        Ok(Some(check::scene(&world, at, text.as_deref())))
    }

    /// The findings for a scene as if `text` were its prose: for prose
    /// being written in an editor and not yet saved. `None` if the target
    /// is not in the book. (EDIT-006)
    pub fn check_text(&mut self, target: &Id, text: &str) -> Result<Option<Vec<Finding>>, String> {
        let world = self.world()?;
        let book = compile::Book::new(&world);
        let Some(at) = book.position(target) else {
            return Ok(None);
        };
        Ok(Some(check::scene(&world, at, Some(text))))
    }
}

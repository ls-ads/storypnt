//! The story at a glance, from local state alone: its scenes, what waits
//! in Review, and its runs by how they stand. `storypnt status` and the
//! `status` tool both give it. (CLI-016, CLI-013; convention 4)

use std::collections::BTreeMap;

use serde_json::{Value as Json, json};

use super::{Standing, Story};

/// What `status` counts.
pub struct Glance {
    /// The story's title: the author's words.
    pub title: String,
    pub story_id: Option<String>,
    pub scenes: usize,
    pub written: usize,
    pub stale: usize,
    pub words: i64,
    pub waiting: usize,
    /// How many runs stand in each state.
    pub runs: BTreeMap<String, usize>,
    /// Each vendor's batch that holds steps of a run still to end: run,
    /// batch id, model, and how many steps. (MODEL-011)
    pub batches: Vec<(i64, String, String, usize)>,
}

impl Story {
    /// The story at a glance. Reads only: nothing here calls a model or
    /// the network.
    pub fn at_a_glance(&mut self) -> Result<Glance, String> {
        let world = self.world()?;
        let scenes = self.scene_lines()?;
        let mut runs: BTreeMap<String, usize> = BTreeMap::new();
        let mut batches: Vec<(i64, String, String, usize)> = Vec::new();
        for run in self.runs()? {
            if run.state != "done" {
                for step in self
                    .run_steps(run.seq)?
                    .into_iter()
                    .filter(|step| step.state == "waiting")
                {
                    let Some(id) = step.batch.filter(|id| !id.is_empty()) else {
                        continue;
                    };
                    match batches.iter_mut().find(|(_, known, _, _)| *known == id) {
                        Some(batch) => batch.3 += 1,
                        None => batches.push((run.seq, id, step.model, 1)),
                    }
                }
            }
            *runs.entry(run.state).or_default() += 1;
        }
        let waiting = self
            .proposals()?
            .iter()
            .filter(|proposal| proposal.standing == Standing::Waiting)
            .count();
        Ok(Glance {
            title: world
                .story()
                .map(|object| world.name(&object.id))
                .unwrap_or_default()
                .to_string(),
            story_id: world.story().map(|object| object.id.as_str().to_string()),
            scenes: scenes.len(),
            written: scenes.iter().filter(|line| line.version.is_some()).count(),
            stale: scenes.iter().filter(|line| !line.stale.is_empty()).count(),
            words: scenes
                .iter()
                .filter_map(|line| line.version.as_ref())
                .map(|v| v.words)
                .sum(),
            waiting,
            runs,
            batches,
        })
    }
}

impl Glance {
    /// In words, and as one object. `titled` says whether the story's
    /// title, the author's words, may be given: an agent without the
    /// content power gets the counts alone. (SAFE-016)
    pub fn told(&self, titled: bool) -> (String, Json) {
        let runs_said = match self.runs.is_empty() {
            true => "no runs".to_string(),
            false => self
                .runs
                .iter()
                .map(|(state, count)| format!("{count} {state}"))
                .collect::<Vec<_>>()
                .join(", "),
        };
        let scenes_said = match self.scenes {
            1 => "1 scene".to_string(),
            n => format!("{n} scenes"),
        };
        let counts = format!(
            "{scenes_said}: {} written, {} stale; {} words.\n{} waiting in Review.\nRuns: {runs_said}.",
            self.written, self.stale, self.words, self.waiting
        );
        let mut text = match titled {
            true => format!("{}\n{counts}", self.title),
            false => counts,
        };
        for (run, id, model, steps) in &self.batches {
            let steps = match steps {
                1 => "1 step".to_string(),
                n => format!("{n} steps"),
            };
            text.push_str(&format!("\nBatch {id} at {model} holds {steps} of run {run}."));
        }
        let mut json = json!({
            "story_id": self.story_id,
            "scenes": self.scenes,
            "written": self.written,
            "stale": self.stale,
            "words": self.words,
            "waiting": self.waiting,
        });
        // Nothing empty is sent. (Convention A3)
        if !self.runs.is_empty() {
            json["runs"] = json!(self.runs);
        }
        if !self.batches.is_empty() {
            let batches: Vec<Json> = self
                .batches
                .iter()
                .map(|(run, id, model, steps)| json!({ "run": run, "batch": id, "model": model, "count": steps }))
                .collect();
            json["batches"] = json!(batches);
        }
        (text, json)
    }
}

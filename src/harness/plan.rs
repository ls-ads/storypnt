//! Planning a run: the scenes it covers, in reading order, what each is to
//! have done to it and by which model, and what it all is expected to
//! cost, worked out before anything is sent. Nothing runs until the author
//! has seen the plan and said yes. (GEN-004, GEN-013, GEN-016, SAFE-015)
//!
//! Each scene a run writes is then read by a model of its own: once for
//! what the prose says that the story does not hold, offered in
//! Review, and once against the scene's limits and the story's records.
//! Each reading is a step with its model and its price, which the author
//! can leave out like any other. (GEN-006, CHECK-008, MODEL-006)

use std::collections::HashSet;

use super::estimate::{self, Cache, Ratios};
use super::inconsistencies;
use super::premise;
use super::reading;
use super::revise;
use crate::compile::Book;
use crate::config::{self, Configured, Job};
use crate::model::Id;
use crate::provider::{KeySource, Model, Usage, batch};
use crate::tools::{ModelUse, RunRow, SceneLine, Story, VersionRow};
use crate::world::World;

/// What a run covers.
#[derive(Clone, Debug, PartialEq)]
pub enum Scope {
    /// One scene, by its scene or the event it tells. It is drafted
    /// whatever it holds, because the author asked for it by name.
    Scene(Id),
    /// The scenes of a chapter, a part or the book that have no prose yet
    /// or have gone stale.
    Chapter(Id),
    Part(Id),
    Book,
    /// The stale scenes, wherever they are: the rebuild after a change.
    Stale,
    /// No scene: a starting state for the story, from its premise, offered
    /// in Review. (GEN-011)
    Premise,
    /// No scene: the whole book's prose read for where it contradicts
    /// itself, kept beside the checks' findings. (CHECK-012)
    Inconsistencies,
    /// One scene, drafted by each of several models in turn, every draft
    /// kept beside the scene's own prose for the author to compare; none
    /// becomes current. (MODEL-012)
    Compare(Id),
    /// No scene: the author talking the story over with a model, a call
    /// at a time. Nothing is planned for it, and nothing carries it on.
    /// (GEN-008)
    Talk,
}

impl Scope {
    /// How a run's record keeps it: by id, so a renamed chapter is still
    /// the run's chapter.
    pub fn key(&self) -> String {
        match self {
            Scope::Scene(id) => format!("scene {}", id.0),
            Scope::Compare(id) => format!("compare {}", id.0),
            Scope::Chapter(id) => format!("chapter {}", id.0),
            Scope::Part(id) => format!("part {}", id.0),
            Scope::Book => "book".to_string(),
            Scope::Stale => "stale".to_string(),
            Scope::Premise => "premise".to_string(),
            Scope::Inconsistencies => "inconsistencies".to_string(),
            Scope::Talk => "talk".to_string(),
        }
    }

    pub fn from_key(key: &str) -> Option<Scope> {
        match key.split_once(' ') {
            Some(("scene", id)) => Some(Scope::Scene(Id::new(id))),
            Some(("compare", id)) => Some(Scope::Compare(Id::new(id))),
            Some(("chapter", id)) => Some(Scope::Chapter(Id::new(id))),
            Some(("part", id)) => Some(Scope::Part(Id::new(id))),
            _ if key == "book" => Some(Scope::Book),
            _ if key == "stale" => Some(Scope::Stale),
            _ if key == "premise" => Some(Scope::Premise),
            _ if key == "inconsistencies" => Some(Scope::Inconsistencies),
            _ if key == "talk" => Some(Scope::Talk),
            _ => None,
        }
    }

    /// The scope in words, as the story names things now.
    pub fn described(&self, world: &World) -> String {
        match self {
            Scope::Scene(id) => format!("the scene \"{}\"", world.name(id)),
            Scope::Compare(id) => format!("the scene \"{}\", by each model, to compare", world.name(id)),
            Scope::Chapter(id) => format!("the chapter \"{}\"", world.name(id)),
            Scope::Part(id) => format!("the part \"{}\"", world.name(id)),
            Scope::Book => "the book".to_string(),
            Scope::Stale => "the stale scenes".to_string(),
            Scope::Premise => "a starting state from the premise".to_string(),
            Scope::Inconsistencies => "the book, for where it contradicts itself".to_string(),
            Scope::Talk => "a talk about the story".to_string(),
        }
    }

    /// Whether the scene in `line` is within it.
    fn reaches(&self, world: &World, line: &SceneLine) -> bool {
        let slot = &line.slot;
        match self {
            Scope::Scene(id) | Scope::Compare(id) => slot.scene.as_ref() == Some(id) || slot.events.contains(id),
            Scope::Chapter(id) => slot.chapter.as_ref() == Some(id),
            Scope::Part(id) => slot
                .chapter
                .as_ref()
                .is_some_and(|chapter| world.reference(chapter, "part").as_ref() == Some(id)),
            Scope::Book => true,
            Scope::Stale => !line.stale.is_empty(),
            Scope::Premise | Scope::Inconsistencies | Scope::Talk => false,
        }
    }
}

/// What a step does to its scene. (D-031)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Write it from its brief: it has no prose yet, or the events it
    /// tells have changed.
    Draft,
    /// Rewrite only its opening, so that it follows on from the scene
    /// before, which now ends differently.
    Seam,
    /// Change only the passages its brief's changes reach.
    Revise,
    /// Leave its words as they are and mark them as built from the story
    /// as it stands: for text the author judges still fits. Costs nothing.
    Keep,
    /// Read its prose for what it established that the story does not
    /// hold, and offer that in Review. (GEN-006)
    Extract,
    /// Read its prose against the scene's limits on what is shown and
    /// against the story's records, and report it. (CHECK-008, CHECK-012)
    Check,
    /// Not a scene's: propose a starting state from the story's premise,
    /// offered in Review. (GEN-011)
    Outline,
    /// Not a scene's: read every scene's prose for where the book
    /// contradicts itself, kept beside the checks' findings. (CHECK-012)
    Inconsistencies,
}

impl Action {
    /// What a step can do to a scene's prose.
    pub const ALL: [Action; 4] = [Action::Draft, Action::Seam, Action::Revise, Action::Keep];
    /// What a model reading the prose after it is written does.
    pub const READINGS: [Action; 2] = [Action::Extract, Action::Check];

    pub fn name(self) -> &'static str {
        match self {
            Action::Draft => "draft",
            Action::Seam => "seam",
            Action::Revise => "revise",
            Action::Keep => "keep",
            Action::Extract => "extract",
            Action::Check => "check",
            Action::Outline => "outline",
            Action::Inconsistencies => "inconsistencies",
        }
    }

    pub fn from_name(name: &str) -> Option<Action> {
        Action::ALL
            .into_iter()
            .chain(Action::READINGS)
            .chain([Action::Outline, Action::Inconsistencies])
            .find(|action| action.name() == name)
    }

    /// Whether it writes the scene's prose anew.
    pub fn writes(self) -> bool {
        matches!(self, Action::Draft | Action::Seam | Action::Revise)
    }

    /// Whether it reads the scene's prose rather than writing it.
    pub fn reads(self) -> bool {
        Action::READINGS.contains(&self)
    }

    /// The job whose model does it, as `providers.ini` says. (MODEL-006)
    pub fn job(self) -> Job {
        match self {
            Action::Extract => Job::Extract,
            Action::Check | Action::Inconsistencies => Job::Check,
            _ => Job::Draft,
        }
    }
}

/// One scene's step in a plan.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// The scene, or the event it tells where it has no scene of its own.
    pub target: Id,
    pub title: String,
    pub action: Action,
    /// Whether the scene has prose to revise, seam or keep: one with none
    /// can only be drafted.
    pub drafted: bool,
    /// The model that does it, by its name in `providers.ini`.
    pub model: String,
    /// Why it is in the run, in a few words.
    pub why: String,
    /// The characters of the brief it is sent.
    pub brief_chars: usize,
    /// The words it is expected to write.
    pub words: u64,
    /// What it is expected to take, and to cost in millionths of a dollar;
    /// `None` when nobody knows the model's price.
    pub usage: Usage,
    pub cost: Option<u64>,
    /// What the vendor's prompt cache is expected to save. (MODEL-008)
    pub saved: u64,
    /// Whether it goes in a vendor's batch: sent with the others at once,
    /// answered within a day, at the batch rate. (MODEL-011)
    pub batched: bool,
    /// What stops the run from starting while this step is in it: the
    /// model the scene names is not set up, say. Leaving the step out
    /// leaves the problem out with it. (GEN-013)
    pub problem: Option<String>,
}

/// A scene the scope reaches that the run leaves alone, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Passed {
    pub title: String,
    pub why: String,
}

/// A run, planned.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub scope: Scope,
    /// The scope in words.
    pub described: String,
    /// The model the run uses where a scene does not name its own: its
    /// profile in providers.ini, and the model its endpoint is asked for.
    pub model: String,
    pub model_id: String,
    pub steps: Vec<Step>,
    /// Scenes left as they are, and why; scenes that are current are only
    /// counted.
    pub passed: Vec<Passed>,
    pub current: usize,
    /// What would stop the run from working: a model that is not set up,
    /// a key that is not there. Nothing starts while there is any. Made
    /// afresh from the steps whenever they change.
    pub problems: Vec<String>,
    /// What stops the run whatever its steps: a story with no sheet.
    standing: Vec<String>,
    /// The run this plan carries on, if it is one stopped before.
    pub resumes: Option<i64>,
    /// Asked to batch: why steps the batch could not take run one by one
    /// instead, each said once. (MODEL-011)
    pub in_order: Vec<String>,
    /// The run stops cleanly on reaching either: tokens sent and written,
    /// and millionths of a dollar. A money limit of 0 is none, for a run
    /// whose price nobody knows or that costs nothing. (SAFE-004)
    pub limit_tokens: u64,
    pub limit_cost: u64,
}

/// How much room the default limits leave over the estimate: half as
/// much again. (SAFE-004)
pub fn default_limit(estimate: u64) -> u64 {
    estimate.saturating_add(estimate.div_ceil(2))
}

impl Plan {
    /// How many scenes the run does anything to.
    pub fn scenes(&self) -> usize {
        let mut seen: Vec<&Id> = Vec::new();
        for step in &self.steps {
            if !seen.contains(&&step.target) {
                seen.push(&step.target);
            }
        }
        seen.len()
    }

    /// Leave every step that does `action` out of the run, and estimate
    /// what is left again: `storypnt run --no-extract`.
    pub fn leave_out(&mut self, story: &mut Story, models: &[Configured], action: Action) -> Result<(), String> {
        self.steps.retain(|step| step.action != action);
        self.estimate_again(story, models)
    }

    /// Every token the run is expected to send and write.
    pub fn tokens(&self) -> u64 {
        self.steps.iter().map(|step| step.usage.input + step.usage.output).sum()
    }

    /// What the run is expected to cost, if every model's price is known.
    pub fn cost(&self) -> Option<u64> {
        self.steps.iter().map(|step| step.cost).sum()
    }

    pub fn saved(&self) -> u64 {
        self.steps.iter().map(|step| step.saved).sum()
    }

    /// The characters of every brief the run sends.
    pub fn brief_chars(&self) -> usize {
        self.steps.iter().map(|step| step.brief_chars).sum()
    }

    /// The models the run uses, each once, in the order first used.
    pub fn models(&self) -> Vec<&str> {
        let mut found: Vec<&str> = Vec::new();
        for step in &self.steps {
            if !found.contains(&step.model.as_str()) {
                found.push(&step.model);
            }
        }
        found
    }

    /// Change one step's action, as the author can in the rebuild plan,
    /// and estimate the plan again. (GEN-013)
    pub fn set_action(
        &mut self,
        story: &mut Story,
        models: &[Configured],
        n: usize,
        action: Action,
    ) -> Result<(), String> {
        let mut planner = Planner::new(story, models)?;
        let (world, lines) = planner.read()?;
        let book = Book::new(&world);
        let Some(step) = self.steps.get_mut(n) else {
            return Ok(());
        };
        if !step.drafted && action != Action::Draft {
            return Err("a scene with no prose yet can only be drafted".to_string());
        }
        step.action = action;
        self.redo_caching(&mut planner, &book, &lines)?;
        self.set_default_limits();
        Ok(())
    }

    /// Put in a vendor's batch each step that needs nothing another step
    /// of the run writes, on a model whose vendor has a batch service, and
    /// estimate again at the batch rate. A scene's writing needs the scene
    /// before it as it will stand, and a reading needs the scene's own
    /// prose: those wait for that step, and run one by one after the batch.
    /// (MODEL-011)
    pub fn batch(&mut self, story: &mut Story, models: &[Configured]) -> Result<(), String> {
        let world = story.world()?;
        let book = Book::new(&world);
        let written: Vec<(Option<usize>, Id)> = self
            .steps
            .iter()
            .filter(|step| step.action.writes())
            .map(|step| (book.position(&step.target), step.target.clone()))
            .collect();
        let mut in_order = Vec::new();
        let mut waiting = 0;
        for step in &mut self.steps {
            let Some(model) = models.iter().find(|configured| configured.model.name == step.model) else {
                continue;
            };
            if matches!(step.action, Action::Keep | Action::Outline | Action::Inconsistencies) {
                continue;
            }
            if !batch::has_batch(&model.model) {
                let why = format!(
                    "{} has no batch service storypnt can use, so its steps run one by one",
                    step.model
                );
                if !in_order.contains(&why) {
                    in_order.push(why);
                }
                continue;
            }
            let needs = match step.action.reads() {
                true => written.iter().any(|(_, target)| *target == step.target),
                false => {
                    let before = book.position(&step.target).and_then(|at| at.checked_sub(1));
                    before.is_some() && written.iter().any(|(position, _)| *position == before)
                }
            };
            if needs {
                waiting += 1;
            } else {
                step.batched = true;
            }
        }
        match waiting {
            0 => {}
            1 => in_order.push("1 step needs what another writes, so it runs after the batch".to_string()),
            n => in_order.push(format!("{n} steps need what others write, so they run after the batch")),
        }
        self.in_order = in_order;
        self.estimate_again(story, models)
    }

    /// How many steps go in a batch.
    pub fn batched(&self) -> usize {
        self.steps.iter().filter(|step| step.batched).count()
    }

    /// Estimate every step again, after steps were left out or their
    /// actions changed, with the default limits and the problems to match.
    pub fn estimate_again(&mut self, story: &mut Story, models: &[Configured]) -> Result<(), String> {
        let mut planner = Planner::new(story, models)?;
        let (world, lines) = planner.read()?;
        let book = Book::new(&world);
        self.redo_caching(&mut planner, &book, &lines)?;
        self.set_default_limits();
        self.gather_problems(&planner);
        Ok(())
    }

    /// What stops the run as its steps now stand: what stops it whatever
    /// they are, each step's own, and a model they use whose key is
    /// missing.
    fn gather_problems(&mut self, planner: &Planner<'_>) {
        let mut problems = self.standing.clone();
        for problem in self.steps.iter().filter_map(|step| step.problem.as_ref()) {
            if !problems.contains(problem) {
                problems.push(problem.clone());
            }
        }
        problems.extend(planner.missing_keys(&self.models()));
        self.problems = problems;
    }

    /// Estimate every step again in order, now that which step is the
    /// first of its model, and so writes the cache, may have changed.
    fn redo_caching(&mut self, planner: &mut Planner<'_>, book: &Book, lines: &[SceneLine]) -> Result<(), String> {
        planner.cached.clear();
        for step in &mut self.steps {
            if step.action == Action::Outline {
                planner.estimate_outline(book.world(), step);
            } else if step.action == Action::Inconsistencies {
                planner.estimate_inconsistencies(book.world(), step);
            } else if let Some(at) = book.position(&step.target) {
                planner.estimate(book, lines, at, step)?;
            }
        }
        Ok(())
    }

    fn set_default_limits(&mut self) {
        self.limit_tokens = default_limit(self.tokens());
        self.limit_cost = self.cost().map_or(0, default_limit);
    }
}

/// The model a scene must go to, whatever model is asked for: the one it
/// names, or the one set up for its content level. `None` where any model
/// may take it. (AGENT-021, convention 13.12)
pub fn routed(story: &mut Story, target: &Id, models: &[Configured]) -> Result<Option<String>, String> {
    let planner = Planner::new(story, models)?;
    let world = planner.story.world()?;
    let lines = planner.story.scene_lines()?;
    let book = Book::new(&world);
    let Some(at) = book.position(target) else {
        return Ok(None);
    };
    // A model the scene names goes with it even where it is not set up.
    let named = lines[at]
        .slot
        .scene
        .as_ref()
        .and_then(|scene| world.text(scene, "model"));
    if let Some(named) = named.map(str::trim).filter(|named| !named.is_empty()) {
        return Ok(Some(named.to_string()));
    }
    let (model, _) = planner.scene_model(&world, &book, at, &lines[at], "");
    Ok(Some(model).filter(|model| !model.is_empty()))
}

/// Every scene that must go to a model of the author's whatever is asked
/// for: its place in the book, the scene and the events it tells, and the
/// model. Worked out as `routed` works out one. (AGENT-021, 13.12)
pub fn routed_all(story: &mut Story, models: &[Configured]) -> Result<Vec<(usize, Vec<Id>, String)>, String> {
    let planner = Planner::new(story, models)?;
    let world = planner.story.world()?;
    let lines = planner.story.scene_lines()?;
    let book = Book::new(&world);
    let mut routed = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let named = line.slot.scene.as_ref().and_then(|scene| world.text(scene, "model"));
        let model = match named.map(str::trim).filter(|named| !named.is_empty()) {
            Some(named) => named.to_string(),
            None => planner.scene_model(&world, &book, at, line, "").0,
        };
        if model.is_empty() {
            continue;
        }
        let mut ids: Vec<Id> = line.slot.scene.iter().cloned().collect();
        ids.extend(line.slot.events.iter().cloned());
        routed.push((at, ids, model));
    }
    Ok(routed)
}

/// Each scene of `world` that must go to one of the author's models, by
/// the scene and events it tells, with the model: what `routed_all` finds,
/// worked out from the world alone, so the world before a change can be
/// held against the world after it. (AGENT-021, 13.12)
pub fn routed_in(world: &World, models: &[Configured]) -> Vec<(Vec<Id>, String)> {
    let book = Book::new(world);
    let mut routed = Vec::new();
    for (at, slot) in book.scenes().iter().enumerate() {
        let named = slot.scene.as_ref().and_then(|scene| world.text(scene, "model"));
        let model = match named.map(str::trim).filter(|named| !named.is_empty()) {
            Some(named) => named.to_string(),
            None => match models.iter().find_map(|configured| {
                let (key, band) = configured.above.as_ref()?;
                book.content_limit(at, key)
                    .is_some_and(|limit| limit.level > *band)
                    .then_some(configured.model.name.clone())
            }) {
                Some(model) => model,
                None => continue,
            },
        };
        let mut ids: Vec<Id> = slot.scene.iter().cloned().collect();
        ids.extend(slot.events.iter().cloned());
        routed.push((ids, model));
    }
    routed
}

/// Why a change from `before` to `after` takes a scene away from the
/// author's model it went to, if it does: each scene or event routed
/// before must still be, to the same model. Routing more is allowed.
pub fn unrouted_by(before: &World, after: &World, models: &[Configured]) -> Option<String> {
    let now = routed_in(after, models);
    routed_in(before, models).into_iter().find_map(|(ids, model)| {
        ids.iter()
            .find(|id| after.object(id).is_none() || !now.iter().any(|(still, to)| *to == model && still.contains(id)))
            .map(|_| {
                format!("that would take a scene away from the author's model {model}, which only the author can do")
            })
    })
}

/// Whether any scene of the book has a content level set, by itself or
/// through what it tells: the sign that a profile may be set up to take
/// such scenes, though providers.ini cannot be found to say so.
pub fn any_content_level(story: &mut Story) -> Result<bool, String> {
    let world = story.world()?;
    let keys: Vec<String> = world
        .kinds()
        .iter()
        .flat_map(|kind| world.fields(&kind.id))
        .filter(|field| !field.ceiling)
        .filter_map(|field| field.content.clone())
        .collect();
    let book = Book::new(&world);
    let scenes = story.scene_lines()?.len();
    Ok((0..scenes).any(|at| {
        keys.iter()
            .any(|key| book.content_limit(at, key).is_some_and(|limit| limit.level > 0))
    }))
}

/// Plan a run over `scope`, drafting with the model named `model`, or the
/// one `providers.ini` gives for drafting.
pub fn plan(story: &mut Story, scope: Scope, models: &[Configured], model: Option<&str>) -> Result<Plan, String> {
    if let Scope::Compare(scene) = scope {
        let named: Vec<String> = model.into_iter().map(str::to_string).collect();
        return plan_compare(story, scene, models, &named);
    }
    let mut planner = Planner::new(story, models)?;
    let run_model = planner.run_model(model)?;
    let (world, lines) = planner.read()?;
    let book = Book::new(&world);
    let mut plan = Plan {
        described: scope.described(&world),
        scope,
        model_id: planner
            .model(&run_model)
            .map(|model| model.id.clone())
            .unwrap_or_default(),
        model: run_model.clone(),
        steps: Vec::new(),
        passed: Vec::new(),
        current: 0,
        problems: Vec::new(),
        standing: Vec::new(),
        resumes: None,
        in_order: Vec::new(),
        limit_tokens: 0,
        limit_cost: 0,
    };
    if matches!(plan.scope, Scope::Premise | Scope::Inconsistencies) {
        let step = match plan.scope {
            Scope::Premise => planner.outline_step(&world, run_model, &mut plan.standing),
            _ => planner.inconsistency_step(&world, run_model, &mut plan.standing),
        };
        plan.steps.extend(step);
        plan.gather_problems(&planner);
        plan.set_default_limits();
        return Ok(plan);
    }
    for (at, line) in lines.iter().enumerate() {
        if !plan.scope.reaches(&world, line) {
            continue;
        }
        let Some(target) = line.slot.id().cloned() else {
            continue;
        };
        let title = world.name(&target).to_string();
        match decide(&plan.scope, &world, line) {
            Decided::Do(action, why) => {
                let (model, problem) = planner.scene_model(&world, &book, at, line, &run_model);
                let mut step = Step {
                    target,
                    title,
                    action,
                    drafted: line.version.is_some(),
                    model,
                    why,
                    brief_chars: 0,
                    words: 0,
                    usage: Usage::default(),
                    cost: None,
                    saved: 0,
                    batched: false,
                    problem,
                };
                planner.estimate(&book, &lines, at, &mut step)?;
                let writes = step.action != Action::Keep;
                plan.steps.push(step);
                if writes {
                    // Each reading is of the writing, not of the reading
                    // planned before it.
                    let written = plan.steps[plan.steps.len() - 1].clone();
                    for action in Action::READINGS {
                        let mut reading = planner.reading(&written, action, &run_model);
                        planner.estimate(&book, &lines, at, &mut reading)?;
                        plan.steps.push(reading);
                    }
                }
            }
            Decided::Pass(why) => plan.passed.push(Passed { title, why }),
            Decided::Current => plan.current += 1,
        }
    }
    plan.gather_problems(&planner);
    plan.set_default_limits();
    Ok(plan)
}

/// Plan drafting one scene with each of `named` models, for the author to
/// compare the drafts side by side: one draft step a model, and no
/// readings, since no draft becomes the scene's prose. A model the scene's
/// content may not go to is a problem, as on any run. (MODEL-012, AGENT-021)
pub fn plan_compare(story: &mut Story, scene: Id, models: &[Configured], named: &[String]) -> Result<Plan, String> {
    let mut unique: Vec<&String> = Vec::new();
    for name in named {
        if !unique.contains(&name) {
            unique.push(name);
        }
    }
    if unique.len() < 2 {
        return Err(
            "a comparison takes two models or more: storypnt run STORY compare SCENE -m NAME -m NAME".to_string(),
        );
    }
    let mut planner = Planner::new(story, models)?;
    for name in &unique {
        planner.run_model(Some(name))?;
    }
    let (world, lines) = planner.read()?;
    let book = Book::new(&world);
    let scope = Scope::Compare(scene);
    let mut plan = Plan {
        described: scope.described(&world),
        scope,
        model: unique[0].clone(),
        model_id: planner
            .model(unique[0])
            .map(|model| model.id.clone())
            .unwrap_or_default(),
        steps: Vec::new(),
        passed: Vec::new(),
        current: 0,
        problems: Vec::new(),
        standing: Vec::new(),
        resumes: None,
        in_order: Vec::new(),
        limit_tokens: 0,
        limit_cost: 0,
    };
    let Some(at) = lines.iter().position(|line| plan.scope.reaches(&world, line)) else {
        return Err("that scene is not in the book".to_string());
    };
    let line = &lines[at];
    let target = line.slot.id().cloned().ok_or("that scene is not in the book")?;
    let routed = planner.content_route(&book, at).map(str::to_string);
    for name in unique {
        let problem = routed
            .as_ref()
            .filter(|routed| *routed != name)
            .map(|routed| format!("the scene's content goes only to the model \"{routed}\", not \"{name}\""));
        let mut step = Step {
            target: target.clone(),
            title: world.name(&target).to_string(),
            action: Action::Draft,
            drafted: line.version.is_some(),
            model: name.clone(),
            why: "to compare".to_string(),
            brief_chars: 0,
            words: 0,
            usage: Usage::default(),
            cost: None,
            saved: 0,
            batched: false,
            problem,
        };
        planner.estimate(&book, &lines, at, &mut step)?;
        plan.steps.push(step);
    }
    plan.gather_problems(&planner);
    plan.set_default_limits();
    Ok(plan)
}

/// Plan carrying on a run that stopped: its steps that did not finish,
/// estimated afresh from the story as it stands. (GEN-005)
pub fn plan_resume(story: &mut Story, run: &RunRow, models: &[Configured]) -> Result<Plan, String> {
    if Scope::from_key(&run.scope) == Some(Scope::Talk) {
        return Err(format!(
            "run {} is a talk, and a talk is not carried on: in the Run view, t begins another",
            run.seq
        ));
    }
    let steps = story.run_steps(run.seq)?;
    let mut planner = Planner::new(story, models)?;
    let (world, lines) = planner.read()?;
    let book = Book::new(&world);
    let scope = Scope::from_key(&run.scope).unwrap_or(Scope::Book);
    let mut plan = Plan {
        described: scope.described(&world),
        scope,
        model_id: run.model_id.clone(),
        model: run.model.clone(),
        steps: Vec::new(),
        passed: Vec::new(),
        current: 0,
        problems: Vec::new(),
        standing: Vec::new(),
        resumes: Some(run.seq),
        in_order: Vec::new(),
        limit_tokens: 0,
        limit_cost: 0,
    };
    for row in steps.iter().filter(|row| unfinished(&row.state)) {
        if row.job == Action::Outline.name() {
            let step = planner.outline_step(&world, row.model.clone(), &mut plan.standing);
            plan.steps.extend(step);
            continue;
        }
        if row.job == Action::Inconsistencies.name() {
            let step = planner.inconsistency_step(&world, row.model.clone(), &mut plan.standing);
            plan.steps.extend(step);
            continue;
        }
        let target = Id::new(&row.scene);
        let Some(at) = book.position(&target) else {
            plan.passed.push(Passed {
                title: row.scene.clone(),
                why: "no longer in the book".to_string(),
            });
            continue;
        };
        let gone = !models.iter().any(|configured| configured.model.name == row.model);
        let problem = gone.then(|| format!("the model \"{}\" is no longer set up in providers.ini", row.model));
        let mut step = Step {
            title: world.name(&target).to_string(),
            target,
            action: Action::from_name(&row.job).unwrap_or(Action::Draft),
            drafted: lines[at].version.is_some(),
            model: row.model.clone(),
            why: if row.note.is_empty() {
                "not done yet".to_string()
            } else {
                row.note.clone()
            },
            brief_chars: 0,
            words: 0,
            usage: Usage::default(),
            cost: None,
            saved: 0,
            batched: row.batch.is_some(),
            problem,
        };
        planner.estimate(&book, &lines, at, &mut step)?;
        plan.steps.push(step);
    }
    plan.gather_problems(&planner);
    plan.set_default_limits();
    Ok(plan)
}

/// The scope `words` name: the book, the stale scenes, or a chapter, part
/// or scene and its name. No words is the book.
pub fn scope_named(world: &World, words: &[String]) -> Result<Scope, String> {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] | ["book"] => Ok(Scope::Book),
        ["stale"] => Ok(Scope::Stale),
        ["premise"] => Ok(Scope::Premise),
        ["inconsistencies"] => Ok(Scope::Inconsistencies),
        [kind @ ("chapter" | "part" | "scene" | "compare"), name @ ..] if !name.is_empty() => {
            let name = name.join(" ");
            let fits = |id: &Id| match *kind {
                "scene" | "compare" => world.is_kind(id, "scene") || world.is_kind(id, "event"),
                kind => world.is_kind(id, kind),
            };
            // By its id, as the tools name it, or by its name.
            let by_id = Id::new(name.trim());
            let found: Vec<Id> = match world.contains(&by_id) && fits(&by_id) {
                true => vec![by_id],
                false => world.called(&name).into_iter().filter(fits).collect(),
            };
            match found.as_slice() {
                [id] => Ok(match *kind {
                    "chapter" => Scope::Chapter(id.clone()),
                    "part" => Scope::Part(id.clone()),
                    "compare" => Scope::Compare(id.clone()),
                    _ => Scope::Scene(id.clone()),
                }),
                [] if *kind == "compare" => Err(format!("there is no scene called \"{name}\"")),
                [] => Err(format!("there is no {kind} called \"{name}\"")),
                more => Err(format!("{} of the story are called \"{name}\": rename one", more.len())),
            }
        }
        _ => Err(format!(
            "a run takes the book, stale, premise, or a chapter, part or scene and its name, or compare and a scene's name, not \"{}\"",
            words.join(" ")
        )),
    }
}

/// What a run covers, as the `run` and `plan` tools name it: a word, and
/// for a chapter, part or scene its id, never its name, so that what is
/// refused says nothing of the story's words. (CLI-013, SAFE-016)
pub fn scope_of(world: &World, what: &str, object: Option<&Id>) -> Result<Scope, String> {
    let fits = |kind: &str| -> Result<Id, String> {
        let id = object.ok_or_else(|| format!("{what} takes object, the {kind}'s id"))?;
        let is = match kind {
            "scene" => world.is_kind(id, "scene") || world.is_kind(id, "event"),
            kind => world.is_kind(id, kind),
        };
        match is {
            true => Ok(id.clone()),
            false => Err(format!("{} is not the id of a {kind}", id.as_str())),
        }
    };
    let scope = match what {
        "book" => Scope::Book,
        "stale" => Scope::Stale,
        "premise" => Scope::Premise,
        "inconsistencies" => Scope::Inconsistencies,
        "chapter" => Scope::Chapter(fits("chapter")?),
        "part" => Scope::Part(fits("part")?),
        "scene" => Scope::Scene(fits("scene")?),
        "compare" => Scope::Compare(fits("scene")?),
        _ => {
            return Err(format!(
                "what is book, stale, premise, inconsistencies, chapter, part, scene or compare, not {what}"
            ));
        }
    };
    if object.is_some()
        && matches!(
            scope,
            Scope::Book | Scope::Stale | Scope::Premise | Scope::Inconsistencies
        )
    {
        return Err(format!("{what} takes no object"));
    }
    Ok(scope)
}

/// Whether a step in this state is still to be done.
pub fn unfinished(state: &str) -> bool {
    matches!(state, "waiting" | "failed" | "stopped")
}

/// The run that stopped before it finished, newest first, if there is one
/// to carry on.
pub fn unfinished_run(story: &Story) -> Result<Option<RunRow>, String> {
    for run in story.runs()? {
        // A talk is not carried on: what was said lasted only while it went.
        if run.state == "done" || Scope::from_key(&run.scope) == Some(Scope::Talk) {
            continue;
        }
        if story.run_steps(run.seq)?.iter().any(|step| unfinished(&step.state)) {
            return Ok(Some(run));
        }
    }
    Ok(None)
}

/// What a run does with a scene its scope reaches.
enum Decided {
    Do(Action, String),
    Pass(String),
    /// Drafted and not stale: nothing to do, and not worth a line.
    Current,
}

/// Whose a version is, as a plan tells the author: "yours", or the agent's
/// that wrote it, by its name, so an agent's work is never passed off as
/// the author's. (TEXT-003)
fn whose(version: &VersionRow) -> String {
    match (version.writer.as_str(), version.name.as_str()) {
        ("agent", "") => "an agent's".to_string(),
        ("agent", name) => format!("{name}'s"),
        _ => "yours".to_string(),
    }
}

/// What the scene in `line` needs. A scene named by the author is drafted
/// whatever it holds; in a wider run, the author's own text and a final
/// scene are left alone (SAFE-002), and a stale scene is redrafted,
/// revised or seamed as its brief's changes say. (D-031)
fn decide(scope: &Scope, world: &World, line: &SceneLine) -> Decided {
    let Some(version) = &line.version else {
        return Decided::Do(Action::Draft, "not drafted yet".to_string());
    };
    // Prose the author or an agent wrote is theirs, not a model's to redo.
    let theirs = version.writer != "model";
    let whose = whose(version);
    let stale = line.stale.first().map(|change| format!("stale: {}", change.summary()));
    if matches!(scope, Scope::Scene(_)) {
        let why = match (theirs, stale) {
            (true, _) => format!("{whose}: the new version becomes current, and {whose} stays among its versions"),
            (false, Some(stale)) => stale,
            (false, None) => "drafted again, as asked".to_string(),
        };
        return Decided::Do(Action::Draft, why);
    }
    if line.slot.scene.as_ref().is_some_and(|scene| world.flag(scene, "final")) {
        return Decided::Pass("final".to_string());
    }
    if theirs {
        let why = match (stale, version.writer == "agent") {
            (Some(stale), false) => format!("{stale}; yours, so only you change it"),
            (Some(stale), true) => format!("{stale}; {whose}, so a run leaves it"),
            (None, _) => whose,
        };
        return Decided::Pass(why);
    }
    let Some(why) = stale else {
        return Decided::Current;
    };
    let action = if line.stale.iter().any(|change| change.is_of_events()) {
        Action::Draft
    } else if line.stale.iter().all(|change| change.is_of_the_scene_before()) {
        Action::Seam
    } else {
        Action::Revise
    };
    Decided::Do(action, why)
}

/// What planning needs from the story and the models, read once.
struct Planner<'s> {
    story: &'s mut Story,
    models: &'s [Configured],
    history: Vec<ModelUse>,
    /// The models whose share of the brief is in the vendor's cache by the
    /// step being estimated.
    cached: HashSet<String>,
}

impl<'s> Planner<'s> {
    fn new(story: &'s mut Story, models: &'s [Configured]) -> Result<Planner<'s>, String> {
        let history = story.model_use()?;
        Ok(Planner {
            story,
            models,
            history,
            cached: HashSet::new(),
        })
    }

    fn read(&mut self) -> Result<(std::sync::Arc<World>, Vec<SceneLine>), String> {
        Ok((self.story.world()?, self.story.scene_lines()?))
    }

    /// The model a run drafts with: the one named, else the one
    /// `providers.ini` gives for drafting.
    fn run_model(&self, named: Option<&str>) -> Result<String, String> {
        if self.models.is_empty() {
            return Err("no model is set up: storypnt config set NAME".to_string());
        }
        match named {
            Some(name) if self.models.iter().any(|model| model.model.name == name) => Ok(name.to_string()),
            Some(name) => Err(format!(
                "no model is called \"{name}\" in providers.ini; storypnt config list shows them"
            )),
            None => Ok(config::chosen(self.models, Job::Draft)
                .map(|model| model.model.name.clone())
                .unwrap_or_default()),
        }
    }

    fn model(&self, name: &str) -> Option<&Model> {
        self.models
            .iter()
            .map(|configured| &configured.model)
            .find(|model| model.name == name)
    }

    /// The one step of a premise run, estimated; `None`, with the problem
    /// said, when the story has no premise or no sheet to start from.
    fn outline_step(&mut self, world: &World, model: String, standing: &mut Vec<String>) -> Option<Step> {
        let Some(story) = world.story() else {
            standing.push("the story has no sheet of its own".to_string());
            return None;
        };
        let problem = premise::ask(world)
            .is_none()
            .then(|| "the story has no premise yet: write one on its sheet, at the top of the World view".to_string());
        let mut step = Step {
            target: story.id.clone(),
            title: world.name(&story.id).to_string(),
            action: Action::Outline,
            drafted: false,
            model,
            why: "a cast, places, arcs and events, offered in Review".to_string(),
            brief_chars: 0,
            words: 0,
            usage: Usage::default(),
            cost: None,
            saved: 0,
            batched: false,
            problem,
        };
        self.estimate_outline(world, &mut step);
        Some(step)
    }

    /// Fill in what asking for a starting state is expected to take.
    fn estimate_outline(&mut self, world: &World, step: &mut Step) {
        let (Some(model), Some(ask)) = (self.model(&step.model).cloned(), premise::ask(world)) else {
            return;
        };
        let stable = ask.stable.chars().count();
        step.brief_chars = stable + ask.varying.chars().count();
        let cache = self.cache(&model, step.action);
        let ratios: Ratios = estimate::ratios(&model, &self.history);
        step.usage = estimate::usage(ratios, step.brief_chars, stable, cache, premise::OUTLINE_WORDS);
        self.price(&model, step);
    }

    /// The step of a run that reads the whole book for where it
    /// contradicts itself: refused when no scene has prose yet, or the
    /// book is too long to send at once. (CHECK-012)
    fn inconsistency_step(&mut self, world: &World, model: String, standing: &mut Vec<String>) -> Option<Step> {
        let Some(story) = world.story() else {
            standing.push("the story has no sheet of its own".to_string());
            return None;
        };
        let title = world.name(&story.id).to_string();
        let problem = match self.inconsistency_ask(world, &title) {
            Ok(Some(_)) => None,
            Ok(None) => Some("no scene has prose yet to read".to_string()),
            Err(why) => Some(why),
        };
        let mut step = Step {
            target: story.id.clone(),
            title,
            action: Action::Inconsistencies,
            drafted: false,
            model,
            why: "where the book contradicts itself, kept beside the checks' findings".to_string(),
            brief_chars: 0,
            words: 0,
            usage: Usage::default(),
            cost: None,
            saved: 0,
            batched: false,
            problem,
        };
        self.estimate_inconsistencies(world, &mut step);
        Some(step)
    }

    fn inconsistency_ask(&mut self, world: &World, title: &str) -> Result<Option<reading::Ask>, String> {
        let written = self.story.written()?;
        inconsistencies::ask(world, title, &written)
    }

    /// Fill in what reading the book for contradictions is expected to take.
    fn estimate_inconsistencies(&mut self, world: &World, step: &mut Step) {
        let Some(model) = self.model(&step.model).cloned() else {
            return;
        };
        let Ok(Some(ask)) = self.inconsistency_ask(world, &step.title.clone()) else {
            return;
        };
        let stable = ask.stable.chars().count();
        step.brief_chars = stable + ask.varying.chars().count();
        let cache = self.cache(&model, step.action);
        let ratios: Ratios = estimate::ratios(&model, &self.history);
        step.usage = estimate::usage(ratios, step.brief_chars, stable, cache, inconsistencies::FIND_WORDS);
        self.price(&model, step);
    }

    /// A reading of what `written` writes, with its model, to be
    /// estimated.
    fn reading(&self, written: &Step, action: Action, run_model: &str) -> Step {
        // A scene that names its model, or is above a content level that
        // another model is set up for, is read by the model that writes
        // it: its prose is meant for that model alone. Otherwise the model
        // set up for the reading's job, else the run's, which is the one
        // the author chose for the run. (MODEL-006, SAFE-016, GEN-016)
        let set_up = self
            .models
            .iter()
            .find(|configured| configured.jobs.contains(&action.job()));
        let model = match set_up {
            Some(configured) if written.model == run_model => configured.model.name.clone(),
            _ => written.model.clone(),
        };
        let why = match action {
            Action::Extract => "what its prose adds to the story, offered in Review",
            _ => "its prose against its limits and the story's records",
        };
        Step {
            action,
            drafted: true,
            model,
            why: why.to_string(),
            brief_chars: 0,
            words: 0,
            usage: Usage::default(),
            cost: None,
            saved: 0,
            batched: false,
            // The writing's problem is the writing's: a reading left in
            // with its writing left out does not stop the run for it.
            problem: None,
            ..written.clone()
        }
    }

    /// The model for the scene at `at`: the one the scene names, else the
    /// first set up for scenes above a content level this one passes,
    /// else the run's. With it, what stops the run if the scene names a
    /// model that is not set up. (GEN-016, D-035)
    fn scene_model(
        &self,
        world: &World,
        book: &Book,
        at: usize,
        line: &SceneLine,
        run_model: &str,
    ) -> (String, Option<String>) {
        let named = line.slot.scene.as_ref().and_then(|scene| world.text(scene, "model"));
        let mut problem = None;
        if let Some(named) = named.map(str::trim).filter(|named| !named.is_empty()) {
            if self.model(named).is_some() {
                return (named.to_string(), None);
            }
            let title = line.slot.id().map_or("", |id| world.name(id));
            problem = Some(format!(
                "the scene \"{title}\" names the model \"{named}\", which providers.ini has not got"
            ));
        }
        match self.content_route(book, at) {
            Some(routed) => (routed.to_string(), problem),
            None => (run_model.to_string(), problem),
        }
    }

    /// The model the scene at `at` must go to for what it shows, where a
    /// profile in providers.ini is named for content past a level.
    fn content_route(&self, book: &Book, at: usize) -> Option<&str> {
        self.models.iter().find_map(|configured| {
            let (key, band) = configured.above.as_ref()?;
            book.content_limit(at, key)
                .is_some_and(|limit| limit.level > *band)
                .then_some(configured.model.name.as_str())
        })
    }

    /// Fill in what `step` is expected to take, the scene at `at` being
    /// as `lines` has it.
    fn estimate(&mut self, book: &Book, lines: &[SceneLine], at: usize, step: &mut Step) -> Result<(), String> {
        let Some(model) = self.model(&step.model).cloned() else {
            step.usage = Usage::default();
            step.cost = None;
            return Ok(());
        };
        let before = match at.checked_sub(1).and_then(|before| lines[before].version.as_ref()) {
            Some(version) => self.story.version_text(&version.id)?,
            None => None,
        };
        let Some(brief) = book.brief(at, before.as_deref()) else {
            return Ok(());
        };
        let target = book.target(at).map_or(0, |target| target.words.max(0) as u64);
        let target = if target == 0 { estimate::SCENE_WORDS } else { target };
        if step.action.reads() {
            return self.estimate_reading(book, &brief, target, &model, step);
        }
        if step.action == Action::Keep {
            // Nothing is sent: the prose is kept as it is.
            step.brief_chars = 0;
            step.words = 0;
            step.usage = Usage::default();
            step.cost = Some(0);
            step.saved = 0;
            return Ok(());
        }
        // What the run will send, built as the run builds it. (SAFE-015)
        let version = lines[at].version.as_ref();
        let current = match version {
            Some(version) => self.story.version_text(&version.id)?.unwrap_or_default(),
            None => String::new(),
        };
        let kept = match version {
            Some(version) if step.action == Action::Revise => {
                self.story.version_brief(&version.id)?.unwrap_or_default()
            }
            _ => String::new(),
        };
        let (stable, varying, words) = revise::writing(step.action, &brief, &current, &kept, target);
        let chars = stable.chars().count() + varying.chars().count();
        step.brief_chars = chars;
        step.words = words;
        let cache = self.cache(&model, step.action);
        let ratios: Ratios = estimate::ratios(&model, &self.history);
        step.usage = estimate::usage(ratios, chars, stable.chars().count(), cache, words);
        self.price(&model, step);
        Ok(())
    }

    /// Fill in what a reading of the scene is expected to take: the scene
    /// will by then hold about `target` words of prose, and the answer is
    /// short whatever the scene.
    fn estimate_reading(
        &mut self,
        book: &Book,
        brief: &crate::compile::Brief,
        target: u64,
        model: &Model,
        step: &mut Step,
    ) -> Result<(), String> {
        let world = book.world();
        let (ask, words) = match step.action {
            Action::Extract => (reading::extract_ask(world, brief, ""), reading::EXTRACT_WORDS),
            _ => (reading::check_ask(world, brief, ""), reading::CHECK_WORDS),
        };
        let chars = ask.stable.chars().count() + ask.varying.chars().count() + estimate::chars_of_words(target);
        step.brief_chars = chars;
        step.words = 0;
        let cache = self.cache(model, step.action);
        let ratios: Ratios = estimate::ratios(model, &self.history);
        step.usage = estimate::usage(ratios, chars, ask.stable.chars().count(), cache, words);
        self.price(model, step);
        Ok(())
    }

    /// Whether this call finds what it shares with others in the vendor's
    /// cache, or is the first to send it. Each job sends a part of its own.
    fn cache(&mut self, model: &Model, action: Action) -> Cache {
        if self.cached.insert(format!("{} {}", model.name, action.job().name())) {
            Cache::Writes
        } else {
            Cache::Reads
        }
    }

    fn price(&self, model: &Model, step: &mut Step) {
        let price = model.price();
        let rate = |cost: u64| if step.batched { batch::at_rate(cost) } else { cost };
        step.cost = price.map(|(prices, _)| rate(step.usage.cost(&prices)));
        step.saved = price.map_or(0, |(prices, _)| step.usage.saved(&prices));
    }

    /// Say so now of a model whose key is in a variable that is not set,
    /// rather than at its first step. A key a command gives is not asked
    /// for until the call, so planning runs nothing.
    fn missing_keys(&self, used: &[&str]) -> Vec<String> {
        let mut problems = Vec::new();
        for name in used {
            if let Some(model) = self.model(name)
                && let KeySource::Env(variable) = &model.key
                && std::env::var_os(variable).is_none_or(|value| value.is_empty())
            {
                let mut problem = format!("{name}: no key: {variable} is not set in the environment");
                // And the way that works without one. (MODEL-002)
                if let Some(instead) = model.wire.by_subscription() {
                    problem.push_str(&format!("; {instead}, as api = agent"));
                }
                problems.push(problem);
            }
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scope_is_kept_by_key_and_read_back() {
        for scope in [
            Scope::Scene(Id::new("s1")),
            Scope::Chapter(Id::new("c1")),
            Scope::Part(Id::new("p1")),
            Scope::Book,
            Scope::Stale,
        ] {
            assert_eq!(Scope::from_key(&scope.key()), Some(scope));
        }
        assert_eq!(Scope::from_key("everything"), None);
    }

    #[test]
    fn the_default_limit_is_half_as_much_again() {
        assert_eq!(default_limit(1_000), 1_500);
        assert_eq!(default_limit(3), 5);
        assert_eq!(default_limit(0), 0);
    }
}

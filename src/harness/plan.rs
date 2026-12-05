//! Planning a run: the scenes it covers, in reading order, what each is to
//! have done to it and by which model, and what it all is expected to
//! cost, worked out before anything is sent. Nothing runs until the author
//! has seen the plan and said yes. (GEN-004, GEN-013, GEN-016, SAFE-003)
//!
//! Each scene a run writes is then read by a model of its own: once for
//! what the prose says that the story does not hold, offered in
//! Review, and once against the scene's limits and the story's records.
//! Each reading is a step with its model and its price, which the author
//! can leave out like any other. (GEN-006, CHECK-008, MODEL-006)

use std::collections::HashSet;

use super::estimate::{self, Cache, Ratios};
use super::premise;
use super::reading;
use super::revise;
use crate::compile::Book;
use crate::config::{self, Configured, Job};
use crate::model::Id;
use crate::provider::{KeySource, Model, Usage};
use crate::tools::{ModelUse, RunRow, SceneLine, Story};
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
}

impl Scope {
    /// How a run's record keeps it: by id, so a renamed chapter is still
    /// the run's chapter.
    pub fn key(&self) -> String {
        match self {
            Scope::Scene(id) => format!("scene {}", id.0),
            Scope::Chapter(id) => format!("chapter {}", id.0),
            Scope::Part(id) => format!("part {}", id.0),
            Scope::Book => "book".to_string(),
            Scope::Stale => "stale".to_string(),
            Scope::Premise => "premise".to_string(),
        }
    }

    pub fn from_key(key: &str) -> Option<Scope> {
        match key.split_once(' ') {
            Some(("scene", id)) => Some(Scope::Scene(Id::new(id))),
            Some(("chapter", id)) => Some(Scope::Chapter(Id::new(id))),
            Some(("part", id)) => Some(Scope::Part(Id::new(id))),
            _ if key == "book" => Some(Scope::Book),
            _ if key == "stale" => Some(Scope::Stale),
            _ if key == "premise" => Some(Scope::Premise),
            _ => None,
        }
    }

    /// The scope in words, as the story names things now.
    pub fn described(&self, world: &World) -> String {
        match self {
            Scope::Scene(id) => format!("the scene \"{}\"", world.name(id)),
            Scope::Chapter(id) => format!("the chapter \"{}\"", world.name(id)),
            Scope::Part(id) => format!("the part \"{}\"", world.name(id)),
            Scope::Book => "the book".to_string(),
            Scope::Stale => "the stale scenes".to_string(),
            Scope::Premise => "a starting state from the premise".to_string(),
        }
    }

    /// Whether the scene in `line` is within it.
    fn reaches(&self, world: &World, line: &SceneLine) -> bool {
        let slot = &line.slot;
        match self {
            Scope::Scene(id) => slot.scene.as_ref() == Some(id) || slot.events.contains(id),
            Scope::Chapter(id) => slot.chapter.as_ref() == Some(id),
            Scope::Part(id) => slot
                .chapter
                .as_ref()
                .is_some_and(|chapter| world.reference(chapter, "part").as_ref() == Some(id)),
            Scope::Book => true,
            Scope::Stale => !line.stale.is_empty(),
            Scope::Premise => false,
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
    /// against the story's records, and report it. (CHECK-008, CHECK-003)
    Check,
    /// Not a scene's: propose a starting state from the story's premise,
    /// offered in Review. (GEN-011)
    Outline,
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
        }
    }

    pub fn from_name(name: &str) -> Option<Action> {
        Action::ALL
            .into_iter()
            .chain(Action::READINGS)
            .chain([Action::Outline])
            .find(|action| action.name() == name)
    }

    /// Whether it reads the scene's prose rather than writing it.
    pub fn reads(self) -> bool {
        Action::READINGS.contains(&self)
    }

    /// The job whose model does it, as `providers.ini` says. (MODEL-006)
    pub fn job(self) -> Job {
        match self {
            Action::Extract => Job::Extract,
            Action::Check => Job::Check,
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
    /// The model the run uses where a scene does not name its own.
    pub model: String,
    pub steps: Vec<Step>,
    /// Scenes left as they are, and why; scenes that are current are only
    /// counted.
    pub passed: Vec<Passed>,
    pub current: usize,
    /// What would stop the run from working: a model that is not set up,
    /// a key that is not there. Nothing starts while there is any.
    pub problems: Vec<String>,
    /// The run this plan carries on, if it is one stopped before.
    pub resumes: Option<i64>,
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
    /// what is left again: `storypnt write --no-extract`.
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

    /// Estimate every step again, after steps were left out or their
    /// actions changed, with the default limits to match.
    pub fn estimate_again(&mut self, story: &mut Story, models: &[Configured]) -> Result<(), String> {
        let mut planner = Planner::new(story, models)?;
        let (world, lines) = planner.read()?;
        let book = Book::new(&world);
        self.redo_caching(&mut planner, &book, &lines)?;
        self.set_default_limits();
        Ok(())
    }

    /// Estimate every step again in order, now that which step is the
    /// first of its model, and so writes the cache, may have changed.
    fn redo_caching(&mut self, planner: &mut Planner<'_>, book: &Book, lines: &[SceneLine]) -> Result<(), String> {
        planner.cached.clear();
        for step in &mut self.steps {
            if step.action == Action::Outline {
                planner.estimate_outline(book.world(), step);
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

/// Plan a run over `scope`, drafting with the model named `model`, or the
/// one `providers.ini` gives for drafting.
pub fn plan(story: &mut Story, scope: Scope, models: &[Configured], model: Option<&str>) -> Result<Plan, String> {
    let mut planner = Planner::new(story, models)?;
    let run_model = planner.run_model(model)?;
    let (world, lines) = planner.read()?;
    let book = Book::new(&world);
    let mut plan = Plan {
        described: scope.described(&world),
        scope,
        model: run_model.clone(),
        steps: Vec::new(),
        passed: Vec::new(),
        current: 0,
        problems: Vec::new(),
        resumes: None,
        limit_tokens: 0,
        limit_cost: 0,
    };
    if plan.scope == Scope::Premise {
        let step = planner.outline_step(&world, run_model, &mut plan.problems);
        plan.steps.extend(step);
        let missing = planner.missing_keys(&plan.models());
        plan.problems.extend(missing);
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
                let model = planner.scene_model(&world, &book, at, line, &run_model, &mut plan.problems);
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
                };
                planner.estimate(&book, &lines, at, &mut step)?;
                let writes = step.action != Action::Keep;
                plan.steps.push(step);
                if writes {
                    for action in Action::READINGS {
                        let mut reading = planner.reading(&plan.steps[plan.steps.len() - 1], action);
                        planner.estimate(&book, &lines, at, &mut reading)?;
                        plan.steps.push(reading);
                    }
                }
            }
            Decided::Pass(why) => plan.passed.push(Passed { title, why }),
            Decided::Current => plan.current += 1,
        }
    }
    let missing = planner.missing_keys(&plan.models());
    plan.problems.extend(missing);
    plan.set_default_limits();
    Ok(plan)
}

/// Plan carrying on a run that stopped: its steps that did not finish,
/// estimated afresh from the story as it stands. (GEN-005)
pub fn plan_resume(story: &mut Story, run: &RunRow, models: &[Configured]) -> Result<Plan, String> {
    let steps = story.run_steps(run.seq)?;
    let mut planner = Planner::new(story, models)?;
    let (world, lines) = planner.read()?;
    let book = Book::new(&world);
    let scope = Scope::from_key(&run.scope).unwrap_or(Scope::Book);
    let mut plan = Plan {
        described: scope.described(&world),
        scope,
        model: run.model.clone(),
        steps: Vec::new(),
        passed: Vec::new(),
        current: 0,
        problems: Vec::new(),
        resumes: Some(run.seq),
        limit_tokens: 0,
        limit_cost: 0,
    };
    for row in steps.iter().filter(|row| unfinished(&row.state)) {
        if row.job == Action::Outline.name() {
            let step = planner.outline_step(&world, row.model.clone(), &mut plan.problems);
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
        if !models.iter().any(|configured| configured.model.name == row.model) {
            plan.problems.push(format!(
                "the model \"{}\" is no longer set up in providers.ini",
                row.model
            ));
        }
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
        };
        planner.estimate(&book, &lines, at, &mut step)?;
        plan.steps.push(step);
    }
    let missing = planner.missing_keys(&plan.models());
    plan.problems.extend(missing);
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
        [kind @ ("chapter" | "part" | "scene"), name @ ..] if !name.is_empty() => {
            let name = name.join(" ");
            let fits = |id: &Id| match *kind {
                "scene" => world.is_kind(id, "scene") || world.is_kind(id, "event"),
                kind => world.is_kind(id, kind),
            };
            let found: Vec<Id> = world.called(&name).into_iter().filter(fits).collect();
            match found.as_slice() {
                [id] => Ok(match *kind {
                    "chapter" => Scope::Chapter(id.clone()),
                    "part" => Scope::Part(id.clone()),
                    _ => Scope::Scene(id.clone()),
                }),
                [] => Err(format!("there is no {kind} called \"{name}\"")),
                more => Err(format!("{} of the story are called \"{name}\": rename one", more.len())),
            }
        }
        _ => Err(format!(
            "a run takes the book, stale, premise, or a chapter, part or scene and its name, not \"{}\"",
            words.join(" ")
        )),
    }
}

/// Whether a step in this state is still to be done.
pub fn unfinished(state: &str) -> bool {
    matches!(state, "waiting" | "failed" | "stopped")
}

/// The run that stopped before it finished, newest first, if there is one
/// to carry on.
pub fn unfinished_run(story: &Story) -> Result<Option<RunRow>, String> {
    for run in story.runs()? {
        if run.state == "done" {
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

/// What the scene in `line` needs. A scene named by the author is drafted
/// whatever it holds; in a wider run, the author's own text and a final
/// scene are left alone (SAFE-002), and a stale scene is redrafted,
/// revised or seamed as its brief's changes say. (D-031)
fn decide(scope: &Scope, world: &World, line: &SceneLine) -> Decided {
    let Some(version) = &line.version else {
        return Decided::Do(Action::Draft, "not drafted yet".to_string());
    };
    let theirs = version.writer != "model";
    let stale = line.stale.first().map(|change| format!("stale: {}", change.summary()));
    if matches!(scope, Scope::Scene(_)) {
        let why = match (theirs, stale) {
            (true, _) => "yours: the new version becomes current, and yours stays among its versions".to_string(),
            (false, Some(stale)) => stale,
            (false, None) => "drafted again, as asked".to_string(),
        };
        return Decided::Do(Action::Draft, why);
    }
    if line.slot.scene.as_ref().is_some_and(|scene| world.flag(scene, "final")) {
        return Decided::Pass("final".to_string());
    }
    if theirs {
        let why = match stale {
            Some(stale) => format!("{stale}; yours, so only you change it"),
            None => "yours".to_string(),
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
            return Err("no model is set up: storypnt config add NAME".to_string());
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
    fn outline_step(&mut self, world: &World, model: String, problems: &mut Vec<String>) -> Option<Step> {
        let Some(story) = world.story() else {
            problems.push("the story has no sheet of its own".to_string());
            return None;
        };
        if premise::ask(world).is_none() {
            problems
                .push("the story has no premise yet: write one on its sheet, at the top of the World view".to_string());
        }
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

    /// A reading of what `written` writes, by the model `providers.ini`
    /// gives for its job, to be estimated.
    fn reading(&self, written: &Step, action: Action) -> Step {
        let model = config::chosen(self.models, action.job())
            .map(|configured| configured.model.name.clone())
            .unwrap_or_else(|| written.model.clone());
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
            ..written.clone()
        }
    }

    /// The model for the scene at `at`: the one the scene names, else the
    /// first set up for scenes above a content level this one passes,
    /// else the run's. (GEN-016, D-035)
    fn scene_model(
        &self,
        world: &World,
        book: &Book,
        at: usize,
        line: &SceneLine,
        run_model: &str,
        problems: &mut Vec<String>,
    ) -> String {
        let named = line.slot.scene.as_ref().and_then(|scene| world.text(scene, "model"));
        if let Some(named) = named.map(str::trim).filter(|named| !named.is_empty()) {
            if self.model(named).is_some() {
                return named.to_string();
            }
            let title = line.slot.id().map_or("", |id| world.name(id));
            problems.push(format!(
                "the scene \"{title}\" names the model \"{named}\", which providers.ini has not got"
            ));
        }
        for configured in self.models {
            if let Some((key, band)) = &configured.above
                && book.content_limit(at, key).is_some_and(|limit| limit.level > *band)
            {
                return configured.model.name.clone();
            }
        }
        run_model.to_string()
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
        let text = brief.text();
        let (stable, _) = brief.parts();
        let current = match lines[at].version.as_ref() {
            Some(version) => self.story.version_text(&version.id)?.unwrap_or_default(),
            None => String::new(),
        };
        let target = book.target(at).map_or(0, |target| target.words.max(0) as u64);
        let target = if target == 0 { estimate::SCENE_WORDS } else { target };
        if step.action.reads() {
            return self.estimate_reading(book, &brief, target, &model, step);
        }
        let (chars, words) = match step.action {
            Action::Draft => (text.chars().count(), target),
            Action::Seam => (
                text.chars().count() + revise::opening(&current).chars().count() + revise::ASKED_CHARS,
                revise::SEAM_WORDS,
            ),
            Action::Revise => {
                let written = crate::prose::count_words(&current).max(0) as u64;
                let words = (written.max(target) as f64 * revise::REVISED_SHARE).ceil() as u64;
                (
                    text.chars().count() + current.chars().count() + revise::ASKED_CHARS,
                    words,
                )
            }
            Action::Keep | Action::Extract | Action::Check | Action::Outline => (0, 0),
        };
        step.brief_chars = text.chars().count();
        step.words = words;
        if step.action == Action::Keep {
            step.usage = Usage::default();
            step.cost = Some(0);
            step.saved = 0;
            return Ok(());
        }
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
        step.cost = price.map(|(prices, _)| step.usage.cost(&prices));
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
                problems.push(format!("{name}: no key: {variable} is not set in the environment"));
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

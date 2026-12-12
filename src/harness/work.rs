//! The worker: goes through a run's waiting steps in order, each against
//! the story as it stands when the step begins, and writes down how each
//! ended the moment it ends. A run cut short, whether stopped, killed or
//! left when its terminal closed, so picks up where it was. (GEN-001,
//! GEN-005, SAFE-004, MODEL-007)
//!
//! It runs on a thread of its own, with a story of its own open, and makes
//! each change as the model that wrote it. It tells the face what is
//! happening through `Report`s.
//!
//! A reading step sends a scene's prose to a model to read: what it
//! established goes to Review as a proposal, never into the story, and how
//! it stands against its limits and the records is kept in the step's
//! note, against the version read. (GEN-006, CHECK-008)

use std::path::Path;
use std::time::{Duration, Instant};

use super::estimate::{self, Cache};
use super::hold;
use super::inconsistencies;
use super::plan::{Action, Plan, Scope};
use super::premise;
use super::reading;
use super::revise;
use super::words::counted;
use crate::check;
use crate::compile::{Book, Brief};
use crate::config::{Configured, Job};
use crate::model::Id;
use crate::provider::batch::{self, Polled};
use crate::provider::{self, Answer, Ask, Ending, Model, Stop, Usage, prices};
use crate::tools::{AUTHOR, ModelUse, NewRun, RunBegan, StepEnd, StepRow, Story, VersionRow, Written};

/// How often, at most, the text of an answer is passed on as it arrives:
/// about 30 times a second, which is as often as a face redraws. (PERF-005)
pub(super) const TEXT_EVERY: Duration = Duration::from_millis(33);

/// The fewest tokens a call is allowed to write, so that a short scene is
/// not cut off by a tight estimate.
const FEWEST_OUT: u64 = 4_096;

/// The most a call may write when neither the author nor storypnt's table
/// knows the model's own limit.
const MOST_OUT: u64 = 32_000;

/// What the worker tells the face as it goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Report {
    /// A step begins.
    Step {
        n: i64,
        of: i64,
        title: String,
        model: String,
        action: Action,
        brief_chars: usize,
    },
    /// Text of the step's answer, as it arrives.
    Text(String),
    /// A step ended, `done`, `failed`, `stopped` or `skipped`: why, and what
    /// it spent in tokens and millionths of a dollar.
    Ended {
        n: i64,
        state: String,
        note: String,
        tokens: u64,
        cost: u64,
    },
    /// A vendor's batch holds steps of the run: sent, or asked after,
    /// with how many of its asks are answered. (MODEL-011)
    Batch {
        id: String,
        model: String,
        done: u64,
        of: u64,
    },
    /// The run ended: its state, why, and what it has spent in all.
    Done {
        state: String,
        note: String,
        tokens: u64,
        cost: u64,
    },
}

/// Keep a planned run, or reopen the one the plan resumes, and make a
/// state version of the story as it stands before any model touches it.
/// Gives back the run's number. (WORLD-010)
pub fn start(story: &mut Story, plan: &Plan) -> Result<i64, String> {
    if !plan.problems.is_empty() {
        return Err(plan.problems.join("; "));
    }
    if plan.steps.is_empty() {
        return Err(format!("there is nothing in {} to draft", plan.described));
    }
    let estimate = plan.cost().unwrap_or(0) as i64;
    let (limit_tokens, limit_cost) = (plan.limit_tokens as i64, plan.limit_cost as i64);
    let run = match plan.resumes {
        Some(run) => {
            story.reopen_run(run, limit_tokens, limit_cost, estimate)?;
            run
        }
        None => {
            let steps: Vec<(&str, &str, &str)> = plan
                .steps
                .iter()
                .map(|step| (step.action.name(), step.target.as_str(), step.model.as_str()))
                .collect();
            let scope = plan.scope.key();
            let run = story
                .start_run(&NewRun {
                    model: &plan.model,
                    model_id: &plan.model_id,
                    actor: "",
                    scope: &scope,
                    limit_tokens,
                    limit_cost,
                    estimate,
                    steps: &steps,
                })?
                .seq;
            // Steps to go in a vendor's batch, not sent yet. (MODEL-011)
            let batched: Vec<i64> = (1..)
                .zip(&plan.steps)
                .filter(|(_, step)| step.batched)
                .map(|(n, _)| n)
                .collect();
            story.set_step_batch(run, &batched, Some(""))?;
            run
        }
    };
    story.make_state_version(&format!("before run {run}"))?;
    // Where the story stood as the run first began, to know later what is
    // the run's own work and what came since. (GEN-005)
    if plan.resumes.is_none() {
        let targets: Vec<Id> = plan.steps.iter().map(|step| step.target.clone()).collect();
        story.mark_run_began(run, &targets)?;
    }
    Ok(run)
}

/// What the worker does while a vendor's batch is at work. (MODEL-011)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Batches {
    /// Wait for it, asking after it now and then, until it ends or the
    /// run is stopped: as a person's run does.
    Wait,
    /// Ask once, and if it is still at work, stop the run there, to be
    /// carried on later from the batch: as a tool's run does, which an
    /// agent waits on.
    Leave,
}

/// Work through run `run` of the story at `path`, calling the models set
/// up in `models`, until every step has ended or `stop` is pulled. `wait`
/// is how long one read from a vendor may wait (`provider::WAIT`).
pub fn work(
    path: &Path,
    run: i64,
    models: &[Configured],
    stop: &Stop,
    wait: Duration,
    report: &mut dyn FnMut(Report),
) -> Result<(), String> {
    work_with(path, run, models, (stop, wait, Batches::Wait), report)
}

/// `work`, saying what to do while a vendor's batch is at work.
pub fn work_with(
    path: &Path,
    run: i64,
    models: &[Configured],
    (stop, wait, batches): (&Stop, Duration, Batches),
    report: &mut dyn FnMut(Report),
) -> Result<(), String> {
    // Held until the worker ends, however it ends.
    let _held = hold::hold(path, run)?;
    let story = Story::open(path)?;
    let row = story.run_row(run)?.ok_or_else(|| format!("there is no run {run}"))?;
    if Scope::from_key(&row.scope) == Some(Scope::Talk) {
        return Err(format!("run {run} is a talk, and a talk is not carried on"));
    }
    let steps = story.run_steps(run)?;
    let began = match story.run_began(run)? {
        Some(began) => began,
        // A run kept before storypnt noted where runs begin: nothing is
        // taken to be its own work, or to have come since.
        None => RunBegan {
            proposal: i64::MAX,
            scenes: Vec::new(),
        },
    };
    let mut worker = Worker {
        history: story.model_use()?,
        story,
        run,
        actor: row.actor.clone(),
        scope: Scope::from_key(&row.scope),
        began,
        limit_hit: None,
        models,
        stop: stop.clone(),
        wait,
        tokens: (row.tokens_in + row.tokens_out).max(0) as u64,
        cost: row.cost.max(0) as u64,
        tokens_before: (row.tokens_in + row.tokens_out).max(0) as u64,
        cost_before: row.cost.max(0) as u64,
        limit_tokens: row.limit_tokens.max(0) as u64,
        limit_cost: row.limit_cost.max(0) as u64,
        cached: Vec::new(),
        failed: 0,
        ended: Vec::new(),
        unwritten: Vec::new(),
        tools: None,
        phase: Phase::Call,
        gathered: Vec::new(),
        answers: Vec::new(),
        committed: (0, 0),
    };
    let of = steps.len() as i64;
    // What goes in a vendor's batch first: none of it needs what the
    // steps after write. (MODEL-011)
    worker.cancel_left(path)?;
    let mut ended: Option<(&str, String)> = None;
    let mut steps = steps;
    if steps.iter().any(|step| step.state == "waiting" && step.batch.is_some()) {
        ended = worker.batches(&steps, of, batches, report)?;
        steps = worker.story.run_steps(run)?;
    }
    let one_by_one = steps
        .iter()
        .filter(|step| step.state == "waiting" && step.batch.is_none());
    for step in one_by_one.take_while(|_| ended.is_none()) {
        if stop.pulled() {
            // By the run's own limit, which an answer passed as it ended,
            // or by the author.
            let note = worker.limit_hit.take().unwrap_or_else(|| "you stopped it".to_string());
            ended = Some(("stopped", note));
            break;
        }
        match worker.step(step, of, report)? {
            Next::Go => {}
            Next::End(state, note) => {
                ended = Some((state, note));
                break;
            }
        }
    }
    let (state, mut note) = ended.unwrap_or_else(|| {
        let note = match worker.failed {
            0 => String::new(),
            1 => "1 step did not finish".to_string(),
            n => format!("{n} steps did not finish"),
        };
        ("done", note)
    });
    // A run through the whole book is a version of the book. (TEXT-008)
    if state == "done" && worker.scope == Some(Scope::Book) {
        let number = worker.story.make_draft(&format!("run {run}"))?;
        note = match note.is_empty() {
            true => format!("draft {number} made"),
            false => format!("{note}; draft {number} made"),
        };
    }
    worker.story.set_run_state(run, state, &note)?;
    report(Report::Done {
        state: state.to_string(),
        note,
        tokens: worker.tokens,
        cost: worker.cost,
    });
    Ok(())
}

/// How the worker makes a step's call. (MODEL-011)
enum Phase {
    /// Makes it, there and then.
    Call,
    /// Sets its ask aside, for a vendor's batch.
    Gather,
    /// Takes its answer from batch `0`'s answers.
    Answer(String),
}

/// An ask set aside for a batch: the step's, and the model it goes to.
struct Gathered {
    n: i64,
    model: Model,
    ask: Ask,
}

/// How a step's ask is known in its batch: Anthropic takes letters,
/// digits, `-` and `_`.
fn ask_id(n: i64) -> String {
    format!("step-{n}")
}

/// The longest wait between asking after a batch: a batch takes up to a
/// day, and most end within an hour.
const MOST_BETWEEN: Duration = Duration::from_secs(60);

/// After a step: go on to the next, or end the run.
enum Next {
    Go,
    End(&'static str, String),
}

struct Worker<'m> {
    story: Story,
    run: i64,
    /// Who started the run, kept on each version it writes. (13.7)
    actor: String,
    scope: Option<Scope>,
    /// Where the story stood when the run first began. A version or a
    /// proposal newer than that is the run's own work, or came while it
    /// ran. (GEN-005)
    began: RunBegan,
    /// The limit an answer passed as it ended: the run stops once that
    /// step is kept, as the answer is whole and paid for.
    limit_hit: Option<String>,
    models: &'m [Configured],
    history: Vec<ModelUse>,
    stop: Stop,
    wait: Duration,
    /// What the run has spent in all, and what it had spent when this
    /// pass began: the limits hold for this pass.
    tokens: u64,
    cost: u64,
    tokens_before: u64,
    cost_before: u64,
    limit_tokens: u64,
    limit_cost: u64,
    /// The models that have been sent the shared part of a job's request
    /// in this pass, so the vendor has it cached: model and job.
    cached: Vec<String>,
    failed: usize,
    /// How each step of this pass ended, by its number.
    ended: Vec<(i64, String)>,
    /// The scenes whose writing in this pass did not end done, and how it
    /// ended: there is nothing new of theirs to read.
    unwritten: Vec<(Id, String)>,
    /// What an agent program did with tools of its own in the call just
    /// made, told in the step's note however the step ends. (GEN-009)
    tools: Option<String>,
    /// Whether calls are made now, set aside for a batch, or answered
    /// from one; the asks set aside, and the answers a batch sent back.
    /// (MODEL-011)
    phase: Phase,
    gathered: Vec<Gathered>,
    answers: Vec<(String, Answer)>,
    /// What the asks set aside are expected to take, in tokens and
    /// millionths of a dollar, held against the limits as if spent.
    committed: (u64, u64),
}

/// One call a step makes.
struct Call {
    title: String,
    model: Model,
    /// What the call shares with the others of its job, sent first for
    /// the vendor's cache, and its own part.
    stable: String,
    varying: String,
    /// The words it is expected to write.
    words: u64,
    job: Job,
    begun: Report,
    /// Whether the answer's text goes to the face as it comes: prose does,
    /// a reading's JSON does not.
    stream: bool,
}

/// What came of a call.
enum Called {
    /// It finished: its answer, and what it used and cost.
    Answer { text: String, usage: Usage, cost: u64 },
    /// The step has ended already, and the run goes on or ends so.
    Ended(Next),
}

/// A step that reads a scene's prose, with what it reads.
struct Read {
    n: i64,
    of: i64,
    action: Action,
    model: Model,
    target: Id,
    at: usize,
    title: String,
    brief: Brief,
    /// The scene's current version and its text, if it has prose.
    current: Option<(VersionRow, String)>,
}

impl Worker<'_> {
    /// Record how step `n` ended, and tell the face.
    fn end(
        &mut self,
        n: i64,
        state: &str,
        note: &str,
        (usage, cost): (Usage, u64),
        version: Option<&Id>,
        report: &mut dyn FnMut(Report),
    ) -> Result<(), String> {
        let told;
        let note = match self.tools.take() {
            Some(tools) => {
                told = format!("{note}; {tools}");
                told.as_str()
            }
            None => note,
        };
        self.story.end_step(
            self.run,
            n,
            &StepEnd {
                state,
                tokens_in: usage.input as i64,
                tokens_out: usage.output as i64,
                cost: cost as i64,
                version: version.map(Id::as_str),
                note,
            },
        )?;
        self.tokens += usage.input + usage.output;
        self.cost += cost;
        if state == "failed" {
            self.failed += 1;
        }
        self.ended.push((n, state.to_string()));
        report(Report::Ended {
            n,
            state: state.to_string(),
            note: note.to_string(),
            tokens: usage.input + usage.output,
            cost,
        });
        Ok(())
    }

    fn step(&mut self, step: &StepRow, of: i64, report: &mut dyn FnMut(Report)) -> Result<Next, String> {
        let nothing = Usage::default();
        let Some(configured) = self.models.iter().find(|model| model.model.name == step.model) else {
            let note = format!("the model \"{}\" is no longer set up in providers.ini", step.model);
            self.end(step.n, "failed", &note, (nothing, 0), None, report)?;
            return Ok(Next::End("failed", note));
        };
        let model = configured.model.clone();
        let target = Id::new(&step.scene);
        let world = self.story.world()?;
        if step.job == Action::Outline.name() {
            return self.outline(step, of, model, &world, report);
        }
        if step.job == Action::Inconsistencies.name() {
            return self.inconsistencies(step, of, model, &world, report);
        }
        let book = Book::new(&world);
        let Some(at) = book.position(&target) else {
            self.end(step.n, "skipped", "no longer in the book", (nothing, 0), None, report)?;
            return Ok(Next::Go);
        };
        let title = world.name(&target).to_string();
        let current = self.story.prose(&target)?;
        let before = match at.checked_sub(1).and_then(|before| book.scenes()[before].id()) {
            Some(id) => self.story.prose(id)?.map(|(_, text)| text),
            None => None,
        };
        let Some(brief) = book.brief(at, before.as_deref()) else {
            self.end(step.n, "skipped", "no longer in the book", (nothing, 0), None, report)?;
            return Ok(Next::Go);
        };
        let mut action = Action::from_name(&step.job).unwrap_or(Action::Draft);
        if action.reads() {
            let read = Read {
                n: step.n,
                of,
                action,
                model,
                target,
                at,
                title,
                brief,
                current,
            };
            return self.read(read, &book, report);
        }
        if current.is_none() && action != Action::Draft {
            // Its prose has gone since the run was planned: there is
            // nothing to revise, only a scene to write.
            action = Action::Draft;
        }
        let next = self.write(
            step,
            of,
            action,
            model,
            (&target, at, &title),
            (&book, brief),
            current,
            report,
        )?;
        if let Some((_, state)) = self.ended.iter().rev().find(|(n, _)| *n == step.n)
            && state != "done"
        {
            self.unwritten.push((target, state.clone()));
        }
        Ok(next)
    }

    /// A step that writes the scene's prose, or keeps it as it is.
    #[allow(clippy::too_many_arguments)]
    fn write(
        &mut self,
        step: &StepRow,
        of: i64,
        action: Action,
        model: Model,
        (target, at, title): (&Id, usize, &str),
        (book, brief): (&Book, Brief),
        current: Option<(VersionRow, String)>,
        report: &mut dyn FnMut(Report),
    ) -> Result<Next, String> {
        let nothing = Usage::default();
        let target = target.clone();
        let title = title.to_string();
        let begun = |brief_chars: usize| Report::Step {
            n: step.n,
            of,
            title: title.clone(),
            model: step.model.clone(),
            action,
            brief_chars,
        };
        let briefed = brief.text().chars().count();

        let scene = book.scenes()[at].scene.as_ref();
        let version = current.as_ref().map(|(version, _)| version);
        if let Some(note) = self.left_alone(book.world(), (&target, scene), action, version)? {
            report(begun(briefed));
            self.end(step.n, "skipped", &note, (nothing, 0), None, report)?;
            return Ok(Next::Go);
        }
        if action == Action::Keep {
            report(begun(briefed));
            let kept = self.story.keep_as_built(&target)?;
            let note = "kept as it is, as built from the story as it stands";
            self.end(
                step.n,
                "done",
                note,
                (nothing, 0),
                kept.as_ref().map(|row| &row.id),
                report,
            )?;
            return Ok(Next::Go);
        }
        // Written by this run already, before storypnt was stopped short of
        // keeping the step's end: a version by this run's model, from the
        // brief as it stands, made since the run began, that no step keeps.
        // What it spent is the version's. (GEN-005)
        let signature = model.signature();
        if let Some((version, _)) = &current
            && version.writer == "model"
            && version.name == signature
            && self.made_since(&target, version)
            && version.fingerprint == brief.fingerprint()
            && self.story.run_of_version(&version.id)?.is_none()
        {
            report(begun(briefed));
            let note = "written before storypnt was stopped";
            let spent = Usage {
                input: version.tokens_in.max(0) as u64,
                output: version.tokens_out.max(0) as u64,
                ..nothing
            };
            let cost = version.cost.max(0) as u64;
            self.end(step.n, "done", note, (spent, cost), Some(&version.id), report)?;
            return Ok(Next::Go);
        }

        let current_text = current.as_ref().map(|(_, text)| text.clone()).unwrap_or_default();
        let kept = match (&current, action) {
            (Some((version, _)), Action::Revise) => self.story.version_brief(&version.id)?.unwrap_or_default(),
            _ => String::new(),
        };
        let target_words = book.target(at).map_or(0, |target| target.words.max(0) as u64);
        let target_words = if target_words == 0 {
            estimate::SCENE_WORDS
        } else {
            target_words
        };
        let (stable, varying, words) = revise::writing(action, &brief, &current_text, &kept, target_words);
        let call = Call {
            title: title.clone(),
            model: model.clone(),
            begun: begun(stable.chars().count() + varying.chars().count()),
            stable,
            varying,
            words,
            job: Job::Draft,
            stream: true,
        };
        let (answer, usage, cost) = match self.call(step.n, call, report)? {
            Called::Answer { text, usage, cost } => (text, usage, cost),
            Called::Ended(next) => return Ok(next),
        };

        let (text, changed) = match action {
            Action::Seam | Action::Revise => match revise::apply(&current_text, &answer) {
                Ok(revised) => (revised.text, Some(revised.changes)),
                Err(why) => {
                    let note = format!("{why}: not kept");
                    self.end(step.n, "failed", &note, (usage, cost), None, report)?;
                    return Ok(Next::Go);
                }
            },
            Action::Draft
            | Action::Keep
            | Action::Extract
            | Action::Check
            | Action::Outline
            | Action::Inconsistencies => (cleaned(&answer), None),
        };
        if text.trim().is_empty() {
            self.end(
                step.n,
                "failed",
                "the model sent back no text",
                (usage, cost),
                None,
                report,
            )?;
            return Ok(Next::Go);
        }
        // The author may have changed the scene while the model wrote: then
        // what the model wrote is kept beside theirs, not over it.
        let now_current = self.story.prose(&target)?.map(|(version, _)| version.id);
        let meanwhile = now_current != current.as_ref().map(|(version, _)| version.id.clone());
        // A draft to compare is kept beside, whatever the scene holds: the
        // author chooses among them. (MODEL-012)
        let comparing = matches!(self.scope, Some(Scope::Compare(_)));
        let (brief_text, fingerprint) = (brief.text(), brief.fingerprint());
        let written = Written {
            signature: &signature,
            model: &model.id,
            profile: &model.name,
            actor: &self.actor,
            brief: &brief_text,
            fingerprint: &fingerprint,
            tokens_in: usage.input as i64,
            tokens_out: usage.output as i64,
            cost: cost as i64,
        };
        self.story.act_as(&signature);
        let saved = match meanwhile || comparing {
            true => self.story.save_model_prose_aside(&target, &text, &written),
            false => self.story.save_model_prose(&target, &text, &written),
        };
        // Prose that comes back as it was, as from a revision that finds
        // nothing to change, stands for the brief as it is now: kept so, the
        // scene is no longer stale, and the same revision is not sent and
        // paid for again. (D-031)
        let kept = match saved {
            Ok(None) if !meanwhile && !comparing => self.story.keep_as_built(&target),
            _ => Ok(None),
        };
        self.story.act_as(AUTHOR);
        let saved = saved?;
        let kept = kept?;

        let world = self.story.world()?;
        let findings = check::scene(&world, at, Some(&text))
            .iter()
            .filter(|finding| !finding.check.of_the_plan())
            .count();
        let mut note = match changed {
            Some(0) => "nothing needed to change".to_string(),
            Some(1) => "1 passage changed".to_string(),
            Some(n) => format!("{n} passages changed"),
            None => format!("{} words", counted(crate::prose::count_words(&text).max(0) as u64)),
        };
        match findings {
            0 => {}
            1 => note.push_str("; 1 finding"),
            n => note.push_str(&format!("; {n} findings")),
        }
        if comparing && let Some(version) = &saved {
            note.push_str(&format!("; kept beside as version {}", version.number));
        } else if meanwhile {
            note.push_str("; kept beside the version you made while it was written");
        }
        if saved.is_none() {
            note.push_str("; the same as the version it had");
        }
        self.end(
            step.n,
            "done",
            &note,
            (usage, cost),
            saved.as_ref().or(kept.as_ref()).map(|row| &row.id),
            report,
        )?;
        Ok(Next::Go)
    }

    /// Why the run now leaves a scene it was to write, if it does: the
    /// author has made it final, or written it, since; or another run has
    /// written it since this one began. A scene the author named is
    /// written whatever it held when they asked. (SAFE-002, GEN-005)
    fn left_alone(
        &self,
        world: &crate::world::World,
        (target, scene): (&Id, Option<&Id>),
        action: Action,
        current: Option<&VersionRow>,
    ) -> Result<Option<String>, String> {
        let named = matches!(self.scope, Some(Scope::Scene(_) | Scope::Compare(_)));
        if action == Action::Keep {
            return Ok(None);
        }
        if !named && scene.is_some_and(|scene| world.flag(scene, "final")) {
            return Ok(Some("you have marked it final, so the run leaves it alone".to_string()));
        }
        let Some(version) = current else {
            return Ok(None);
        };
        let since = self.made_since(target, version);
        if version.writer != "model" && (since || !named) {
            let note = "you have written it since the run was planned, so the run leaves it alone";
            return Ok(Some(note.to_string()));
        }
        if since
            && let Some(other) = self.story.run_of_version(&version.id)?
            && other != self.run
        {
            return Ok(Some(format!(
                "run {other} has written it since this run began, so this run leaves it alone"
            )));
        }
        Ok(None)
    }

    /// Whether `current`, the version of `target`'s prose current now, was
    /// made since the run began: by the run, or by someone else meanwhile.
    fn made_since(&self, target: &Id, current: &VersionRow) -> bool {
        self.began
            .scenes
            .iter()
            .find(|(scene, _)| scene == target.as_str())
            .is_some_and(|(_, then)| then.as_deref() != Some(current.id.as_str()))
    }

    /// Whether `who` has offered changes about `about` in Review since the
    /// run began: a reading kept before storypnt was stopped short of
    /// keeping its step's end. (GEN-005)
    fn offered_already(&self, who: &str, about: &str) -> Result<bool, String> {
        self.story.offered_since(self.began.proposal, who, about)
    }

    /// A step that reads the scene's prose: for what it established, which
    /// is offered in Review, or against its limits and the records, which
    /// the step's note keeps beside the version read. (GEN-006, CHECK-008)
    fn read(&mut self, read: Read, book: &Book, report: &mut dyn FnMut(Report)) -> Result<Next, String> {
        let nothing = Usage::default();
        let Read {
            n,
            of,
            action,
            model,
            target,
            at,
            title,
            brief,
            current,
        } = read;
        let begun = |brief_chars: usize| Report::Step {
            n,
            of,
            title: title.clone(),
            model: model.name.clone(),
            action,
            brief_chars,
        };
        // A reading follows its writing. One whose writing failed fails
        // with it, so that carrying on the run tries both again; one whose
        // writing the run passed over is passed over too.
        let writing = self
            .unwritten
            .iter()
            .find(|(id, _)| *id == target)
            .map(|(_, state)| state.as_str());
        let passed_over = match (writing, &current) {
            (Some("skipped"), _) => Some(("skipped", "the run leaves this scene alone")),
            (Some(_), _) => Some(("failed", "its writing in this run did not finish")),
            (None, None) => Some(("skipped", "it has no prose to read")),
            (None, Some(_)) => None,
        };
        let Some((version, prose)) = current.filter(|_| passed_over.is_none()) else {
            report(begun(0));
            let (state, note) = passed_over.unwrap_or_default();
            self.end(n, state, note, (nothing, 0), None, report)?;
            return Ok(Next::Go);
        };
        let (who, about) = (format!("{}, from the drafts", model.name), format!("in \"{title}\""));
        if action == Action::Extract && self.offered_already(&who, &about)? {
            report(begun(0));
            let note = "offered in Review before storypnt was stopped";
            self.end(n, "done", note, (nothing, 0), Some(&version.id), report)?;
            return Ok(Next::Go);
        }
        let world = book.world();
        let (ask, words) = match action {
            Action::Extract => (reading::extract_ask(world, &brief, &prose), reading::EXTRACT_WORDS),
            _ => (reading::check_ask(world, &brief, &prose), reading::CHECK_WORDS),
        };
        let call = Call {
            title: title.clone(),
            model: model.clone(),
            begun: begun(ask.stable.chars().count() + ask.varying.chars().count()),
            stable: ask.stable,
            varying: ask.varying,
            words,
            job: action.job(),
            stream: false,
        };
        let (answer, usage, cost) = match self.call(n, call, report)? {
            Called::Answer { text, usage, cost } => (text, usage, cost),
            Called::Ended(next) => return Ok(next),
        };
        let noted = match action {
            Action::Extract => self.offer((&who, &model), (&about, Some(&target)), &answer),
            _ => reading::reading(&answer).map(|read| reading::reported(book, at, &read)),
        };
        match noted {
            Ok(note) => self.end(n, "done", &note, (usage, cost), Some(&version.id), report)?,
            Err(why) => {
                let note = format!("{why}: not kept");
                self.end(n, "failed", &note, (usage, cost), None, report)?;
            }
        }
        Ok(Next::Go)
    }

    /// The step of a premise run: ask for a starting state, and offer it
    /// in Review as one proposal. (GEN-011)
    fn outline(
        &mut self,
        step: &StepRow,
        of: i64,
        model: Model,
        world: &crate::world::World,
        report: &mut dyn FnMut(Report),
    ) -> Result<Next, String> {
        let nothing = Usage::default();
        let title = world
            .story()
            .map(|story| world.name(&story.id).to_string())
            .unwrap_or_default();
        let Some(ask) = premise::ask(world) else {
            let note = "the story has no premise to start from";
            self.end(step.n, "failed", note, (nothing, 0), None, report)?;
            return Ok(Next::Go);
        };
        let begun = Report::Step {
            n: step.n,
            of,
            title: title.clone(),
            model: model.name.clone(),
            action: Action::Outline,
            brief_chars: ask.stable.chars().count() + ask.varying.chars().count(),
        };
        let who = format!("{}, from the premise", model.name);
        if self.offered_already(&who, "from the premise")? {
            report(begun);
            let note = "offered in Review before storypnt was stopped";
            self.end(step.n, "done", note, (nothing, 0), None, report)?;
            return Ok(Next::Go);
        }
        let call = Call {
            title,
            model: model.clone(),
            stable: ask.stable,
            varying: ask.varying,
            words: premise::OUTLINE_WORDS,
            job: Job::Draft,
            begun,
            stream: false,
        };
        let (answer, usage, cost) = match self.call(step.n, call, report)? {
            Called::Answer { text, usage, cost } => (text, usage, cost),
            Called::Ended(next) => return Ok(next),
        };
        match self.offer((&who, &model), ("from the premise", None), &answer) {
            Ok(note) => self.end(step.n, "done", &note, (usage, cost), None, report)?,
            Err(why) => {
                let note = format!("{why}: not kept");
                self.end(step.n, "failed", &note, (usage, cost), None, report)?;
            }
        }
        Ok(Next::Go)
    }

    /// The step of a run that reads the whole book for where it
    /// contradicts itself: what it finds is kept as a step of this run for
    /// each scene it names, against that scene's current prose, so the
    /// checks show it beside their own findings. (CHECK-012)
    fn inconsistencies(
        &mut self,
        step: &StepRow,
        of: i64,
        model: Model,
        world: &crate::world::World,
        report: &mut dyn FnMut(Report),
    ) -> Result<Next, String> {
        let nothing = Usage::default();
        let title = world
            .story()
            .map(|story| world.name(&story.id).to_string())
            .unwrap_or_default();
        let written = self.story.written()?;
        let ask = match inconsistencies::ask(world, &title, &written) {
            Ok(Some(ask)) => ask,
            Ok(None) => {
                self.end(
                    step.n,
                    "failed",
                    "no scene has prose yet to read",
                    (nothing, 0),
                    None,
                    report,
                )?;
                return Ok(Next::Go);
            }
            Err(why) => {
                self.end(step.n, "failed", &why, (nothing, 0), None, report)?;
                return Ok(Next::Go);
            }
        };
        let begun = Report::Step {
            n: step.n,
            of,
            title: title.clone(),
            model: model.name.clone(),
            action: Action::Inconsistencies,
            brief_chars: ask.stable.chars().count() + ask.varying.chars().count(),
        };
        let call = Call {
            title,
            model: model.clone(),
            stable: ask.stable,
            varying: ask.varying,
            words: inconsistencies::FIND_WORDS,
            job: Job::Check,
            begun,
            stream: false,
        };
        let (answer, usage, cost) = match self.call(step.n, call, report)? {
            Called::Answer { text, usage, cost } => (text, usage, cost),
            Called::Ended(next) => return Ok(next),
        };
        let found = reading::object_in(&answer).and_then(|answer| inconsistencies::found(world, &answer));
        match found {
            Ok(found) => {
                let note = inconsistencies::summed(&found);
                self.story
                    .keep_found(Some(self.run), (&model.name, ""), &found, &note)?;
                self.end(step.n, "done", &note, (usage, cost), None, report)?;
            }
            Err(why) => {
                let note = format!("{why}: not kept");
                self.end(step.n, "failed", &note, (usage, cost), None, report)?;
            }
        }
        Ok(Next::Go)
    }

    /// Offer in Review the changes a model's answer asks for, as one
    /// proposal from `who`, its label headed by `about`. A change the story
    /// will not take is left out and the rest offered without it. Gives
    /// back the step's note: a line to sum it up, then a line for each
    /// change left out.
    fn offer(
        &mut self,
        (who, model): (&str, &Model),
        (about, scene): (&str, Option<&Id>),
        answer: &str,
    ) -> Result<String, String> {
        // Who started the run, the model as its vendor names it, and the
        // profile it came through, kept apart; and the scene it read.
        // (AGENT-020, 13.12)
        let by = crate::store::By {
            actor: self.actor.clone(),
            model: model.id.clone(),
            profile: model.name.clone(),
            scene: scene.map_or_else(String::new, |scene| scene.as_str().to_string()),
        };
        let mut asked = reading::changes(answer)?;
        let mut left_out: Vec<String> = Vec::new();
        let offered = loop {
            if asked.is_empty() {
                break 0;
            }
            match self.story.propose_about((who, &by), Some(about), &asked) {
                Ok(proposed) => break proposed.lines.len(),
                Err(error) if error.starts_with("nothing would change") => break 0,
                Err(error) => {
                    // The change it names goes, and only it: each time
                    // round there is one change fewer, so this ends.
                    let Some(at) = reading::failing_change(&error).filter(|at| *at <= asked.len()) else {
                        return Err(error);
                    };
                    let why = error.split_once(": ").map_or(error.as_str(), |(_, why)| why);
                    left_out.push(why.to_string());
                    asked = reading::without(&asked, at - 1);
                }
            }
        };
        let mut note = match offered {
            0 => "nothing new to offer".to_string(),
            1 => "1 change offered in Review".to_string(),
            n => format!("{n} changes offered in Review"),
        };
        match left_out.len() {
            0 => {}
            1 => note.push_str("; 1 left out"),
            n => note.push_str(&format!("; {n} left out")),
        }
        for why in left_out {
            note.push_str(&format!("\n- left out: {why}"));
        }
        Ok(note)
    }

    /// Send one call for step `n` and wait for its answer, within the run's
    /// limits before it is sent and as the answer comes. A call that ends
    /// any way but finished ends its step here. (SAFE-004, MODEL-007)
    fn call(&mut self, n: i64, call: Call, report: &mut dyn FnMut(Report)) -> Result<Called, String> {
        let nothing = Usage::default();
        let (title, model, words, stream) = (call.title.as_str(), &call.model, call.words, call.stream);
        let (stable, varying) = (call.stable.clone(), call.varying.clone());
        // The limits, before anything is sent. (SAFE-004)
        let ratios = estimate::ratios(model, &self.history);
        let cached = format!("{} {}", model.name, call.job.name());
        let cache = if self.cached.contains(&cached) {
            Cache::Reads
        } else {
            Cache::Writes
        };
        let chars = stable.chars().count() + varying.chars().count();
        let planned = estimate::usage(ratios, chars, stable.chars().count(), cache, words);
        let prices = model.price().map(|(prices, _)| prices);
        // A batch's asks are charged at its rate, and those set aside
        // already count as spent. (MODEL-011)
        let batched = !matches!(self.phase, Phase::Call);
        let rate = |cost: u64| if batched { batch::at_rate(cost) } else { cost };
        let spent_tokens = self.tokens - self.tokens_before + self.committed.0;
        let spent_cost = self.cost - self.cost_before + self.committed.1;
        let over_tokens = self.limit_tokens > 0 && spent_tokens + planned.input + planned.output > self.limit_tokens;
        let over_cost = prices
            .is_some_and(|prices| self.limit_cost > 0 && spent_cost + rate(planned.cost(&prices)) > self.limit_cost);
        if matches!(self.phase, Phase::Gather) && (over_tokens || over_cost) {
            // Not set aside: it waits, to be asked on its own after the
            // batch, when the limits stop the run at it if they still do.
            self.story.set_step_batch(self.run, &[n], None)?;
            return Ok(Called::Ended(Next::Go));
        }
        if over_tokens {
            let note = format!(
                "\"{title}\" would go over the budget: it is expected to take {} tokens, and {} of the {} are left",
                counted(planned.input + planned.output),
                counted(self.limit_tokens.saturating_sub(spent_tokens)),
                counted(self.limit_tokens)
            );
            return Ok(Called::Ended(Next::End("stopped", note)));
        }
        if let Some(prices) = prices
            && over_cost
        {
            let note = format!(
                "\"{title}\" would go over the budget: it is expected to cost {}, and {} of the {} is left",
                prices::money(rate(planned.cost(&prices))),
                prices::money(self.limit_cost.saturating_sub(spent_cost)),
                prices::money(self.limit_cost)
            );
            return Ok(Called::Ended(Next::End("stopped", note)));
        }
        let most = model.most_output().unwrap_or(MOST_OUT);
        // Never more than the limits leave room for: then a vendor that
        // counts only at the end, as one that thinks first may, cannot write
        // past either of them. (SAFE-004)
        let room = match self.limit_tokens {
            0 => u64::MAX,
            limit => limit.saturating_sub(spent_tokens + planned.input),
        };
        let paid_room = match prices {
            Some(prices) if self.limit_cost > 0 && prices.output > 0 => {
                let sending = Usage { output: 0, ..planned }.cost(&prices);
                let left = self.limit_cost.saturating_sub(spent_cost + sending);
                // A token written costs a millionth of the output price.
                u64::try_from(u128::from(left) * 1_000_000 / u128::from(prices.output)).unwrap_or(u64::MAX)
            }
            _ => u64::MAX,
        };
        let max_output = (planned.output * 2).max(FEWEST_OUT).min(most).min(room).min(paid_room);

        if matches!(self.phase, Phase::Gather) {
            self.committed.0 += planned.input + planned.output;
            self.committed.1 += prices.map_or(0, |prices| rate(planned.cost(&prices)));
            self.cached.push(cached);
            self.gathered.push(Gathered {
                n,
                model: model.clone(),
                ask: Ask {
                    stable,
                    varying,
                    max_output,
                },
            });
            return Ok(Called::Ended(Next::Go));
        }
        report(call.begun);
        if let Phase::Answer(id) = &self.phase {
            return self.answered(n, id.clone(), (model, max_output), (&planned, ratios), report);
        }
        // The key is borrowed for this call only. (SAFE-006)
        let key = match model.key.borrow() {
            Ok(key) => key,
            Err(message) => {
                // With no key, the way that works without one. (MODEL-002)
                let message = match model.wire.by_subscription() {
                    Some(instead) => {
                        format!("{message}; {instead}, as api = agent (see Subscriptions in docs/models.md)")
                    }
                    None => message,
                };
                self.end(n, "failed", &message, (nothing, 0), None, report)?;
                return Ok(Called::Ended(Next::End("failed", message)));
            }
        };
        let ask = Ask {
            stable,
            varying,
            max_output,
        };
        let stop = self.stop.clone();
        let (limit_tokens, limit_cost) = (self.limit_tokens, self.limit_cost);
        let mut pending = String::new();
        let mut passed_on = Instant::now();
        let mut chars_written = 0usize;
        let mut limit_reached: Option<String> = None;
        let answer = provider::call(model, key.as_ref(), &ask, &stop, self.wait, &mut |text, usage| {
            pending.push_str(text);
            chars_written += text.chars().count();
            if stream && passed_on.elapsed() >= TEXT_EVERY {
                report(Report::Text(std::mem::take(&mut pending)));
                passed_on = Instant::now();
            }
            // The limits again as the answer runs, from what the vendor has
            // counted so far or, where it counts only at the end, from the
            // words that have come. (SAFE-004)
            let running = Usage {
                input: usage.input.max(planned.input),
                output: usage.output.max(estimate::counted(ratios, chars_written as u64 / 6)),
                cache_read: usage.cache_read,
                cache_write: usage.cache_write,
            };
            let over_tokens = limit_tokens > 0 && spent_tokens + running.input + running.output > limit_tokens;
            let over_cost =
                limit_cost > 0 && prices.is_some_and(|prices| spent_cost + running.cost(&prices) > limit_cost);
            if limit_reached.is_none() && (over_tokens || over_cost) {
                limit_reached = Some(match over_tokens {
                    true => format!("reached the budget of {} tokens", counted(limit_tokens)),
                    false => format!("reached the budget of {}", prices::money(limit_cost)),
                });
                stop.pull();
            }
        });
        if stream && !pending.is_empty() {
            report(Report::Text(pending));
        }
        self.cached.push(cached);
        if !answer.tools.is_empty() {
            self.tools = Some(format!("the program's own tools: {}", answer.tools.join("; ")));
        }
        if limit_reached.is_some() {
            self.limit_hit = limit_reached.clone();
        }
        let usage = used(&answer, &planned, estimate::counted(ratios, chars_written as u64 / 6));
        let cost = prices.map_or(0, |prices| usage.cost(&prices));

        match answer.ending {
            Ending::Finished => {}
            Ending::CutOff => {
                let note = format!(
                    "cut off at {} tokens, the most it was allowed: not kept",
                    counted(max_output)
                );
                self.end(n, "failed", &note, (usage, cost), None, report)?;
                return Ok(Called::Ended(Next::Go));
            }
            Ending::Refused(why) => {
                let note = format!("refused: {why}");
                self.end(n, "failed", &note, (usage, cost), None, report)?;
                return Ok(Called::Ended(Next::Go));
            }
            Ending::Stopped => {
                let note = limit_reached.unwrap_or_else(|| "you stopped it".to_string());
                self.end(n, "stopped", &note, (usage, cost), None, report)?;
                return Ok(Called::Ended(Next::End("stopped", note)));
            }
            Ending::Failed(failure) => {
                let mut note = failure.message;
                if failure.before_answer {
                    note.push_str(
                        "; the vendor may have done the work all the same, so storypnt does not ask again without you",
                    );
                }
                self.end(n, "failed", &note, (usage, cost), None, report)?;
                return Ok(Called::Ended(Next::End("failed", note)));
            }
        }

        Ok(Called::Answer {
            text: answer.text,
            usage,
            cost,
        })
    }
}

impl Worker<'_> {
    /// Step `n`'s answer, as batch `id` sent it back: kept as a call's
    /// would be, at the batch's rate. An ask the batch did not do fails by
    /// itself, and the run goes on. (MODEL-011)
    fn answered(
        &mut self,
        n: i64,
        id: String,
        (model, max_output): (&Model, u64),
        (planned, ratios): (&Usage, estimate::Ratios),
        report: &mut dyn FnMut(Report),
    ) -> Result<Called, String> {
        let at = self.answers.iter().position(|(ask, _)| *ask == ask_id(n));
        let answer = match at {
            Some(at) => self.answers.remove(at).1,
            None => batch::not_done(&format!("batch {id} sent back no answer for it")),
        };
        let came = estimate::counted(ratios, answer.text.chars().count() as u64 / 6);
        let usage = match answer.ending {
            // An ask the vendor did not do is not charged for.
            Ending::Failed(_) | Ending::Stopped => answer.usage,
            _ => used(&answer, planned, came),
        };
        let cost = model
            .price()
            .map_or(0, |(prices, _)| batch::at_rate(usage.cost(&prices)));
        let note = match answer.ending {
            Ending::Finished => {
                return Ok(Called::Answer {
                    text: answer.text,
                    usage,
                    cost,
                });
            }
            Ending::CutOff => format!(
                "cut off at {} tokens, the most it was allowed: not kept",
                counted(max_output)
            ),
            Ending::Refused(why) => format!("refused: {why}"),
            Ending::Stopped => format!("batch {id} was cancelled before it was done"),
            Ending::Failed(failure) => format!("in batch {id}, {}", failure.message),
        };
        self.end(n, "failed", &note, (usage, cost), None, report)?;
        Ok(Called::Ended(Next::Go))
    }

    /// Send the steps set to go in a batch, one batch to each model, wait
    /// for each batch the run has at a vendor, and keep its answers as the
    /// steps' own. `Some` if the run ends here: stopped while a batch is
    /// at work, which the run carries on from, or failed. (MODEL-011)
    fn batches(
        &mut self,
        steps: &[StepRow],
        of: i64,
        batches: Batches,
        report: &mut dyn FnMut(Report),
    ) -> Result<Option<(&'static str, String)>, String> {
        let unsent: Vec<&StepRow> = steps
            .iter()
            .filter(|step| step.state == "waiting" && step.batch.as_deref() == Some(""))
            .collect();
        if !unsent.is_empty() {
            self.phase = Phase::Gather;
            for step in unsent {
                if let Next::End(state, note) = self.step(step, of, report)? {
                    self.phase = Phase::Call;
                    return Ok(Some((state, note)));
                }
            }
            self.phase = Phase::Call;
            self.committed = (0, 0);
            let mut gathered = std::mem::take(&mut self.gathered);
            while let Some(first) = gathered.first() {
                let model = first.model.clone();
                let (these, rest): (Vec<Gathered>, Vec<Gathered>) =
                    gathered.into_iter().partition(|ask| ask.model.name == model.name);
                gathered = rest;
                let ns: Vec<i64> = these.iter().map(|ask| ask.n).collect();
                let items: Vec<batch::Item> = these
                    .into_iter()
                    .map(|ask| batch::Item {
                        id: ask_id(ask.n),
                        ask: ask.ask,
                    })
                    .collect();
                let key = match model.key.borrow() {
                    Ok(key) => key,
                    Err(message) => return Ok(Some(("failed", message))),
                };
                match batch::submit(&model, key.as_ref(), &items, self.wait) {
                    Ok(id) => {
                        self.story.set_step_batch(self.run, &ns, Some(&id))?;
                        report(Report::Batch {
                            id,
                            model: model.name.clone(),
                            done: 0,
                            of: ns.len() as u64,
                        });
                    }
                    // Nothing went, so nothing is charged: the steps stay
                    // set to go, and carrying the run on sends them.
                    Err(message) => return Ok(Some(("failed", format!("the batch could not be sent: {message}")))),
                }
            }
        }

        let steps = self.story.run_steps(self.run)?;
        let mut sent: Vec<(String, String)> = Vec::new();
        for step in steps.iter().filter(|step| step.state == "waiting") {
            if let Some(id) = step.batch.as_ref().filter(|id| !id.is_empty())
                && !sent.iter().any(|(known, _)| known == id)
            {
                sent.push((id.clone(), step.model.clone()));
            }
        }
        for (id, name) in sent {
            let Some(configured) = self.models.iter().find(|configured| configured.model.name == name) else {
                let note = format!("the model \"{name}\" of batch {id} is no longer set up in providers.ini");
                return Ok(Some(("failed", note)));
            };
            let model = configured.model.clone();
            let answers = match self.wait_for(&model, &id, batches, report)? {
                Ok(answers) => answers,
                Err(ended) => return Ok(Some(ended)),
            };
            self.answers = answers;
            self.phase = Phase::Answer(id.clone());
            let these = steps
                .iter()
                .filter(|step| step.state == "waiting" && step.batch.as_deref() == Some(id.as_str()));
            for step in these {
                if let Next::End(state, note) = self.step(step, of, report)? {
                    self.phase = Phase::Call;
                    return Ok(Some((state, note)));
                }
            }
            self.phase = Phase::Call;
            self.charge_unused(&model)?;
        }
        Ok(None)
    }

    /// Cancel at the vendor each batch of an earlier run that this one
    /// was started instead of carrying on: that run is left, and what its
    /// batch has not done yet is not wanted. Its steps, carried on all the
    /// same, would be asked one by one. (MODEL-011)
    fn cancel_left(&mut self, path: &Path) -> Result<(), String> {
        for run in self.story.runs()? {
            if run.seq >= self.run || run.state == "done" || super::held_elsewhere(path, run.seq) {
                continue;
            }
            let steps = self.story.run_steps(run.seq)?;
            let mut sent: Vec<(String, String, Vec<i64>)> = Vec::new();
            for step in steps.iter().filter(|step| step.state == "waiting") {
                let Some(id) = step.batch.as_ref().filter(|id| !id.is_empty()) else {
                    continue;
                };
                match sent.iter_mut().find(|(known, _, _)| known == id) {
                    Some((_, _, ns)) => ns.push(step.n),
                    None => sent.push((id.clone(), step.model.clone(), vec![step.n])),
                }
            }
            for (id, name, ns) in sent {
                let Some(configured) = self.models.iter().find(|configured| configured.model.name == name) else {
                    continue;
                };
                let model = &configured.model;
                let Ok(key) = model.key.borrow() else {
                    continue;
                };
                // A batch that has ended already cannot be cancelled, and
                // one the vendor cannot be reached about is left as it is.
                if batch::cancel(model, key.as_ref(), &id, self.wait).is_ok() {
                    self.story.set_step_batch(run.seq, &ns, None)?;
                }
            }
        }
        Ok(())
    }

    /// Ask after batch `id` until it ends, and give back its answers; or
    /// how the run ends, if it is stopped first, or left to carry on later.
    #[allow(clippy::type_complexity)]
    fn wait_for(
        &mut self,
        model: &Model,
        id: &str,
        batches: Batches,
        report: &mut dyn FnMut(Report),
    ) -> Result<Result<Vec<(String, Answer)>, (&'static str, String)>, String> {
        let carry_on = format!(
            "batch {id} is at work at {}, and carrying the run on takes it up from there",
            model.vendor
        );
        let mut between = Duration::from_secs(1);
        let mut told = None;
        loop {
            if self.stop.pulled() {
                return Ok(Err(("stopped", format!("you stopped it; {carry_on}"))));
            }
            let key = match model.key.borrow() {
                Ok(key) => key,
                Err(message) => return Ok(Err(("failed", message))),
            };
            match batch::poll(model, key.as_ref(), id, self.wait) {
                Ok(Polled::Ended(answers)) => return Ok(Ok(answers)),
                Ok(Polled::Working { done, of }) => {
                    if told != Some(done) {
                        told = Some(done);
                        report(Report::Batch {
                            id: id.to_string(),
                            model: model.name.clone(),
                            done,
                            of,
                        });
                    }
                }
                Err(message) => {
                    let note = format!("cannot learn how batch {id} stands: {message}; carrying the run on asks again");
                    return Ok(Err(("failed", note)));
                }
            }
            if batches == Batches::Leave {
                return Ok(Err(("stopped", carry_on)));
            }
            // Wait, but not past a stop.
            let waited = Instant::now();
            while waited.elapsed() < between && !self.stop.pulled() {
                std::thread::sleep(Duration::from_millis(50));
            }
            between = (between * 2).min(MOST_BETWEEN);
        }
    }

    /// A batch's answers that no step kept, as when the author wrote the
    /// scene while the batch was at work: the vendor charged for them all
    /// the same, so they are added to their steps' spending.
    fn charge_unused(&mut self, model: &Model) -> Result<(), String> {
        for (ask, answer) in std::mem::take(&mut self.answers) {
            let Some(n) = ask.strip_prefix("step-").and_then(|n| n.parse::<i64>().ok()) else {
                continue;
            };
            let Some(row) = self.story.run_steps(self.run)?.into_iter().find(|row| row.n == n) else {
                continue;
            };
            let cost = model
                .price()
                .map_or(0, |(prices, _)| batch::at_rate(answer.usage.cost(&prices)));
            let note = format!("{}; the batch's answer was not kept", row.note);
            self.story.end_step(
                self.run,
                n,
                &StepEnd {
                    state: &row.state,
                    tokens_in: answer.usage.input as i64,
                    tokens_out: answer.usage.output as i64,
                    cost: cost as i64,
                    version: row.version.as_deref(),
                    note: &note,
                },
            )?;
            self.tokens += answer.usage.input + answer.usage.output;
            self.cost += cost;
        }
        Ok(())
    }
}

/// What a call used: the vendor's own count where it gave one. Vendors
/// charge for work begun, though a call stopped or broken off may never say
/// what it used, and some vendors never count at all: then at least the
/// brief that went, as `planned` estimates it, and the `came` tokens that
/// came back, as the limits counted them while it ran. A call that never
/// reached the vendor, or that the vendor refused outright, used nothing.
/// (SAFE-004)
pub(super) fn used(answer: &Answer, planned: &Usage, came: u64) -> Usage {
    let said = answer.usage;
    let cut_short = matches!(answer.ending, Ending::Stopped | Ending::Failed(_));
    let said_nothing = said.input == 0 && said.output == 0;
    if !answer.sent || !(cut_short || said_nothing) {
        return said;
    }
    Usage {
        input: said.input.max(planned.input),
        output: said.output.max(came),
        ..said
    }
}

/// A draft as it is kept: what a model sometimes sends around the prose,
/// though the brief asks it not to, taken off. A local model's thinking
/// in `<think>` marks, a fence round the whole, a heading on top.
fn cleaned(text: &str) -> String {
    let mut text = text.trim();
    if text.starts_with("<think>")
        && let Some(end) = text.find("</think>")
    {
        text = text[end + "</think>".len()..].trim();
    }
    if text.starts_with("```") && text.ends_with("```") && text.len() > 6 {
        let inner = &text[3..text.len() - 3];
        text = inner.split_once('\n').map_or(inner, |(_, rest)| rest).trim();
    }
    if text.starts_with("# ")
        && let Some((_, rest)) = text.split_once('\n')
    {
        text = rest.trim();
    }
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_comes_round_the_prose_is_taken_off() {
        assert_eq!(cleaned("  The tide came in.\n"), "The tide came in.");
        assert_eq!(cleaned("<think>a plan</think>\nThe tide came in."), "The tide came in.");
        assert_eq!(cleaned("```markdown\nThe tide came in.\n```"), "The tide came in.");
        assert_eq!(cleaned("# Low Water\n\nThe tide came in."), "The tide came in.");
        assert_eq!(cleaned("*** The tide came in."), "*** The tide came in.");
    }
}

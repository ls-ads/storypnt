//! Running models from the terminal view. `r` in Draft plans a run of
//! what is under the cursor, `R` the rebuild of every stale scene, and
//! `:run` any of them by name; the plan opens in a box, and nothing is
//! sent until `y`. The run then works on a thread of its own and reports
//! through the main loop's inbox, so the keys never wait on it. The Run
//! view shows it, and every run before it. (GEN-001, GEN-004, GEN-005,
//! GEN-007, GEN-013, SAFE-015, SAFE-004, PERF-002)

use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::{App, Request, View};
use crate::config::{self, Configured};
use crate::harness::{self, Action, Plan, Report, Scope};
use crate::model::Id;
use crate::provider::Stop;
use crate::tui::chord::Chord;
use crate::tui::draft::Row;
use crate::tui::plan_box::PlanBox;
use crate::tui::run::{Live, spent_in_words};

/// A run for the main loop to set to work on a thread of its own.
pub struct Work {
    /// The story file, which the run opens for itself.
    pub path: PathBuf,
    pub run: i64,
    pub models: Vec<Configured>,
    /// Pulled to stop it. The view keeps a clone.
    pub stop: Stop,
}

/// The vendors to ask for their prices, on a thread of the main loop's,
/// and what the author asked for that waits on their answer.
pub struct AskWork {
    pub models: Vec<Configured>,
    pub then: Then,
}

impl AskWork {
    /// Ask them: a few seconds at most, for a vendor that never answers.
    pub fn work(mut self) -> (Vec<Configured>, Then) {
        harness::ask_vendors(&mut self.models);
        (self.models, self.then)
    }
}

/// What the author asked for that waits on the vendors' prices.
#[derive(Clone, Debug, PartialEq)]
pub enum Then {
    /// A run of this scope, with this model if one was named.
    Plan(Scope, Option<String>),
    /// `r` in the Run view: the run under the cursor carried on.
    CarryOn,
    /// A talk with the model named, held to this many hundredths of a cent.
    Talk(Option<String>, Option<u64>),
}

/// Said while the vendors are asked.
pub const ASKING: &str = "asking the vendors for their prices, for a few seconds at most: \
the plan opens when they answer";

/// Shown by `?` in the Run view. Kept in step with the keys below.
pub(super) const HELP_RUN: &str = "\
Every run of a model through the story, the newest first, and the steps
of the run under the cursor: what each did, how it ended, what it spent.
While a run works, its answer shows under its steps as it arrives.

  j  k             down, up
  gg  G            the first, the last
  Tab  l  h        the steps, the runs
  Enter            on a step: its scene, in Draft
  r                carry on the run under the cursor where it stopped
  t                talk the story over with a model: what it may cost
                   shows first; once the talk is open, t says something
  T                read the whole talk
  Ctrl-c           stop the run at work, or the model answering: the
                   call ends at once, and nothing of the answer it was
                   writing is kept
  :run             plan a run: :run book, :run stale, :run chapter NAME,
                   :run part NAME, :run scene NAME (r and R in Draft),
                   or :run premise for a starting state from the premise
  :talk            begin another talk: :talk MODEL with another model,
                   :talk MODEL $5 to hold it to $5 rather than $2";

impl App {
    /// Plan runs with `models` rather than those in `providers.ini`: what
    /// a test gives, so it never reads the machine's own.
    pub fn using_models(&mut self, models: Vec<Configured>) {
        self.models_given = Some(models);
    }

    /// Plan with `models`, rather than those in `providers.ini`, whose
    /// vendors are asked for their prices as `providers.ini`'s would be.
    pub fn using_models_to_ask(&mut self, models: Vec<Configured>) {
        self.models_to_ask = Some(models);
    }

    /// The models set up, read afresh each time a run is planned, so a
    /// change to `providers.ini` counts without starting storypnt again.
    ///
    /// The vendors of hosted models with no price set are asked for their
    /// price lists the first time a plan is wanted, and not before:
    /// opening a story contacts nobody. They are asked once, and told
    /// nothing of the story. (MODEL-004, SAFE-010)
    ///
    /// They are asked on a thread of their own, so the keys never wait on
    /// a slow vendor (PERF-002): then this gives `None`, says so, and
    /// `then` is done when they answer. `None` too when the models cannot
    /// be read, and the footer says why.
    pub(super) fn models(&mut self, then: Then) -> Option<Vec<Configured>> {
        if let Some(models) = &self.models_given {
            return Some(models.clone());
        }
        let loaded = match &self.models_to_ask {
            Some(models) => Ok(models.clone()),
            None => config::load(),
        };
        let models = match loaded {
            Ok(models) => models,
            Err(error) => {
                self.message = Some((error, true));
                return None;
            }
        };
        if self.said.is_none() && !harness::any_to_ask(&models) {
            self.said = Some(models.clone());
        }
        if let Some(said) = &self.said {
            return Some(harness::with_what_vendors_said(models, said));
        }
        if !self.asking {
            self.asking = true;
            self.requests.push_back(Request::Ask(AskWork { models, then }));
        }
        self.say(ASKING);
        None
    }

    /// The vendors have answered, or the time for them is up: what they
    /// said is kept, and what waited on it is done.
    pub fn vendors_answered(&mut self, said: Vec<Configured>, then: Then) {
        self.said = Some(said);
        self.asking = false;
        self.message = None;
        match then {
            Then::Plan(scope, model) => self.plan_run(scope, model.as_deref()),
            Then::CarryOn => self.carry_on_run(),
            Then::Talk(named, limit_cost) => self.offer_talk(named.as_deref(), limit_cost),
        }
    }

    pub(super) fn on_run_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Tab | KeyCode::BackTab => self.run.on_steps = !self.run.on_steps,
            KeyCode::Char('l') | KeyCode::Right => self.run.on_steps = true,
            KeyCode::Char('h') | KeyCode::Left => self.run.on_steps = false,
            KeyCode::Enter if self.run.on_steps => self.run_go_to_scene(),
            KeyCode::Enter => self.run.on_steps = true,
            KeyCode::Char('r') => self.carry_on_run(),
            KeyCode::Char('t') => self.talk_key(),
            KeyCode::Char('T') => self.read_talk(),
            _ => {}
        }
    }

    /// Read the runs again, and the steps of the one under the cursor.
    pub(super) fn load_runs(&mut self) -> Result<(), String> {
        let runs = self.story.runs()?;
        self.run.load_runs(runs, &self.world);
        self.load_run_steps()
    }

    pub(super) fn load_run_steps(&mut self) -> Result<(), String> {
        let steps = match self.run.run() {
            Some(run) => self.story.run_steps(run.seq)?,
            None => Vec::new(),
        };
        self.run.load_steps(steps, &self.world);
        Ok(())
    }

    /// Move in the Run view, reading the steps of a run moved to.
    pub(super) fn run_move_by(&mut self, delta: isize) {
        if self.run.move_by(delta) {
            let loaded = self.load_run_steps();
            self.check(loaded);
        }
    }

    pub(super) fn run_go_to(&mut self, index: usize) {
        if self.run.go_to(index) {
            let loaded = self.load_run_steps();
            self.check(loaded);
        }
    }

    /// Enter on a step: its scene, in Draft.
    fn run_go_to_scene(&mut self) {
        let Some(step) = self.run.step() else { return };
        // A starting state from the premise is a proposal, and waits in
        // Review.
        if step.job == Action::Outline.name() {
            self.show_view(View::Review);
            return;
        }
        // A reading of the whole book lists what it found with the checks.
        if step.job == Action::Inconsistencies.name() {
            self.list_checks();
            return;
        }
        let target = Id::new(&step.scene);
        self.show_view(View::Draft);
        if self.draft.select(&target) {
            self.load_pager();
        } else {
            self.say("that scene is no longer in the book");
        }
    }

    /// `r` and `R` in Draft: plan a run of what is under the cursor (a
    /// scene, a chapter, a part), or the rebuild of every stale scene.
    pub(super) fn plan_from_draft(&mut self, rebuild: bool) {
        let scope = match self.draft.row() {
            _ if rebuild => Scope::Stale,
            Some(Row::Scene(..)) => match self.draft.scene().and_then(|scene| scene.slot.id().cloned()) {
                Some(target) => Scope::Scene(target),
                None => return,
            },
            Some(Row::Chapter(Some(id), _)) => Scope::Chapter(id.clone()),
            Some(Row::Part(Some(id))) => Scope::Part(id.clone()),
            Some(Row::Chapter(None, _)) => {
                return self.say("these scenes are in no chapter: r on the book's line drafts them with the rest");
            }
            Some(Row::Part(None)) => {
                return self.say("these chapters are in no part: r on the book's line drafts them with the rest");
            }
            Some(Row::Book) | None => Scope::Book,
        };
        self.plan_run(scope, None);
    }

    /// `:run WHAT`: plan a run of the book, the stale scenes, or a
    /// chapter, part or scene by its name; or of a starting state from the
    /// premise.
    pub(super) fn run_named(&mut self, what: &str) {
        // A name may be typed in quotes, as at a shell.
        let words: Vec<String> = what.replace('"', "").split_whitespace().map(str::to_string).collect();
        match harness::scope_named(&self.world, &words) {
            Ok(scope) => self.plan_run(scope, None),
            Err(error) => self.message = Some((error, true)),
        }
    }

    /// Plan a run of `scope`, and open the plan for the author's yes.
    fn plan_run(&mut self, scope: Scope, model: Option<&str>) {
        if let Some(live) = &self.run.live {
            let busy = format!("run {} is at work: Ctrl-c stops it", live.run);
            self.say(busy);
            return;
        }
        let Some(models) = self.models(Then::Plan(scope.clone(), model.map(str::to_string))) else {
            return;
        };
        let planned = harness::plan(&mut self.story, scope, &models, model).map(|plan| (plan, models));
        match planned {
            Ok((plan, models)) => self.open_plan(plan, models),
            Err(error) => self.message = Some((error, true)),
        }
    }

    /// `r` in the Run view: carry on the run under the cursor, its steps
    /// that did not finish planned afresh. (GEN-005)
    fn carry_on_run(&mut self) {
        let Some(run) = self.run.run().cloned() else {
            self.say("no runs yet: r in Draft plans one");
            return;
        };
        if run.scope == Scope::Talk.key() {
            let said = match self.run.talk.as_ref().is_some_and(|talk| talk.run == run.seq) {
                true => format!("run {} is the talk open here: t says something in it", run.seq),
                false => format!(
                    "run {} is a talk, and a talk is not carried on: :talk begins another",
                    run.seq
                ),
            };
            return self.say(said);
        }
        if let Some(live) = &self.run.live {
            let busy = format!("run {} is at work: Ctrl-c stops it", live.run);
            self.say(busy);
            return;
        }
        if self
            .story_path
            .as_deref()
            .is_some_and(|path| harness::held_elsewhere(path, run.seq))
        {
            let elsewhere = format!(
                "run {} is at work in another storypnt: r carries it on here once that one stops",
                run.seq
            );
            self.say(elsewhere);
            return;
        }
        let Some(models) = self.models(Then::CarryOn) else {
            return;
        };
        let planned = (|| {
            let steps = self.story.run_steps(run.seq)?;
            if !steps.iter().any(|step| harness::unfinished(&step.state)) {
                return Ok(None);
            }
            Ok(Some((harness::plan_resume(&mut self.story, &run, &models)?, models)))
        })();
        match planned {
            Ok(Some((plan, models))) => self.open_plan(plan, models),
            Ok(None) => self.say(format!(
                "run {} finished every step: there is nothing to carry on",
                run.seq
            )),
            Err(error) => self.message = Some((error, true)),
        }
    }

    /// Open `plan` for the author's yes, or say why there is nothing to.
    fn open_plan(&mut self, plan: Plan, models: Vec<Configured>) {
        if !plan.steps.is_empty() {
            self.plan_box = Some(PlanBox::new(plan, models));
            return;
        }
        // A rebuild reaches only the stale scenes, so it counts no others.
        if plan.passed.is_empty() && matches!(plan.scope, Scope::Stale) {
            return self.say("no scene has gone stale: there is nothing to rebuild");
        }
        let why = match (plan.passed.first(), plan.current) {
            (Some(passed), _) if plan.passed.len() == 1 => {
                format!("\"{}\" is left as it is: {}", passed.title, passed.why)
            }
            (Some(_), _) => format!("{} scenes are left as they are", plan.passed.len()),
            (None, 0) => "it has no scenes yet".to_string(),
            (None, _) => "every scene is drafted and current".to_string(),
        };
        self.say(format!("nothing to draft in {}: {why}", plan.described));
    }

    /// A key while a plan is open: `y` starts it, Esc leaves it; and in a
    /// new run, each step's action can change, or the step be left out,
    /// and `e` and `c` leave out or put back the readings of one kind.
    pub(super) fn on_plan_key(&mut self, key: KeyEvent) {
        let Some(plan_box) = &mut self.plan_box else { return };
        let changed = match (key.code, Chord::of(key.modifiers)) {
            (KeyCode::Char('y'), Chord::Plain) => return self.start_planned(),
            (KeyCode::Esc, _) | (KeyCode::Char('q' | 'n'), Chord::Plain) | (KeyCode::Char('c'), Chord::Ctrl) => {
                self.plan_box = None;
                self.say("not started: nothing was sent");
                return;
            }
            (KeyCode::Char('m'), Chord::Plain) => return self.plan_with_next_model(),
            (KeyCode::Char('j'), Chord::Plain) | (KeyCode::Down, _) => {
                plan_box.move_by(1);
                false
            }
            (KeyCode::Char('k'), Chord::Plain) | (KeyCode::Up, _) => {
                plan_box.move_by(-1);
                false
            }
            (KeyCode::Char('l'), Chord::Plain) | (KeyCode::Right, _) => plan_box.turn(true),
            (KeyCode::Char('h'), Chord::Plain) | (KeyCode::Left, _) => plan_box.turn(false),
            (KeyCode::Char(' '), Chord::Plain) => plan_box.leave_out(),
            (KeyCode::Char('e'), Chord::Plain) => plan_box.readings(Action::Extract),
            (KeyCode::Char('c'), Chord::Plain) => plan_box.readings(Action::Check),
            _ => false,
        };
        if changed && let Err(error) = plan_box.plan.estimate_again(&mut self.story, &plan_box.models) {
            self.message = Some((error, true));
        }
    }

    /// `m` in a plan: plan it again with the next model set up.
    fn plan_with_next_model(&mut self) {
        let Some(plan_box) = self.plan_box.take() else { return };
        let Some(next) = plan_box.next_model() else {
            self.plan_box = Some(plan_box);
            self.say("there is no other model to choose: storypnt config set sets one up");
            return;
        };
        match harness::plan(
            &mut self.story,
            plan_box.plan.scope.clone(),
            &plan_box.models,
            Some(&next),
        ) {
            Ok(plan) => {
                let mut again = PlanBox::new(plan, plan_box.models.clone());
                if again.keep_choices_of(&plan_box)
                    && let Err(error) = again.plan.estimate_again(&mut self.story, &again.models)
                {
                    self.message = Some((error, true));
                }
                self.plan_box = Some(again);
                self.say(format!("planned again with {next}"));
            }
            Err(error) => {
                self.plan_box = Some(plan_box);
                self.message = Some((error, true));
            }
        }
    }

    /// `y`: start the run planned, and set it to work.
    fn start_planned(&mut self) {
        // A y that arrives together with other keys is pasted text, not
        // the author's answer. (SAFE-015)
        if self.burst {
            self.answered = Some("y");
            self.say("a run starts only on a y pressed by itself");
            return;
        }
        let Some(plan_box) = self.plan_box.take() else { return };
        let Some(path) = self.story_path.clone() else {
            self.plan_box = Some(plan_box);
            self.message = Some((
                "a run needs the story file's path, and it is not known here".to_string(),
                true,
            ));
            return;
        };
        if let Some(problem) = plan_box.plan.problems.first() {
            let problem = format!("cannot start: {problem}");
            self.plan_box = Some(plan_box);
            self.message = Some((problem, true));
            return;
        }
        if plan_box.plan.steps.is_empty() {
            self.plan_box = Some(plan_box);
            self.say("every step is left out: there is nothing to run");
            return;
        }
        let run = match harness::start(&mut self.story, &plan_box.plan) {
            Ok(run) => run,
            Err(error) => {
                self.message = Some((error, true));
                return;
            }
        };
        let stop = Stop::new();
        self.requests.push_back(Request::Work(Work {
            path,
            run,
            models: plan_box.models,
            stop: stop.clone(),
        }));
        self.run.live = Some(Live::new(run, stop));
        // Starting made a state version of the story as it stood.
        self.refresh();
        self.show_view(View::Run);
        self.run.on_steps = true;
        if self.run.select(run) {
            let loaded = self.load_run_steps();
            self.check(loaded);
        }
        self.say(format!("run {run} started · Ctrl-c stops it"));
    }

    /// What the run at work says, as the main loop hands it over.
    pub fn on_report(&mut self, report: Report) {
        let Some(live) = &mut self.run.live else { return };
        let run = live.run;
        match report {
            Report::Step {
                n,
                of,
                title,
                model,
                action,
                brief_chars,
            } => {
                live.step = Some(n);
                live.progress = format!("{n}/{of}");
                live.doing = harness::begun(action, &title, &model, brief_chars);
                live.answer.load(String::new(), String::new());
            }
            Report::Text(text) => live.answer.append(&text),
            Report::Batch { id, model, done, of } => {
                live.doing = format!("batch {id} at {model}: {done} of {of} answered, within a day");
            }
            // The run has written to the story: show what it wrote.
            Report::Ended { .. } => {
                self.look_for_outside_changes();
            }
            Report::Done {
                state,
                note,
                tokens,
                cost,
            } => {
                self.look_for_outside_changes();
                let ended = match note.is_empty() {
                    true => format!("run {run} {state}"),
                    false => format!("run {run} {state}: {note}"),
                };
                let said = match (tokens, cost) {
                    (0, 0) => ended,
                    _ => format!("{ended} · spent {}", spent_in_words(tokens, cost)),
                };
                self.message = Some((said, state == "failed"));
            }
        }
    }

    /// The run's thread has ended. `outcome` is an error if the run could
    /// not go on: the story could not be read or written.
    pub fn run_over(&mut self, run: i64, outcome: Result<(), String>) {
        if self.run.live.as_ref().is_some_and(|live| live.run == run) {
            self.run.live = None;
        }
        if let Err(error) = outcome {
            self.message = Some((format!("run {run} ended: {error}"), true));
        }
        self.look_for_outside_changes();
        // The list says how the run ended.
        if !self.behind.contains(&View::Run) {
            self.behind.push(View::Run);
        }
        let caught_up = self.catch_up();
        self.check(caught_up);
        if self.quit_after_run {
            self.quit = true;
        }
    }

    /// Ctrl-c: stop the run at work. The call in flight ends at once, and
    /// nothing of its answer is kept. (SAFE-005)
    /// Ctrl-c: stop the run at work, as the family's tools do; with none,
    /// quit, as `q` does. No change waits to be written, so there is
    /// nothing to lose and nothing to ask. (NAV-008, convention 11.3)
    pub(super) fn stop_run(&mut self) {
        let Some(live) = &mut self.run.live else {
            self.ask_to_quit();
            return;
        };
        let run = live.run;
        if live.stopping {
            self.say(format!("run {run} is stopping"));
            return;
        }
        live.stop.pull();
        live.stopping = true;
        self.say(format!("stopping run {run}: the call in flight ends now"));
    }

    /// `q`: quit; but a run at work is stopped first, cleanly, and
    /// storypnt quits once it has. A second `q` quits at once.
    pub(super) fn ask_to_quit(&mut self) {
        let Some(live) = self.run.live.as_mut().filter(|_| !self.quit_after_run) else {
            self.quit = true;
            return;
        };
        live.stop.pull();
        live.stopping = true;
        let run = live.run;
        self.quit_after_run = true;
        self.say(format!("stopping run {run}, then quitting · q again quits now"));
    }

    /// Stop the run at work, if there is one, and give back its number:
    /// what closing storypnt does before it waits for the run to end.
    pub fn stop_live_run(&mut self) -> Option<i64> {
        let live = self.run.live.as_mut()?;
        live.stop.pull();
        live.stopping = true;
        Some(live.run)
    }

    /// The bottom line's word for a run at work: `run 3 2/12`, or `talk 4`.
    pub(super) fn run_badge(&self) -> String {
        let talking = |run: i64| self.run.talk.as_ref().is_some_and(|talk| talk.run == run);
        match &self.run.live {
            Some(live) if talking(live.run) && live.stopping => format!("talk {} stopping", live.run),
            Some(live) if talking(live.run) => format!("talk {}", live.run),
            Some(live) if live.stopping => format!("run {} stopping", live.run),
            Some(live) if live.progress.is_empty() => format!("run {}", live.run),
            Some(live) => format!("run {} {}", live.run, live.progress),
            None => String::new(),
        }
    }
}

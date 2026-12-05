//! The worker: goes through a run's waiting steps in order, each against
//! the story as it stands when the step begins, and writes down how each
//! ended the moment it ends. A run cut short, whether stopped, killed or
//! left when its terminal closed, so picks up where it was. (GEN-001,
//! GEN-005, SAFE-004, MODEL-007)
//!
//! It runs on a thread of its own, with a story of its own open, and makes
//! each change as the model that wrote it. It tells the face what is
//! happening through `Report`s.

use std::path::Path;
use std::time::{Duration, Instant};

use super::estimate::{self, Cache};
use super::plan::{Action, Plan, Scope};
use super::revise;
use super::words::counted;
use crate::check;
use crate::compile::Book;
use crate::config::Configured;
use crate::model::Id;
use crate::provider::{self, Ask, Ending, Stop, Usage, prices};
use crate::tools::{AUTHOR, ModelUse, NewRun, StepEnd, StepRow, Story, Written};

/// How often, at most, the text of an answer is passed on as it arrives:
/// about 30 times a second, which is as often as a face redraws. (PERF-005)
const TEXT_EVERY: Duration = Duration::from_millis(33);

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
            story
                .start_run(&NewRun {
                    model: &plan.model,
                    scope: &scope,
                    limit_tokens,
                    limit_cost,
                    estimate,
                    steps: &steps,
                })?
                .seq
        }
    };
    story.make_state_version(&format!("before run {run}"))?;
    Ok(run)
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
    let story = Story::open(path)?;
    let row = story.run_row(run)?.ok_or_else(|| format!("there is no run {run}"))?;
    let steps = story.run_steps(run)?;
    let mut worker = Worker {
        history: story.model_use()?,
        story,
        run,
        scope: Scope::from_key(&row.scope),
        started: row.started,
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
    };
    let of = steps.len() as i64;
    let mut ended: Option<(&str, String)> = None;
    for step in steps.iter().filter(|step| step.state == "waiting") {
        if stop.pulled() {
            ended = Some(("stopped", "you stopped it".to_string()));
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

/// After a step: go on to the next, or end the run.
enum Next {
    Go,
    End(&'static str, String),
}

struct Worker<'m> {
    story: Story,
    run: i64,
    scope: Option<Scope>,
    /// When the run began, to know a version this run wrote.
    started: i64,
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
    /// The models that have been sent the shared part of the brief in
    /// this pass, so the vendor has it cached.
    cached: Vec<String>,
    failed: usize,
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
        let book = Book::new(&world);
        let Some(at) = book.position(&target) else {
            self.end(step.n, "skipped", "no longer in the book", (nothing, 0), None, report)?;
            return Ok(Next::Go);
        };
        let title = world.name(&target).to_string();
        let current = self.story.prose(&target)?;
        let mut action = Action::from_name(&step.job).unwrap_or(Action::Draft);
        if current.is_none() && action != Action::Draft {
            // Its prose has gone since the run was planned: there is
            // nothing to revise, only a scene to write.
            action = Action::Draft;
        }
        let before = match at.checked_sub(1).and_then(|before| book.scenes()[before].id()) {
            Some(id) => self.story.prose(id)?.map(|(_, text)| text),
            None => None,
        };
        let Some(brief) = book.brief(at, before.as_deref()) else {
            self.end(step.n, "skipped", "no longer in the book", (nothing, 0), None, report)?;
            return Ok(Next::Go);
        };
        let begun = Report::Step {
            n: step.n,
            of,
            title: title.clone(),
            model: step.model.clone(),
            action,
            brief_chars: brief.text().chars().count(),
        };

        // Text the author wrote while a wider run was going is theirs: a run
        // never replaces it unasked. (SAFE-002)
        let named = matches!(self.scope, Some(Scope::Scene(_)));
        if !named && action != Action::Keep && current.as_ref().is_some_and(|(version, _)| version.writer != "model") {
            report(begun);
            let note = "you have written it since the run was planned, so the run leaves it alone";
            self.end(step.n, "skipped", note, (nothing, 0), None, report)?;
            return Ok(Next::Go);
        }
        if action == Action::Keep {
            report(begun);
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
        // keeping the step's end. (GEN-005)
        let signature = model.signature();
        if let Some((version, _)) = &current
            && version.writer == "model"
            && version.name == signature
            && version.made >= self.started
            && version.fingerprint == brief.fingerprint()
        {
            report(begun);
            let note = "written before storypnt was stopped";
            self.end(step.n, "done", note, (nothing, 0), Some(&version.id), report)?;
            return Ok(Next::Go);
        }

        let (stable, varying) = brief.parts();
        let current_text = current.as_ref().map(|(_, text)| text.clone()).unwrap_or_default();
        let target_words = book.target(at).map_or(0, |target| target.words.max(0) as u64);
        let target_words = if target_words == 0 {
            estimate::SCENE_WORDS
        } else {
            target_words
        };
        let (varying, words) = match action {
            Action::Seam => (revise::seam_request(&varying, &current_text), revise::SEAM_WORDS),
            Action::Revise => {
                let kept = match &current {
                    Some((version, _)) => self.story.version_brief(&version.id)?.unwrap_or_default(),
                    None => String::new(),
                };
                let changes = brief.changes_since(&kept);
                let words = (target_words as f64 * revise::REVISED_SHARE).ceil() as u64;
                (revise::revise_request(&varying, &current_text, &changes), words)
            }
            Action::Draft | Action::Keep => (varying, target_words),
        };

        // The limits, before anything is sent. (SAFE-004)
        let ratios = estimate::ratios(&model, &self.history);
        let cache = if self.cached.contains(&model.name) {
            Cache::Reads
        } else {
            Cache::Writes
        };
        let chars = stable.chars().count() + varying.chars().count();
        let planned = estimate::usage(ratios, chars, stable.chars().count(), cache, words);
        let prices = model.price().map(|(prices, _)| prices);
        let spent_tokens = self.tokens - self.tokens_before;
        let spent_cost = self.cost - self.cost_before;
        if self.limit_tokens > 0 && spent_tokens + planned.input + planned.output > self.limit_tokens {
            let note = format!(
                "\"{title}\" would pass the limit: it is expected to take {} tokens, and {} of the {} are left",
                counted(planned.input + planned.output),
                counted(self.limit_tokens.saturating_sub(spent_tokens)),
                counted(self.limit_tokens)
            );
            return Ok(Next::End("stopped", note));
        }
        if let Some(prices) = prices
            && self.limit_cost > 0
            && spent_cost + planned.cost(&prices) > self.limit_cost
        {
            let note = format!(
                "\"{title}\" would pass the limit: it is expected to cost {}, and {} of the {} is left",
                prices::money(planned.cost(&prices)),
                prices::money(self.limit_cost.saturating_sub(spent_cost)),
                prices::money(self.limit_cost)
            );
            return Ok(Next::End("stopped", note));
        }
        let most = model
            .max_output
            .or_else(|| prices::listed_limits(&model.id).map(|(_, most)| most))
            .unwrap_or(MOST_OUT);
        let room = match self.limit_tokens {
            0 => u64::MAX,
            limit => limit.saturating_sub(spent_tokens + planned.input),
        };
        let max_output = (planned.output * 2).max(FEWEST_OUT).min(most).min(room);

        report(begun);
        // The key is borrowed for this call only. (SAFE-006)
        let key = match model.key.borrow() {
            Ok(key) => key,
            Err(message) => {
                self.end(step.n, "failed", &message, (nothing, 0), None, report)?;
                return Ok(Next::End("failed", message));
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
        let answer = provider::call(&model, key.as_ref(), &ask, &stop, self.wait, &mut |text, usage| {
            pending.push_str(text);
            chars_written += text.chars().count();
            if passed_on.elapsed() >= TEXT_EVERY {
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
                    true => format!("reached the limit of {} tokens", counted(limit_tokens)),
                    false => format!("reached the limit of {}", prices::money(limit_cost)),
                });
                stop.pull();
            }
        });
        if !pending.is_empty() {
            report(Report::Text(pending));
        }
        self.cached.push(model.name.clone());
        // A call stopped part-way was still worked on, and vendors charge
        // for that, but one that counts only at the end has said nothing of
        // it. So once words have come, count at least what the limits
        // counted while it ran. (SAFE-004)
        let usage = match answer.ending {
            Ending::Stopped if chars_written > 0 => Usage {
                input: answer.usage.input.max(planned.input),
                output: answer
                    .usage
                    .output
                    .max(estimate::counted(ratios, chars_written as u64 / 6)),
                ..answer.usage
            },
            _ => answer.usage,
        };
        let cost = prices.map_or(0, |prices| usage.cost(&prices));

        match answer.ending {
            Ending::Finished => {}
            Ending::CutOff => {
                let note = format!(
                    "cut off at {} tokens, the most it was allowed: not kept",
                    counted(max_output)
                );
                self.end(step.n, "failed", &note, (usage, cost), None, report)?;
                return Ok(Next::Go);
            }
            Ending::Refused(why) => {
                let note = format!("refused: {why}");
                self.end(step.n, "failed", &note, (usage, cost), None, report)?;
                return Ok(Next::Go);
            }
            Ending::Stopped => {
                let note = limit_reached.unwrap_or_else(|| "you stopped it".to_string());
                self.end(step.n, "stopped", &note, (usage, cost), None, report)?;
                return Ok(Next::End("stopped", note));
            }
            Ending::Failed(failure) => {
                let mut note = failure.message;
                if failure.before_answer {
                    note.push_str(
                        "; the vendor may have done the work all the same, so storypnt does not ask again without you",
                    );
                }
                self.end(step.n, "failed", &note, (usage, cost), None, report)?;
                return Ok(Next::End("failed", note));
            }
        }

        let (text, changed) = match action {
            Action::Seam | Action::Revise => match revise::apply(&current_text, &answer.text) {
                Ok(revised) => (revised.text, Some(revised.changes)),
                Err(why) => {
                    let note = format!("{why}: not kept");
                    self.end(step.n, "failed", &note, (usage, cost), None, report)?;
                    return Ok(Next::Go);
                }
            },
            Action::Draft | Action::Keep => (cleaned(&answer.text), None),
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
        let (brief_text, fingerprint) = (brief.text(), brief.fingerprint());
        let written = Written {
            signature: &signature,
            brief: &brief_text,
            fingerprint: &fingerprint,
            tokens_in: usage.input as i64,
            tokens_out: usage.output as i64,
            cost: cost as i64,
        };
        self.story.act_as(&signature);
        let saved = match meanwhile {
            true => self.story.save_model_prose_aside(&target, &text, &written),
            false => self.story.save_model_prose(&target, &text, &written),
        };
        self.story.act_as(AUTHOR);
        let saved = saved?;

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
        if meanwhile {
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
            saved.as_ref().map(|row| &row.id),
            report,
        )?;
        Ok(Next::Go)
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

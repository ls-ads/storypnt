//! `storypnt run`: a run with no terminal view, for a script, or for a
//! book left to draft on its own. It shows the plan, waits for the
//! author's yes (or `--yes`), then prints each step as it ends. (GEN-010,
//! CLI-002, CLI-006) `storypnt plan` shows the same plan and stops.
//!
//! A run that stops before it finishes, at its budget or because storypnt
//! was killed, carries on where it was the next time `run` is given, after
//! a fresh plan of what is left and a fresh yes. (GEN-005)

use std::io::BufRead;

use crate::cli::{self, Run};
use crate::config::{self, Configured};
use crate::harness::{self, Action, Plan, Report, Scope};
use crate::provider::{self, Stop, prices};
use crate::tools::Story;

/// Why a report could not be printed.
fn shown(error: std::io::Error) -> String {
    format!("cannot write to the terminal: {error}")
}

/// `storypnt plan`: the plan `run` would show, and nothing started. A
/// plan that could not start fails as `run` would. (CLI-006)
pub fn plan(request: &Run, out: &mut dyn std::io::Write) -> Result<(), String> {
    let mut models = config::load()?;
    harness::ask_vendors(&mut models);
    let mut story = Story::open(&request.story)?;
    let plan = plan_for(&mut story, request, &models)?;
    match request.json {
        true => writeln!(out, "{}", plan_json(&plan)).map_err(shown)?,
        false => show(&plan, &models, out)?,
    }
    if !plan.problems.is_empty() {
        return Err(format!("cannot start: {}", plan.problems.join("; ")));
    }
    story.close()
}

/// Millionths of a dollar as dollars, for JSON.
fn dollars(millionths: u64) -> f64 {
    millionths as f64 / 1_000_000.0
}

/// The plan as one object, for `--json`: what it covers, its steps, what
/// it is expected to take and where it stops. (CLI-008)
fn plan_json(plan: &Plan) -> serde_json::Value {
    let steps: Vec<serde_json::Value> = plan
        .steps
        .iter()
        .map(|step| {
            serde_json::json!({
                "action": step.action.name(),
                "scene_id": step.target.as_str(),
                "title": step.title,
                "model": step.model,
                "why": step.why,
                "tokens": step.usage.input + step.usage.output,
                "cost_usd": step.cost.map(dollars),
            })
        })
        .collect();
    let left: Vec<serde_json::Value> = plan
        .passed
        .iter()
        .map(|passed| serde_json::json!({ "title": passed.title, "why": passed.why }))
        .collect();
    serde_json::json!({
        "scope": plan.described,
        "model": plan.model,
        "resumes_run": plan.resumes,
        "steps": steps,
        "left": left,
        "tokens": plan.tokens(),
        "cost_usd": plan.cost().map(dollars),
        "budget_tokens": plan.limit_tokens,
        "budget_usd": (plan.limit_cost > 0).then(|| dollars(plan.limit_cost)),
        "problems": plan.problems,
    })
}

/// The plan as both commands print it: what it costs, then its steps.
pub(crate) fn show(plan: &Plan, models: &[Configured], out: &mut dyn std::io::Write) -> Result<(), String> {
    for line in harness::summary(plan, models) {
        writeln!(out, "{line}").map_err(shown)?;
    }
    if plan.steps.is_empty() {
        writeln!(out, "Nothing to do.").map_err(shown)?;
        return Ok(());
    }
    writeln!(out).map_err(shown)?;
    for (n, step) in plan.steps.iter().enumerate() {
        writeln!(out, "{}", harness::step_line(n + 1, step)).map_err(shown)?;
    }
    for passed in &plan.passed {
        writeln!(out, "      left     \"{}\": {}", passed.title, passed.why).map_err(shown)?;
    }
    writeln!(out).map_err(shown)
}

/// Run `storypnt run`. `asking` says whether there is a person at a
/// terminal to say yes.
/// `out` takes how the run ended and what it spent; `ask`, standard
/// error, takes the plan, the progress and the question put to a person,
/// so that standard output holds only the outcome. (CLI-007)
pub fn run(
    request: &Run,
    input: &mut dyn BufRead,
    out: &mut dyn std::io::Write,
    ask: &mut dyn std::io::Write,
    asking: bool,
) -> Result<(), String> {
    let mut models = config::load()?;
    harness::ask_vendors(&mut models);
    let mut story = Story::open(&request.story)?;
    let plan = plan_for(&mut story, request, &models)?;
    show(&plan, &models, ask)?;
    if plan.steps.is_empty() {
        return story.close();
    }
    if !plan.problems.is_empty() {
        return Err(format!("cannot start: {}", plan.problems.join("; ")));
    }
    if !request.yes {
        if !asking {
            return Err("a run waits for your yes: add --yes to start it without being asked".to_string());
        }
        out.flush().map_err(shown)?;
        write!(ask, "Start? [y/N] ").map_err(shown)?;
        ask.flush().map_err(shown)?;
        let mut answer = String::new();
        input
            .read_line(&mut answer)
            .map_err(|error| format!("cannot read the answer: {error}"))?;
        if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
            writeln!(out, "Not started.").map_err(shown)?;
            return story.close();
        }
    }
    let run = harness::start(&mut story, &plan)?;
    story.close()?;
    writeln!(ask, "Run {run} started.").map_err(shown)?;

    let mut ended: Option<(String, String)> = None;
    let mut printing: Result<(), std::io::Error> = Ok(());
    let mut outcome: Option<String> = None;
    let mut outcome_json = serde_json::Value::Null;
    harness::work(
        &request.story,
        run,
        &models,
        &Stop::new(),
        provider::WAIT,
        &mut |report| {
            let line = match report {
                Report::Step {
                    n,
                    of,
                    title,
                    model,
                    action,
                    brief_chars,
                } => Some(format!(
                    "[{n}/{of}] {}",
                    harness::begun(action, &title, &model, brief_chars)
                )),
                Report::Text(_) => None,
                Report::Ended {
                    state,
                    note,
                    tokens,
                    cost,
                    ..
                } => {
                    // A reading's note sums it up on its first line, and
                    // lists what it found on the lines after.
                    let mut lines = note.lines();
                    let mut shown = format!(
                        "        {state}: {} ({} tokens, {})",
                        lines.next().unwrap_or(""),
                        harness::counted(tokens),
                        prices::money(cost)
                    );
                    for line in lines {
                        shown.push_str(&format!(
                            "
          {line}"
                        ));
                    }
                    Some(shown)
                }
                Report::Done {
                    state,
                    note,
                    tokens,
                    cost,
                } => {
                    let line = match note.is_empty() {
                        true => format!("Run {run} {state}."),
                        false => format!("Run {run} {state}: {note}."),
                    };
                    outcome_json = serde_json::json!({
                        "run": run,
                        "state": state,
                        "note": note,
                        "tokens": tokens,
                        "cost_usd": dollars(cost),
                    });
                    ended = Some((state, note));
                    outcome = Some(format!(
                        "{line}\nSpent {} and {} tokens in all.",
                        prices::money(cost),
                        harness::counted(tokens)
                    ));
                    None
                }
            };
            if let Some(line) = line
                && printing.is_ok()
            {
                printing = writeln!(ask, "{line}");
            }
        },
    )?;
    printing.map_err(shown)?;
    match (request.json, outcome) {
        (true, _) if !outcome_json.is_null() => writeln!(out, "{outcome_json}").map_err(shown)?,
        (false, Some(outcome)) => writeln!(out, "{outcome}").map_err(shown)?,
        _ => {}
    }
    match ended {
        Some((state, _)) if state == "done" => Ok(()),
        Some((state, note)) => Err(format!(
            "run {run} {state}: {note}; storypnt run {} carries it on",
            cli::shell_word(&request.story)
        )),
        None => Err(format!("run {run} ended without saying how")),
    }
}

/// The plan for what `run` or `plan` was asked: the run that stopped before it
/// finished, carried on, unless a new one is asked for.
fn plan_for(story: &mut Story, request: &Run, models: &[Configured]) -> Result<Plan, String> {
    let mut plan = match harness::unfinished_run(story)? {
        Some(run) if !request.new => {
            if harness::held_elsewhere(&request.story, run.seq) {
                return Err(format!(
                    "run {} is at work in another storypnt: storypnt run carries it on once that one stops, or --new starts another",
                    run.seq
                ));
            }
            if !request.what.is_empty() || request.model.is_some() || request.no_extract || request.no_check {
                let world = story.world()?;
                let scope =
                    Scope::from_key(&run.scope).map_or_else(|| run.scope.clone(), |scope| scope.described(&world));
                return Err(format!(
                    "run {} ({scope}) has not finished: storypnt run {} carries it on, or --new starts another",
                    run.seq,
                    cli::shell_word(&request.story)
                ));
            }
            harness::plan_resume(story, &run, models)?
        }
        _ => {
            let world = story.world()?;
            let scope = harness::scope_named(&world, &request.what)?;
            let mut plan = match scope {
                Scope::Compare(scene) => harness::plan_compare(story, scene, models, &request.models)?,
                _ if request.models.iter().any(|model| Some(model) != request.models.first()) => {
                    return Err("only a comparison takes more than one --model: run STORY compare SCENE".to_string());
                }
                scope => harness::plan(story, scope, models, request.model.as_deref())?,
            };
            if request.no_extract {
                plan.leave_out(story, models, Action::Extract)?;
            }
            if request.no_check {
                plan.leave_out(story, models, Action::Check)?;
            }
            plan
        }
    };
    if let Some(budget) = &request.budget {
        plan.limit_cost = prices::read_dollars(budget)
            .filter(|budget| *budget > 0)
            .ok_or_else(|| format!("--budget takes dollars, such as 5 or 2.50, not {budget}"))?;
    }
    if let Some(budget) = &request.budget_tokens {
        let digits: String = budget.chars().filter(|c| !matches!(c, ',' | '_')).collect();
        plan.limit_tokens = digits
            .parse()
            .ok()
            .filter(|budget| *budget > 0)
            .ok_or_else(|| format!("--budget-tokens takes a number of tokens, not {budget}"))?;
    }
    Ok(plan)
}

//! `storypnt write`: a run with no terminal view, for a script, or for a
//! book left to draft on its own. It shows the plan, waits for the
//! author's yes (or `--yes`), then prints each step as it ends. (GEN-010,
//! CLI-002, SAFE-003)
//!
//! A run that stops before it finishes, at its limit or because storypnt
//! was killed, carries on where it was the next time `write` runs, after
//! a fresh plan of what is left and a fresh yes. (GEN-005)

use std::io::BufRead;

use crate::cli::{self, Write};
use crate::config::{self, Configured};
use crate::harness::{self, Action, Plan, Report, Scope};
use crate::model::Id;
use crate::provider::{self, Stop, prices};
use crate::tools::Story;
use crate::world::World;

/// Run `storypnt write`. `asking` says whether there is a person at a
/// terminal to say yes.
pub fn run(write: &Write, input: &mut dyn BufRead, out: &mut dyn std::io::Write, asking: bool) -> Result<(), String> {
    let models = config::load()?;
    let mut story = Story::open(&write.story)?;
    let plan = plan_for(&mut story, write, &models)?;
    let shown = |error: std::io::Error| format!("cannot write to the terminal: {error}");
    for line in harness::summary(&plan, &models) {
        writeln!(out, "{line}").map_err(shown)?;
    }
    if plan.steps.is_empty() {
        writeln!(out, "Nothing to do.").map_err(shown)?;
        return story.close();
    }
    writeln!(out).map_err(shown)?;
    for (n, step) in plan.steps.iter().enumerate() {
        writeln!(out, "{}", harness::step_line(n + 1, step)).map_err(shown)?;
    }
    for passed in &plan.passed {
        writeln!(out, "     left  \"{}\": {}", passed.title, passed.why).map_err(shown)?;
    }
    writeln!(out).map_err(shown)?;
    if !plan.problems.is_empty() {
        return Err(format!("cannot start: {}", plan.problems.join("; ")));
    }
    if !write.yes {
        if !asking {
            return Err("a run waits for your yes: add --yes to start it without being asked".to_string());
        }
        write!(out, "Start? [y/N] ").map_err(shown)?;
        out.flush().map_err(shown)?;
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
    writeln!(out, "Run {run} started.").map_err(shown)?;

    let mut ended: Option<(String, String)> = None;
    let mut printing: Result<(), std::io::Error> = Ok(());
    harness::work(
        &write.story,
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
                    "[{n}/{of}] {} \"{title}\" with {model}, from {} characters of brief",
                    doing(action),
                    harness::counted(brief_chars as u64)
                )),
                Report::Text(_) => None,
                Report::Ended {
                    state,
                    note,
                    tokens,
                    cost,
                    ..
                } => Some(format!(
                    "        {state}: {note} ({} tokens, {})",
                    harness::counted(tokens),
                    prices::money(cost)
                )),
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
                    ended = Some((state, note));
                    Some(format!(
                        "{line}\nSpent {} and {} tokens in all.",
                        prices::money(cost),
                        harness::counted(tokens)
                    ))
                }
            };
            if let Some(line) = line
                && printing.is_ok()
            {
                printing = writeln!(out, "{line}");
            }
        },
    )?;
    printing.map_err(shown)?;
    match ended {
        Some((state, _)) if state == "done" => Ok(()),
        Some((state, note)) => Err(format!(
            "run {run} {state}: {note}; storypnt write {} carries it on",
            cli::shell_word(&write.story)
        )),
        None => Err(format!("run {run} ended without saying how")),
    }
}

/// The plan for what `write` was asked: the run that stopped before it
/// finished, carried on, unless a new one is asked for.
fn plan_for(story: &mut Story, write: &Write, models: &[Configured]) -> Result<Plan, String> {
    let mut plan = match harness::unfinished_run(story)? {
        Some(run) if !write.new => {
            if !write.what.is_empty() || write.model.is_some() {
                let world = story.world()?;
                let scope =
                    Scope::from_key(&run.scope).map_or_else(|| run.scope.clone(), |scope| scope.described(&world));
                return Err(format!(
                    "run {} ({scope}) has not finished: storypnt write {} carries it on, or --new starts another",
                    run.seq,
                    cli::shell_word(&write.story)
                ));
            }
            harness::plan_resume(story, &run, models)?
        }
        _ => {
            let world = story.world()?;
            let scope = scope_of(&world, &write.what)?;
            harness::plan(story, scope, models, write.model.as_deref())?
        }
    };
    if let Some(limit) = &write.limit {
        plan.limit_cost = prices::read_dollars(limit)
            .filter(|limit| *limit > 0)
            .ok_or_else(|| format!("--limit takes dollars, such as 5 or 2.50, not {limit}"))?;
    }
    if let Some(limit) = &write.limit_tokens {
        let digits: String = limit.chars().filter(|c| !matches!(c, ',' | '_')).collect();
        plan.limit_tokens = digits
            .parse()
            .ok()
            .filter(|limit| *limit > 0)
            .ok_or_else(|| format!("--limit-tokens takes a number of tokens, not {limit}"))?;
    }
    Ok(plan)
}

/// What the words after the story name: the book, the stale scenes, or a
/// chapter, part or scene by its name.
pub fn scope_of(world: &World, what: &[String]) -> Result<Scope, String> {
    let words: Vec<&str> = what.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] | ["book"] => Ok(Scope::Book),
        ["stale"] => Ok(Scope::Stale),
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
            "write drafts the book, stale, or a chapter, part or scene and its name, not \"{}\"",
            what.join(" ")
        )),
    }
}

/// What a step is doing, for its line.
fn doing(action: Action) -> &'static str {
    match action {
        Action::Draft => "drafting",
        Action::Seam => "seaming",
        Action::Revise => "revising",
        Action::Keep => "keeping",
    }
}

//! A run as asked for: what `storypnt run` and `storypnt plan` read from
//! their command line, and the `run` and `plan` tools from their
//! arguments, planned the same way and told in the same object. (CLI-013)

use std::path::Path;

use serde_json::{Value as Json, json};

use super::{Action, Plan, Scope, plan, plan_compare, plan_resume, scope_named, unfinished_run};
use crate::config::Configured;
use crate::provider::prices;
use crate::tools::Story;

/// What a run was asked to do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Asked {
    /// What to draft, as words: empty for the book, or `book`, `stale`,
    /// or `chapter`, `part` or `scene` and a name.
    pub what: Vec<String>,
    /// What to draft, worked out already: the tools name a scene, chapter
    /// or part by id, not by name. Used instead of `what` when given.
    pub scope: Option<Scope>,
    /// Every model asked for, in order: more than one only to compare.
    /// The last one given is the one used.
    pub models: Vec<String>,
    /// The budgets as given: dollars, and tokens.
    pub budget: Option<String>,
    pub budget_tokens: Option<String>,
    /// Start a new run even though one stopped before it finished.
    pub new: bool,
    /// Leave out the readings of what each scene established, and of how
    /// it stands against its limits and the records.
    pub no_extract: bool,
    pub no_check: bool,
    /// Send what needs no other step's output in a vendor's batch.
    /// (MODEL-011)
    pub batch: bool,
}

impl Asked {
    fn model(&self) -> Option<&str> {
        self.models.last().map(String::as_str)
    }

    fn narrowed(&self) -> bool {
        !self.what.is_empty() || self.scope.is_some() || !self.models.is_empty() || self.no_extract || self.no_check
    }
}

/// The plan for what was asked: the run that stopped before it finished,
/// carried on, unless a new one is asked for. `path` is the story's file,
/// for whether another storypnt holds the run, and for what to type.
pub fn plan_asked(story: &mut Story, path: &Path, asked: &Asked, models: &[Configured]) -> Result<Plan, String> {
    let typed = crate::cli::shell_word(path);
    let mut plan = match unfinished_run(story)? {
        Some(run) if !asked.new => {
            if super::held_elsewhere(path, run.seq) {
                return Err(format!(
                    "run {} is at work in another storypnt: storypnt run carries it on once that one stops, or --new starts another",
                    run.seq
                ));
            }
            if asked.narrowed() {
                let world = story.world()?;
                let scope =
                    Scope::from_key(&run.scope).map_or_else(|| run.scope.clone(), |scope| scope.described(&world));
                return Err(format!(
                    "run {} ({scope}) has not finished: storypnt run {typed} carries it on, or --new starts another",
                    run.seq
                ));
            }
            plan_resume(story, &run, models)?
        }
        _ => {
            let scope = match &asked.scope {
                Some(scope) => scope.clone(),
                None => scope_named(&*story.world()?, &asked.what)?,
            };
            let mut plan = match scope {
                Scope::Compare(scene) => plan_compare(story, scene, models, &asked.models)?,
                _ if asked.models.iter().any(|model| Some(model) != asked.models.first()) => {
                    return Err("only a comparison takes more than one --model: run STORY compare SCENE".to_string());
                }
                scope => plan(story, scope, models, asked.model())?,
            };
            if asked.no_extract {
                plan.leave_out(story, models, Action::Extract)?;
            }
            if asked.no_check {
                plan.leave_out(story, models, Action::Check)?;
            }
            if asked.batch {
                plan.batch(story, models)?;
            }
            plan
        }
    };
    if let Some(budget) = &asked.budget {
        plan.limit_cost = prices::read_dollars(budget)
            .filter(|budget| *budget > 0)
            .ok_or_else(|| format!("--budget takes dollars, such as 5 or 2.50, not {budget}"))?;
    }
    if let Some(budget) = &asked.budget_tokens {
        let digits: String = budget.chars().filter(|c| !matches!(c, ',' | '_')).collect();
        plan.limit_tokens = digits
            .parse()
            .ok()
            .filter(|budget| *budget > 0)
            .ok_or_else(|| format!("--budget-tokens takes a number of tokens, not {budget}"))?;
    }
    Ok(plan)
}

/// Millionths of a dollar as dollars, for JSON.
pub fn dollars(millionths: u64) -> f64 {
    millionths as f64 / 1_000_000.0
}

/// The plan as one object: what it covers, its steps, what it is expected
/// to take and where it stops. (CLI-008) `titled` says whether the
/// author's words may be given, each step's title and why, and what the
/// plan covers: an agent without the content power gets ids, models and
/// figures alone. (SAFE-016)
pub fn plan_json(plan: &Plan, titled: bool) -> Json {
    let steps: Vec<Json> = plan
        .steps
        .iter()
        .map(|step| {
            let mut item = json!({
                "action": step.action.name(),
                "scene_id": step.target.as_str(),
                "model": step.model,
                "tokens": step.usage.input + step.usage.output,
                "cost_usd": step.cost.map(dollars),
                "batched": step.batched,
            });
            if titled {
                item["title"] = json!(step.title);
                item["why"] = json!(step.why);
            }
            item
        })
        .collect();
    let left: Vec<Json> = plan
        .passed
        .iter()
        .map(|passed| match titled {
            true => json!({ "title": passed.title, "why": passed.why }),
            false => json!({}),
        })
        .collect();
    let mut json = json!({
        "model": plan.model,
        "resumes_run": plan.resumes,
        "steps": steps,
        "tokens": plan.tokens(),
        "cost_usd": plan.cost().map(dollars),
        "budget_tokens": plan.limit_tokens,
        "budget_usd": (plan.limit_cost > 0).then(|| dollars(plan.limit_cost)),
        "problems": plan.problems,
        "batched": plan.batched(),
        "in_order": plan.in_order,
    });
    match titled {
        true => {
            json["scope"] = json!(plan.described);
            json["left"] = json!(left);
        }
        false => json["left"] = json!(left.len()),
    }
    json
}

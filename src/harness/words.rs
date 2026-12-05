//! A plan in words, as the faces show it before the author says yes: which
//! models, sold by whom, how much text goes to them, what it is expected
//! to cost, and where the run will stop. (SAFE-003, SAFE-004)

use super::plan::{Action, Plan, Step};
use crate::config::Configured;
use crate::provider::{Model, Source, prices};

/// The head of a plan, a line each: what it covers, each model and its
/// price, how much is sent and written, the estimate, the limit, what it
/// leaves alone, and anything that stops it from starting.
pub fn summary(plan: &Plan, models: &[Configured]) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(match plan.resumes {
        Some(run) => format!("Carry on run {run}: {}.", plan.described),
        None => format!("Draft {}.", plan.described),
    });
    let used: Vec<&Model> = plan
        .models()
        .into_iter()
        .filter_map(|name| models.iter().find(|configured| configured.model.name == name))
        .map(|configured| &configured.model)
        .collect();
    for model in &used {
        lines.push(format!("  {}: {}, {}", model.name, model.signature(), priced(model)));
    }
    if plan.steps.is_empty() {
        return lines;
    }
    let counts: Vec<String> = Action::ALL
        .into_iter()
        .filter_map(|action| {
            let n = plan.steps.iter().filter(|step| step.action == action).count();
            (n > 0).then(|| format!("{n} to {}", action.name()))
        })
        .collect();
    lines.push(format!("  {}: {}.", scenes(plan.steps.len()), counts.join(", ")));
    let sent: usize = plan
        .steps
        .iter()
        .filter(|step| step.action != Action::Keep)
        .map(|step| step.brief_chars)
        .sum();
    let words: u64 = plan.steps.iter().map(|step| step.words).sum();
    let local = used.iter().all(|model| model.is_local());
    lines.push(format!(
        "  Sends {} characters of briefs{}, and writes about {} words.",
        counted(sent as u64),
        if local { ", which stay on this machine" } else { "" },
        counted(words)
    ));
    let tokens = counted(plan.tokens());
    lines.push(match plan.cost() {
        Some(0) => format!("  About {tokens} tokens in all, at no cost."),
        Some(cost) if plan.saved() > 0 => format!(
            "  Estimate: {}, about {tokens} tokens in all; the vendor's cache saves about {}.",
            prices::money(cost),
            prices::money(plan.saved())
        ),
        Some(cost) => format!("  Estimate: {}, about {tokens} tokens in all.", prices::money(cost)),
        None => format!("  About {tokens} tokens in all; what they cost is not known."),
    });
    lines.push(match plan.limit_cost {
        0 => format!("  Stops at {} tokens.", counted(plan.limit_tokens)),
        cost => format!(
            "  Stops at {} or {} tokens, whichever comes first.",
            prices::money(cost),
            counted(plan.limit_tokens)
        ),
    });
    if !plan.passed.is_empty() {
        lines.push(format!("  Left as they are: {}.", scenes(plan.passed.len())));
    }
    if plan.current > 0 {
        let are = if plan.current == 1 { "is" } else { "are" };
        lines.push(format!("  {} {are} drafted and current.", scenes(plan.current)));
    }
    for problem in &plan.problems {
        lines.push(format!("  Cannot start: {problem}."));
    }
    lines
}

/// One step as a list shows it: its number, what it does, to which scene,
/// with which model, why, and what it is expected to cost.
pub fn step_line(n: usize, step: &Step) -> String {
    let cost = match (step.action, step.cost) {
        (Action::Keep, _) => "no cost".to_string(),
        (_, Some(0)) => format!("{} tokens", counted(step.usage.input + step.usage.output)),
        (_, Some(cost)) => prices::money(cost),
        (_, None) => format!("{} tokens", counted(step.usage.input + step.usage.output)),
    };
    format!(
        "{n:>4}  {:<6}  \"{}\" with {}: {} ({cost})",
        step.action.name(),
        step.title,
        step.model,
        step.why
    )
}

/// What a model costs, and where that figure comes from. (MODEL-004)
fn priced(model: &Model) -> String {
    match model.price() {
        Some((_, Source::Local)) => Source::Local.described(),
        Some((prices, source)) => format!(
            "{} in, {} out a million tokens, {}",
            prices::per_million_shown(prices.input),
            prices::per_million_shown(prices.output),
            source.described()
        ),
        None => "price not known: price_in and price_out in providers.ini say it".to_string(),
    }
}

fn scenes(n: usize) -> String {
    match n {
        1 => "1 scene".to_string(),
        n => format!("{n} scenes"),
    }
}

/// A count with its thousands marked: `12,400`.
pub fn counted(n: u64) -> String {
    crate::world::thousands(n.min(i64::MAX as u64) as i64)
}

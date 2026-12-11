//! `storypnt allow STORY [POWERS]`: which powers this machine lets an
//! agent hold for a story. An agent started with a power gets it only
//! where this allows it too. (AGENT-011)
//!
//! Granting is trust, so a person does it, at a terminal, by typing the
//! story's name: never with `--yes`, never from an agent. Taking a power
//! away only narrows what agents may do, so it asks nothing.

use std::io::BufRead;
use std::path::Path;

use crate::policy::{Power, StoryKey, Trust};
use crate::tools::Story;

/// Show, or set, the powers this machine allows agents for the story at
/// `path`. `powers` replaces what was allowed; `None` shows it.
pub fn run(path: &Path, powers: Option<&[Power]>) -> Result<(), String> {
    use std::io::IsTerminal;
    let at_terminal = std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
    let mut input = std::io::stdin().lock();
    allow(
        path,
        powers,
        &Trust::here(),
        at_terminal.then_some(&mut input as &mut dyn BufRead),
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    )
}

/// `allow` with what it reads and writes given: `input` is the person at
/// a terminal, if there is one.
pub fn allow(
    path: &Path,
    powers: Option<&[Power]>,
    trust: &Trust,
    input: Option<&mut dyn BufRead>,
    out: &mut dyn std::io::Write,
    ask: &mut dyn std::io::Write,
) -> Result<(), String> {
    let story = Story::open(path)?;
    let key = StoryKey::of(&story, path)?;
    story.close()?;
    let name = story_name(path);
    let shown = |error: std::io::Error| format!("cannot write to the terminal: {error}");
    let Some(wanted) = powers else {
        writeln!(out, "{}", allowed_line(trust, &key)).map_err(shown)?;
        return Ok(());
    };
    let granting: Vec<Power> = wanted
        .iter()
        .copied()
        .filter(|power| !trust.allows(&key, *power))
        .collect();
    if !granting.is_empty() {
        let Some(input) = input else {
            return Err("allowing a power is for a person at a terminal, who types the story's name".to_string());
        };
        let names: Vec<&str> = granting.iter().map(|power| power.name()).collect();
        writeln!(
            ask,
            "Agents started with {} on {} will be able to {}.",
            granting.iter().map(|power| power.flag()).collect::<Vec<_>>().join(" "),
            path.display(),
            names
                .iter()
                .map(|name| what_it_lets(name))
                .collect::<Vec<_>>()
                .join(", ")
        )
        .map_err(shown)?;
        write!(ask, "Type the story's name ({name}) to allow it: ").map_err(shown)?;
        ask.flush().map_err(shown)?;
        let mut typed = String::new();
        input
            .read_line(&mut typed)
            .map_err(|error| format!("cannot read the answer: {error}"))?;
        if typed.trim() != name {
            return Err(format!("not allowed: what was typed is not {name}"));
        }
    }
    for power in Power::ALL {
        trust.set_allowed(&key, power, wanted.contains(&power))?;
    }
    writeln!(out, "{}", allowed_line(trust, &key)).map_err(shown)?;
    Ok(())
}

/// The name a person types to grant a power: the story file's name,
/// without its ending, as storypnt shows it.
fn story_name(path: &Path) -> String {
    path.file_stem().map_or_else(
        || path.display().to_string(),
        |stem| stem.to_string_lossy().into_owned(),
    )
}

fn what_it_lets(power: &str) -> &'static str {
    match power {
        "content" => "read the story's text",
        "direct" => "change it without waiting in Review",
        _ => "start runs that cost money",
    }
}

/// `tides.storypnt  allow content direct`, or `allow nothing`.
fn allowed_line(trust: &Trust, key: &StoryKey) -> String {
    let allowed: Vec<&str> = Power::ALL
        .into_iter()
        .filter(|power| trust.allows(key, *power))
        .map(Power::name)
        .collect();
    let allowed = if allowed.is_empty() {
        "nothing".to_string()
    } else {
        allowed.join(" ")
    };
    format!("{}  allow {allowed}", key.path.display())
}

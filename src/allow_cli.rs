//! `storypnt config set STORY --allow POWERS`, `--deny POWERS`, and
//! `config show STORY`: which powers this machine lets an agent hold for
//! a story, kept in `allow.ini`. An agent gets a power only where this
//! allows it too (AGENT-017); with nothing set, a story allows direct and
//! spend, and not content (convention A20).
//!
//! Granting is trust, so a person does it, at a terminal, by typing the
//! story's name: never with `--yes`, never from an agent. Taking a power
//! away only narrows what agents may do, so it asks nothing.

use std::io::BufRead;
use std::path::Path;

use crate::policy::{Power, StoryKey, Trust};
use crate::tools::Story;

/// What `config set` changes: powers turned on, every power turned off
/// (`--allow none`), or powers turned off.
pub enum Change {
    Allow(Vec<Power>),
    Nothing,
    Deny(Vec<Power>),
}

/// Show, or change, the powers this machine allows agents for the story
/// at `path`; `None` shows them.
/// `input` is standard input, already held by the caller; it is read
/// only when a person is at a terminal to answer.
pub fn run(path: &Path, change: Option<Change>, input: &mut dyn BufRead) -> Result<(), String> {
    use std::io::IsTerminal;
    let at_terminal = std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
    let trust = Trust::here();
    // Only the person's folder as the system reports it is read: with no answer,
    // there is nowhere an allowance would be honoured. (Convention A12)
    trust.file()?;
    allow(
        path,
        change,
        &trust,
        at_terminal.then_some(input),
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    )
}

/// `allow` with what it reads and writes given: `input` is the person at
/// a terminal, if there is one.
pub fn allow(
    path: &Path,
    change: Option<Change>,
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
    // A file that cannot be read is said, naming it, not taken as empty.
    let allowed = trust.allowed_or_why(&key)?;
    let Some(change) = change else {
        writeln!(out, "{}", allowed_line(&key, &allowed)).map_err(shown)?;
        return Ok(());
    };
    let wanted: Vec<Power> = match &change {
        Change::Allow(powers) => Power::ALL
            .into_iter()
            .filter(|power| allowed.contains(power) || powers.contains(power))
            .collect(),
        Change::Nothing => Vec::new(),
        Change::Deny(powers) => allowed
            .iter()
            .copied()
            .filter(|power| !powers.contains(power))
            .collect(),
    };
    let wanted = &wanted;
    let granting: Vec<Power> = wanted
        .iter()
        .copied()
        .filter(|power| !allowed.contains(power))
        .collect();
    if !granting.is_empty() {
        let Some(input) = input else {
            return Err("allowing a power is for a person at a terminal, who types the story's name".to_string());
        };
        let names: Vec<&str> = granting.iter().map(|power| power.name()).collect();
        writeln!(
            ask,
            "Agents on {} will be able to {}.",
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
    trust.set(&key, wanted)?;
    writeln!(out, "{}", allowed_line(&key, &trust.allowed_or_why(&key)?)).map_err(shown)?;
    Ok(())
}

/// The name a person types to grant a power: the story file's name,
/// without its ending, as storypnt shows it.
pub fn story_name(path: &Path) -> String {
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
fn allowed_line(key: &StoryKey, powers: &[Power]) -> String {
    let allowed: Vec<&str> = Power::ALL
        .into_iter()
        .filter(|power| powers.contains(power))
        .map(Power::name)
        .collect();
    let allowed = if allowed.is_empty() {
        "nothing".to_string()
    } else {
        allowed.join(" ")
    };
    format!("{}  allow {allowed}", key.path.display())
}

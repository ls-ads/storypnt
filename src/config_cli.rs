//! `storypnt config`: add, list, show, edit, check and remove models in
//! `providers.ini`, by flags or by answering questions, in the manner of
//! gridpnt's own `config`. (CLI-017)

use std::io::{BufRead, Write};
use std::path::Path;

use crate::config::{self, Section};
use crate::provider::{self, Wire, address, prices};

pub const USAGE: &str = "\
storypnt config — the models storypnt may call, in providers.ini (never keys)

Usage:
  storypnt config                   where providers.ini is, and its models
  storypnt config set NAME [FLAGS]  add a model, or change one (asks for what the flags leave out)
  storypnt config list              list the models
  storypnt config show NAME         print one model's section
  storypnt config check [NAME]      check providers.ini; with NAME, ask the vendor about the model,
                                    or start the agent program and see that it is signed in
  storypnt config edit              edit a copy of providers.ini in $VISUAL or $EDITOR; it
                                    replaces the file only once it checks out
  storypnt config remove NAME [--yes]
                                    remove a model (asks first, unless --yes)
  storypnt config path              print where providers.ini is
  storypnt config set STORY --allow POWERS
                                    the powers agents may hold for a story on this machine:
                                    content, direct, spend, with commas, or none; granting
                                    asks you to type the story's name at a terminal
  storypnt config show STORY        the powers allowed for a story (a name ending .storypnt)

Flags for add (--price-in=4 works as --price-in 4):
  --api API            anthropic, openai, compatible (Chat Completions), gemini,
                       or agent: a vendor's own agent program, on your subscription
  --model ID           the vendor's name for the model, such as claude-opus-5-5
  --endpoint URL       where it answers; needed for compatible, such as http://localhost:11434/v1
  --command CMD        for agent: what starts the program speaking the Agent
                       Client Protocol, such as codex-acp
  --vendor NAME        who sells it, kept with each version it writes (else from the api or url)
  --key-env VAR        the environment variable holding the key (else the vendor's usual one)
  --env-file PATH      an env file to read --key-env's variable from first
  --key-command CMD    a command that prints the key, such as a password manager's
  --price-in DOLLARS   dollars a million tokens sent, if not storypnt's table's
  --price-out DOLLARS  dollars a million tokens written back
  --price-cache DOLLARS  dollars a million tokens read from the vendor's cache
  --for JOBS           the jobs it is for: draft, check, extract (else all)
  --above 'KEY BAND'   it drafts every scene above this content level, such as 'sex 2'
  --default yes        the model to use when nothing says which
  -f, --force          change a model that is set up already without asking

A key never goes in providers.ini: storypnt reads it from the environment
or from the command's output each time it calls the model, and keeps it
nowhere. An agent program needs no key: it is signed in in its own way.";

/// How an error that is the words' fault, not the set-up's, begins, so
/// that it exits 2 as every usage error does. `main` takes it off.
/// (CLI-007)
pub const MISUSED: &str = "usage: ";

fn usage(why: impl std::fmt::Display) -> String {
    format!("{MISUSED}{why}")
}

/// Run `storypnt config` with the words after it. `input` answers the
/// questions `set` and `remove` ask on `asks`, standard error, when
/// `asking` (a person is at a terminal). (CLI-007)
pub fn run(
    args: &[String],
    input: &mut dyn BufRead,
    out: &mut dyn Write,
    asks: &mut dyn Write,
    asking: bool,
) -> Result<(), String> {
    let path = config::path().ok_or("cannot tell where providers.ini goes: no home folder is set")?;
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let written = |error: std::io::Error| format!("cannot write: {error}");
    match words.as_slice() {
        [] => {
            writeln!(out, "{}", path.display()).map_err(written)?;
            list(&path, out)
        }
        ["-h" | "--help"] => writeln!(out, "{USAGE}").map_err(written),
        ["path"] => writeln!(out, "{}", path.display()).map_err(written),
        ["list"] => list(&path, out),
        ["ls", ..] => Err(usage(
            "`config ls` is now `config list`, as every datapnt tool names it",
        )),
        ["rm", ..] => Err(usage(
            "`config rm` is now `config remove`, as every datapnt tool names it",
        )),
        // --allow marks the name as a story's, not a model's. (AGENT-017)
        // One word for one meaning across the family: the old one is
        // refused, naming the new. (CLI-017)
        ["add", ..] => Err(usage(
            "`config add` is now `config set`, as every datapnt tool names it",
        )),
        ["set", story, "--allow", powers] => allowance(story, Some((true, powers)), input),
        ["set", story, flag] if flag.starts_with("--allow=") => {
            allowance(story, flag.strip_prefix("--allow=").map(|powers| (true, powers)), input)
        }
        ["set", _, "--allow"] => Err(usage("--allow takes powers: content, direct, spend, or none")),
        // Turning a power off narrows, so it asks nothing. (Convention A20)
        ["set", story, "--deny", powers] => allowance(story, Some((false, powers)), input),
        ["set", story, flag] if flag.starts_with("--deny=") => {
            allowance(story, flag.strip_prefix("--deny=").map(|powers| (false, powers)), input)
        }
        ["set", _, "--deny"] => Err(usage("--deny takes powers: content, direct, spend")),
        ["show", story] if is_story(story) => allowance(story, None, input),
        ["show", name] => {
            let sections = config::parse(&read(&path)?);
            let section = find(&sections, name)?;
            for line in config::section_lines(section) {
                writeln!(out, "{line}").map_err(written)?;
            }
            // What its `api` means, as a comment the file would accept.
            if let Some(means) = api_means(section) {
                writeln!(out, "; api: {means}").map_err(written)?;
            }
            Ok(())
        }
        ["remove", name] | ["remove", name, "--yes" | "-y"] | ["remove", "--yes" | "-y", name] => {
            let text = read(&path)?;
            find(&config::parse(&text), name)?;
            // Asked first, as removing cannot be undone. (CLI-017)
            let yes = words.iter().any(|word| *word == "--yes" || *word == "-y");
            if !yes {
                if !asking {
                    return Err(format!(
                        "removing {name} waits for your yes: add --yes to remove it without being asked"
                    ));
                }
                let answer = ask(input, asks, &format!("Remove {name}? (y/N)"), None)?;
                if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
                    return writeln!(out, "{name} is left as it was").map_err(written);
                }
            }
            write(&path, &config::with_section(&text, name, &[]))?;
            writeln!(out, "removed {name}").map_err(written)
        }
        ["check"] => {
            let models = config::models(&config::parse(&read(&path)?))?;
            writeln!(out, "providers.ini is fine: {}", count(models.len())).map_err(written)
        }
        ["check", name] => check(&path, name, out),
        ["edit"] => edit(&path, out),
        ["set", rest @ ..] => add(&path, rest, input, out, asks, asking),
        _ => Err(usage(format!(
            "cannot read that: try storypnt config --help\n\n{USAGE}"
        ))),
    }
}

/// `storypnt --json config ...`: the answer as one object. The models
/// and the settings of one come as fields; what the other commands say
/// comes as its lines, under `said`. Nothing is ever asked: `--json` is
/// for a script. (CLI-008)
pub fn run_json(args: &[String]) -> Result<serde_json::Value, String> {
    use serde_json::json;
    let path = config::path().ok_or("cannot tell where providers.ini goes: no home folder is set")?;
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["path"] => Ok(json!({ "path": path.display().to_string() })),
        ["ls", ..] => Err("`config ls` is now `config list`, as every datapnt tool names it".to_string()),
        ["rm", ..] => Err("`config rm` is now `config remove`, as every datapnt tool names it".to_string()),
        [] | ["list"] => {
            let models = config::models(&config::parse(&read(&path)?))?;
            let items: Vec<serde_json::Value> = models
                .iter()
                .map(|configured| {
                    let model = &configured.model;
                    json!({
                        "name": model.name,
                        "model": model.id,
                        "vendor": model.vendor,
                        "local": model.is_local(),
                        "default": configured.default,
                        "for": configured.jobs.iter().map(|job| job.name()).collect::<Vec<_>>(),
                    })
                })
                .collect();
            Ok(json!({ "path": path.display().to_string(), "items": items, "next_cursor": null }))
        }
        ["show", name] if !is_story(name) => {
            let sections = config::parse(&read(&path)?);
            let section = find(&sections, name)?;
            let settings: serde_json::Map<String, serde_json::Value> = config::SETTINGS
                .iter()
                .filter_map(|key| section.get(key).map(|value| (key.to_string(), json!(value))))
                .collect();
            Ok(json!({ "name": name, "settings": settings, "api_means": api_means(section) }))
        }
        _ => {
            let mut said = Vec::new();
            run(args, &mut std::io::empty(), &mut said, &mut std::io::sink(), false)?;
            let said = String::from_utf8_lossy(&said);
            Ok(json!({ "said": said.lines().filter(|line| !line.is_empty()).collect::<Vec<_>>() }))
        }
    }
}

/// What a model's `api` stands for, if it names one storypnt knows.
fn api_means(section: &config::Section) -> Option<&'static str> {
    section
        .get("api")
        .and_then(crate::provider::Wire::from_name)
        .map(crate::provider::Wire::means)
}

/// Whether a name given to `config show` is a story's: models are not
/// named so.
fn is_story(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case("storypnt"))
}

/// Show what a story allows, or change it: `--allow` turns powers on,
/// `--allow none` turns every one off, and `--deny` turns those named off.
fn allowance(story: &str, change: Option<(bool, &str)>, input: &mut dyn BufRead) -> Result<(), String> {
    use crate::allow_cli::Change;
    let change = match change {
        None => None,
        Some((true, "none")) => Some(Change::Nothing),
        Some((on, given)) => {
            let powers = crate::policy::Power::parse_list(given)?;
            Some(match on {
                true => Change::Allow(powers),
                false => Change::Deny(powers),
            })
        }
    };
    crate::allow_cli::run(Path::new(story), change, input)
}

fn read(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

/// Write the file whole: beside it first, then moved in place.
fn write(path: &Path, text: &str) -> Result<(), String> {
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    crate::folders::write_lines(path, &lines)
}

fn find<'a>(sections: &'a [Section], name: &str) -> Result<&'a Section, String> {
    sections
        .iter()
        .find(|section| section.name == name)
        .ok_or(format!("no model is called {name}: storypnt config list shows them"))
}

fn count(n: usize) -> String {
    match n {
        1 => "1 model".to_string(),
        n => format!("{n} models"),
    }
}

/// Each model on a line: its name, the vendor's id, who sells it and what
/// it costs, with where the price comes from.
fn list(path: &Path, out: &mut dyn Write) -> Result<(), String> {
    let models = config::models(&config::parse(&read(path)?))?;
    let written = |error: std::io::Error| format!("cannot write: {error}");
    if models.is_empty() {
        return writeln!(out, "no models yet: storypnt config set NAME").map_err(written);
    }
    for configured in &models {
        let model = &configured.model;
        let price = match model.price() {
            Some((prices, source)) if prices == prices::Prices::FREE => source.described(),
            Some((prices, source)) => format!(
                "{} in, {} out a million tokens, {}",
                prices::per_million_shown(prices.input),
                prices::per_million_shown(prices.output),
                source.described()
            ),
            None => "price unknown: add price_in and price_out".to_string(),
        };
        let mut notes = Vec::new();
        if configured.default {
            notes.push("default".to_string());
        }
        if !configured.jobs.is_empty() {
            let jobs: Vec<&str> = configured.jobs.iter().map(|job| job.name()).collect();
            notes.push(format!("for {}", jobs.join(", ")));
        }
        if let Some((key, level)) = &configured.above {
            notes.push(format!("drafts scenes above {key} {level}"));
        }
        let notes = if notes.is_empty() {
            String::new()
        } else {
            format!(" [{}]", notes.join("; "))
        };
        writeln!(out, "{}  {}  {}{notes}", model.name, model.signature(), price).map_err(written)?;
    }
    Ok(())
}

/// Check the file, then ask the vendor about one model: whether the key
/// works and the model is there, and its limits. No story text is sent
/// and nothing is charged.
fn check(path: &Path, name: &str, out: &mut dyn Write) -> Result<(), String> {
    let models = config::models(&config::parse(&read(path)?))?;
    let configured = models
        .iter()
        .find(|model| model.model.name == name)
        .ok_or(format!("no model is called {name}: storypnt config list shows them"))?;
    let model = &configured.model;
    let written = |error: std::io::Error| format!("cannot write: {error}");
    if model.wire == Wire::Agent {
        let said = provider::about_program(model, provider::WAIT)?;
        writeln!(out, "{name}: {said} answers, and is signed in").map_err(written)?;
        let costs = prices::Source::Subscription.described();
        return writeln!(out, "  drafts {costs}").map_err(written);
    }
    // With no key, the way that works without one. (MODEL-002)
    let key = model
        .key
        .borrow()
        .map_err(|message| match model.wire.by_subscription() {
            Some(instead) => format!("{message}; {instead}: see storypnt config --help for --api agent"),
            None => message,
        })?;
    let about = provider::about(model, key.as_ref(), provider::WAIT)?;
    writeln!(out, "{name}: {} answers", model.vendor).map_err(written)?;
    let (context, max_output) = match (about.context, about.max_output) {
        (None, None) => match prices::listed_limits(&model.id) {
            Some((context, output)) => (
                format!(
                    "{} tokens (storypnt's table, {})",
                    thousands(context),
                    prices::TABLE_DATE
                ),
                format!("{} tokens (storypnt's table)", thousands(output)),
            ),
            None => ("not said".to_string(), "not said".to_string()),
        },
        (context, output) => (
            context.map_or("not said".to_string(), |n| format!("{} tokens", thousands(n))),
            output.map_or("not said".to_string(), |n| format!("{} tokens", thousands(n))),
        ),
    };
    writeln!(out, "  reads up to {context}").map_err(written)?;
    writeln!(out, "  writes up to {max_output}").map_err(written)?;
    // What was just asked stands for the vendor here; the author's own
    // word still comes first.
    let asked = provider::Model {
        said: about.clone(),
        ..model.clone()
    };
    if let Some((tools, source)) = asked.tools() {
        let can = if tools { "can" } else { "cannot" };
        let says = match source {
            prices::Source::Author => "as providers.ini says".to_string(),
            prices::Source::Vendor => "as its vendor says".to_string(),
            _ => format!("by storypnt's table of {}", prices::TABLE_DATE),
        };
        writeln!(
            out,
            "  {can} use tools, {says}, so a talk with it {}",
            if tools { "works" } else { "is refused" }
        )
        .map_err(written)?;
    }
    // The author's own price wins over the vendor's, and the vendor's
    // over storypnt's table.
    let price = match (model.prices, about.prices, model.price()) {
        (Some(prices), _, _) => describe(prices, prices::Source::Author),
        (None, Some(prices), _) => describe(prices, prices::Source::Vendor),
        (None, None, Some((prices, source))) => describe(prices, source),
        (None, None, None) => "unknown: add price_in and price_out to its section".to_string(),
    };
    writeln!(out, "  costs {price}").map_err(written)
}

fn describe(prices: prices::Prices, source: prices::Source) -> String {
    if prices == prices::Prices::FREE {
        return source.described();
    }
    format!(
        "{} in and {} out a million tokens, {}",
        prices::per_million_shown(prices.input),
        prices::per_million_shown(prices.output),
        source.described()
    )
}

fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Open a copy of the file in the author's editor, and put it in the
/// file's place only once it checks out: a mistake never leaves storypnt
/// unable to read its models. A copy that does not check out is kept,
/// and the next edit opens it again. (CLI-017)
fn edit(path: &Path, out: &mut dyn Write) -> Result<(), String> {
    let copy = path.with_file_name("providers.ini.edit");
    if !copy.exists() {
        let text = match path.exists() {
            true => read(path)?,
            false => "; storypnt's models: storypnt config --help says what goes here\n".to_string(),
        };
        write(&copy, &text)?;
    }
    // The same editor as `e` in the terminal view, run the same way.
    crate::tui::editor::open(&copy)?;
    let models = config::models(&config::parse(&read(&copy)?)).map_err(|why| {
        format!(
            "{why}\nproviders.ini is left as it was; storypnt config edit opens your copy again, {}",
            copy.display()
        )
    })?;
    std::fs::rename(&copy, path)
        .map_err(|error| format!("cannot put the copy in place of {}: {error}", path.display()))?;
    writeln!(out, "providers.ini is fine: {}", count(models.len())).map_err(|error| format!("cannot write: {error}"))
}

/// The settings `add` takes as flags, and the question it asks for each
/// one it needs and was not given.
const FLAGS: &[(&str, &str)] = &[
    ("api", "api"),
    ("model", "model"),
    // The endpoint is kept as `url` in providers.ini. (Convention A9)
    ("endpoint", "url"),
    ("command", "command"),
    ("vendor", "vendor"),
    ("key-env", "key_env"),
    ("env-file", "env_file"),
    ("key-command", "key_command"),
    ("price-in", "price_in"),
    ("price-out", "price_out"),
    ("price-cache", "price_cache"),
    ("for", "for"),
    ("above", "above"),
    ("default", "default"),
];

fn add(
    path: &Path,
    args: &[&str],
    input: &mut dyn BufRead,
    out: &mut dyn Write,
    asks: &mut dyn Write,
    asking: bool,
) -> Result<(), String> {
    let mut name: Option<String> = None;
    let mut force = false;
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if *arg == "-f" || *arg == "--force" {
            force = true;
            continue;
        }
        if let Some(flag) = arg.strip_prefix("--") {
            let (flag, given) = match flag.split_once('=') {
                Some((flag, value)) => (flag, Some(value.to_string())),
                None => (flag, None),
            };
            let flag = flag.replace('_', "-");
            if flag == "url" {
                return Err(usage("--url is now --endpoint, as every datapnt tool names it"));
            }
            let (_, key) = FLAGS
                .iter()
                .find(|(known, _)| *known == flag)
                .ok_or(usage(format!("set takes no --{flag}: try storypnt config --help")))?;
            let value = match given {
                Some(value) => value,
                None => args.next().ok_or(usage(format!("--{flag} needs a value")))?.to_string(),
            };
            // providers.ini is read from any folder, so an env file is
            // kept by its whole path.
            let value = match *key {
                "env_file" => std::path::absolute(&value)
                    .map_err(|error| format!("cannot tell where {value} is: {error}"))?
                    .display()
                    .to_string(),
                _ => value,
            };
            entries.push((key.to_string(), value));
        } else if name.is_none() {
            name = Some(arg.to_string());
        } else {
            return Err(usage(format!("cannot read {arg}: try storypnt config --help")));
        }
    }
    let written = |error: std::io::Error| format!("cannot write: {error}");
    let name = match name {
        Some(name) => name,
        None if asking => ask(input, asks, "A name for it, one word (such as opus)", None)?,
        None => return Err(usage("set needs a name for the model: storypnt config set NAME")),
    };
    let text = read(path)?;
    let sections = config::parse(&text);
    let existing = sections.iter().find(|section| section.name == name);
    if existing.is_some() && !force {
        if !asking {
            return Err(format!("{name} is set up already: add --force to change it"));
        }
        let answer = ask(
            input,
            asks,
            &format!("{name} is set up already. Change it? (y/N)"),
            Some("n"),
        )?;
        if !answer.eq_ignore_ascii_case("y") && !answer.eq_ignore_ascii_case("yes") {
            return writeln!(out, "left as it was").map_err(written);
        }
    }
    // A change keeps what it does not change.
    let mut section = existing.cloned().unwrap_or(Section {
        name: name.clone(),
        entries: Vec::new(),
    });
    section.entries.extend(entries);
    if asking {
        fill_in(&mut section, existing.is_some(), input, asks)?;
    }
    for (key, value) in &section.entries {
        if let Some(what) = config::cut_short(value) {
            return Err(format!(
                "{key} cannot hold {what}: nothing was written (a command that needs one can go in a script)"
            ));
        }
    }
    let configured = config::model(&section)?;
    // A password in an address is a credential, which storypnt never
    // writes down. (SAFE-006)
    if section.get("url").is_some_and(address::has_password) {
        return Err(
            "the url holds a password, which storypnt never writes to providers.ini: give the key with --key-env or --key-command instead"
                .to_string(),
        );
    }
    write(
        path,
        &config::with_section(&text, &name, &config::section_lines(&section)),
    )?;
    writeln!(
        out,
        "{} {name}: {}",
        if existing.is_some() { "changed" } else { "added" },
        configured.model.signature()
    )
    .map_err(written)?;
    if configured.model.price().is_none() {
        writeln!(
            out,
            "storypnt does not know its price: add --price-in and --price-out, or no run can be held to a budget in money"
        )
        .map_err(written)?;
    }
    let checks = match configured.model.wire {
        Wire::Agent => "starts the program and sees that it is signed in",
        _ => "asks the vendor whether it answers",
    };
    writeln!(out, "storypnt config check {name} {checks}").map_err(written)
}

/// Ask for whatever the section needs and does not have. A model being
/// `changing` keeps the key it had, perhaps the vendor's usual variable,
/// so its key is not asked for again.
fn fill_in(section: &mut Section, changing: bool, input: &mut dyn BufRead, asks: &mut dyn Write) -> Result<(), String> {
    if section.get("api").is_none() {
        let api = ask(
            input,
            asks,
            "Which API: anthropic, openai, compatible (Chat Completions), gemini, or agent for a vendor's agent program",
            None,
        )?;
        section.entries.push(("api".to_string(), api));
    }
    let wire = section.get("api").and_then(Wire::from_name);
    // An agent program needs only the command that starts it: it chooses
    // its own model, and is signed in in its own way.
    if wire == Some(Wire::Agent) {
        if section.get("command").is_none() {
            let command = ask(
                input,
                asks,
                "The command that starts it speaking the Agent Client Protocol (such as codex-acp, or gemini --acp)",
                None,
            )?;
            section.entries.push(("command".to_string(), command));
        }
        return Ok(());
    }
    if section.get("model").is_none() {
        let example = match wire {
            Some(Wire::Anthropic) => " (such as claude-opus-5-5)",
            Some(Wire::Gemini) => " (such as gemini-4-neon)",
            _ => "",
        };
        let id = ask(input, asks, &format!("The vendor's name for the model{example}"), None)?;
        section.entries.push(("model".to_string(), id));
    }
    if wire == Some(Wire::Compatible) && section.get("url").is_none() {
        let url = ask(
            input,
            asks,
            "Where it answers (such as http://localhost:11434/v1 for Ollama)",
            None,
        )?;
        section.entries.push(("url".to_string(), url));
    }
    if !changing && section.get("key_env").is_none() && section.get("key_command").is_none() {
        let usual = wire.and_then(Wire::default_key);
        let question = match usual {
            Some(var) => format!("The environment variable with its key, or ! and a command that prints it [{var}]"),
            None => {
                "The environment variable with its key, ! and a command that prints it, or nothing for none".to_string()
            }
        };
        let answer = ask(input, asks, &question, Some(usual.unwrap_or("")))?;
        if let Some(command) = answer.strip_prefix('!') {
            section
                .entries
                .push(("key_command".to_string(), command.trim().to_string()));
        } else if !answer.is_empty() && Some(answer.as_str()) != usual {
            section.entries.push(("key_env".to_string(), answer));
        }
    }
    Ok(())
}

/// Ask one question on the terminal; an empty answer takes `usual`.
fn ask(input: &mut dyn BufRead, asks: &mut dyn Write, question: &str, usual: Option<&str>) -> Result<String, String> {
    write!(asks, "{question}: ")
        .and_then(|()| asks.flush())
        .map_err(|error| format!("cannot write: {error}"))?;
    let mut answer = String::new();
    input
        .read_line(&mut answer)
        .map_err(|error| format!("cannot read the answer: {error}"))?;
    let answer = answer.trim().to_string();
    match (answer.is_empty(), usual) {
        (true, Some(usual)) => Ok(usual.to_string()),
        (true, None) => Err("no answer given; nothing was changed".to_string()),
        (false, _) => Ok(answer),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a test's providers.ini goes: a folder of its own, emptied.
    fn scratch(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("storypnt-config-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder.join("providers.ini")
    }

    fn add_answering(path: &Path, args: &[&str], answers: &str) -> (Result<(), String>, String) {
        let mut input = answers.as_bytes();
        let mut out = Vec::new();
        let mut asks = Vec::new();
        let result = add(path, args, &mut input, &mut out, &mut asks, true);
        asks.extend(out);
        (result, String::from_utf8(asks).unwrap())
    }

    #[test]
    fn add_asks_for_what_a_model_needs_and_was_not_given() {
        let path = scratch("asks");
        // A name, the API, the vendor's id for the model, where it
        // answers, and no key.
        let (result, shown) = add_answering(&path, &[], "pico\ncompatible\nqwen3\nhttp://localhost:11434/v1\n\n");
        assert_eq!(result, Ok(()), "{shown}");
        for question in [
            "A name for it, one word (such as opus): ",
            "Which API: anthropic, openai, compatible (Chat Completions), gemini, or agent for a vendor's agent program: ",
            "The vendor's name for the model: ",
            "Where it answers (such as http://localhost:11434/v1 for Ollama): ",
            "The environment variable with its key, ! and a command that prints it, or nothing for none: ",
        ] {
            assert!(shown.contains(question), "{question}\n{shown}");
        }
        assert!(shown.contains("added pico: qwen3 (Ollama)"), "{shown}");
        let models = config::models(&config::parse(&read(&path).unwrap())).unwrap();
        let model = &models[0].model;
        assert_eq!(
            (model.name.as_str(), model.wire, model.id.as_str(), model.url.as_str()),
            ("pico", Wire::Compatible, "qwen3", "http://localhost:11434/v1")
        );

        // Given by flags, nothing is asked for; set up already, it is
        // changed only on a yes.
        let (result, shown) = add_answering(&path, &["pico", "--model", "qwen4"], "\n");
        assert_eq!(result, Ok(()));
        assert!(shown.contains("pico is set up already. Change it? (y/N): "), "{shown}");
        assert!(shown.contains("left as it was"), "{shown}");
        let (result, shown) = add_answering(&path, &["pico", "--model", "qwen4"], "y\n");
        assert_eq!(result, Ok(()));
        assert!(shown.contains("changed pico: qwen4 (Ollama)"), "{shown}");
        assert!(!shown.contains("Where it answers"), "{shown}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_key_given_as_an_answer_is_refused_and_nothing_is_written() {
        let path = scratch("key");
        let key = "sk-proj-Zq81mVb0aX3cT7nW2yL5uP9dK4hR6sJ1fG8eB0";
        let answers = format!("anthropic\nclaude-opus-5-5\n{key}\n");
        let (result, shown) = add_answering(&path, &["opus"], &answers);
        let error = result.unwrap_err();
        assert!(!error.contains(key) && !shown.contains("added"), "{error}\n{shown}");
        assert!(read(&path).unwrap().is_empty());

        // A command that prints the key is kept, and never the key.
        let answers = "anthropic\nclaude-opus-5-5\n!pass show anthropic\n";
        let (result, shown) = add_answering(&path, &["opus"], answers);
        assert_eq!(result, Ok(()), "{shown}");
        let text = read(&path).unwrap();
        assert!(text.contains("key_command = pass show anthropic"), "{text}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// A model being changed keeps the key it had, which may be the
    /// vendor's usual variable, so the question is not put again.
    #[test]
    fn changing_a_model_does_not_ask_for_its_key_again() {
        let path = scratch("force");
        let (result, _) = add_answering(
            &path,
            &["opus", "--api", "anthropic", "--model", "claude-opus-5-5"],
            "\n",
        );
        assert_eq!(result, Ok(()));
        let (result, shown) = add_answering(&path, &["opus", "--force", "--model", "claude-opus-5-6"], "\n");
        assert_eq!(result, Ok(()), "{shown}");
        assert!(!shown.contains("its key"), "{shown}");
        assert!(shown.contains("changed opus: claude-opus-5-6 (Anthropic)"), "{shown}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_value_the_file_would_cut_short_is_refused_and_nothing_is_written() {
        let path = scratch("cut");
        for args in [
            ["prog", "--api", "agent", "--command", "sh -c 'draft ; tidy'"],
            ["opus", "--api", "anthropic", "--key-command", "pass show vendor #2"],
            ["opus", "--api", "anthropic", "--key-command", "pass show\nvendor"],
        ] {
            let (result, shown) = add_answering(&path, &args, "claude-opus-5-5\n");
            let error = result.unwrap_err();
            assert!(error.contains("nothing was written"), "{error}");
            assert!(!shown.contains("added"), "{shown}");
            assert!(read(&path).unwrap().is_empty(), "{args:?}");
        }
        let (result, _) = add_answering(
            &path,
            &["prog", "--api", "agent", "--command", "sh -c 'draft;tidy'"],
            "",
        );
        assert_eq!(result, Ok(()));
        let sections = config::parse(&read(&path).unwrap());
        assert_eq!(sections[0].get("command"), Some("sh -c 'draft;tidy'"));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}

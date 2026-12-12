//! Models: what the author sets up in `providers.ini`, one section a
//! model. With colours (M4), the only settings storypnt keeps on a
//! machine; everything about how the book reads belongs to the story
//! itself. (D-007)
//!
//! ```ini
//! [opus]
//! api = anthropic
//! model = claude-opus-5-5
//!
//! [local]
//! api = compatible
//! model = llama3.3
//! url = http://localhost:11434/v1
//!
//! [gemini]
//! api = agent
//! command = gemini --acp
//! ```
//!
//! A key is never kept here (SAFE-006): a section names the environment
//! variable that holds it (`key_env`) or a command that prints it
//! (`key_command`), and anything that looks like a key itself is refused.
//! An agent program (`api = agent`) takes no key at all: it is signed in
//! already, in its own way, and `command` says how to start it.

use std::path::PathBuf;

use crate::folders;
use crate::provider::prices::{self, Prices};
use crate::provider::{About, KeySource, Model, Wire, address, program_name};

/// The file's name in the config folder.
pub const FILE: &str = "providers.ini";

/// The settings a section may have, in the order `config show` writes them.
pub const SETTINGS: &[&str] = &[
    "api",
    "model",
    "url",
    "command",
    "vendor",
    "key_env",
    "env_file",
    "key_command",
    "price_in",
    "price_out",
    "price_cache",
    "price_cache_write",
    "context",
    "max_output",
    "tools",
    "for",
    "above",
    "default",
];

/// A job in a run that a model can be given. (MODEL-006)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    /// Writing a scene's prose.
    Draft,
    /// Reading a draft for what plain rules cannot see.
    Check,
    /// Finding what a draft established that the story does not hold.
    Extract,
}

impl Job {
    pub const ALL: [Job; 3] = [Job::Draft, Job::Check, Job::Extract];

    pub fn name(self) -> &'static str {
        match self {
            Job::Draft => "draft",
            Job::Check => "check",
            Job::Extract => "extract",
        }
    }

    fn from_name(name: &str) -> Option<Job> {
        Job::ALL.into_iter().find(|job| job.name().eq_ignore_ascii_case(name))
    }
}

/// One section of an INI file, its settings in the order written.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub name: String,
    pub entries: Vec<(String, String)>,
}

impl Section {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .rev()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
            .filter(|value| !value.is_empty())
    }
}

/// A model as set up, with what storypnt needs beyond calling it.
#[derive(Clone, Debug, PartialEq)]
pub struct Configured {
    pub model: Model,
    /// The jobs it is the one for, unless a run says otherwise.
    pub jobs: Vec<Job>,
    /// Scenes it drafts whatever model the run uses: those whose content
    /// level of this key is above this band. (GEN-016, D-035)
    pub above: Option<(String, i64)>,
    /// Marked as the model to use when nothing else says which.
    pub default: bool,
}

/// Read INI text. `#` and `;` start a comment line, as does ` ;` or ` #`
/// after a value, and `;` or `#` after a heading. Lines before the first
/// section are passed over, and so is the byte-order mark some editors
/// put at the start of a file.
pub fn parse(text: &str) -> Vec<Section> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut sections: Vec<Section> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if is_comment(line) {
            continue;
        }
        if let Some(name) = heading(line) {
            sections.push(Section {
                name: name.to_string(),
                entries: Vec::new(),
            });
        } else if let (Some((key, value)), Some(section)) = (line.split_once('='), sections.last_mut()) {
            let value = value.split(" ;").next().unwrap_or(value);
            let value = value.split(" #").next().unwrap_or(value);
            section
                .entries
                .push((key.trim().to_lowercase(), value.trim().to_string()));
        }
    }
    sections
}

/// What in `value` the reader above would not keep, if anything: a comment
/// marker after a space, where it would cut the value short, or a line
/// break, which would end it. Such a value is refused before it is
/// written, rather than saved and read back as less than was given.
pub fn cut_short(value: &str) -> Option<&'static str> {
    if value.contains('\n') || value.contains('\r') {
        Some("a line break")
    } else if value.contains(" ;") || value.contains(" #") {
        Some("\" ;\" or \" #\", where providers.ini starts a comment")
    } else {
        None
    }
}

/// The name a heading line gives its section: `[opus]`, with or without a
/// comment after it (`[opus] ; the best`).
fn heading(line: &str) -> Option<&str> {
    let (name, after) = line.trim().strip_prefix('[')?.split_once(']')?;
    let after = after.trim();
    (after.is_empty() || after.starts_with(';') || after.starts_with('#')).then_some(name.trim())
}

/// Whether a line is blank or a comment.
fn is_comment(line: &str) -> bool {
    let line = line.trim();
    line.is_empty() || line.starts_with('#') || line.starts_with(';')
}

/// Where `providers.ini` is on this machine.
pub fn path() -> Option<PathBuf> {
    folders::config_dir().map(|dir| dir.join(FILE))
}

/// Every model the author has set up. No file is no models, not an error.
pub fn load() -> Result<Vec<Configured>, String> {
    let Some(path) = path() else {
        return Ok(Vec::new());
    };
    load_from(&path)
}

/// The models set up in the file at `path`. No file is no models.
pub fn load_from(path: &std::path::Path) -> Result<Vec<Configured>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => models(&parse(&text)).map_err(|error| format!("{}: {error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

/// The models the sections describe, every one checked.
pub fn models(sections: &[Section]) -> Result<Vec<Configured>, String> {
    let mut models: Vec<Configured> = Vec::new();
    for section in sections {
        if models.iter().any(|model| model.model.name == section.name) {
            return Err(format!("[{}] is set up twice", section.name));
        }
        models.push(model(section)?);
    }
    Ok(models)
}

/// The model a section describes, or what is wrong with it.
pub fn model(section: &Section) -> Result<Configured, String> {
    let name = &section.name;
    if name.is_empty() || name.chars().any(|c| c.is_whitespace() || c == ']') {
        return Err(format!("[{name}]: a model's name is one word"));
    }
    for (key, value) in &section.entries {
        if is_secret(key) {
            return Err(format!(
                "[{name}] must not keep a key in providers.ini; name where to find it with key_env or key_command"
            ));
        }
        if !SETTINGS.contains(&key.as_str()) {
            return Err(format!("[{name}]: no setting is called {key}"));
        }
        let named_as_a_key = key == "key_env" && a_key_for_a_name(value);
        if (looks_like_a_key(value) || named_as_a_key) && key != "key_command" {
            return Err(format!(
                "[{name}]: {key} looks like a key itself; storypnt never keeps one (name the variable that holds it with key_env)"
            ));
        }
    }
    let api = section.get("api").ok_or(format!(
        "[{name}] needs api = anthropic, openai, compatible, gemini or agent"
    ))?;
    let wire = Wire::from_name(api).ok_or(format!(
        "[{name}]: api is anthropic, openai, compatible, gemini or agent, not {api}"
    ))?;
    let command = section.get("command").unwrap_or_default().to_string();
    if wire == Wire::Agent {
        if command.is_empty() {
            return Err(format!(
                "[{name}] needs command = what starts the agent program speaking the Agent Client Protocol, such as gemini --acp"
            ));
        }
        if section.get("key_env").is_some() || section.get("key_command").is_some() {
            return Err(format!(
                "[{name}]: an agent program is signed in in its own way, so it takes no key_env or key_command"
            ));
        }
        if section.get("url").is_some() {
            return Err(format!(
                "[{name}]: an agent program has no url; command says how to start it"
            ));
        }
    } else if !command.is_empty() {
        return Err(format!(
            "[{name}]: command is for api = agent; this model is reached at its url"
        ));
    }
    let id = match (section.get("model"), wire) {
        (Some(id), _) => id.to_string(),
        // The program chooses its own model: it is named for the program.
        (None, Wire::Agent) => program_name(&command),
        (None, _) => return Err(format!("[{name}] needs model = the vendor's name for the model")),
    };
    let url = match (section.get("url"), wire.default_url()) {
        _ if wire == Wire::Agent => String::new(),
        (Some(url), _) => url.trim_end_matches('/').to_string(),
        (None, Some(url)) => url.to_string(),
        (None, None) => {
            return Err(format!(
                "[{name}] needs url = where the server answers, such as http://localhost:11434/v1"
            ));
        }
    };
    if wire != Wire::Agent && !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(format!("[{name}]: url starts with https:// or http://"));
    }
    let key = match (section.get("key_env"), section.get("key_command")) {
        (Some(_), Some(_)) => return Err(format!("[{name}]: key_env or key_command, not both")),
        (Some(var), None) => {
            if !var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Err(format!(
                    "[{name}]: key_env names an environment variable, such as ANTHROPIC_API_KEY"
                ));
            }
            KeySource::Env(var.to_string())
        }
        (None, Some(command)) => KeySource::Command(command.to_string()),
        (None, None) => match wire.default_key() {
            Some(var) => KeySource::Env(var.to_string()),
            None => KeySource::None,
        },
    };
    // An env file the author named is read for the variable, and nothing
    // else is: it takes key_env, or the vendor's usual one. (SAFE-018)
    let key = match (section.get("env_file"), key) {
        (None, key) => key,
        (Some(file), KeySource::Env(name)) => KeySource::EnvFile {
            name,
            file: std::path::PathBuf::from(file),
        },
        (Some(_), _) => {
            return Err(format!(
                "[{name}]: env_file names where key_env is read, so it goes with key_env, not key_command"
            ));
        }
    };
    let vendor = section.get("vendor").map(str::to_string).unwrap_or_else(|| match wire {
        Wire::Agent => vendor_of_program(&command),
        _ => vendor_of(wire, &url),
    });
    let money = |key: &str| -> Result<Option<u64>, String> {
        section
            .get(key)
            .map(|text| {
                prices::read_dollars(text).ok_or(format!(
                    "[{name}]: {key} is dollars a million tokens, such as 4 or 0.20"
                ))
            })
            .transpose()
    };
    let prices = match (money("price_in")?, money("price_out")?) {
        (Some(input), Some(output)) => Some(Prices {
            input,
            output,
            cache_read: money("price_cache")?.unwrap_or(input),
            cache_write: money("price_cache_write")?.unwrap_or(input),
        }),
        (None, None) => None,
        _ => return Err(format!("[{name}]: price_in and price_out go together")),
    };
    let count = |key: &str| -> Result<Option<u64>, String> {
        section
            .get(key)
            .map(|text| {
                text.replace([',', '_'], "")
                    .parse()
                    .map_err(|_| format!("[{name}]: {key} is a number of tokens"))
            })
            .transpose()
    };
    let jobs = match section.get("for") {
        None => Vec::new(),
        Some(list) => list
            .split(',')
            .map(str::trim)
            .filter(|job| !job.is_empty())
            .map(|job| Job::from_name(job).ok_or(format!("[{name}]: for lists jobs: draft, check, extract")))
            .collect::<Result<_, _>>()?,
    };
    let above = match section.get("above") {
        None => None,
        Some(rule) => {
            let (key, level) = rule
                .split_once(char::is_whitespace)
                .ok_or(format!("[{name}]: above is a content level and a band, such as sex 2"))?;
            let level: i64 = level
                .trim()
                .parse()
                .map_err(|_| format!("[{name}]: above is a content level and a band, such as sex 2"))?;
            Some((key.trim().to_lowercase(), level))
        }
    };
    // Read in any case, as `api` is: `Yes` means what `yes` does.
    let yes_or_no = |key: &str| match section.get(key).map(str::to_ascii_lowercase).as_deref() {
        None => Ok(None),
        Some("no") => Ok(Some(false)),
        Some("yes") => Ok(Some(true)),
        Some(other) => Err(format!("[{name}]: {key} is yes or no, not {other}")),
    };
    let default = yes_or_no("default")?.unwrap_or(false);
    Ok(Configured {
        model: Model {
            name: name.clone(),
            wire,
            id,
            url,
            command,
            vendor,
            key,
            prices,
            context: count("context")?,
            max_output: count("max_output")?,
            tools: yes_or_no("tools")?,
            said: About::default(),
        },
        jobs,
        above,
        default,
    })
}

/// A setting whose name says it holds a secret.
fn is_secret(key: &str) -> bool {
    ["key", "api_key", "apikey", "token", "secret", "password"].contains(&key)
}

/// A value shaped like a vendor's key: a known prefix, or one long run of
/// the letters, digits, `-` and `_` keys are written in. A model's id has
/// a `/`, `:` or `.` in it when it is that long, and an address `://`.
fn looks_like_a_key(value: &str) -> bool {
    let prefixed = ["sk-", "sk_", "AIza", "xai-", "gsk_", "pplx-"]
        .iter()
        .any(|prefix| value.starts_with(prefix));
    let long_word = value.len() >= 40 && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    prefixed && value.len() > 20 || long_word
}

/// Whether what was given as an environment variable's name is more
/// likely a key pasted in its place: as long as a key, with lower-case
/// letters and digits through it and no `_`, which a variable's name,
/// written in capitals and underscores by custom, seldom is. (SAFE-006)
fn a_key_for_a_name(value: &str) -> bool {
    let lower = value.chars().any(|c| c.is_ascii_lowercase());
    let digits = value.chars().any(|c| c.is_ascii_digit());
    value.len() >= 20 && lower && digits && !value.contains('_')
}

/// Who sells a model reached through Chat Completions, from where it is,
/// for the record each version keeps (TEXT-003). Known vendors by their
/// host; servers on this machine by the port each kind listens on; any
/// other by its host, never with a name or password from the address.
fn vendor_of(wire: Wire, url: &str) -> String {
    if wire != Wire::Compatible {
        return wire.vendor().to_string();
    }
    let hostname = address::hostname(url).to_ascii_lowercase();
    let known = [
        ("openrouter.ai", "OpenRouter"),
        ("api.mistral.ai", "Mistral"),
        ("api.x.ai", "xAI"),
        ("api.deepseek.com", "DeepSeek"),
        ("api.groq.com", "Groq"),
        ("api.together.xyz", "Together"),
        ("api.moonshot.ai", "Moonshot"),
        ("ollama.com", "Ollama"),
    ];
    let named = known
        .iter()
        .find(|(host, _)| hostname == *host || hostname.ends_with(&format!(".{host}")));
    if let Some((_, vendor)) = named {
        return vendor.to_string();
    }
    let listening = match address::port(url) {
        Some(11434) => Some("Ollama"),
        Some(1234) => Some("LM Studio"),
        Some(8080) => Some("llama.cpp"),
        _ => None,
    };
    match listening {
        Some(server) if address::is_local(url) => server.to_string(),
        _ => address::host(url).to_string(),
    }
}

/// Who makes an agent program, from the program a command starts, for
/// the record each version keeps (TEXT-003). A program storypnt does not
/// know is named for itself; `vendor` in its section can say better.
fn vendor_of_program(command: &str) -> String {
    let program = program_name(command);
    let known = [
        ("claude", "Anthropic"),
        ("gemini", "Google"),
        ("codex", "OpenAI"),
        ("copilot", "GitHub"),
    ];
    let lower = program.to_ascii_lowercase();
    match known.iter().find(|(start, _)| lower.starts_with(start)) {
        Some((_, vendor)) => vendor.to_string(),
        None => program,
    }
}

/// The model to use for `job` when nothing else says: the one marked
/// default, if it does that job; else the first set up for the job by
/// `for`; else the first with no `for`, which does every job; else the
/// first of all.
pub fn chosen(models: &[Configured], job: Job) -> Option<&Configured> {
    models
        .iter()
        .find(|model| model.default && (model.jobs.is_empty() || model.jobs.contains(&job)))
        .or_else(|| models.iter().find(|model| model.jobs.contains(&job)))
        .or_else(|| models.iter().find(|model| model.jobs.is_empty()))
        .or_else(|| models.first())
}

/// `text` with the section `name` replaced by `lines`, or added at the end;
/// with `lines` empty, the section removed. Everything else stays as it
/// was, comments too: the comment lines just above the next heading are
/// that section's, and stay with it.
pub fn with_section(text: &str, name: &str, lines: &[String]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut inside = false;
    let mut placed = false;
    // The lines of the section being replaced, held until the next heading
    // shows which of the last of them belong to it.
    let mut dropped: Vec<&str> = Vec::new();
    for line in text.lines() {
        if let Some(heading) = heading(line) {
            if inside {
                let kept = comments_above(&dropped);
                if !kept.is_empty() && out.last().is_some_and(|line| !line.trim().is_empty()) {
                    out.push(String::new());
                }
                out.extend(kept);
                dropped.clear();
            }
            inside = heading == name;
            if inside && !placed {
                out.extend(lines.iter().cloned());
                placed = true;
            }
        }
        if inside {
            dropped.push(line);
        } else {
            out.push(line.to_string());
        }
    }
    if !placed && !lines.is_empty() {
        if out.last().is_some_and(|line| !line.trim().is_empty()) {
            out.push(String::new());
        }
        out.extend(lines.iter().cloned());
    }
    while out.last().is_some_and(|line| line.trim().is_empty()) {
        out.pop();
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// The comment lines at the end of `lines`, from the first comment of the
/// block of comments and blank lines that ends them: what sits just above
/// the next heading.
fn comments_above(lines: &[&str]) -> Vec<String> {
    let trailing = lines.iter().rev().take_while(|line| is_comment(line)).count();
    let block = &lines[lines.len() - trailing..];
    let first = block.iter().position(|line| !line.trim().is_empty());
    first.map_or_else(Vec::new, |first| {
        block[first..].iter().map(|line| line.to_string()).collect()
    })
}

/// A section's lines as `config set` writes them.
pub fn section_lines(section: &Section) -> Vec<String> {
    let mut lines = vec![format!("[{}]", section.name)];
    for key in SETTINGS {
        if let Some(value) = section.get(key) {
            lines.push(format!("{key} = {value}"));
        }
    }
    lines.push(String::new());
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(name: &str, entries: &[(&str, &str)]) -> Section {
        Section {
            name: name.to_string(),
            entries: entries
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        }
    }

    #[test]
    fn a_vendor_needs_only_its_api_and_model() {
        let opus = model(&section("opus", &[("api", "anthropic"), ("model", "claude-opus-5-5")])).unwrap();
        assert_eq!(opus.model.url, "https://api.anthropic.com");
        assert_eq!(opus.model.key, KeySource::Env("ANTHROPIC_API_KEY".to_string()));
        assert_eq!(opus.model.vendor, "Anthropic");
        assert_eq!(opus.model.signature(), "claude-opus-5-5 (Anthropic)");
    }

    #[test]
    fn a_compatible_server_needs_its_address_and_is_named_from_it() {
        let missing = model(&section("local", &[("api", "compatible"), ("model", "llama3.3")])).unwrap_err();
        assert!(missing.contains("needs url"), "{missing}");
        let local = model(&section(
            "local",
            &[
                ("api", "compatible"),
                ("model", "llama3.3"),
                ("url", "http://localhost:11434/v1/"),
            ],
        ))
        .unwrap();
        assert_eq!(local.model.url, "http://localhost:11434/v1");
        assert_eq!(local.model.vendor, "Ollama");
        assert_eq!(local.model.key, KeySource::None);
        let routed = model(&section(
            "router",
            &[
                ("api", "compatible"),
                ("model", "x"),
                ("url", "https://openrouter.ai/api/v1"),
                ("key_env", "OPENROUTER_API_KEY"),
            ],
        ))
        .unwrap();
        assert_eq!(routed.model.vendor, "OpenRouter");
    }

    #[test]
    fn a_key_is_never_kept_in_the_file() {
        let kept = model(&section(
            "opus",
            &[("api", "anthropic"), ("model", "m"), ("api_key", "abc")],
        ))
        .unwrap_err();
        assert!(kept.contains("must not keep a key"), "{kept}");
        let pasted = model(&section(
            "opus",
            &[
                ("api", "anthropic"),
                ("model", "m"),
                ("key_env", "sk-ant-api03-abcdefghijklmnopqrstuvwxyz"),
            ],
        ))
        .unwrap_err();
        assert!(pasted.contains("looks like a key itself"), "{pasted}");
        let command = model(&section(
            "opus",
            &[
                ("api", "anthropic"),
                ("model", "m"),
                ("key_command", "op read op://x/y"),
            ],
        ))
        .unwrap();
        assert_eq!(command.model.key, KeySource::Command("op read op://x/y".to_string()));
    }

    #[test]
    fn an_agent_program_needs_its_command_and_no_key() {
        let gemini = model(&section("sub", &[("api", "agent"), ("command", "gemini --acp")])).unwrap();
        assert_eq!(gemini.model.wire, Wire::Agent);
        assert_eq!(gemini.model.command, "gemini --acp");
        assert_eq!(gemini.model.signature(), "gemini (Google)");
        assert_eq!(gemini.model.key, KeySource::None);
        assert_eq!(
            gemini.model.price(),
            Some((Prices::FREE, crate::provider::Source::Subscription))
        );
        let named = model(&section(
            "claude",
            &[
                ("api", "agent"),
                ("command", "npx @agentclientprotocol/claude-agent-acp"),
                ("model", "claude-opus-5-5"),
            ],
        ))
        .unwrap();
        assert_eq!(named.model.signature(), "claude-opus-5-5 (Anthropic)");
        let missing = model(&section("sub", &[("api", "agent")])).unwrap_err();
        assert!(missing.contains("needs command"), "{missing}");
        let keyed = model(&section(
            "sub",
            &[
                ("api", "agent"),
                ("command", "gemini --acp"),
                ("key_env", "GEMINI_API_KEY"),
            ],
        ))
        .unwrap_err();
        assert!(keyed.contains("takes no key_env"), "{keyed}");
        let stray = model(&section(
            "opus",
            &[("api", "anthropic"), ("model", "m"), ("command", "claude")],
        ))
        .unwrap_err();
        assert!(stray.contains("command is for api = agent"), "{stray}");
    }

    #[test]
    fn prices_jobs_and_levels_are_read() {
        let haiku = model(&section(
            "haiku",
            &[
                ("api", "anthropic"),
                ("model", "claude-haiku-5-5"),
                ("price_in", "0.10"),
                ("price_out", "0.50"),
                ("for", "check, extract"),
                ("above", "sex 2"),
            ],
        ))
        .unwrap();
        assert_eq!(
            haiku.model.prices.map(|p| (p.input, p.output, p.cache_read)),
            Some((100_000, 500_000, 100_000))
        );
        assert_eq!(haiku.jobs, vec![Job::Check, Job::Extract]);
        assert_eq!(haiku.above, Some(("sex".to_string(), 2)));
        let half = model(&section("x", &[("api", "openai"), ("model", "m"), ("price_in", "1")])).unwrap_err();
        assert!(half.contains("go together"), "{half}");

        // Values are read in any case, as `api` and `above` always were.
        let opus = model(&section(
            "opus",
            &[
                ("api", "Anthropic"),
                ("model", "claude-opus-5-5"),
                ("for", "Draft, CHECK"),
                ("default", "Yes"),
            ],
        ))
        .unwrap();
        assert_eq!((opus.jobs, opus.default), (vec![Job::Draft, Job::Check], true));
    }

    #[test]
    fn the_default_model_for_a_job_is_the_marked_one_then_the_one_for_the_job() {
        let models = models(&parse(
            "[opus]\napi = anthropic\nmodel = a\n\n[haiku]\napi = anthropic\nmodel = b\nfor = extract\n",
        ))
        .unwrap();
        assert_eq!(chosen(&models, Job::Draft).map(|m| m.model.name.as_str()), Some("opus"));
        assert_eq!(
            chosen(&models, Job::Extract).map(|m| m.model.name.as_str()),
            Some("haiku")
        );
    }

    #[test]
    fn a_section_is_replaced_in_place_and_the_rest_kept() {
        let text = "; my models\n[opus]\napi = anthropic\nmodel = a\n\n[local]\napi = compatible\n";
        let changed = with_section(
            text,
            "opus",
            &["[opus]".to_string(), "api = openai".to_string(), String::new()],
        );
        assert_eq!(
            changed,
            "; my models\n[opus]\napi = openai\n\n[local]\napi = compatible\n"
        );
        let removed = with_section(text, "local", &[]);
        assert_eq!(removed, "; my models\n[opus]\napi = anthropic\nmodel = a\n");
        let added = with_section(text, "new", &["[new]".to_string(), "api = gemini".to_string()]);
        assert!(added.ends_with("api = compatible\n\n[new]\napi = gemini\n"), "{added}");
    }
}

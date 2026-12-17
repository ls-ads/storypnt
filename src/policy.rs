//! What agents may do to a story, and the one way they reach it. (D-017;
//! AGENT-003, AGENT-004, AGENT-005, AGENT-006)
//!
//! A face that serves agents (`storypnt mcp`, and the harness's own model
//! later) is given an `Agent` and nothing else: it cannot name a `Story`, so
//! no call it makes can miss these rules. An `Agent` reads whatever the
//! author can see. A change it asks for is held in Review until the author
//! applies it, or, where the author has let agents write directly to this
//! story on this machine, is made at once as one change in the agent's
//! name, and listed in Review all the same. Prose it saves is a new
//! version, which never displaces the author's own words as the current
//! one.
//!
//! Nothing here lets an agent unlock an object, undo, trim the history,
//! change kinds or fields, or touch the setting that lets it write
//! directly: an `Agent` has no way to ask.
//!
//! The setting is kept outside the story, in a small file of storypnt's own
//! (`Trust`), so a story file never carries it to another machine, and a
//! story from elsewhere always opens strict. (trust model, rule 4)

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::check::{Finding, ModelReading};
use crate::compile::Brief;
use crate::model::Id;
use crate::tools::{AUTHOR, Applied, Proposal, Story};
use crate::world::World;

pub use crate::tools::{
    Asked, CALLER_PROFILE, Checked, EditLine, Piece, Proposed, SavedProse, SceneLine, Standing, Target, VersionRow,
    asked_from_json, told_to_agents,
};

/// How a run ended, and what it spent: millionths of a dollar, and
/// tokens.
#[derive(Debug, Default)]
pub struct RunEnded {
    pub run: i64,
    pub state: String,
    pub note: String,
    pub tokens: u64,
    pub cost: u64,
}

/// The longest name an agent's changes carry.
const LONGEST_NAME: usize = 40;

/// The name an agent's changes carry: what it calls itself, on one line and
/// cut short, and never one that could be read as the author's.
pub fn agent_name(given: &str) -> String {
    let visible: String = given.chars().filter(|c| !invisible(*c)).collect();
    let words = crate::values::one_line(&visible)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let name: String = words.chars().take(LONGEST_NAME).collect();
    let name = name.trim();
    if name.is_empty() {
        "agent".to_string()
    } else if reads_as_the_author(name) {
        format!("agent {name}")
    } else {
        name.to_string()
    }
}

/// The author is "author" in Review and in what agents read, and "you" in
/// Draft, so an agent may call itself neither, with or without "the".
fn reads_as_the_author(name: &str) -> bool {
    let lower = name.to_lowercase();
    let core = lower.trim_matches(|c: char| !c.is_alphanumeric());
    let core = core.strip_prefix("the ").unwrap_or(core);
    core.starts_with(AUTHOR) || core == "you"
}

/// Characters a terminal prints as nothing: a name is read without them,
/// or "author" behind a zero-width space would show as the author.
fn invisible(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}'
        | '\u{180B}'..='\u{180F}'
        | '\u{200B}'..='\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}'
        | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}'
        | '\u{E0000}'..='\u{E0FFF}')
}

/// A story as this machine's own records know it: its id, which every
/// copy shares, and where it is. A copy put somewhere else, or another
/// story put in its place, is a different story here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoryKey {
    pub id: String,
    pub path: PathBuf,
}

impl StoryKey {
    pub fn of(story: &Story, path: &Path) -> Result<StoryKey, String> {
        let path = path
            .canonicalize()
            .map_err(|error| format!("cannot find where {} is: {error}", path.display()))?;
        Ok(StoryKey {
            id: story.story_id()?,
            path,
        })
    }

    /// Its line in a file of storypnt's own, or `None` for a path no line
    /// can hold.
    pub(crate) fn line(&self) -> Option<String> {
        let path = self.path.to_str()?;
        if path.contains(['\t', '\n', '\r']) || self.id.contains(['\t', '\n', '\r']) {
            return None;
        }
        Some(format!("{}\t{path}", self.id))
    }

    /// Its section's name in `allow.ini`.
    pub(crate) fn section(&self) -> String {
        format!("story {}", self.id)
    }
}

/// What an agent may be let do beyond reading what storypnt itself made
/// of a story: each is off unless the author grants it. (AGENT-017)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    /// Receive the story's text: names, titles, values, briefs and prose.
    Content,
    /// Have its changes made at once rather than wait in Review.
    Direct,
    /// Start a run that costs money, within a budget.
    Spend,
}

impl Power {
    pub const ALL: [Power; 3] = [Power::Content, Power::Direct, Power::Spend];

    /// Its name, as `config set --allow` and the launch flag take it.
    pub fn name(self) -> &'static str {
        match self {
            Power::Content => "content",
            Power::Direct => "direct",
            Power::Spend => "spend",
        }
    }

    pub fn named(name: &str) -> Option<Power> {
        Power::ALL.into_iter().find(|power| power.name() == name)
    }

    /// Powers as `config set --allow` takes them: names with commas, or
    /// `none`.
    pub fn parse_list(given: &str) -> Result<Vec<Power>, String> {
        if given.trim() == "none" {
            return Ok(Vec::new());
        }
        let mut powers = Vec::new();
        for name in given.split(',').map(str::trim).filter(|name| !name.is_empty()) {
            let power =
                Power::named(name).ok_or_else(|| format!("{name} is not a power: content, direct, spend, or none"))?;
            if !powers.contains(&power) {
                powers.push(power);
            }
        }
        if powers.is_empty() {
            return Err("--allow takes powers: content, direct, spend, or none".to_string());
        }
        Ok(powers)
    }

    /// The flag that grants it when the MCP server starts.
    pub fn flag(self) -> String {
        format!("--allow-{}", self.name())
    }

    /// Whether an agent holds it with nothing granted: all but content,
    /// which is the person's text. (Convention A20)
    pub fn is_on_by_default(self) -> bool {
        self != Power::Content
    }
}

/// The powers one agent holds, as granted when it was started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Powers {
    pub content: bool,
    pub direct: bool,
    /// It may start runs that cost money. Its budgets, when the person set
    /// any, are a ceiling; with none there is none. (Convention A20)
    pub spending: bool,
    /// The most a run it starts may cost, in millionths of a dollar.
    pub spend: Option<i64>,
    /// The most tokens a run it starts may use: for a model with no price,
    /// the only budget that can hold it. (Convention 8.6)
    pub spend_tokens: Option<u64>,
    /// It is the person, at the command line: the author decides on
    /// proposals there as in the Review view.
    pub person: bool,
    /// The command line, but without a terminal on its standard input: a
    /// script, which may be an agent's. It holds the person's powers, but
    /// is guarded as an agent is wherever a tool keeps what the person
    /// wrote or decided. (Convention A16)
    pub scripted: bool,
}

impl Powers {
    /// The person at the command line, who is not gated. (Convention 8.8)
    pub fn person() -> Powers {
        Powers {
            content: true,
            direct: true,
            spending: true,
            spend: None,
            spend_tokens: None,
            person: true,
            scripted: false,
        }
    }

    /// The command line run by a script. (Convention A16)
    pub fn scripted() -> Powers {
        Powers {
            scripted: true,
            ..Powers::person()
        }
    }

    /// Whether what it does is the author's own: the person, typing at a
    /// terminal. (Convention A16)
    pub fn is_the_author(&self) -> bool {
        self.person && !self.scripted
    }

    /// The model the author talks to in the Run view, which the author
    /// started: it reads the story, and writes directly where the story
    /// lets agents.
    pub fn own_model() -> Powers {
        Powers {
            person: false,
            // Its runs are the author's to start. (13.4)
            spending: false,
            ..Powers::person()
        }
    }

    pub fn has(&self, power: Power) -> bool {
        match power {
            Power::Content => self.content,
            Power::Direct => self.direct,
            Power::Spend => self.spending,
        }
    }

    /// What an MCP agent holds with no flag at all: it may change the story
    /// at once and start runs, but is not given the story's text, which is
    /// the person's to grant. (Convention A20)
    pub fn agent_default() -> Powers {
        Powers {
            direct: true,
            spending: true,
            ..Powers::default()
        }
    }

    /// The powers held, by name.
    pub fn names(&self) -> Vec<&'static str> {
        Power::ALL
            .into_iter()
            .filter(|power| self.has(*power))
            .map(Power::name)
            .collect()
    }
}

/// The family's one sentence for a tool called without a power it needs.
/// (Convention A6)
pub fn needs(tool: &str, power: Power) -> String {
    match power.is_on_by_default() {
        false => format!(
            "{tool} needs {}, which the person grants when starting storypnt mcp and allows for this story with \
             storypnt config set",
            power.flag()
        ),
        true => format!(
            "{tool} needs the {name} power, which the person turned off for this server (--deny-{name}) or for this \
             story; they turn it on again, at a terminal, with: storypnt config set STORY --allow {name}",
            name = power.name()
        ),
    }
}

/// Which stories on this machine allow each power: `allow.ini`, in the
/// person's own folder as the system reports it (family
/// convention A12), a section for each story by its id, with its path and
/// the powers it allows:
///
/// ```ini
/// [story 3fa8c1d2e4b5a697]
/// path = /home/ana/books/tides.storypnt
/// allow = content
/// deny = spend
/// ```
///
/// Content is allowed only where `allow` names it. Direct and spend are
/// on for a story unless `deny` names them, so a story with no section
/// has those two (convention A20). A power an agent is started with is
/// honoured only where this allows it too (AGENT-017); only a person
/// changes it, at a terminal, by `storypnt config set STORY --allow` or
/// `--deny`, or `:direct` in the viewer.
#[derive(Clone, Debug)]
pub struct Trust {
    /// The file, or why there is none to read.
    file: Result<PathBuf, String>,
}

impl Trust {
    /// The person's own `allow.ini`, as the operating system places it:
    /// never a path a project or an environment variable names. (CLI-018)
    pub fn here() -> Trust {
        Trust {
            file: crate::os_folder::config_dir().map(|folder| folder.join("allow.ini")),
        }
    }

    /// `allow.ini` in `folder`: for tests.
    pub fn at(folder: PathBuf) -> Trust {
        Trust {
            file: Ok(folder.join("allow.ini")),
        }
    }

    /// Where the allowances are read from, or why they cannot be.
    pub fn file(&self) -> Result<&Path, String> {
        self.file.as_deref().map_err(|why| {
            format!("no power can be allowed: the operating system did not say where your own folder is ({why})")
        })
    }

    /// The file's sections; none for a file not made yet, and why for one
    /// that cannot be read.
    fn sections(&self) -> Result<Vec<crate::config::Section>, String> {
        let file = self.file()?;
        match std::fs::read_to_string(file) {
            Ok(text) => Ok(crate::config::parse(&text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(format!("cannot read {}: {error}", file.display())),
        }
    }

    /// The powers this story allows, by its id and its path both, so a
    /// copy elsewhere allows nothing. Anything that cannot be read allows
    /// nothing.
    pub fn allowed(&self, story: &StoryKey) -> Vec<Power> {
        self.allowed_or_why(story).unwrap_or_default()
    }

    /// The same, or why the file could not be read.
    pub fn allowed_or_why(&self, story: &StoryKey) -> Result<Vec<Power>, String> {
        let sections = self.sections()?;
        let section = sections
            .iter()
            .rev()
            .find(|section| section.name == story.section() && section.get("path") == story.path.to_str());
        let names = |key: &str| -> Vec<Power> {
            let words = section.and_then(|section| section.get(key)).unwrap_or_default();
            Power::ALL
                .into_iter()
                .filter(|power| words.split([',', ' ']).any(|word| word.trim() == power.name()))
                .collect()
        };
        let (allow, deny) = (names("allow"), names("deny"));
        Ok(Power::ALL
            .into_iter()
            .filter(|power| match power.is_on_by_default() {
                true => !deny.contains(power),
                false => allow.contains(power),
            })
            .collect())
    }

    /// Whether this story allows `power`.
    pub fn allows(&self, story: &StoryKey, power: Power) -> bool {
        self.allowed(story).contains(&power)
    }

    /// Allow exactly `powers` for this story: what is not among them and
    /// is on by default is written down as denied. The defaults take the
    /// section away. (Convention A20)
    pub fn set(&self, story: &StoryKey, powers: &[Power]) -> Result<(), String> {
        let file = self.file()?;
        let path = story
            .path
            .to_str()
            .filter(|path| !path.contains(['\n', '\r']))
            .ok_or("that story's path has characters storypnt cannot keep")?;
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(format!("cannot read {}: {error}", file.display())),
        };
        let allow: Vec<&str> = Power::ALL
            .into_iter()
            .filter(|power| !power.is_on_by_default() && powers.contains(power))
            .map(Power::name)
            .collect();
        let deny: Vec<&str> = Power::ALL
            .into_iter()
            .filter(|power| power.is_on_by_default() && !powers.contains(power))
            .map(Power::name)
            .collect();
        let mut lines = Vec::new();
        if !allow.is_empty() || !deny.is_empty() {
            lines.push(format!("[{}]", story.section()));
            lines.push(format!("path = {path}"));
            if !allow.is_empty() {
                lines.push(format!("allow = {}", allow.join(" ")));
            }
            if !deny.is_empty() {
                lines.push(format!("deny = {}", deny.join(" ")));
            }
        }
        let text = crate::config::with_section(&text, &story.section(), &lines);
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        crate::folders::write_lines(file, &lines)
    }

    /// Allow `power` for this story, or stop allowing it, keeping the rest.
    pub fn set_allowed(&self, story: &StoryKey, power: Power, on: bool) -> Result<(), String> {
        let mut powers: Vec<Power> = self
            .allowed_or_why(story)?
            .into_iter()
            .filter(|kept| *kept != power)
            .collect();
        if on {
            powers.push(power);
        }
        self.set(story, &powers)
    }

    /// Whether agents may write to this story directly.
    pub fn is_direct(&self, story: &StoryKey) -> bool {
        self.allows(story, Power::Direct)
    }

    /// Let agents write to this story directly, or stop them.
    pub fn set_direct(&self, story: &StoryKey, on: bool) -> Result<(), String> {
        self.set_allowed(story, Power::Direct, on)
    }
}

/// An agent at work on one story.
pub struct Agent {
    story: Story,
    /// Where the story is, for a run a task starts, which opens it anew.
    path: std::path::PathBuf,
    name: String,
    key: StoryKey,
    trust: Trust,
    powers: Powers,
    /// What the story is called until it has a title: its file's name.
    file_title: String,
    /// What this agent's runs have spent so far, in millionths of a dollar
    /// and in tokens: a budget granted is for the whole connection, not
    /// for each run. (SAFE-015)
    spent: (u64, u64),
    /// What each run has been charged so far, so a run charged its
    /// estimate while a batch was out is settled, not charged twice, when
    /// it is carried on.
    charged: std::collections::HashMap<i64, (u64, u64)>,
    /// The scenes that go only to the author's models, as they stand for
    /// the call being answered: nothing of them reaches this agent.
    /// (13.12)
    routed: Routed,
    /// Where the models are set up, when not where storypnt looks for
    /// them: for a test, which must not read the person's own.
    set_up_at: Option<std::path::PathBuf>,
}

/// The scenes the author's set-up sends to one of their models only, for
/// an agent: by place in the book, and by the scene and events each tells.
/// The one rule: what is made of such a scene's text, or its plan, is
/// given to no agent. The person is given everything. (AGENT-021, 13.12)
#[derive(Clone, Debug, Default)]
pub struct Routed {
    scenes: Vec<(usize, Vec<Id>, String)>,
    /// The set-up could not be read: then no scene's text is given, as
    /// any of them might be one.
    unread: Option<String>,
    /// The names of the scenes kept and of the events they tell, longest
    /// first: what `mask` takes out of anything said to the agent. With
    /// the set-up unread, every scene's and event's.
    names: Vec<String>,
}

/// What a name kept from an agent reads as in its place.
pub const KEPT_NAME: &str = "[kept from agents]";

impl Routed {
    fn why(&self, model: &str) -> String {
        match &self.unread {
            Some(why) => format!("{why}, so no scene's text is given to an agent until it can be read"),
            None => format!(
                "this scene goes only to the author's model {model}, set up for it, so it is given to no agent or other model"
            ),
        }
    }

    /// Why the scene at `at` in the book is kept from the agent, if it is.
    pub fn at(&self, at: usize) -> Option<String> {
        if self.unread.is_some() {
            return Some(self.why(""));
        }
        self.scenes
            .iter()
            .find(|(place, _, _)| *place == at)
            .map(|(_, _, model)| self.why(model))
    }

    /// Why the scene, or the event a scene tells, is kept from the agent,
    /// if it is.
    pub fn of(&self, id: &Id) -> Option<String> {
        if self.unread.is_some() {
            return Some(self.why(""));
        }
        self.scenes
            .iter()
            .find(|(_, ids, _)| ids.contains(id))
            .map(|(_, _, model)| self.why(model))
    }

    pub fn is_empty(&self) -> bool {
        self.scenes.is_empty() && self.unread.is_none()
    }

    /// `text` with every name of a scene kept from the agent, or of an
    /// event it tells, put out of sight wherever it stands as a whole
    /// word: a brief of a later scene that says when a value last moved,
    /// the plan's titles, an error, a character's knowledge. Each tool
    /// keeps the text of such a scene back itself; this keeps back what
    /// they name it, whatever path brought the name. (13.12)
    pub fn mask(&self, text: &str) -> String {
        let mut text = text.to_string();
        for name in &self.names {
            text = put_out_of_sight(&text, name);
        }
        text
    }

    /// `json` with `mask` applied to every string in it.
    pub fn mask_json(&self, json: &mut serde_json::Value) {
        if self.names.is_empty() {
            return;
        }
        match json {
            serde_json::Value::String(text) => *text = self.mask(text),
            serde_json::Value::Array(items) => items.iter_mut().for_each(|item| self.mask_json(item)),
            serde_json::Value::Object(fields) => fields.values_mut().for_each(|value| self.mask_json(value)),
            _ => {}
        }
    }
}

/// `text` with each `name` replaced by `KEPT_NAME`: in any case, and with
/// a plural or possessive ending taken with it (`stairs`, `Mira's`,
/// `Mira’s`, `Bess'`), where it stands as a word of its own. A name in a
/// script written without spaces, as Chinese or Thai is, is taken out
/// wherever it stands, since no space marks where its words end. A name
/// of fewer than three characters is left, as hiding it would garble
/// every answer and say little. Stated limits: other inflections, a
/// name spelt otherwise, and a former name the agent learned before it
/// changed are not caught. (AGENT-021, 13.12)
fn put_out_of_sight(text: &str, name: &str) -> String {
    if name.chars().count() < 3 {
        return text.to_string();
    }
    let unspaced = name.chars().any(unspaced_script);
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let mut out = String::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let found = starts_with_any_case(rest, name).map(|length| length + ending(&rest[length..]));
        let before = text[..at].chars().next_back();
        match found {
            Some(length) if unspaced || !(word(before) || word(rest[length..].chars().next())) => {
                out.push_str(KEPT_NAME);
                at += length;
            }
            _ => {
                let next = rest.chars().next().map_or(1, char::len_utf8);
                out.push_str(&rest[..next]);
                at += next;
            }
        }
    }
    out
}

/// How many bytes of `text` spell `name` from its start, in any case.
fn starts_with_any_case(text: &str, name: &str) -> Option<usize> {
    let mut length = 0;
    let mut letters = text.chars();
    for wanted in name.chars() {
        let got = letters.next()?;
        if !got.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
        length += got.len_utf8();
    }
    Some(length)
}

/// The plural or possessive ending that starts `text`, in bytes: `'s`,
/// `’s`, `'`, `’`, `es` or `s`, or nothing.
fn ending(text: &str) -> usize {
    ["'s", "’s", "'S", "’S", "es", "ES", "s", "S", "'", "’"]
        .iter()
        .find(|suffix| text.starts_with(**suffix))
        .map_or(0, |suffix| suffix.len())
}

/// Whether `c` belongs to a script written without spaces between words.
fn unspaced_script(c: char) -> bool {
    matches!(c,
        '\u{0E00}'..='\u{0EFF}'   // Thai, Lao
        | '\u{1000}'..='\u{109F}' // Myanmar
        | '\u{1780}'..='\u{17FF}' // Khmer
        | '\u{3040}'..='\u{30FF}' // Hiragana, Katakana
        | '\u{3400}'..='\u{4DBF}' // Han
        | '\u{4E00}'..='\u{9FFF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{20000}'..='\u{2FA1F}')
}

/// What is left of a budget granted, in millionths of a dollar and in
/// tokens; None where none was granted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Left {
    pub cost: Option<u64>,
    pub tokens: Option<u64>,
}

/// What an agent is told of a story in an older format, which the MCP
/// server does not upgrade: the person does, with the command named.
/// `None` when the story is in this storypnt's format. (Convention A17)
/// Whether each power in `powers` is allowed for the story `key` names in
/// `trust`'s file; if not, why, and how the author allows it.
/// (AGENT-017, family convention A12)
fn granted(trust: &Trust, key: &StoryKey, powers: Powers, path: &Path) -> Result<(), String> {
    let story = crate::cli::shell_word(path);
    // A file that cannot be read grants nothing, and the refusal says
    // which file and why. (Family convention A12)
    // Only content is granted: the powers on by default are withheld where
    // the story denies them, and the server says so. (Convention A20)
    if !powers.content {
        return Ok(());
    }
    let powers = Powers {
        direct: false,
        spending: false,
        ..powers
    };
    let allowed = if Power::ALL.iter().any(|power| powers.has(*power)) {
        trust.allowed_or_why(key).map_err(|why| {
            format!(
                "no power can be granted: {why}; the author allows powers with: storypnt config set {story} --allow"
            )
        })?
    } else {
        Vec::new()
    };
    let missing: Vec<Power> = Power::ALL
        .into_iter()
        .filter(|power| powers.has(*power) && !allowed.contains(power))
        .collect();
    if !missing.is_empty() {
        let flags: Vec<String> = missing.iter().map(|power| power.flag()).collect();
        let names: Vec<&str> = missing.iter().map(|power| power.name()).collect();
        let file = trust.file().map(|file| file.display().to_string()).unwrap_or_default();
        return Err(format!(
            "{} {} given, but {file} does not allow {} for this story; the author allows it, at a terminal, with: storypnt config set {story} --allow {}",
            flags.join(" and "),
            if flags.len() == 1 { "is" } else { "are" },
            names.join(" or "),
            names.join(",")
        ));
    }
    Ok(())
}

/// Whether `powers` are allowed for a story waiting to be upgraded, which
/// is not opened: its id is read from the file as it stands. One too old
/// to say its id grants no power, as none can have been allowed for it.
/// The check is made all the same, so flags the author never allowed are
/// refused whether or not the story is upgraded yet. (AGENT-017)
pub fn granted_unopened(path: &Path, trust: &Trust, powers: Powers) -> Result<(), String> {
    if !powers.content {
        return Ok(());
    }
    let id = Story::id_unopened(path).ok_or_else(|| {
        format!(
            "no power can be granted: the story is too old to say which story it is; the person runs storypnt upgrade {} first",
            crate::cli::shell_word(path)
        )
    })?;
    let path_found = path
        .canonicalize()
        .map_err(|error| format!("cannot find where {} is: {error}", path.display()))?;
    granted(trust, &StoryKey { id, path: path_found }, powers, path)
}

/// The powers an agent holds on the story at `path`: what the launch
/// flags in `ceiling` give and the person allows for this story, and no
/// more. (AGENT-026, convention A20) A story with nothing set has the
/// powers on by default; an allowance that cannot be read allows none.
pub fn within_allowance(path: &Path, trust: &Trust, ceiling: Powers) -> Result<Powers, String> {
    let story = Story::open(path)?;
    let key = StoryKey::of(&story, path)?;
    story.close()?;
    Ok(within(&trust.allowed(&key), ceiling))
}

/// `ceiling` narrowed to `allowed`.
fn within(allowed: &[Power], ceiling: Powers) -> Powers {
    let spending = ceiling.spending && allowed.contains(&Power::Spend);
    Powers {
        content: ceiling.content && allowed.contains(&Power::Content),
        direct: ceiling.direct && allowed.contains(&Power::Direct),
        spending,
        spend: ceiling.spend.filter(|_| spending),
        spend_tokens: ceiling.spend_tokens.filter(|_| spending),
        ..ceiling
    }
}

pub fn waits_for_upgrade(path: &Path) -> Result<Option<String>, String> {
    let Some(format) = Story::older_format(path)? else {
        return Ok(None);
    };
    Ok(Some(format!(
        "the story is in story format {format}, older than this storypnt's {}, and an agent does not upgrade it: \
         the person runs storypnt upgrade {}, which keeps a copy of it as it was",
        crate::store::FORMAT,
        crate::cli::shell_word(path)
    )))
}

impl Agent {
    /// Open the story at `path` for an agent holding `powers`. It is
    /// called `agent` until it says what it is called.
    pub fn open(path: &Path, trust: Trust, powers: Powers) -> Result<Agent, String> {
        let mut story = Story::open(path)?;
        let key = StoryKey::of(&story, path)?;
        let name = agent_name("");
        story.act_as(&name);
        // The person is the author, whatever the command line is called:
        // what they decide no agent may take back. (SAFE-002)
        if powers.is_the_author() {
            story.decide_as_author();
        }
        // An agent that may not read the story is told nothing of it by
        // what its changes come to: a value it sets to what is there is
        // kept, as any other. (SAFE-016)
        if !powers.content {
            story.make_blind();
        }
        let file_title = path.file_stem().map_or_else(
            || path.display().to_string(),
            |stem| stem.to_string_lossy().into_owned(),
        );
        Ok(Agent {
            story,
            path: path.to_path_buf(),
            name,
            key,
            trust,
            powers,
            file_title,
            spent: (0, 0),
            charged: std::collections::HashMap::new(),
            routed: Routed::default(),
            set_up_at: None,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Take the name the agent gives itself.
    pub fn call(&mut self, given: &str) {
        // The command line's own actors are kept as they are: they say
        // whether the person or a script acted. (Convention A16)
        self.name = match given {
            crate::tools::AT_TERMINAL | crate::tools::SCRIPTED => given.to_string(),
            _ => agent_name(given),
        };
        // Who decides was settled as the story opened: the author for the
        // person, and for a script or an agent, itself.
        self.story.act_as(&self.name);
    }

    /// Open the story for an agent started over MCP: each power granted
    /// at launch must be allowed for this story on this machine too, or
    /// the agent is not started, and both halves are named. A grant is
    /// never quietly dropped. (AGENT-017)
    pub fn open_granted(path: &Path, trust: Trust, powers: Powers) -> Result<Agent, String> {
        let mut agent = Agent::open(path, trust, powers)?;
        granted(&agent.trust, &agent.key, powers, path)?;
        // What the story denies is withheld, not refused. (Convention A20)
        agent.powers = within(&agent.trust.allowed(&agent.key), powers);
        Ok(agent)
    }

    /// The powers the story allows here, as this machine has them now.
    pub fn allowed_here(&self) -> Vec<Power> {
        self.trust.allowed(&self.key)
    }

    /// The powers this agent was started with.
    pub fn powers(&self) -> Powers {
        self.powers
    }

    /// Whether this agent may receive the story's text.
    pub fn content(&self) -> bool {
        self.powers.content
    }

    /// Whether this agent's changes are made at once: it was granted the
    /// power, and the story allows it as this machine has it now, which
    /// `:direct off` narrows. (AGENT-017)
    pub fn direct(&self) -> bool {
        self.powers.direct && self.trust.is_direct(&self.key)
    }

    pub fn close(self) -> Result<(), String> {
        self.story.close()
    }

    // ---- reading: whatever the author can see (AGENT-018) ----

    pub fn world(&mut self) -> Result<Arc<World>, String> {
        self.story.world()
    }

    /// A scene's brief. An agent gets none for a scene kept from it, and
    /// one after such a scene says only that the scene before is kept.
    /// (13.12)
    pub fn brief(&mut self, target: &Id) -> Result<Option<Brief>, String> {
        if self.routed.is_empty() {
            return self.story.brief(target);
        }
        if let Some(why) = self.routed.of(target) {
            return Err(why);
        }
        let world = self.story.world()?;
        let book = crate::compile::Book::new(&world);
        let before_kept = book
            .position(target)
            .and_then(|at| at.checked_sub(1))
            .is_some_and(|before| self.routed.at(before).is_some());
        match before_kept {
            true => self.story.brief_after_withheld(target),
            false => self.story.brief(target),
        }
    }

    /// Every change and move through the history, newest first. Reading
    /// it needs no power: without content its answer is ids, kinds of
    /// actor, times and which way each move went. (CLI-011)
    pub fn timeline(&self) -> Result<crate::tools::Timeline, String> {
        self.story.timeline()
    }

    /// A scene's current prose, with its version.
    pub fn prose(&mut self, target: &Id) -> Result<Option<(VersionRow, String)>, String> {
        self.story.prose(target)
    }

    pub fn scene_lines(&mut self) -> Result<Vec<SceneLine>, String> {
        self.story.scene_lines()
    }

    /// A scene's versions. An agent is given none of a scene kept from
    /// it: how many there are, who wrote them and their length are made
    /// of the scene. (AGENT-021, 13.12)
    pub fn scene_versions(&self, scene: &Id) -> Result<Vec<VersionRow>, String> {
        if let Some(why) = self.routed.of(scene) {
            return Err(why);
        }
        self.story.scene_versions(scene)
    }

    pub fn version_text(&self, version: &Id) -> Result<Option<String>, String> {
        self.story.version_text(version)
    }

    /// What the checks find in the whole book. Checking changes nothing.
    pub fn check(&mut self) -> Result<Checked, String> {
        self.story.check()
    }

    /// What the checks find in one scene. `None` when it is not in the book.
    pub fn check_scene(&mut self, target: &Id) -> Result<Option<Vec<Finding>>, String> {
        self.story.check_scene(target)
    }

    /// Who wrote the book, scene by scene. (SAFE-009, AGENT-013)
    /// Who wrote the book, scene by scene. A scene kept from an agent is
    /// given with no versions and no writers, and counts for no words.
    /// (AGENT-021, 13.12)
    pub fn authorship(&mut self) -> Result<crate::authorship::Book, String> {
        let title = self.file_title.clone();
        let mut book = self.story.authorship(&title)?;
        for (at, scene) in book.scenes.iter_mut().enumerate() {
            if self.routed.at(at).is_some() {
                scene.versions.clear();
                scene.shares.clear();
            }
        }
        Ok(book)
    }

    /// Who wrote one scene. `None` when it is not in the book.
    pub fn scene_authorship(&mut self, target: &Id) -> Result<Option<crate::authorship::Scene>, String> {
        if let Some(why) = self.routed.of(target) {
            return Err(why);
        }
        self.story.scene_authorship(target)
    }

    /// What a model found reading one scene's current prose in a run.
    pub fn model_reading(&mut self, target: &Id) -> Result<Vec<ModelReading>, String> {
        self.story.model_reading(target)
    }

    // ---- changing ----

    /// Ask for edits to the world: kept as one proposal for the author, or
    /// made at once if the author lets agents write directly here.
    pub fn propose(&mut self, asked: &[Asked]) -> Result<Proposed, String> {
        if self.direct() {
            self.story.write_directly(&self.name, asked)
        } else {
            self.story.propose(&self.name, asked)
        }
    }

    /// Set when this agent's last change started a new branch of the
    /// history: how many changes the author had undone, now kept on the
    /// branch it left. Said once. (D-033)
    pub fn take_branch_notice(&mut self) -> Option<usize> {
        self.story.take_branch_notice()
    }

    /// Say why the next change this agent makes is made. (AGENT-016)
    pub fn set_message(&mut self, message: Option<&str>) {
        self.story.set_message(message);
    }

    /// The story's version: the change it stands at, which every change,
    /// the author's or an agent's, moves. (AGENT-016)
    pub fn story_version(&self) -> Result<i64, String> {
        self.story.story_version()
    }

    // ---- deciding ----

    /// Every proposal, oldest first. Reading them needs no power; what an
    /// agent is told of each is for the caller to narrow.
    pub fn proposals(&mut self) -> Result<Vec<Proposal>, String> {
        self.story.proposals()
    }

    /// Whether this agent may apply or reject proposals: the person may;
    /// an agent may where it holds the direct power and the story allows
    /// it. (AGENT-014)
    pub fn may_decide(&self, tool: &str) -> Result<(), String> {
        if self.powers.person || self.direct() {
            return Ok(());
        }
        Err(needs(tool, Power::Direct))
    }

    /// Take back the story's last change, or with `to` every change after
    /// that numbered state. Redo is the same verb the other way: a revert
    /// is a move along the history, which the author can take back. An
    /// agent needs the direct power for it, and may undo only what agents
    /// did: undoing what the author did is for the author. Gives back how many
    /// changes were taken back. (CLI-011; convention 2.3)
    pub fn revert(&mut self, to: Option<i64>) -> Result<(usize, Option<crate::store::Move>), String> {
        self.may_decide("revert")?;
        let target = match to {
            Some(number) => self
                .story
                .state_head(number)?
                .ok_or_else(|| format!("there is no state {number}: the history view lists them"))?,
            None => {
                let head = self.story.head()?;
                if head == 0 {
                    return Err("there is nothing to revert".to_string());
                }
                self.story.history_change(head)?.map_or(0, |change| change.parent)
            }
        };
        let changes = self
            .story
            .changes_after(target)?
            .ok_or("that state is not behind the story as it stands")?;
        if changes.is_empty() {
            return Ok((0, None));
        }
        if !self.powers.is_the_author()
            && let Some(own) = changes
                .iter()
                .find(|change| change.who == crate::tools::AUTHOR || change.decided == crate::tools::AUTHOR)
        {
            return Err(format!(
                "that would take back the author's own change \"{}\"; only the author can",
                own.label
            ));
        }
        self.story.go_to_change(target)?;
        let recorded = self.story.moves()?.pop();
        Ok((changes.len(), recorded))
    }

    /// Apply waiting proposals. An agent never makes a version of a
    /// scene current this way: which prose stands is the author's to
    /// choose, whatever is granted. (AGENT-014, AGENT-006)
    pub fn apply_proposals(&mut self, ids: &[Id]) -> Result<Applied, String> {
        self.may_decide("apply_proposals")?;
        if !self.powers.is_the_author() {
            let proposals = self.story.proposals()?;
            for id in ids {
                let picks_prose = proposals
                    .iter()
                    .any(|proposal| proposal.id == *id && proposal.lines.iter().any(|line| line.version));
                if picks_prose {
                    return Err(format!(
                        "proposal {} makes a version of a scene's prose current, which only the author chooses",
                        id.as_str()
                    ));
                }
            }
        }
        self.story.apply_proposals(ids)
    }

    /// Turn a waiting proposal down.
    pub fn reject_proposal(&mut self, id: &Id) -> Result<(), String> {
        self.may_decide("reject_proposal")?;
        self.story.reject_proposal(id)
    }

    /// Keep prose for a scene as a new version, marked as this agent's.
    /// `None` if it is the current version already, word for word.
    pub fn save_prose(&mut self, target: &Id, text: &str) -> Result<Option<SavedProse>, String> {
        // The person typing at a terminal writes as the author, whose
        // prose is made current at once; any other caller's waits behind
        // the author's. (Convention A16)
        if self.powers.is_the_author() && self.name == crate::tools::AT_TERMINAL {
            let kept = self.story.save_prose(target, text, AUTHOR, "")?;
            return Ok(kept.map(|version| SavedProse {
                version,
                current: true,
                proposal: None,
            }));
        }
        self.story
            .save_agent_prose(&self.name, ("", "", &self.name), target, text)
    }

    /// Who a result the agent's own model made is kept as: the model it
    /// names, from this agent. (Convention 13.7)
    fn submitted_by(&self, model: &str) -> String {
        format!("{}, from {}", agent_name(model), self.name)
    }

    /// Offer changes the agent's model made for a task in Review, as
    /// storypnt's own model's are offered: they wait for the author
    /// whatever the agent may write directly. (Convention 13.8)
    pub fn offer(
        &mut self,
        model: &str,
        (about, scene): (Option<&str>, Option<&Id>),
        asked: &[Asked],
    ) -> Result<Proposed, String> {
        let who = self.submitted_by(model);
        let by = crate::store::By {
            actor: self.name.clone(),
            model: agent_name(model),
            profile: CALLER_PROFILE.to_string(),
            scene: scene.map_or_else(String::new, |scene| scene.as_str().to_string()),
        };
        self.story.propose_about((&who, &by), about, asked)
    }

    /// Keep prose the agent's model drafted for a task, as an agent's
    /// prose is kept: never current over the author's own words.
    pub fn save_submitted_prose(&mut self, model: &str, target: &Id, text: &str) -> Result<Option<SavedProse>, String> {
        let who = self.submitted_by(model);
        self.story
            .save_agent_prose(&who, (model, "caller", &self.name), target, text)
    }

    /// The run a task on one of the author's profiles would be. (13.4)
    pub fn plan_task(
        &mut self,
        task: crate::harness::tasks::Task,
        target: Option<&Id>,
        models: &[crate::config::Configured],
        model: &str,
    ) -> Result<crate::harness::Plan, String> {
        crate::harness::tasks::plan_task(&mut self.story, task, target, models, model)
    }

    /// The models set up for this actor. The person's are read where
    /// storypnt looks, which the person may move (STORYPNT_HOME and the
    /// usual folders). An agent's come from nowhere but the person's own
    /// folder as the operating system reports it, beside `allow.ini`: a
    /// launch setting names other folders, and whoever sets a server's
    /// launch could then name the profiles and the routing an agent is
    /// held to. (AGENT-021, 13.12; family convention A12)
    pub fn models(&self) -> Result<Vec<crate::config::Configured>, String> {
        match (&self.set_up_at, self.powers.person) {
            (Some(path), _) => crate::config::load_from(path),
            (None, true) => crate::config::load(),
            (None, false) => crate::config::load_from(&self.agents_set_up()?),
        }
    }

    /// Where an agent's models are read from: `providers.ini` in the
    /// person's own folder as the operating system reports it.
    pub fn agents_set_up(&self) -> Result<std::path::PathBuf, String> {
        match &self.set_up_at {
            Some(path) => Ok(path.clone()),
            None => Ok(self.trust.file()?.with_file_name(crate::config::FILE)),
        }
    }

    /// The models whose settings say what is kept from an agent, read as
    /// `models` reads them. Where an agent's file is missing and the story
    /// has a scene that may be the author's alone (one naming a model, or
    /// with a content level set, which a profile could route), nothing
    /// tells which scenes are kept: it is treated as unreadable, and every
    /// scene is kept from the agent. (AGENT-021, 13.12)
    pub fn routing_models(&mut self) -> Result<Vec<crate::config::Configured>, String> {
        let models = self.models()?;
        if self.powers.person {
            return Ok(models);
        }
        let file = self.agents_set_up()?;
        if !file.exists() && crate::harness::may_be_routed(&mut self.story)? {
            return Err(format!("providers.ini is not in {}", file.display()));
        }
        Ok(models)
    }

    /// Read the models from `path` in place of where storypnt looks.
    pub fn set_up_from(&mut self, path: &std::path::Path) {
        self.set_up_at = Some(path.to_path_buf());
    }

    /// Work out, for the call about to be answered, which scenes go only
    /// to the author's models: from `models`, or from why they could not
    /// be read. Nothing is kept from the person. (13.12)
    pub fn route(&mut self, models: Result<&[crate::config::Configured], String>) -> Result<(), String> {
        // A change an agent makes, directly or by applying a proposal, may
        // not take a scene from the author's model: where a scene goes is
        // the author's to decide. With the set-up unread, nothing says
        // which scenes are the author's, so no change is made. (13.12)
        if !self.powers.person {
            let guard: crate::tools::Guard = match &models {
                Ok(models) => {
                    let models = models.to_vec();
                    std::sync::Arc::new(move |before, after| crate::harness::unrouted_by(before, after, &models))
                }
                Err(why) => {
                    let why = format!("{why}, so no change is made until it can be read");
                    std::sync::Arc::new(move |_, _| Some(why.clone()))
                }
            };
            self.story.guard_changes(guard);
        }
        self.routed = match (self.powers.person, models) {
            (true, _) => Routed::default(),
            (false, Ok(models)) => Routed {
                scenes: crate::harness::routed_all(&mut self.story, models)?,
                unread: None,
                names: Vec::new(),
            },
            (false, Err(why)) => Routed {
                scenes: Vec::new(),
                unread: Some(why),
                names: Vec::new(),
            },
        };
        if !self.routed.is_empty() {
            let world = self.story.world()?;
            let ids: Vec<Id> = match self.routed.unread {
                Some(_) => ["scene", "event"]
                    .iter()
                    .flat_map(|key| world.objects_of_key(key))
                    .map(|object| object.id.clone())
                    .collect(),
                None => self.routed.scenes.iter().flat_map(|(_, ids, _)| ids.clone()).collect(),
            };
            let mut names: Vec<String> = ids.iter().map(|id| world.name(id).to_string()).collect();
            names.sort_by_key(|name| std::cmp::Reverse(name.len()));
            names.dedup();
            self.routed.names = names;
        }
        Ok(())
    }

    /// The scenes kept from this agent, as `route` last found them.
    pub fn routed_away(&self) -> &Routed {
        &self.routed
    }

    /// The model a scene must go to, if its content level or its own
    /// setting sends it to one.
    pub fn routed(&mut self, target: &Id, models: &[crate::config::Configured]) -> Result<Option<String>, String> {
        crate::harness::routed(&mut self.story, target, models)
    }

    /// The scenes a batch of `task` may take, with whether each needs it.
    pub fn task_items(
        &mut self,
        task: crate::harness::tasks::Task,
    ) -> Result<Vec<crate::harness::tasks::Item>, String> {
        crate::harness::tasks::items(&mut self.story, task)
    }

    /// One run for `task` over the scenes `targets`, and the scenes it
    /// could not take, with why.
    pub fn plan_batch(
        &mut self,
        task: crate::harness::tasks::Task,
        targets: &[Id],
        models: &[crate::config::Configured],
        model: &str,
    ) -> Result<crate::harness::tasks::Batch, String> {
        crate::harness::tasks::plan_batch(&mut self.story, task, targets, models, model)
    }

    /// A second, account-wide guard. Never use a project-supplied location.
    fn daily_plan(
        &self,
        source: &crate::harness::Plan,
    ) -> Result<(crate::harness::Plan, Option<crate::store::daily::Hold>), String> {
        let mut plan = source.clone();
        if self.powers.person {
            return Ok((plan, None));
        }
        let dir = self.trust.file()?.parent().ok_or("missing allowance folder")?;
        let Some(hold) = crate::store::daily::Hold::reserve(
            dir,
            plan.limit_tokens,
            plan.limit_cost,
            plan.resumes.map(|id| (self.key.id.as_str(), id)),
        )?
        else {
            return Ok((plan, None));
        };
        if plan.tokens() > hold.tokens || hold.cost.is_some_and(|cap| plan.cost().is_none_or(|cost| cost > cap)) {
            hold.before_dispatch_failed()?;
            return Err("daily agent allowance cannot cover this plan or its price is unknown".into());
        }
        plan.limit_tokens = hold.tokens;
        if let Some(cap) = hold.cost {
            plan.limit_cost = cap;
        }
        Ok((plan, Some(hold)))
    }

    fn settle_daily(&self, run: i64, hold: Option<crate::store::daily::Hold>) -> Result<(), String> {
        if let Some(hold) = hold {
            if self
                .story
                .run_steps(run)?
                .iter()
                .any(|s| s.state == "waiting" && s.batch.is_some())
            {
                return hold.waiting(&self.key.id, run);
            }
            let (cost, tokens) = self.charged.get(&run).copied().ok_or("missing agent charge")?;
            hold.settle(tokens, cost)?;
        }
        Ok(())
    }

    /// Start a task's planned run and work it through to its end, as this
    /// agent. Gives back how it ended and its steps.
    pub fn run_task(
        &mut self,
        plan: &crate::harness::Plan,
        models: &[crate::config::Configured],
    ) -> Result<(crate::harness::tasks::Ran, Vec<crate::store::StepRow>), String> {
        let (bounded, hold) = self.daily_plan(plan)?;
        let plan = &bounded;
        let run = match crate::harness::start(&mut self.story, plan) {
            Ok(run) => run,
            Err(e) => {
                if let Some(h) = hold {
                    h.before_dispatch_failed()?;
                }
                return Err(e);
            }
        };
        let ran = crate::harness::tasks::work_task(&self.path, run, models);
        self.charge(run, plan)?;
        let ran = ran?;
        self.settle_daily(run, hold)?;
        let steps = self.story.run_steps(run)?;
        Ok((ran, steps))
    }

    /// Count what run `run` spent against this connection's budgets, as
    /// the story records it step by step: a run that ended in an error
    /// still spent what it sent. A run that stopped with a vendor's batch
    /// still out has not been billed for it yet, so it is charged what
    /// `plan` expected besides, until it is carried on to its end and
    /// settled at what it spent. (SAFE-015)
    fn charge(&mut self, run: i64, plan: &crate::harness::Plan) -> Result<(), String> {
        let row = self.story.run_row(run)?.ok_or("the run is no longer in the story")?;
        let mut owed = (row.cost.max(0) as u64, (row.tokens_in + row.tokens_out).max(0) as u64);
        let out = self
            .story
            .run_steps(run)?
            .iter()
            .any(|step| step.state == "waiting" && step.batch.is_some());
        if out {
            owed.0 += plan.cost().unwrap_or(0);
            owed.1 += plan.tokens();
        }
        let before = self.charged.insert(run, owed).unwrap_or_default();
        self.spent.0 = (self.spent.0 + owed.0).saturating_sub(before.0);
        self.spent.1 = (self.spent.1 + owed.1).saturating_sub(before.1);
        Ok(())
    }

    /// The story at a glance, in words and as one object; its title only
    /// with the content power. (CLI-013, SAFE-016)
    pub fn at_a_glance(&mut self) -> Result<(String, serde_json::Value), String> {
        let glance = self.story.at_a_glance()?;
        Ok(glance.told(self.content()))
    }

    /// The plan for a run as asked, as `storypnt plan` makes it. (CLI-013)
    pub fn plan_asked(
        &mut self,
        asked: &crate::harness::Asked,
        models: &[crate::config::Configured],
    ) -> Result<crate::harness::Plan, String> {
        crate::harness::plan_asked(&mut self.story, &self.path, asked, models)
    }

    /// What a run covers, named by a word and an id. (CLI-013)
    pub fn scope_of(&mut self, what: &str, object: Option<&Id>) -> Result<crate::harness::Scope, String> {
        crate::harness::scope_of(&*self.story.world()?, what, object)
    }

    /// Start a planned run and work it through to its end, here and now,
    /// as `storypnt run` does once it has its yes; what it spends counts
    /// against this connection's budgets. (CLI-013, SAFE-015) A vendor's
    /// batch still at work is not waited on: the run stops there, and
    /// carrying it on takes the batch up again. (MODEL-011)
    pub fn run_plan(
        &mut self,
        plan: &crate::harness::Plan,
        models: &[crate::config::Configured],
    ) -> Result<RunEnded, String> {
        let (bounded, hold) = self.daily_plan(plan)?;
        let plan = &bounded;
        let run = match crate::harness::start(&mut self.story, plan) {
            Ok(run) => run,
            Err(e) => {
                if let Some(h) = hold {
                    h.before_dispatch_failed()?;
                }
                return Err(e);
            }
        };
        let mut ended = RunEnded {
            run,
            ..RunEnded::default()
        };
        let worked = crate::harness::work_with(
            &self.path,
            run,
            models,
            (
                &crate::provider::Stop::new(),
                crate::provider::WAIT,
                crate::harness::Batches::Leave,
            ),
            &mut |report| {
                if let crate::harness::Report::Done {
                    state,
                    note,
                    tokens,
                    cost,
                } = report
                {
                    ended.state = state;
                    ended.note = note;
                    ended.tokens = tokens;
                    ended.cost = cost;
                }
            },
        );
        self.charge(run, plan)?;
        worked?;
        self.settle_daily(run, hold)?;
        Ok(ended)
    }

    /// Write the book, or one chapter or part of it, beside the story, as
    /// `storypnt export` does with no --out: an agent does not choose
    /// where on the machine it goes. Needs the direct power, as a change
    /// made at once does. (CLI-013) A scene that goes only to the
    /// author's model is left out of an agent's export, and counted: it
    /// is the author's to send. (13.12)
    pub fn export(
        &mut self,
        format: crate::export::Format,
        piece: Option<&crate::tools::Piece>,
    ) -> Result<(PathBuf, crate::tools::Exported), String> {
        self.may_decide("export")?;
        crate::tools::ready_to_write(None, format)?;
        let title = self.path.file_stem().map_or_else(
            || self.path.display().to_string(),
            |stem| stem.to_string_lossy().into_owned(),
        );
        let kept: Vec<usize> = match self.powers.person {
            true => Vec::new(),
            false => (0..self.story.scene_lines()?.len())
                .filter(|at| self.routed.at(*at).is_some())
                .collect(),
        };
        let exported = self
            .story
            .export_leaving_out(format, &title, Some(&self.path), piece, &kept)?;
        let place = crate::tools::export_place(&self.path, None, &exported);
        if let Err(error) = crate::tools::write_export(&place, &exported) {
            // The book was never written, so it is no draft.
            self.story.take_back_draft(&exported)?;
            return Err(error);
        }
        Ok((place, exported))
    }

    /// What is left of the budgets granted, after what this connection's
    /// runs have spent. (SAFE-015)
    pub fn left(&self) -> Left {
        Left {
            cost: self
                .powers
                .spend
                .map(|budget| (budget.max(0) as u64).saturating_sub(self.spent.0)),
            tokens: self
                .powers
                .spend_tokens
                .map(|budget| budget.saturating_sub(self.spent.1)),
        }
    }

    /// What this connection's runs have spent: millionths of a dollar, and
    /// tokens.
    pub fn spent(&self) -> (u64, u64) {
        self.spent
    }

    /// Each scene's current prose, in book order, for the scenes with any.
    pub fn written(&mut self) -> Result<Vec<(Id, String)>, String> {
        self.story.written()
    }

    /// Keep what the agent's model found reading the whole book, beside the
    /// checks' own findings as a run's reading is kept. Gives back the run
    /// that holds it.
    pub fn keep_found(&mut self, model: &str, found: &[(Id, String)], note: &str) -> Result<i64, String> {
        self.story
            .keep_found(None, (CALLER_PROFILE, &agent_name(model)), found, note)
    }

    /// Keep what the agent's model read in a scene's prose, beside the
    /// checks' own findings as a run's reading is kept. Gives back the
    /// note kept.
    pub fn keep_reading(
        &mut self,
        model: &str,
        target: &Id,
        version: &Id,
        read: &crate::harness::tasks::Reading,
    ) -> Result<String, String> {
        let scene = self.story.scene_for(target)?;
        let world = self.story.world()?;
        let book = crate::compile::Book::new(&world);
        let at = book
            .scenes()
            .iter()
            .position(|slot| slot.scene.as_ref() == Some(&scene))
            .ok_or("the scene is not in the book")?;
        let note = crate::harness::tasks::reported(&book, at, read);
        self.story
            .keep_reading((CALLER_PROFILE, &agent_name(model)), &scene, version, &note)?;
        Ok(note)
    }
}

#[cfg(test)]
mod tests {
    /// A kept name is taken out where it stands as a whole word, and
    /// left inside a longer word; a very short name is left alone.
    #[test]
    fn a_kept_name_is_put_out_of_sight_as_a_whole_word() {
        use super::put_out_of_sight;
        assert_eq!(
            put_out_of_sight("since \"The stair\", and The stair again", "The stair"),
            "since \"[kept from agents]\", and [kept from agents] again"
        );
        // Inside a longer word it stays; any case, a plural and a
        // possessive go; in a script without spaces it goes wherever it is.
        assert_eq!(
            put_out_of_sight("The stairways held", "The stair"),
            "The stairways held"
        );
        assert_eq!(
            put_out_of_sight("the STAIR, the stairs, The stair's step and Moss’ coat", "The stair"),
            "[kept from agents], [kept from agents], [kept from agents] step and Moss’ coat"
        );
        assert_eq!(put_out_of_sight("Moss’ coat", "Moss"), "[kept from agents] coat");
        assert_eq!(put_out_of_sight("她在雨巷里走", "雨巷里"), "她在[kept from agents]走");
        assert_eq!(put_out_of_sight("At dawn", "At"), "At dawn");
    }

    use super::agent_name;

    #[test]
    fn an_agent_is_never_named_as_the_author() {
        assert_eq!(agent_name("claude-code"), "claude-code");
        assert_eq!(agent_name("  "), "agent");
        assert_eq!(agent_name("author"), "agent author");
        assert_eq!(agent_name("Author's helper"), "agent Author's helper");
        assert_eq!(agent_name("two\nlines"), "two lines");
        assert_eq!(agent_name(&"x".repeat(100)).len(), 40);
        // What prints as nothing is dropped before the name is read.
        assert_eq!(agent_name("\u{200B}author"), "agent author");
        assert_eq!(agent_name("au\u{2060}thor\u{FEFF}"), "agent author");
        assert_eq!(agent_name("\u{200B}"), "agent");
        // Draft calls the author "you".
        assert_eq!(agent_name("You"), "agent You");
        assert_eq!(agent_name("the Author"), "agent the Author");
        assert_eq!(agent_name("young reader"), "young reader");
    }
}

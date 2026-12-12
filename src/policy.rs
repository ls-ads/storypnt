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
    Asked, Checked, EditLine, Proposed, SavedProse, SceneLine, Standing, Target, VersionRow, asked_from_json,
};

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

    /// Its line in the file, or `None` for a path no line can hold.
    pub(crate) fn line(&self) -> Option<String> {
        let path = self.path.to_str()?;
        if path.contains(['\t', '\n', '\r']) || self.id.contains(['\t', '\n', '\r']) {
            return None;
        }
        Some(format!("{}\t{path}", self.id))
    }
}

/// What an agent may be let do beyond reading what storypnt itself made
/// of a story: each is off unless the author grants it. (AGENT-011)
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

    /// Its name, as `storypnt allow` and the launch flag take it.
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

    /// The flag that grants it when the MCP server starts.
    pub fn flag(self) -> String {
        format!("--allow-{}", self.name())
    }
}

/// The powers one agent holds, as granted when it was started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Powers {
    pub content: bool,
    pub direct: bool,
    /// The most a run it starts may cost, in millionths of a dollar.
    pub spend: Option<i64>,
    /// It is the person, at the command line: the author decides on
    /// proposals there as in the Review view.
    pub person: bool,
}

impl Powers {
    /// The person at the command line, who is not gated. (Convention 8.8)
    pub fn person() -> Powers {
        Powers {
            content: true,
            direct: true,
            spend: None,
            person: true,
        }
    }

    /// The model the author talks to in the Run view, which the author
    /// started: it reads the story, and writes directly where the story
    /// lets agents.
    pub fn own_model() -> Powers {
        Powers {
            person: false,
            ..Powers::person()
        }
    }

    pub fn has(&self, power: Power) -> bool {
        match power {
            Power::Content => self.content,
            Power::Direct => self.direct,
            Power::Spend => self.spend.is_some(),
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

/// Which stories on this machine allow each power: for each power a file
/// of storypnt's own, one line for each story, its id and its path. A
/// power granted when an agent is started is honoured only where this
/// allows it too (AGENT-011); only a person changes it, at a terminal.
/// The direct power's file is the one `:direct` has always kept.
#[derive(Clone, Debug)]
pub struct Trust {
    folder: Option<PathBuf>,
}

impl Trust {
    /// The files in storypnt's state folder, which is the user's own:
    /// never a path a project or an environment variable names. (CLI-012)
    pub fn here() -> Trust {
        Trust {
            folder: crate::folders::state_dir(),
        }
    }

    /// Files of the caller's choosing, in `folder`: for tests.
    pub fn at(folder: PathBuf) -> Trust {
        Trust { folder: Some(folder) }
    }

    fn file(&self, power: Power) -> Option<PathBuf> {
        self.folder.as_ref().map(|folder| folder.join(power.name()))
    }

    fn lines(&self, power: Power) -> Vec<String> {
        self.file(power)
            .as_deref()
            .map(crate::folders::read_lines)
            .unwrap_or_default()
    }

    /// Whether this story allows `power`. Anything that cannot be read
    /// says no.
    pub fn allows(&self, story: &StoryKey, power: Power) -> bool {
        story.line().is_some_and(|line| self.lines(power).contains(&line))
    }

    /// Allow `power` for this story, or stop allowing it.
    pub fn set_allowed(&self, story: &StoryKey, power: Power, on: bool) -> Result<(), String> {
        let file = self
            .file(power)
            .ok_or("storypnt has nowhere on this machine to keep that: set HOME or LOCALAPPDATA")?;
        let line = story
            .line()
            .ok_or("that story's path has characters storypnt cannot keep")?;
        let mut lines: Vec<String> = self.lines(power).into_iter().filter(|kept| *kept != line).collect();
        if on {
            lines.push(line);
        }
        crate::folders::write_lines(&file, &lines)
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
    name: String,
    key: StoryKey,
    trust: Trust,
    powers: Powers,
    /// What the story is called until it has a title: its file's name.
    file_title: String,
}

impl Agent {
    /// Open the story at `path` for an agent holding `powers`. It is
    /// called `agent` until it says what it is called.
    pub fn open(path: &Path, trust: Trust, powers: Powers) -> Result<Agent, String> {
        let mut story = Story::open(path)?;
        let key = StoryKey::of(&story, path)?;
        let name = agent_name("");
        story.act_as(&name);
        let file_title = path.file_stem().map_or_else(
            || path.display().to_string(),
            |stem| stem.to_string_lossy().into_owned(),
        );
        Ok(Agent {
            story,
            name,
            key,
            trust,
            powers,
            file_title,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Take the name the agent gives itself.
    pub fn call(&mut self, given: &str) {
        self.name = agent_name(given);
        self.story.act_as(&self.name);
    }

    /// Open the story for an agent started over MCP: each power granted
    /// at launch must be allowed for this story on this machine too, or
    /// the agent is not started, and both halves are named. A grant is
    /// never quietly dropped. (AGENT-011)
    pub fn open_granted(path: &Path, trust: Trust, powers: Powers) -> Result<Agent, String> {
        let agent = Agent::open(path, trust, powers)?;
        let missing: Vec<Power> = Power::ALL
            .into_iter()
            .filter(|power| powers.has(*power) && !agent.trust.allows(&agent.key, *power))
            .collect();
        if !missing.is_empty() {
            let flags: Vec<String> = missing.iter().map(|power| power.flag()).collect();
            let names: Vec<&str> = missing.iter().map(|power| power.name()).collect();
            let story = crate::cli::shell_word(path);
            return Err(format!(
                "{} {} given, but this machine does not allow {} for this story; the author allows it, at a terminal, with: storypnt allow {story} {}",
                flags.join(" and "),
                if flags.len() == 1 { "is" } else { "are" },
                names.join(" or "),
                names.join(",")
            ));
        }
        Ok(agent)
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
    /// `:direct off` narrows. (AGENT-011)
    pub fn direct(&self) -> bool {
        self.powers.direct && self.trust.is_direct(&self.key)
    }

    pub fn close(self) -> Result<(), String> {
        self.story.close()
    }

    // ---- reading: whatever the author can see (AGENT-002) ----

    pub fn world(&mut self) -> Result<Arc<World>, String> {
        self.story.world()
    }

    pub fn brief(&mut self, target: &Id) -> Result<Option<Brief>, String> {
        self.story.brief(target)
    }

    /// A scene's current prose, with its version.
    pub fn prose(&mut self, target: &Id) -> Result<Option<(VersionRow, String)>, String> {
        self.story.prose(target)
    }

    pub fn scene_lines(&mut self) -> Result<Vec<SceneLine>, String> {
        self.story.scene_lines()
    }

    pub fn scene_versions(&self, scene: &Id) -> Result<Vec<VersionRow>, String> {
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
    pub fn authorship(&mut self) -> Result<crate::authorship::Book, String> {
        let title = self.file_title.clone();
        self.story.authorship(&title)
    }

    /// Who wrote one scene. `None` when it is not in the book.
    pub fn scene_authorship(&mut self, target: &Id) -> Result<Option<crate::authorship::Scene>, String> {
        self.story.scene_authorship(target)
    }

    /// What a model found reading one scene's current prose in a run.
    pub fn model_reading(&mut self, target: &Id) -> Result<Option<ModelReading>, String> {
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

    // ---- deciding ----

    /// Every proposal, oldest first. Reading them needs no power; what an
    /// agent is told of each is for the caller to narrow.
    pub fn proposals(&mut self) -> Result<Vec<Proposal>, String> {
        self.story.proposals()
    }

    /// Whether this agent may apply or reject proposals: the person may;
    /// an agent may where it holds the direct power and the story allows
    /// it. (AGENT-014)
    pub fn may_decide(&self) -> Result<(), String> {
        if self.powers.person || self.direct() {
            return Ok(());
        }
        Err(
            "deciding on proposals takes the direct power: the author grants it by starting this server \
             with --allow-direct, and allowing direct for the story with storypnt allow"
                .to_string(),
        )
    }

    /// Apply waiting proposals. An agent never makes a version of a
    /// scene current this way: which prose stands is the author's to
    /// choose, whatever is granted. (AGENT-014, AGENT-006)
    pub fn apply_proposals(&mut self, ids: &[Id]) -> Result<Applied, String> {
        self.may_decide()?;
        if !self.powers.person {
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
        self.may_decide()?;
        self.story.reject_proposal(id)
    }

    /// Keep prose for a scene as a new version, marked as this agent's.
    /// `None` if it is the current version already, word for word.
    pub fn save_prose(&mut self, target: &Id, text: &str) -> Result<Option<SavedProse>, String> {
        self.story.save_agent_prose(&self.name, target, text)
    }
}

#[cfg(test)]
mod tests {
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

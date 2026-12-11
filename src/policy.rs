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
use crate::tools::{AUTHOR, Story};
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

/// Which stories on this machine let agents write directly: one line for
/// each, its id and its path, in a file of storypnt's own. Only a person
/// changes it, from the terminal view.
#[derive(Clone, Debug)]
pub struct Trust {
    file: Option<PathBuf>,
}

impl Trust {
    /// The file in storypnt's state folder.
    pub fn here() -> Trust {
        Trust {
            file: crate::folders::state_dir().map(|dir| dir.join("direct")),
        }
    }

    /// A file of the caller's choosing: for tests.
    pub fn at(file: PathBuf) -> Trust {
        Trust { file: Some(file) }
    }

    fn lines(&self) -> Vec<String> {
        self.file.as_deref().map(crate::folders::read_lines).unwrap_or_default()
    }

    /// Whether agents may write to this story directly. Anything that
    /// cannot be read says no.
    pub fn is_direct(&self, story: &StoryKey) -> bool {
        story.line().is_some_and(|line| self.lines().contains(&line))
    }

    /// Let agents write to this story directly, or stop them.
    pub fn set_direct(&self, story: &StoryKey, on: bool) -> Result<(), String> {
        let file = self
            .file
            .as_ref()
            .ok_or("storypnt has nowhere on this machine to keep that: set HOME or LOCALAPPDATA")?;
        let line = story
            .line()
            .ok_or("that story's path has characters storypnt cannot keep")?;
        let mut lines: Vec<String> = self.lines().into_iter().filter(|kept| *kept != line).collect();
        if on {
            lines.push(line);
        }
        crate::folders::write_lines(file, &lines)
    }
}

/// An agent at work on one story.
pub struct Agent {
    story: Story,
    name: String,
    key: StoryKey,
    trust: Trust,
    /// What the story is called until it has a title: its file's name.
    file_title: String,
}

impl Agent {
    /// Open the story at `path` for an agent. It is called `agent` until it
    /// says what it is called.
    pub fn open(path: &Path, trust: Trust) -> Result<Agent, String> {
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

    /// Whether the author lets agents write to this story directly, as
    /// this machine has it now.
    pub fn direct(&self) -> bool {
        self.trust.is_direct(&self.key)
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

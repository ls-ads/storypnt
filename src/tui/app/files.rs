//! Files beside the story. The working copy, taken up when the story
//! opens, brought into step while the author is idle, and started, moved
//! or stopped with `:files` (EDIT-003, EDIT-004); and the book exported
//! with `:export` (OUT-001).

use std::path::{Path, PathBuf};

use super::App;
use crate::export::{FORMATS, Format};
use crate::policy::StoryKey;
use crate::tools::{export_place, ready_to_write, write_export};
use crate::workcopy::{Looked, Places, WorkingCopy};

impl App {
    /// Remember, with `places`, where the working copy of the story at
    /// `path` is kept on this machine, and take it up if it has one. Without
    /// this, `:files` says it cannot. A folder that has gone is not made
    /// again unasked: `:files` makes it.
    pub fn copying(&mut self, places: Places, path: &Path) {
        let Ok(key) = StoryKey::of(&self.story, path) else {
            return;
        };
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let stem = path.file_stem().map_or("story".into(), |stem| stem.to_string_lossy());
        let beside = path.with_file_name(format!("{stem}-manuscript"));
        let kept = places.folder(&key);
        self.places = Some((places, key, beside));
        self.story_path = Some(path);
        let Some(folder) = kept else { return };
        match WorkingCopy::open(&mut self.story, &folder) {
            Ok((copy, looked)) => {
                self.working_copy = Some(copy);
                self.heard_from_files(&looked);
            }
            Err(error) => {
                self.message = Some((
                    format!("the manuscript is not kept in step: {error} · :files makes it again"),
                    true,
                ));
            }
        }
    }

    /// Bring the working copy into step with the story, if there is one,
    /// and say what that did. Gives back whether there is anything to draw.
    pub(super) fn keep_files_in_step(&mut self) -> bool {
        let Some(copy) = &mut self.working_copy else {
            return false;
        };
        match copy.look(&mut self.story) {
            Ok(looked) => self.heard_from_files(&looked),
            Err(error) => {
                // Stopped, so the error is said once rather than at every
                // look until it is mended.
                self.working_copy = None;
                self.message = Some((
                    format!("the manuscript stopped being kept in step: {error} · :files starts it again"),
                    true,
                ));
                true
            }
        }
    }

    /// Read the story again if a look took anything into it, and say what
    /// the look did. Gives back whether there is anything to draw.
    fn heard_from_files(&mut self, looked: &Looked) -> bool {
        if looked.changed_the_story() {
            self.refresh();
        }
        let summary = looked.summary();
        if !summary.is_empty() {
            self.say(summary.clone());
        }
        looked.changed_the_story() || !summary.is_empty()
    }

    /// `:files` puts the manuscript on disk beside the story, one Markdown
    /// file a scene, and keeps it in step; `:files DIR` puts it in DIR
    /// instead; `:files off` stops keeping it, and leaves the files.
    pub(super) fn files(&mut self, rest: &str) {
        let Some((places, key, beside)) = self.places.clone() else {
            return self.message = Some((
                "storypnt cannot tell where this story is kept, so it cannot keep its manuscript".to_string(),
                true,
            ));
        };
        if rest == "off" {
            let forgot = places.set(&key, None);
            match self.working_copy.take() {
                Some(copy) => self.say(format!(
                    "the manuscript is no longer kept in step; its files stay in {}",
                    copy.folder().display()
                )),
                None => self.say("the manuscript was not being kept in step"),
            }
            return self.check(forgot);
        }
        let folder = match rest {
            "" => match &self.working_copy {
                Some(copy) => copy.folder().to_path_buf(),
                None => places.folder(&key).unwrap_or(beside.clone()),
            },
            typed => folder_named(typed, beside.parent().unwrap_or(Path::new(""))),
        };
        if self
            .working_copy
            .as_ref()
            .is_some_and(|copy| same_folder(copy.folder(), &folder))
        {
            return self.say(format!(
                "the manuscript is in {}, kept in step · :files off stops that",
                folder.display()
            ));
        }
        match WorkingCopy::make(&mut self.story, &folder) {
            Ok((copy, looked)) => {
                let remembered = places.set(&key, Some(copy.folder()));
                let shown = copy.folder().display().to_string();
                self.working_copy = Some(copy);
                if looked.changed_the_story() {
                    self.refresh();
                }
                let summary = looked.summary();
                let said = format!("the manuscript is in {shown}, one file a scene, kept in step while storypnt runs");
                self.say(if summary.is_empty() {
                    said
                } else {
                    format!("{said} · {summary}")
                });
                self.check(remembered);
            }
            Err(error) => self.message = Some((error, true)),
        }
    }
}

impl App {
    /// `:export` writes the book beside the story as Markdown, from the
    /// newest draft or one made for it if the book has changed since;
    /// `:export FORMAT`, `:export FILE` or `:export FORMAT FILE` say how
    /// and where. (OUT-001, TEXT-008)
    pub(super) fn export(&mut self, rest: &str) {
        let Some(path) = self.story_path.clone() else {
            return self.message = Some((
                "storypnt cannot tell where this story is kept, so it cannot tell where the book goes".to_string(),
                true,
            ));
        };
        let (first, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let (format, file) = match Format::named(first) {
            Some(format) => (Some(format), after.trim()),
            // One word with no ending and no folder is a format misnamed,
            // not a file to make.
            None if !rest.is_empty() && !rest.contains(['.', '/', '\\', ' ']) => {
                return self.message = Some((format!("there is no format called {rest}: say {FORMATS}"), true));
            }
            None => (None, rest),
        };
        let named = (!file.is_empty()).then(|| folder_named(file, path.parent().unwrap_or(Path::new(""))));
        // Unnamed, the format follows the file's ending, or is Markdown.
        let format = format
            .or_else(|| named.as_deref().and_then(Format::of_file))
            .unwrap_or(Format::Markdown);
        if let Err(error) = ready_to_write(named.as_deref(), format) {
            return self.message = Some((error, true));
        }
        let title = self.title.clone();
        let exported = match self.story.export(format, &title, Some(&path)) {
            Ok(exported) => exported,
            Err(error) => return self.message = Some((error, true)),
        };
        let place = export_place(&path, named.as_deref(), &exported);
        match write_export(&place, &exported) {
            Ok(_) => {
                if exported.new_draft {
                    self.refresh();
                }
                self.say(exported.told(&place).join(" · "));
            }
            Err(error) => {
                // The book was never written, so it is no draft.
                let taken_back = self.story.take_back_draft(&exported);
                self.message = Some((taken_back.err().unwrap_or(error), true));
            }
        }
    }
}

/// A folder the author typed: from their home for `~`, and from the
/// story's own folder when it is not a full path. Made whole, so that the
/// folder remembered is the same wherever storypnt is started from.
fn folder_named(typed: &str, story_folder: &Path) -> PathBuf {
    let home = crate::folders::home_dir();
    let path = match (typed.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(typed),
    };
    let path = if path.is_absolute() {
        path
    } else {
        story_folder.join(path)
    };
    std::path::absolute(&path).unwrap_or(path)
}

/// Whether two paths name one folder.
fn same_folder(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

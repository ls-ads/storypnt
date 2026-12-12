//! Files beside the story. The working copy, taken up when the story
//! opens, brought into step while the author is idle, and started, moved
//! or stopped with `:files` (EDIT-003, EDIT-004); and the book exported
//! with `:export` (OUT-001).

use std::path::{Path, PathBuf};

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{App, Request};
use crate::export::Format;
use crate::policy::StoryKey;
use crate::tools::Story;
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
            None if !rest.is_empty() && (!rest.contains(['.', '/', '\\', ' ']) || is_trim_misnamed(first)) => {
                return self.message = Some((crate::export::unknown_format(rest), true));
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
        if self.exporting.is_some() {
            return self.say("the book is being written already: Ctrl-c stops it");
        }
        // A long book takes a while to set out and write, so it is done on
        // a thread of its own and the view goes on answering. (PERF-002)
        let stop = Arc::new(AtomicBool::new(false));
        self.exporting = Some(Arc::clone(&stop));
        self.requests.push_back(Request::Export(ExportWork {
            path,
            named,
            format,
            title: self.title.clone(),
            stop,
        }));
        self.say("writing the book · Ctrl-c stops it");
    }

    /// The export's thread has ended: what it wrote, or why it did not.
    pub fn export_over(&mut self, outcome: Result<Exporting, String>) {
        self.exporting = None;
        match outcome {
            Ok(Exporting::Written { told, new_draft }) => {
                if new_draft {
                    self.refresh();
                }
                self.say(told);
            }
            Ok(Exporting::Stopped) => self.say("stopped: the book was not written, and no draft was made"),
            Err(error) => self.message = Some((error, true)),
        }
    }

    /// Quitting while the book is being written: stop it, and say whether
    /// there was one to wait for.
    pub fn stop_export_on_quit(&mut self) -> bool {
        match &self.exporting {
            Some(stop) => {
                stop.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    /// Ctrl-c while the book is being written: it is not written.
    pub(super) fn stop_export(&mut self) {
        if let Some(stop) = &self.exporting {
            stop.store(true, Ordering::SeqCst);
            self.say("stopping: the book will not be written");
        }
    }
}

/// An export to do away from the loop: everything it needs, and the flag
/// Ctrl-c raises. (PERF-002)
pub struct ExportWork {
    pub path: PathBuf,
    named: Option<PathBuf>,
    format: Format,
    title: String,
    stop: Arc<AtomicBool>,
}

/// How an export ended.
pub enum Exporting {
    Written { told: String, new_draft: bool },
    Stopped,
}

impl ExportWork {
    /// Set the book out and write it, through a connection to the story
    /// of its own, as a run has. Stopped before the file is written, the
    /// draft it made is taken back: a book never written is no draft.
    pub fn work(&self) -> Result<Exporting, String> {
        let mut story = Story::open(&self.path)?;
        let exported = story.export(self.format, &self.title, Some(&self.path))?;
        let stopped = self.stop.load(Ordering::SeqCst);
        let place = export_place(&self.path, self.named.as_deref(), &exported);
        let written = match stopped {
            true => Ok(Vec::new()),
            false => write_export(&place, &exported),
        };
        let outcome = match written {
            Ok(_) if stopped => {
                story.take_back_draft(&exported)?;
                Ok(Exporting::Stopped)
            }
            Ok(_) => Ok(Exporting::Written {
                told: exported.told(&place).join(" · "),
                new_draft: exported.new_draft,
            }),
            Err(error) => Err(story.take_back_draft(&exported).err().unwrap_or(error)),
        };
        story.close()?;
        outcome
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

/// Whether `word` names a book for print at a trim there is not, as
/// `pdf:7x10`: told so, not taken for a file's name.
fn is_trim_misnamed(word: &str) -> bool {
    word.split_once(':')
        .is_some_and(|(format, _)| matches!(format.to_ascii_lowercase().as_str(), "pdf" | "typst" | "typ"))
}

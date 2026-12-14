//! Which story a server registered once for every story serves: the one
//! at or above the folder it was started in. (AGENT-026; convention A19)
//!
//! The folder is the one the operating system reports for the process,
//! never one named in the environment or by a call: whoever starts the
//! server chooses its folder, as a person opening a session in a book's
//! folder does, and nothing an agent says moves it.

use std::path::{Path, PathBuf};

/// What a server here serves: a story, or the one sentence every tool
/// answers when there is none to serve.
pub enum Found {
    One(PathBuf),
    Not(String),
}

/// The story for this process's folder.
pub fn story_here() -> Found {
    match std::env::current_dir() {
        Ok(folder) => story_at_or_above(&folder),
        Err(error) => Found::Not(format!(
            "storypnt cannot tell which folder it was started in ({error}), so it serves no story; start it in a story's folder, or name the story: storypnt mcp STORY"
        )),
    }
}

/// The story in the nearest folder at or above `start` that holds any.
/// Several there are as none: which one is the person's to say.
pub fn story_at_or_above(start: &Path) -> Found {
    for folder in start.ancestors() {
        let stories = stories_in(folder);
        match stories.as_slice() {
            [] => continue,
            [one] => return Found::One(one.clone()),
            many => {
                return Found::Not(format!(
                    "{} holds {} stories, so storypnt cannot tell which to serve; name one on the launch line: storypnt mcp STORY",
                    folder.display(),
                    many.len()
                ));
            }
        }
    }
    Found::Not(format!(
        "there is no story in {} or any folder above it; make one there with: storypnt new NAME",
        start.display()
    ))
}

/// The story files in `folder`, in order. The copy an upgrade keeps of a
/// story as it was (`tides.format-8.storypnt`) is not one.
fn stories_in(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut stories: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "storypnt"))
        .filter(|path| path.is_file())
        .filter(|path| !kept_by_an_upgrade(path))
        .collect();
    stories.sort();
    stories
}

fn kept_by_an_upgrade(path: &Path) -> bool {
    let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
        return false;
    };
    let Some((_, format)) = stem.rsplit_once(".format-") else {
        return false;
    };
    let (format, again) = format.split_once('-').unwrap_or((format, "0"));
    !format.is_empty()
        && format.chars().all(|c| c.is_ascii_digit())
        && !again.is_empty()
        && again.chars().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_an_upgrade_kept_is_not_a_story() {
        assert!(kept_by_an_upgrade(Path::new("tides.format-8.storypnt")));
        assert!(kept_by_an_upgrade(Path::new("tides.format-8-2.storypnt")));
        assert!(!kept_by_an_upgrade(Path::new("tides.storypnt")));
        assert!(!kept_by_an_upgrade(Path::new("the.format-of-it.storypnt")));
    }
}

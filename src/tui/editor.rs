//! Handing text to the author's own editor and taking back what was saved.
//! storypnt edits no prose itself: `e` on a scene, or on a field of long
//! text, opens `$VISUAL` or `$EDITOR` on a file holding the text. (EDIT-001, EDIT-002)
//!
//! The file sits in the system's temporary folder for as long as the editor
//! is open, readable only by its owner where the system allows it, and is
//! removed afterwards whatever happened.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

/// The editor to run, from `$VISUAL`, then `$EDITOR`, then the one every
/// system has. The variable may carry arguments: `code --wait`.
pub fn command(var: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    for name in ["VISUAL", "EDITOR"] {
        if let Some(value) = var(name) {
            let words: Vec<String> = value.split_whitespace().map(str::to_string).collect();
            if !words.is_empty() {
                return words;
            }
        }
    }
    vec![if cfg!(windows) { "notepad" } else { "vi" }.to_string()]
}

/// Open `text` in the editor and give back what the file held when the
/// editor ended, or an error if the editor could not be run or failed.
/// The caller hands the terminal over before and takes it back after.
pub fn edit(text: &str, suffix: &str) -> Result<String, String> {
    let words = command(&|name| std::env::var(name).ok());
    let path = scratch_path(suffix);
    let outcome = write_private(&path, text)
        .and_then(|()| run(&words, &path))
        .and_then(|()| {
            fs::read_to_string(&path).map_err(|error| format!("cannot read back what the editor saved: {error}"))
        });
    // Removed whatever happened: the text must not stay behind in a
    // temporary folder.
    let _ = fs::remove_file(&path);
    outcome
}

fn run(words: &[String], path: &Path) -> Result<(), String> {
    let (program, args) = words.split_first().ok_or("no editor is named")?;
    let status = Command::new(program)
        .args(args)
        .arg(path)
        .status()
        .map_err(|error| format!("cannot start the editor {program}: {error}; set $VISUAL or $EDITOR"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("the editor {program} ended with an error; nothing was changed"))
    }
}

/// A fresh name in the temporary folder: the process and a counter make it
/// unique, and the ending tells the editor what the text is.
fn scratch_path(suffix: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("storypnt-{}-{n}{suffix}", std::process::id()))
}

/// Make the file new (never replacing one), readable only by its owner on
/// systems that have owners, and write `text` to it.
fn write_private(path: &Path, text: &str) -> Result<(), String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file: File = options
        .open(path)
        .map_err(|error| format!("cannot make a file for the editor: {error}"))?;
    file.write_all(text.as_bytes())
        .and_then(|()| file.flush())
        .map_err(|error| format!("cannot write the file for the editor: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_editor_comes_from_visual_then_editor_and_keeps_its_arguments() {
        let both = |name: &str| match name {
            "VISUAL" => Some("code --wait".to_string()),
            "EDITOR" => Some("nvim".to_string()),
            _ => None,
        };
        assert_eq!(command(&both), vec!["code", "--wait"]);
        let editor = |name: &str| (name == "EDITOR").then(|| "nvim".to_string());
        assert_eq!(command(&editor), vec!["nvim"]);
        let blank = |name: &str| (name == "VISUAL").then(|| "  ".to_string());
        assert_eq!(command(&blank).len(), 1);
    }

    #[test]
    fn a_scratch_file_is_new_each_time() {
        assert_ne!(scratch_path(".md"), scratch_path(".md"));
    }
}

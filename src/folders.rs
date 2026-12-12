//! Where storypnt keeps what is not in a story, as gridpnt does: models and
//! colours in the config folder, and what this machine remembers
//! about stories in the state folder. Nothing in a story file ever names
//! these places. (FILE-004)

use std::path::{Path, PathBuf};

/// The user's home folder, from the environment.
pub fn home_dir() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    crate::host::person_var(var)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// `STORYPNT_HOME`, when set: one folder for all of storypnt's own files,
/// on every system. It moves files, never trust: an agent's allowance comes
/// only from the per-user folder the system reports, in `os_folder`.
/// (CLI-018; convention 8.9, 10.1)
fn storypnt_home() -> Option<PathBuf> {
    crate::host::person_var("STORYPNT_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// `STORYPNT_HOME`, or `%APPDATA%\storypnt` on Windows,
/// `$XDG_CONFIG_HOME/storypnt` or `~/.config/storypnt` elsewhere: where
/// `providers.ini` is.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(home) = storypnt_home() {
        return Some(home);
    }
    let base = if cfg!(windows) {
        crate::host::person_var("APPDATA")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    } else {
        crate::host::person_var("XDG_CONFIG_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| home_dir().map(|home| home.join(".config")))
    };
    base.map(|dir| dir.join("storypnt"))
}

/// `state` inside `STORYPNT_HOME`, or `%LOCALAPPDATA%\storypnt` on
/// Windows, `$XDG_STATE_HOME/storypnt` or `~/.local/state/storypnt`
/// elsewhere.
pub fn state_dir() -> Option<PathBuf> {
    if let Some(home) = storypnt_home() {
        return Some(home.join("state"));
    }
    let base = if cfg!(windows) {
        crate::host::person_var("LOCALAPPDATA")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    } else {
        crate::host::person_var("XDG_STATE_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| home_dir().map(|home| home.join(".local").join("state")))
    };
    base.map(|dir| dir.join("storypnt"))
}

/// The lines of one of storypnt's own files; none if it cannot be read.
pub fn read_lines(file: &Path) -> Vec<String> {
    std::fs::read_to_string(file)
        .map(|text| text.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

/// Write one of storypnt's own files whole: beside its place first and
/// then moved in, so it is never seen half written. Its folder is made if
/// it is not there.
pub fn write_lines(file: &Path, lines: &[String]) -> Result<(), String> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|error| format!("cannot make {}: {error}", folder.display()))?;
    }
    let fresh = file.with_extension("new");
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    std::fs::write(&fresh, text).map_err(|error| format!("cannot write {}: {error}", fresh.display()))?;
    std::fs::rename(&fresh, file).map_err(|error| format!("cannot write {}: {error}", file.display()))
}

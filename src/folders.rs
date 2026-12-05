//! Where storypnt keeps what is not in a story, as gridpnt does: models and
//! colours (later) in the config folder, and what this machine remembers
//! about stories in the state folder. Nothing in a story file ever names
//! these places. (FILE-004)

use std::path::PathBuf;

/// The user's home folder, from the environment.
pub fn home_dir() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// `%LOCALAPPDATA%\storypnt` on Windows, `$XDG_STATE_HOME/storypnt` or
/// `~/.local/state/storypnt` elsewhere.
pub fn state_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    } else {
        std::env::var_os("XDG_STATE_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| home_dir().map(|home| home.join(".local").join("state")))
    };
    base.map(|dir| dir.join("storypnt"))
}

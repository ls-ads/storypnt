//! Keys: fetched for each call, dropped after it. (SAFE-006, D-009)
//!
//! A key comes from an environment variable, or from the output of a
//! command set up in `providers.ini`, such as a password manager's. It
//! is read when a call is about to be made, held in memory for that call,
//! and never written anywhere: not to `providers.ini`, not to the story,
//! not to a log.

use std::process::{Command, Stdio};

/// Where a model's key comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeySource {
    /// No key: a model on this machine, or a server that asks for none.
    None,
    /// The environment variable of this name.
    Env(String),
    /// What this command prints, run through the system's shell.
    Command(String),
}

impl KeySource {
    /// Where the key comes from, for a message: ` from ANTHROPIC_API_KEY`.
    pub fn described(&self) -> String {
        match self {
            KeySource::None => String::new(),
            KeySource::Env(name) => format!(" from {name}"),
            KeySource::Command(_) => " from key_command".to_string(),
        }
    }

    /// Fetch the key. `None` for a model that takes none.
    pub fn borrow(&self) -> Result<Option<Key>, String> {
        match self {
            KeySource::None => Ok(None),
            KeySource::Env(name) => match std::env::var(name) {
                Ok(key) if !key.trim().is_empty() => Ok(Some(Key(key.trim().to_string()))),
                _ => Err(format!("no key: {name} is not set in the environment")),
            },
            KeySource::Command(command) => run(command).map(|key| Some(Key(key))),
        }
    }
}

/// A key, for the length of one call. It does not print itself, so it
/// cannot end up in a message or a log by mistake.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(String);

impl Key {
    /// For the request that carries it, and nothing else.
    pub fn reveal(&self) -> &str {
        &self.0
    }

    /// For tests, which have no real key to borrow.
    pub fn new(key: &str) -> Key {
        Key(key.to_string())
    }
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(hidden)")
    }
}

/// Run the author's own command through the system's shell and take its
/// first line of output as the key. Its input is closed, so a command
/// that would ask a question fails instead of waiting for an answer that
/// cannot come while the screen is storypnt's.
fn run(command: &str) -> Result<String, String> {
    let output = shell(command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| format!("cannot run key_command: {error}"))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        let said = said.lines().next().unwrap_or("").trim();
        return Err(match said {
            "" => format!("key_command failed ({})", output.status),
            said => format!("key_command failed: {said}"),
        });
    }
    let printed = String::from_utf8_lossy(&output.stdout);
    match printed.lines().map(str::trim).find(|line| !line.is_empty()) {
        Some(key) => Ok(key.to_string()),
        None => Err("key_command printed no key".to_string()),
    }
}

/// The author's command, to run through the system's shell as they would
/// type it. On Windows it goes to `cmd` as written: passed as an ordinary
/// argument, its quotes would be escaped again on the way, and `cmd` does
/// not undo that, so `echo "sk-x"` would print `\"sk-x\"`. An agent
/// program is started this way too (`agent.rs`).
#[cfg(windows)]
pub(super) fn shell(command: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let mut shell = Command::new("cmd");
    shell.args(["/D", "/S", "/C"]).raw_arg(format!("\"{command}\""));
    shell
}

#[cfg(not(windows))]
pub(super) fn shell(command: &str) -> Command {
    let mut shell = Command::new("sh");
    shell.arg("-c").arg(command);
    shell
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_never_prints_itself() {
        assert_eq!(format!("{:?}", Key::new("sk-secret")), "Key(hidden)");
    }

    #[test]
    fn a_key_comes_from_what_a_command_prints() {
        let key = KeySource::Command("echo sk-from-command".to_string()).borrow();
        assert_eq!(
            key.map(|key| key.map(|key| key.reveal().to_string())),
            Ok(Some("sk-from-command".to_string()))
        );
    }

    #[test]
    fn a_missing_variable_is_said_by_name() {
        let error = KeySource::Env("STORYPNT_TEST_NO_SUCH_KEY".to_string())
            .borrow()
            .unwrap_err();
        assert_eq!(error, "no key: STORYPNT_TEST_NO_SUCH_KEY is not set in the environment");
    }
}

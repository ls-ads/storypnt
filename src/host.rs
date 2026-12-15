//! Every program storypnt starts on the person's machine is made here: an
//! agent program, a key command, the editor, typst, tmux, and the host a
//! server is registered with. One place, so that one rule holds for all.
//!
//! The rule is for tests. A test binary (a debug build of any program but
//! `storypnt` itself, as cargo builds each test) starts each program with
//! PATH holding only a folder of its own, and every home and state folder
//! inside that folder, so a test
//! that names a program by mistake finds nothing, and none can read or
//! change the person's settings, keys or real programs. A test that wants
//! a stand-in gives it by its full path. A release build, and storypnt as
//! a person runs it, are untouched. A program started anywhere else is
//! refused by a check in `tests/layers.rs`.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::Command;

/// A command for `program`, which storypnt is about to start.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[cfg_attr(not(debug_assertions), allow(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(debug_assertions)]
    if let Some(sandbox) = sandbox() {
        fenced(&mut command, sandbox);
    }
    command
}

/// The program `name` as a shell finds it on PATH, by its whole path. On
/// Windows a script counts as a program, as `claude.cmd` is when npm
/// installs it, which `Command::new("claude")` alone would not find. In
/// a test binary PATH is the sandbox's `bin`.
pub fn find_program(name: &str) -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    let path = match sandbox() {
        Some(sandbox) => sandbox.join("bin").into_os_string(),
        None => std::env::var_os("PATH")?,
    };
    #[cfg(not(debug_assertions))]
    let path = std::env::var_os("PATH")?;
    let endings: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    std::env::split_paths(&path)
        .flat_map(|folder| endings.iter().map(move |ending| folder.join(format!("{name}{ending}"))))
        .find(|file| is_program(file))
}

#[cfg(unix)]
fn is_program(file: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    file.metadata()
        .is_ok_and(|data| data.is_file() && data.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_program(file: &std::path::Path) -> bool {
    file.is_file()
}

/// The variable `name` that says where the person's own folders are
/// (the home, the config and state folders, storypnt's own home), as
/// storypnt reads it. In a test binary it names the sandbox's folder, and
/// STORYPNT_HOME is unset, so no test reads the person's settings or
/// state by mistake; everywhere else it is the environment's.
pub fn person_var(name: &str) -> Option<std::ffi::OsString> {
    #[cfg(debug_assertions)]
    if let Some(sandbox) = sandbox() {
        return HOMES
            .contains(&name)
            .then(|| sandbox.join(name.to_lowercase()).into_os_string());
    }
    std::env::var_os(name)
}

/// For tests alone: put `command` inside this test binary's sandbox, as
/// every program storypnt starts from one is. The tests' own helper
/// (`tests/common`) fences storypnt itself this way.
#[cfg(debug_assertions)]
pub fn fence(command: &mut Command) {
    if let Some(sandbox) = sandbox() {
        fenced(command, sandbox);
    }
}

/// How each test program's sandbox is named, before its process id.
#[cfg(debug_assertions)]
const SANDBOX_NAME: &str = "storypnt-zq7-test-folder-host-";

/// Remove the sandboxes of test programs that ended long ago: a sandbox
/// is never removed by its own program, which cannot know when its last
/// test is over. Six hours is far past any run of the tests.
#[cfg(debug_assertions)]
fn sweep_old_sandboxes() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let named = entry.file_name().to_string_lossy().starts_with(SANDBOX_NAME);
        let old = entry
            .metadata()
            .and_then(|data| data.modified())
            .ok()
            .and_then(|changed| changed.elapsed().ok())
            .is_some_and(|age| age > std::time::Duration::from_secs(6 * 60 * 60));
        if named && old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// For tests alone: this test binary's sandbox, and None in any other
/// program. Cargo names a test's program after its file, with a hash
/// (`cli-1a2b…`, `storypnt-1a2b…` for the unit tests); the program itself
/// is `storypnt`. Its `bin` folder is the only PATH a fenced program has.
#[cfg(debug_assertions)]
pub fn sandbox() -> Option<&'static std::path::Path> {
    static SANDBOX: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    SANDBOX
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            let a_test = exe.file_stem()? != "storypnt";
            a_test.then(|| {
                sweep_old_sandboxes();
                std::env::temp_dir().join(format!("{SANDBOX_NAME}{}", std::process::id()))
            })
        })
        .as_deref()
}

/// The operating system's own program `name` (`taskkill`, `kill`), by
/// its full path, never one found on PATH. It is part of the system, not
/// of the person's set-up, so no test needs it fenced.
pub fn system(name: &str) -> Command {
    #[cfg(windows)]
    let program = {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        PathBuf::from(root).join("System32").join(format!("{name}.exe"))
    };
    #[cfg(not(windows))]
    let program = PathBuf::from("/bin").join(name);
    Command::new(program)
}

/// The shell a command line is given to: `sh`, or Windows's own `cmd`, by
/// its full path, so no program of the same name earlier on PATH is run.
pub fn shell_program() -> PathBuf {
    #[cfg(windows)]
    {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        PathBuf::from(root).join("System32").join("cmd.exe")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/bin/sh")
    }
}

/// The variables that say where a person's programs, settings and state
/// are, each pointed into the sandbox in a test. STORYPNT_HOME, which
/// would name one folder for all of them, is taken away instead, so a
/// test can point storypnt at a folder of its own the usual ways.
#[cfg(debug_assertions)]
const HOMES: [&str; 8] = [
    "HOME",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_CACHE_HOME",
];

/// PATH and every home inside `sandbox`, each folder made so a program
/// that writes to one writes there.
#[cfg(debug_assertions)]
fn fenced(command: &mut Command, sandbox: &std::path::Path) {
    let programs = sandbox.join("bin");
    let _ = std::fs::create_dir_all(&programs);
    command.env("PATH", &programs);
    command.env_remove("STORYPNT_HOME");
    for name in HOMES {
        let home = sandbox.join(name.to_lowercase());
        let _ = std::fs::create_dir_all(&home);
        command.env(name, home);
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;

    /// In a test binary, a program is given no PATH but the sandbox's and
    /// no home but one inside it.
    #[test]
    fn a_program_started_from_a_test_reaches_nothing_of_the_persons() {
        let command = command("anything");
        let set: Vec<(String, String)> = command
            .get_envs()
            .filter_map(|(name, value)| Some((name.to_str()?.to_string(), value?.to_str()?.to_string())))
            .collect();
        let sandbox = sandbox()
            .expect("a unit test is a test binary")
            .to_string_lossy()
            .into_owned();
        for name in [
            "PATH",
            "HOME",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "XDG_CONFIG_HOME",
        ] {
            let value = set.iter().find(|(set, _)| set == name).map(|(_, value)| value.clone());
            assert!(
                value.as_deref().is_some_and(|value| value.starts_with(&sandbox)),
                "{name}: {value:?}"
            );
        }
        let home = command.get_envs().find(|(name, _)| *name == "STORYPNT_HOME");
        assert_eq!(home.map(|(_, value)| value), Some(None), "STORYPNT_HOME is taken away");
    }
}

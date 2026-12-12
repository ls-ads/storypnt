//! A folder of its own for each test, removed when the test ends.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

pub mod stair;

/// A marker no story text contains, so a test can look for the folder's
/// name inside a story file and know that a match is a leak.
pub const MARKER: &str = "zq7-test-folder";

static NEXT: AtomicU32 = AtomicU32::new(0);

pub struct Folder {
    path: PathBuf,
}

impl Folder {
    pub fn new() -> Folder {
        let unique = format!(
            "storypnt-{MARKER}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(unique);
        // A folder an earlier run left, under a process id used again.
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a folder for the test");
        Folder { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The path of a file called `name` in this folder. It need not exist.
    pub fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    /// The names of everything in the folder, sorted.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.path)
            .expect("the test folder can be listed")
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

// ---- starting programs (the family's rule on tests and host programs) ----
//
// No test may reach the person's real programs, settings or keys, even by
// mistake. Every program a test starts is made here, with nothing of the
// test's own environment: PATH is a folder holding only what the test
// put there, and every home and state folder is inside this test
// program's sandbox (`storypnt::host::sandbox`), which storypnt also
// fences its own programs into when a test runs it in-process. A real
// typst or tmux is let in by name, by its full path, with the homes still
// fenced. `tests/layers.rs` fails on a program started anywhere else.

/// The sandbox of this test program.
pub fn sandbox() -> &'static Path {
    #[cfg(debug_assertions)]
    return storypnt::host::sandbox().expect("a test program has a sandbox");
    // A release build of storypnt holds no sandbox, so a test built for
    // release (tests/perf.rs) keeps one of its own, named as storypnt's.
    #[cfg(not(debug_assertions))]
    {
        static SANDBOX: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        SANDBOX.get_or_init(|| std::env::temp_dir().join(format!("storypnt-{MARKER}-host-{}", std::process::id())))
    }
}

/// PATH and every home in the sandbox, as storypnt's debug build fences
/// what it starts: for a test built for release, whose storypnt has no
/// fence.
#[cfg(not(debug_assertions))]
fn fence_here(command: &mut Command) {
    let programs = sandbox().join("bin");
    let _ = std::fs::create_dir_all(&programs);
    command.env("PATH", &programs);
    for name in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
    ] {
        let home = sandbox().join(name.to_lowercase());
        let _ = std::fs::create_dir_all(&home);
        command.env(name, home);
    }
}

/// `program`, fenced: an empty environment but for what Windows needs to
/// start a program at all and the temporary folder, PATH and the homes
/// in the sandbox, and storypnt's own folder there too.
pub fn fenced(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    command.env_clear();
    for kept in ["SystemRoot", "windir", "SystemDrive", "TERM"] {
        if let Some(value) = std::env::var_os(kept) {
            command.env(kept, value);
        }
    }
    let temp = std::env::temp_dir();
    for name in ["TEMP", "TMP", "TMPDIR"] {
        command.env(name, &temp);
    }
    #[cfg(debug_assertions)]
    storypnt::host::fence(&mut command);
    #[cfg(not(debug_assertions))]
    fence_here(&mut command);
    command.env("STORYPNT_TEST_OWN_FOLDER", sandbox().join("own"));
    command
}

/// storypnt itself, fenced.
pub fn storypnt() -> Command {
    fenced(env!("CARGO_BIN_EXE_storypnt"))
}

/// This test program again, fenced, for a test that measures itself in a
/// process of its own.
pub fn this_test() -> Command {
    fenced(std::env::current_exe().expect("the test program knows itself"))
}

/// The real `name` (typst, tmux), found on the test's own PATH and given
/// by its full path, or None where it is not installed. The named
/// exceptions to the rule: nothing else of the person's is reached.
pub fn real(name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|folder| folder.join(&file))
        .find(|path| path.is_file())
}

/// Put the real `name` in the sandbox's `bin`, the PATH every fenced
/// program has, so storypnt finds it there; false where it is not
/// installed. Linked where the system allows, else copied, once for the
/// whole test program. Tests run side by side: a copy is never made onto
/// a link another test made, which, being the real program's own file,
/// the copy would empty as it began; and a copy is made under another
/// name and renamed, so no test runs it half written.
pub fn let_in(name: &str) -> bool {
    static LETTING_IN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let Some(found) = real(name) else {
        return false;
    };
    let _one_at_a_time = LETTING_IN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let programs = sandbox().join("bin");
    std::fs::create_dir_all(&programs).expect("the sandbox's bin");
    let file = found.file_name().expect("a program has a name");
    let place = programs.join(file);
    if place.exists() {
        return true;
    }
    if std::fs::hard_link(&found, &place).is_ok() {
        return true;
    }
    let partial = programs.join(format!("{}.partial", file.to_string_lossy()));
    std::fs::copy(&found, &partial).expect("a copy of the program in the sandbox");
    std::fs::rename(&partial, &place).expect("the copy put in place");
    true
}

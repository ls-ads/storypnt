//! A folder of its own for each test, removed when the test ends.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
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

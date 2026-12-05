//! One run is worked by one storypnt at a time: a second, in another
//! terminal or the terminal view, would send each scene again and pay for
//! it twice. A worker holds a lock on a file beside the story while it
//! works, as SQLite keeps its own files there, and lets go of it and takes
//! the file away when it ends. The operating system lets go of the lock
//! however the worker ends, so a storypnt that was killed holds nothing,
//! and its run carries on at once. (GEN-005, SAFE-004)

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

/// A run held by this worker, let go of when dropped.
pub struct Held {
    file: File,
    path: PathBuf,
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.file.unlock();
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Take hold of run `run` of the story at `story`, or say why not.
pub fn hold(story: &Path, run: i64) -> Result<Held, String> {
    let path = lock_file(story, run);
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|error| format!("cannot make {}: {error}", path.display()))?;
    // A face asking whether the run is held holds the lock for a moment
    // itself: worth a second try before saying another storypnt has it.
    for tries_left in [1, 0] {
        match file.try_lock() {
            Ok(()) => return Ok(Held { file, path }),
            Err(TryLockError::WouldBlock) if tries_left > 0 => thread::sleep(Duration::from_millis(50)),
            Err(TryLockError::WouldBlock) => break,
            Err(TryLockError::Error(error)) => return Err(format!("cannot lock {}: {error}", path.display())),
        }
    }
    Err(format!("run {run} is at work in another storypnt"))
}

/// Whether another storypnt is at work on run `run` of the story at
/// `story` now.
pub fn held_elsewhere(story: &Path, run: i64) -> bool {
    // No file, no worker: one at work keeps its file until it ends.
    let Ok(file) = File::open(lock_file(story, run)) else {
        return false;
    };
    match file.try_lock_shared() {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(TryLockError::WouldBlock) => true,
        Err(TryLockError::Error(_)) => false,
    }
}

/// The file a worker of run `run` holds: `book.storypnt-run3.lock` beside
/// `book.storypnt`.
fn lock_file(story: &Path, run: i64) -> PathBuf {
    let mut name = story.file_name().map(|name| name.to_os_string()).unwrap_or_default();
    name.push(format!("-run{run}.lock"));
    story.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_is_held_by_one_worker_at_a_time_and_let_go_of_when_it_ends() {
        let folder = std::env::temp_dir().join(format!("storypnt-hold-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let story = folder.join("book.storypnt");
        assert!(!held_elsewhere(&story, 1));
        let held = hold(&story, 1).unwrap();
        assert!(held_elsewhere(&story, 1));
        assert!(!held_elsewhere(&story, 2));
        let second = hold(&story, 1).map(|_| ()).unwrap_err();
        assert_eq!(second, "run 1 is at work in another storypnt");
        drop(held);
        assert!(!held_elsewhere(&story, 1));
        assert!(!folder.join("book.storypnt-run1.lock").exists());
        let _ = std::fs::remove_dir_all(&folder);
    }
}

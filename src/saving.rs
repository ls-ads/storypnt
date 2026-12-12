//! Whether the story is being written, and for how long: a write and its
//! sync stay on the view's own thread, so a change is on the disk before it
//! is shown (D-025), and when one is slow the view says it is saving rather
//! than seem stuck. (PERF-002)
//!
//! The store marks when each write begins and ends. A watcher on a thread
//! of its own looks every few milliseconds, and once a write has gone on
//! past the bound it says so, once for that write. The view's thread is
//! inside the write then, so nothing else is drawing; once it is out, the
//! view draws itself again whole.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// How long a write may take before the view says it is saving.
pub const BOUND: Duration = Duration::from_millis(250);

/// How often the watcher looks.
const TICK: Duration = Duration::from_millis(20);

/// A write in progress, as the store marks it and a watcher reads it.
#[derive(Debug, Default)]
pub struct Saving {
    /// When the write going on now began; None between writes.
    since: Mutex<Option<Instant>>,
    /// Said for the write going on now: it is said once.
    said_now: AtomicBool,
    /// Said since the view last drew itself whole.
    said: AtomicBool,
}

impl Saving {
    /// A write begins.
    pub fn begin(&self) {
        *self.since.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Instant::now());
        self.said_now.store(false, Ordering::SeqCst);
    }

    /// The write has ended, kept or not.
    pub fn end(&self) {
        *self.since.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    /// Whether the write going on has passed `bound` and has not been said
    /// yet: if so, it counts as said from now.
    pub fn overdue(&self, bound: Duration) -> bool {
        let since = *self.since.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let late = since.is_some_and(|since| since.elapsed() >= bound);
        if late && !self.said_now.swap(true, Ordering::SeqCst) {
            self.said.store(true, Ordering::SeqCst);
            return true;
        }
        false
    }

    /// Whether the watcher said it was saving since this was last asked:
    /// then what it drew is to be drawn over.
    pub fn take_said(&self) -> bool {
        self.said.swap(false, Ordering::SeqCst)
    }
}

/// Watch `saving` on a thread of its own, calling `say` once for each
/// write that passes `bound`, until the flag given back is set.
pub fn watch(saving: Arc<Saving>, bound: Duration, say: impl Fn() + Send + 'static) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    thread::spawn(move || {
        while !stopped.load(Ordering::SeqCst) {
            if saving.overdue(bound) {
                say();
            }
            thread::sleep(TICK);
        }
    });
    stop
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn a_slow_write_is_said_once_and_a_quick_one_not_at_all() {
        let saving = Arc::new(Saving::default());
        let said = Arc::new(AtomicUsize::new(0));
        let counted = said.clone();
        let stop = watch(saving.clone(), Duration::from_millis(60), move || {
            counted.fetch_add(1, Ordering::SeqCst);
        });

        saving.begin();
        thread::sleep(Duration::from_millis(10));
        saving.end();
        thread::sleep(Duration::from_millis(100));
        assert_eq!(said.load(Ordering::SeqCst), 0, "a quick write is not said");
        assert!(!saving.take_said());

        saving.begin();
        thread::sleep(Duration::from_millis(250));
        saving.end();
        assert_eq!(said.load(Ordering::SeqCst), 1, "a slow write is said once");
        assert!(saving.take_said(), "the view is to draw over it");
        assert!(!saving.take_said());
        stop.store(true, Ordering::SeqCst);
    }
}

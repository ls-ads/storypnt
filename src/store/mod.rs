//! The story file: one SQLite database per story. (FILE-001)
//!
//! Only this module speaks SQL. It makes and opens the file, checks that it
//! is a story this program can read, and reads and writes rows. It decides
//! nothing about what a change means: that is `tools`, the only caller that
//! writes.

mod builtin;
mod rows;
mod schema;

use std::fs::OpenOptions;
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

pub use rows::{Change, State, What};
pub use schema::FORMAT;

/// An open story file.
pub struct Store {
    conn: Connection,
}

/// Turn a database error into a message a person can act on.
fn failed(error: rusqlite::Error) -> String {
    format!("the story file could not be used: {error}")
}

impl Store {
    /// Make a new story file at `path`, holding the built-in kinds and
    /// nothing else. Never replaces a file that is already there.
    pub fn create(path: &Path) -> Result<Store, String> {
        // `create_new` claims the name in one step, so two storypnts started
        // together cannot both believe they made the file.
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::AlreadyExists => {
                    format!("{} already exists; storypnt will not replace it", path.display())
                }
                _ => format!("cannot create {}: {error}", path.display()),
            })?;

        let made = Self::fill_new_file(path);
        if made.is_err() {
            // A half-made file would only confuse the next attempt.
            let _ = std::fs::remove_file(path);
        }
        made
    }

    fn fill_new_file(path: &Path) -> Result<Store, String> {
        let mut store = Store {
            conn: Self::connect(path)?,
        };
        // The tables go in before write-ahead logging is switched on, so the
        // finished file is complete on disk by itself from its first moment.
        store.transaction(|store| {
            store.conn.execute_batch(schema::TABLES).map_err(failed)?;
            store.seed_built_in_kinds()?;
            store
                .conn
                .pragma_update(None, "application_id", schema::APPLICATION_ID)
                .map_err(failed)?;
            store
                .conn
                .pragma_update(None, "user_version", schema::FORMAT)
                .map_err(failed)
        })?;
        store.prepare_for_work()?;
        Ok(store)
    }

    /// Open the story file at `path`, refusing anything that is not a story
    /// this version can read. (FILE-003)
    pub fn open(path: &Path) -> Result<Store, String> {
        let shown = path.display();
        match std::fs::metadata(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(format!(
                    "there is no story at {shown} (make one with: storypnt new {shown})"
                ));
            }
            Err(error) => return Err(format!("cannot open {shown}: {error}")),
            Ok(found) if found.is_dir() => return Err(format!("{shown} is a folder, not a story")),
            Ok(_) => {}
        }

        let conn = Self::connect(path)?;
        let not_a_story = || format!("{shown} is not a storypnt story");
        let application_id: i32 = conn
            .pragma_query_value(None, "application_id", |row| row.get(0))
            .map_err(|_| not_a_story())?;
        if application_id != schema::APPLICATION_ID {
            return Err(not_a_story());
        }
        let format: i32 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(failed)?;
        if format > schema::FORMAT {
            return Err(format!(
                "{shown} was made by a newer storypnt (story format {format}; this one reads up to {}). \
                 Update storypnt to open it.",
                schema::FORMAT
            ));
        }
        if format < schema::FORMAT {
            return Err(format!(
                "{shown} has story format {format}, which this storypnt cannot read"
            ));
        }
        // storypnt writes each change straight away, so there is no working
        // on a story it cannot write to. Better to say so now.
        if conn.is_readonly(rusqlite::MAIN_DB).map_err(failed)? {
            return Err(format!(
                "{shown} cannot be written to; storypnt saves every change as it is made"
            ));
        }

        let store = Store { conn };
        store.prepare_for_work()?;
        Ok(store)
    }

    fn connect(path: &Path) -> Result<Connection, String> {
        // No CREATE flag: a missing file is an error here, never a new empty
        // database. No URI flag: a path is only ever a path.
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        Connection::open_with_flags(path, flags).map_err(|error| format!("cannot open {}: {error}", path.display()))
    }

    /// Settings every connection needs. Write-ahead logging lets several
    /// processes read while one writes; SQLite folds the log back into the
    /// one file when the last of them closes. (FILE-006)
    fn prepare_for_work(&self) -> Result<(), String> {
        self.conn.busy_timeout(Duration::from_secs(5)).map_err(failed)?;
        self.conn.pragma_update(None, "foreign_keys", true).map_err(failed)?;
        let mode: String = self
            .conn
            .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
            .map_err(failed)?;
        if !mode.eq_ignore_ascii_case("wal") {
            return Err(format!(
                "the story file could not switch to write-ahead logging (it stayed in {mode} mode)"
            ));
        }
        // Full sync, so what the author has watched happen cannot be lost to
        // a power cut. A person makes a few changes a second at most, and at
        // that pace the wait goes unnoticed.
        self.conn.pragma_update(None, "synchronous", "FULL").map_err(failed)
    }

    /// Run `work` as one transaction: all of it is saved, or none of it.
    pub fn transaction<T>(&mut self, work: impl FnOnce(&Store) -> Result<T, String>) -> Result<T, String> {
        // IMMEDIATE takes the write lock at the start, so two processes that
        // both want to write queue up instead of failing halfway.
        self.conn.execute_batch("BEGIN IMMEDIATE").map_err(failed)?;
        match work(self) {
            Ok(value) => {
                self.conn.execute_batch("COMMIT").map_err(failed)?;
                Ok(value)
            }
            Err(error) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }

    /// Close the story, folding its log back in so that only the story file
    /// remains, and report it if that fails. Dropping a `Store` closes it
    /// too, but silently.
    pub fn close(self) -> Result<(), String> {
        self.conn
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
            .map_err(failed)?;
        self.conn.close().map_err(|(_, error)| failed(error))
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::Store;

    /// SQLite ignores a setting it does not recognise without a word, so the
    /// ones a story relies on are read back from a connection that has them.
    #[test]
    fn a_story_open_for_work_has_its_settings_on() {
        let folder = std::env::temp_dir().join(format!("storypnt-store-settings-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("s.storypnt");

        let settings = |store: &Store| {
            let number = |name: &str| -> i64 { store.conn.pragma_query_value(None, name, |row| row.get(0)).unwrap() };
            let journal: String = store
                .conn
                .pragma_query_value(None, "journal_mode", |row| row.get(0))
                .unwrap();
            (
                journal,
                number("synchronous"),
                number("foreign_keys"),
                number("busy_timeout"),
            )
        };
        // Write-ahead logging, full sync (2), foreign keys checked, and five
        // seconds of patience for another process that is writing.
        let expected = ("wal".to_string(), 2, 1, 5000);

        let made = Store::create(&path).unwrap();
        assert_eq!(settings(&made), expected);
        made.close().unwrap();
        let opened = Store::open(&path).unwrap();
        assert_eq!(settings(&opened), expected);
        opened.close().unwrap();

        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// The bundled SQLite must have what the story file relies on now
    /// (strict tables) and what search will rely on later (FTS5).
    #[test]
    fn the_bundled_sqlite_has_strict_tables_and_full_text_search() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE t (n INTEGER NOT NULL) STRICT;")
            .unwrap();
        assert!(conn.execute("INSERT INTO t (n) VALUES ('words')", []).is_err());
        conn.execute_batch("CREATE VIRTUAL TABLE s USING fts5(body);").unwrap();
    }
}

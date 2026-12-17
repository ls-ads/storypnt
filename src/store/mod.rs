//! The story file: one SQLite database per story. (FILE-001)
//!
//! Only this module speaks SQL. It makes and opens the file, checks that it
//! is a story this program can read, and reads and writes rows. It decides
//! nothing about what a change means: that is `tools`, the only caller that
//! writes.

mod builtin;
pub(crate) mod daily;
mod define;
mod dump;
mod proposals;
mod rows;
mod runs;
mod schema;
mod upgrade;
mod versions;

use std::fs::OpenOptions;
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

pub use builtin::{CONTENT, TOPICS};
pub use proposals::{By, ProposalRow, ProposalState};
pub use rows::{Change, Edit, Move, ObjectRow, ValueRow, What, now};
pub use runs::{ModelUse, NewRun, RunBegan, RunRow, StepEnd, StepRow};
pub use schema::FORMAT;
pub use versions::{DraftRow, NewVersion, Picture, Slot, StateVersionRow, VersionRow, differences};

/// An open story file.
pub struct Store {
    conn: Connection,
    /// Said once, after opening: the file was upgraded, and where the copy
    /// of it as it was is kept.
    notice: Option<String>,
    /// Marked at each write's start and end, for a view to say it is
    /// saving when one is slow. (PERF-002)
    saving: Option<std::sync::Arc<crate::saving::Saving>>,
}

/// The name a new story's own object is given: the file's name, less
/// any ending such as `.storypnt`. Only the name, never the folder it is in. (FILE-004)
fn title_from(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
}

/// Turn a database error into a message a person can act on.
fn failed(error: rusqlite::Error) -> String {
    format!("the story file could not be used: {error}")
}

/// Why the first read of a file failed. Only a file that is not a database
/// at all is "not a story". Anything else, such as a story another program
/// has kept locked for longer than the wait, or a damaged one, is reported
/// as what it is.
fn unreadable(error: rusqlite::Error, shown: &str) -> String {
    match error.sqlite_error_code() {
        Some(rusqlite::ErrorCode::NotADatabase) => format!("{shown} is not a storypnt story"),
        _ => failed(error),
    }
}

impl Store {
    /// Make a new story file at `path`, holding the built-in kinds and
    /// nothing else. Never replaces a file that is already there.
    pub fn create(path: &Path) -> Result<Store, String> {
        let title = title_from(path);
        Self::make(path, |store| {
            store.seed_built_in(&title)?;
            store.write_identity()
        })
    }

    /// Make a new story file at `path`, its tables filled by `fill`. Never
    /// replaces a file that is already there, and leaves none behind when
    /// `fill` fails.
    fn make(path: &Path, fill: impl FnOnce(&Store) -> Result<(), String>) -> Result<Store, String> {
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

        let made = Self::fill_new_file(path, fill);
        if made.is_err() {
            // A half-made file would only confuse the next attempt.
            let _ = std::fs::remove_file(path);
        }
        made
    }

    fn fill_new_file(path: &Path, fill: impl FnOnce(&Store) -> Result<(), String>) -> Result<Store, String> {
        let mut store = Store {
            conn: Self::connect(path)?,
            notice: None,
            saving: None,
        };
        // The tables go in before write-ahead logging is switched on, so the
        // finished file is complete on disk by itself from its first moment.
        store.transaction(|store| {
            store.conn.execute_batch(schema::TABLES).map_err(failed)?;
            fill(store)?;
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

    /// The format of the story at `path`, if it is older than this one,
    /// read without writing anything: the MCP server upgrades nothing, and
    /// says instead what the person runs. Anything that is not a story this
    /// version can read is refused as `open` refuses it. (Convention A17)
    pub fn older_format(path: &Path) -> Result<Option<i32>, String> {
        let shown = path.display();
        match std::fs::metadata(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(format!("there is no story at {shown}"));
            }
            Err(error) => return Err(format!("cannot open {shown}: {error}")),
            Ok(found) if found.is_dir() => return Err(format!("{shown} is a folder, not a story")),
            Ok(_) => {}
        }
        let mut wal = path.as_os_str().to_owned();
        wal.push("-wal");
        let (application_id, format) = if Path::new(&wal).exists() {
            // Open elsewhere: the newest first page may be in the log, so
            // SQLite reads it, beside files that are there already.
            let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
            let conn =
                Connection::open_with_flags(path, flags).map_err(|error| format!("cannot open {shown}: {error}"))?;
            conn.busy_timeout(Duration::from_secs(5)).map_err(failed)?;
            let application_id: i32 = conn
                .pragma_query_value(None, "application_id", |row| row.get(0))
                .map_err(|error| unreadable(error, &shown.to_string()))?;
            let format: i32 = conn
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .map_err(failed)?;
            (application_id, format)
        } else {
            // Closed: the file's own header says both, and reading it
            // leaves nothing beside the story, as opening SQLite would.
            let mut header = [0u8; 72];
            let mut file = std::fs::File::open(path).map_err(|error| format!("cannot open {shown}: {error}"))?;
            std::io::Read::read_exact(&mut file, &mut header)
                .map_err(|_| format!("{shown} is not a storypnt story"))?;
            if !header.starts_with(b"SQLite format 3\0") {
                return Err(format!("{shown} is not a storypnt story"));
            }
            let at = |offset: usize| i32::from_be_bytes(header[offset..offset + 4].try_into().unwrap_or_default());
            (at(68), at(60))
        };
        if application_id != schema::APPLICATION_ID {
            return Err(format!("{shown} is not a storypnt story"));
        }
        Ok((format < schema::FORMAT).then_some(format))
    }

    /// The id of the story at `path`, read without opening it for use: a
    /// story in a format before this one stays as it is, and no file is
    /// made next to it. None when it cannot be read, as from a story too
    /// old to have one.
    pub fn id_unopened(path: &Path) -> Option<String> {
        let mut wal = path.as_os_str().to_owned();
        wal.push("-wal");
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_URI;
        // Closed, the file is read as it stands, as immutable; open
        // elsewhere, SQLite must read its log as well.
        let conn = match Path::new(&wal).exists() {
            true => Connection::open_with_flags(path, flags).ok()?,
            false => {
                let shown = path
                    .to_str()?
                    .replace('\\', "/")
                    .replace('?', "%3f")
                    .replace('#', "%23");
                let rooted = if shown.starts_with('/') {
                    shown
                } else {
                    format!("/{shown}")
                };
                Connection::open_with_flags(format!("file:{rooted}?immutable=1"), flags).ok()?
            }
        };
        conn.query_row("SELECT value FROM meta WHERE key = 'story_id'", [], |row| row.get(0))
            .ok()
    }

    /// Open the story file at `path`, refusing anything that is not a story
    /// this version can read. (FILE-003)
    pub fn open(path: &Path) -> Result<Store, String> {
        let shown = path.display();
        match std::fs::metadata(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(format!("there is no story at {shown}"));
            }
            Err(error) => return Err(format!("cannot open {shown}: {error}")),
            Ok(found) if found.is_dir() => return Err(format!("{shown} is a folder, not a story")),
            Ok(_) => {}
        }

        let conn = Self::connect(path)?;
        let application_id: i32 = conn
            .pragma_query_value(None, "application_id", |row| row.get(0))
            .map_err(|error| unreadable(error, &shown.to_string()))?;
        if application_id != schema::APPLICATION_ID {
            return Err(format!("{shown} is not a storypnt story"));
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
        if format < 1 {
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

        let mut store = Store {
            conn,
            notice: None,
            saving: None,
        };
        if format < schema::FORMAT {
            store.upgrade(path, format)?;
        }
        store.prepare_for_work()?;
        Ok(store)
    }

    /// Bring an older story up to this format, having first kept a copy of
    /// it as it was. (FILE-003)
    fn upgrade(&mut self, path: &Path, format: i32) -> Result<(), String> {
        let copy = upgrade::copy_path(path, format);
        self.keep_copy(&copy)?;
        match self.upgrade_from_older(&title_from(path)) {
            Ok(true) => {}
            // Another storypnt opening the same story upgraded it first.
            Ok(false) => {
                let _ = std::fs::remove_file(&copy);
                return Ok(());
            }
            Err(error) => {
                // The story was left as it was, so the copy is not needed.
                let _ = std::fs::remove_file(&copy);
                return Err(error);
            }
        }
        let kept = copy
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        self.notice = Some(format!(
            "upgraded to story format {}; the file as it was is kept as {kept}",
            schema::FORMAT
        ));
        Ok(())
    }

    /// What there is to say about opening the story, once.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    fn connect(path: &Path) -> Result<Connection, String> {
        // No CREATE flag: a missing file is an error here, never a new empty
        // database. No URI flag: a path is only ever a path.
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(path, flags)
            .map_err(|error| format!("cannot open {}: {error}", path.display()))?;
        // Another program may be writing to the story: wait for it rather
        // than fail. rusqlite waits five seconds by default; this says so
        // here, where the checks in `open` rely on it, instead of trusting
        // a default to stay put.
        conn.busy_timeout(Duration::from_secs(5)).map_err(failed)?;
        Ok(conn)
    }

    /// Settings every connection needs. Write-ahead logging lets several
    /// processes read while one writes; SQLite folds the log back into the
    /// one file when the last of them closes. (FILE-006)
    fn prepare_for_work(&self) -> Result<(), String> {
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
        self.conn.pragma_update(None, "synchronous", "FULL").map_err(failed)?;
        // On macOS an ordinary sync can leave the write in the drive's own
        // cache, where a power cut still loses it; these two ask for the
        // full flush. Elsewhere they are accepted and change nothing.
        self.conn.pragma_update(None, "fullfsync", true).map_err(failed)?;
        self.conn
            .pragma_update(None, "checkpoint_fullfsync", true)
            .map_err(failed)
    }

    /// Run `work` as one transaction: all of it is saved, or none of it.
    /// Mark each write from now on in `saving`. (PERF-002)
    pub fn watch_saving(&mut self, saving: std::sync::Arc<crate::saving::Saving>) {
        self.saving = Some(saving);
    }

    pub fn transaction<T>(&mut self, work: impl FnOnce(&Store) -> Result<T, String>) -> Result<T, String> {
        if let Some(saving) = &self.saving {
            saving.begin();
        }
        let done = self.transaction_unmarked(work);
        if let Some(saving) = &self.saving {
            saving.end();
        }
        done
    }

    fn transaction_unmarked<T>(&mut self, work: impl FnOnce(&Store) -> Result<T, String>) -> Result<T, String> {
        // IMMEDIATE takes the write lock at the start, so two processes that
        // both want to write queue up instead of failing halfway.
        self.conn.execute_batch("BEGIN IMMEDIATE").map_err(failed)?;
        match work(self) {
            Ok(value) => match self.conn.execute_batch("COMMIT") {
                Ok(()) => Ok(value),
                Err(error) => {
                    // A COMMIT that fails can leave the transaction open, and
                    // then every later one would fail too: end it here.
                    let _ = self.conn.execute_batch("ROLLBACK");
                    Err(failed(error))
                }
            },
            Err(error) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }

    /// Run `work` and then take back everything it wrote, keeping only what
    /// it gives back: a trial of edits, to see whether they can be made and
    /// what they come to. Only inside a transaction.
    pub fn trial<T>(&self, work: impl FnOnce(&Store) -> Result<T, String>) -> Result<T, String> {
        self.conn.execute_batch("SAVEPOINT trial").map_err(failed)?;
        let result = work(self);
        let undone = self.conn.execute_batch("ROLLBACK TO trial; RELEASE trial");
        // A trial that cannot be taken back must not let its writes stand.
        undone.map_err(failed)?;
        result
    }

    /// Run `work` so that what it writes stands only if it succeeds: a
    /// failure takes back its own writes and nothing before them. Only
    /// inside a transaction.
    pub fn attempt<T>(&self, work: impl FnOnce(&Store) -> Result<T, String>) -> Result<T, String> {
        self.conn.execute_batch("SAVEPOINT attempt").map_err(failed)?;
        match work(self) {
            Ok(value) => {
                self.conn.execute_batch("RELEASE attempt").map_err(failed)?;
                Ok(value)
            }
            Err(error) => {
                self.conn
                    .execute_batch("ROLLBACK TO attempt; RELEASE attempt")
                    .map_err(failed)?;
                Err(error)
            }
        }
    }

    /// Run `work` on one moment of the story: a change another process
    /// commits part way through is not half seen. Not for use inside a
    /// transaction, which is one moment already.
    pub fn read<T>(&self, work: impl FnOnce(&Store) -> Result<T, String>) -> Result<T, String> {
        self.conn.execute_batch("BEGIN").map_err(failed)?;
        let result = work(self);
        // Reading changes nothing, so ending the read cannot lose anything;
        // a failed end still must not leave the read open.
        if self.conn.execute_batch("COMMIT").is_err() {
            let _ = self.conn.execute_batch("ROLLBACK");
        }
        result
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
                number("fullfsync"),
                number("checkpoint_fullfsync"),
                number("foreign_keys"),
                number("busy_timeout"),
            )
        };
        // Write-ahead logging, full sync (2) with the full flush macOS needs
        // (1, 1), foreign keys checked, and five seconds of patience for
        // another process that is writing.
        let expected = ("wal".to_string(), 2, 1, 1, 1, 5000);

        let made = Store::create(&path).unwrap();
        assert_eq!(settings(&made), expected);
        made.close().unwrap();
        let opened = Store::open(&path).unwrap();
        assert_eq!(settings(&opened), expected);
        opened.close().unwrap();

        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn only_a_file_that_is_not_a_database_is_called_not_a_story() {
        let error = |code| rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), None);
        assert_eq!(
            super::unreadable(error(rusqlite::ffi::SQLITE_NOTADB), "notes.txt"),
            "notes.txt is not a storypnt story"
        );
        let locked = super::unreadable(error(rusqlite::ffi::SQLITE_BUSY), "s.storypnt");
        assert!(locked.contains("locked"), "{locked}");
        assert!(!locked.contains("not a storypnt story"), "{locked}");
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

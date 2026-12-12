//! Bringing a story file from an older format up to this one. (FILE-003)
//!
//! An upgrade happens only after a copy of the file as it was has been kept
//! beside it, and runs as one transaction, through every format between:
//! it finishes, or the file is left exactly as it was.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};

use super::rows::{from_sql, to_sql};
use super::{Store, failed, schema};
use crate::model::Value;

/// Where to keep the copy of a file before upgrading it: beside it, named
/// for the format it had, and never over a file that is already there.
pub fn copy_path(path: &Path, format: i32) -> PathBuf {
    let stem = path
        .file_stem()
        .map_or_else(|| "story".into(), |stem| stem.to_string_lossy().into_owned());
    let folder = path.parent().unwrap_or(Path::new(""));
    let mut candidate = folder.join(format!("{stem}.format-{format}.storypnt"));
    let mut n = 2;
    while candidate.exists() {
        candidate = folder.join(format!("{stem}.format-{format}-{n}.storypnt"));
        n += 1;
    }
    candidate
}

/// The statement that makes `table` in this format, as SQLite keeps it:
/// read from a scratch database given every table, so an upgrade makes a
/// table exactly as a new story does.
fn made_as(table: &str) -> Result<String, String> {
    let scratch = Connection::open_in_memory().map_err(failed)?;
    scratch.execute_batch(schema::TABLES).map_err(failed)?;
    scratch
        .query_row("SELECT sql FROM sqlite_schema WHERE name = ?1", [table], |row| {
            row.get(0)
        })
        .map_err(failed)
}

/// One change as format 1 kept it.
struct OldChange {
    seq: i64,
    id: String,
    at: i64,
    who: String,
    what: String,
    object: String,
    field: Option<String>,
    before: Option<Value>,
    after: Option<Value>,
    state: String,
}

impl Store {
    /// Save the story as it stands to `copy`. SQLite writes it, so
    /// it holds every committed change, including any still in the log.
    pub(super) fn keep_copy(&self, copy: &Path) -> Result<(), String> {
        let shown = copy.to_str().ok_or(
            "this story's name cannot be used for the copy kept before an upgrade; rename it and open it again",
        )?;
        self.conn.execute("VACUUM INTO ?1", [shown]).map_err(failed)?;
        Ok(())
    }

    /// Bring the story up to this format from whichever older one it is
    /// in, a format at a time. `title` names the story's own object, which
    /// format 1 did not have. Gives back false if another storypnt opening
    /// the same story upgraded it first.
    pub(super) fn upgrade_from_older(&mut self, title: &str) -> Result<bool, String> {
        // Tables are rebuilt, and for a moment the old ones and the new
        // point at each other. Foreign keys are checked once, at the end.
        self.conn.pragma_update(None, "foreign_keys", false).map_err(failed)?;
        let done = self.transaction(|store| {
            // Read again now the write lock is held: another storypnt that
            // opened the story at the same moment may have upgraded it.
            let format: i32 = store
                .conn
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .map_err(failed)?;
            if format >= schema::FORMAT {
                return Ok(false);
            }
            if format == 1 {
                store.up_from_format_1(title)?;
            }
            if format <= 2 {
                store.up_from_format_2(title)?;
            }
            if format <= 3 {
                store.up_from_format_3(title)?;
            }
            store.up_from_format_4(title)?;
            store.up_from_format_5()?;
            store.up_from_format_6()?;
            store.up_from_format_7()?;
            store.up_from_format_8()?;
            let broken = store.list("PRAGMA foreign_key_check", [], |row| row.get::<_, String>(0))?;
            if !broken.is_empty() {
                return Err(format!(
                    "the story could not be upgraded: {} rows point at nothing ({})",
                    broken.len(),
                    broken.join(", ")
                ));
            }
            store
                .conn
                .pragma_update(None, "user_version", schema::FORMAT)
                .map_err(failed)?;
            Ok(true)
        });
        self.conn.pragma_update(None, "foreign_keys", true).map_err(failed)?;
        done
    }

    /// Format 1 to 2: the history becomes a tree (D-033), a value can be
    /// held each way, and the story has an object of its own.
    fn up_from_format_1(&self, title: &str) -> Result<(), String> {
        self.conn
            .execute_batch(
                "DROP INDEX IF EXISTS object_by_kind;
                 DROP INDEX IF EXISTS field_names_kind;
                 ALTER TABLE kind RENAME TO old_kind;
                 ALTER TABLE field RENAME TO old_field;
                 ALTER TABLE band RENAME TO old_band;
                 ALTER TABLE choice RENAME TO old_choice;
                 ALTER TABLE object RENAME TO old_object;
                 ALTER TABLE value RENAME TO old_value;
                 ALTER TABLE change RENAME TO old_change;
                 ALTER TABLE meta RENAME TO old_meta;",
            )
            .map_err(failed)?;
        self.conn.execute_batch(schema::TABLES).map_err(failed)?;
        self.conn
            .execute_batch(
                "INSERT INTO kind (id, key, label, plural, position, built_in)
                   SELECT id, key, label, plural, position, built_in FROM old_kind;
                 INSERT INTO field (id, kind_id, key, label, hint, type, is_name, position, built_in, low, high, step)
                   SELECT id, kind_id, key, label, hint, type, is_name, position, built_in, low, high, step FROM old_field;
                 INSERT INTO band (field_id, low, high, words)
                   SELECT field_id, low, high, words FROM old_band;
                 INSERT INTO choice (id, field_id, label, position)
                   SELECT id, field_id, label, position FROM old_choice;
                 INSERT INTO object (id, kind_id, position, created, deleted)
                   SELECT id, kind_id, position, created, deleted FROM old_object;
                 INSERT INTO value (object_id, field_id, side, value)
                   SELECT object_id, field_id, '', value FROM old_value;
                 INSERT INTO meta (key, value) SELECT key, value FROM old_meta;",
            )
            .map_err(failed)?;
        let head = self.carry_history()?;
        self.conn
            .execute_batch(
                "DROP TABLE old_change; DROP TABLE old_value; DROP TABLE old_object;
                 DROP TABLE old_choice; DROP TABLE old_band; DROP TABLE old_field;
                 DROP TABLE old_kind; DROP TABLE old_meta;",
            )
            .map_err(failed)?;
        self.seed_built_in(title)?;
        self.set_head(head)
    }

    /// Format 2 to 3: a step of a run can end stopped, in the middle of
    /// its answer, and a scene can say which model writes it (GEN-016).
    fn up_from_format_2(&self, title: &str) -> Result<(), String> {
        // SQLite cannot change a table's checks in place: the table is made
        // again as this format makes it, and its rows are copied across.
        let columns = "run_seq, n, job, scene_id, model, state, tokens_in, tokens_out, cost, version_id, note";
        self.conn
            .execute_batch(&format!(
                "ALTER TABLE run_step RENAME TO old_run_step;
                 {};
                 INSERT INTO run_step ({columns}) SELECT {columns} FROM old_run_step;
                 DROP TABLE old_run_step;",
                made_as("run_step")?
            ))
            .map_err(failed)?;
        self.seed_built_in(title)
    }

    /// Format 3 to 4: a story keeps its publishing details, which go into
    /// every book it exports (OUT-005). Nothing is changed but what the
    /// seed adds: the kind, and its one object.
    fn up_from_format_3(&self, title: &str) -> Result<(), String> {
        self.seed_built_in(title)
    }

    /// Format 6 to 7: a proposal keeps who asked for it, the model that
    /// made it and the profile it came through apart, as a version does.
    /// (AGENT-020) Before, `who` held them in one line; it is kept as it
    /// was, and the new columns are left empty.
    /// Format 7 to 8: a step of a run may be sent in a vendor's batch,
    /// and keeps the batch's id. No step before this was.
    /// (MODEL-011)
    fn up_from_format_7(&self) -> Result<(), String> {
        let has: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('run_step') WHERE name = 'batch'",
                [],
                |row| row.get(0),
            )
            .map_err(failed)?;
        if has == 0 {
            self.conn
                .execute_batch("ALTER TABLE run_step ADD COLUMN batch TEXT")
                .map_err(failed)?;
        }
        // And a proposal keeps the scene whose prose it came of. No
        // proposal before this said: an agent is not kept from those.
        let has: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('proposal') WHERE name = 'scene'",
                [],
                |row| row.get(0),
            )
            .map_err(failed)?;
        if has == 0 {
            self.conn
                .execute_batch("ALTER TABLE proposal ADD COLUMN scene TEXT NOT NULL DEFAULT ''")
                .map_err(failed)?;
        }
        // And a move keeps the newest change there was, to be listed among
        // the changes. One made before is placed after the later of the two
        // changes it went between: the best the file can say of it.
        let has: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('move') WHERE name = 'newest'",
                [],
                |row| row.get(0),
            )
            .map_err(failed)?;
        if has == 0 {
            self.conn
                .execute_batch(
                    "ALTER TABLE move ADD COLUMN newest INTEGER NOT NULL DEFAULT 0;
                     UPDATE move SET newest = MAX(left_at, reached);",
                )
                .map_err(failed)?;
        }
        Ok(())
    }

    /// Format 8 to 9: before the command line told the person at a
    /// terminal from a script (convention A16), everything it did was kept
    /// under one name, `storypnt cli`, and its prose as an agent's. Which
    /// of the two it was is not known, so it is taken to be the author:
    /// its prose is the author's and each change it made is the author's
    /// decision, which no agent may take back or put its own prose over.
    /// (SAFE-002, SAFE-020)
    fn up_from_format_8(&self) -> Result<(), String> {
        const OLD_CLI: &str = "storypnt cli";
        self.conn
            .execute(
                "UPDATE version SET writer = 'author' WHERE writer = 'agent' AND (name = ?1 OR actor = ?1)",
                [OLD_CLI],
            )
            .map_err(failed)?;
        self.conn
            .execute("UPDATE change SET decided = 'author' WHERE who = ?1", [OLD_CLI])
            .map_err(failed)?;
        Ok(())
    }

    fn up_from_format_6(&self) -> Result<(), String> {
        for column in ["actor", "model", "profile"] {
            let has: i64 = self
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM pragma_table_info('proposal') WHERE name = ?1",
                    [column],
                    |row| row.get(0),
                )
                .map_err(failed)?;
            if has == 0 {
                self.conn
                    .execute_batch(&format!(
                        "ALTER TABLE proposal ADD COLUMN {column} TEXT NOT NULL DEFAULT ''"
                    ))
                    .map_err(failed)?;
            }
        }
        Ok(())
    }

    /// Format 5 to 6: a change keeps who decided it apart from who asked
    /// for it (an agent's proposal applied by the author is the author's
    /// decision), and every move through the history is recorded. Who
    /// decided a change before this is not known: an agent's proposal the
    /// author applied was kept under the agent's name. So each is taken to
    /// be the author's, `tools::AUTHOR`, and no agent may take it back.
    fn up_from_format_5(&self) -> Result<(), String> {
        let has: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('change') WHERE name = 'decided'",
                [],
                |row| row.get(0),
            )
            .map_err(failed)?;
        if has == 0 {
            self.conn
                .execute_batch("ALTER TABLE change ADD COLUMN decided TEXT NOT NULL DEFAULT ''")
                .map_err(failed)?;
        }
        self.conn
            .execute_batch(
                "UPDATE change SET decided = 'author' WHERE decided = '';
                 CREATE TABLE IF NOT EXISTS move (
                     seq       INTEGER PRIMARY KEY,
                     at        INTEGER NOT NULL,
                     actor     TEXT NOT NULL,
                     message   TEXT NOT NULL,
                     left_at   INTEGER NOT NULL,
                     reached   INTEGER NOT NULL
                 ) STRICT;",
            )
            .map_err(failed)
    }

    /// Format 4 to 5: a character has the built-in `alive` field (D-040),
    /// and a character with no value in it is alive.
    /// Who made a version and who started a run are kept as three things
    /// apart (convention 13.7). A story that came up from format 1 has the
    /// columns already, as its tables were made anew.
    fn up_from_format_4(&self, title: &str) -> Result<(), String> {
        for (table, column) in [
            ("version", "model"),
            ("version", "profile"),
            ("version", "actor"),
            ("run", "model_id"),
            ("run", "actor"),
        ] {
            let has: i64 = self
                .conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name = ?1"),
                    [column],
                    |row| row.get(0),
                )
                .map_err(failed)?;
            if has == 0 {
                self.conn
                    .execute_batch(&format!(
                        "ALTER TABLE {table} ADD COLUMN {column} TEXT NOT NULL DEFAULT ''"
                    ))
                    .map_err(failed)?;
            }
        }
        self.seed_built_in(title)
    }

    /// Turn format 1's one line of history into a tree (D-033). A change
    /// still in force, or undone and redoable, was made on the one before
    /// it that was not discarded. Each run of discarded changes was undone
    /// and then overtaken by another change, so it hangs, in its order,
    /// off the change that came just before. Gives back the change the story stands at.
    fn carry_history(&self) -> Result<i64, String> {
        let old = self.list(
            "SELECT seq, id, at, who, what, object_id, field_id, before, after, state
             FROM old_change ORDER BY seq",
            [],
            |row| {
                Ok(OldChange {
                    seq: row.get(0)?,
                    id: row.get(1)?,
                    at: row.get(2)?,
                    who: row.get(3)?,
                    what: row.get(4)?,
                    object: row.get(5)?,
                    field: row.get(6)?,
                    before: from_sql(row.get_ref(7)?),
                    after: from_sql(row.get_ref(8)?),
                    state: row.get(9)?,
                })
            },
        )?;
        let names = self.names_for_labels()?;
        let mut last_kept = 0;
        let mut previous: Option<&OldChange> = None;
        let mut head = 0;
        for change in &old {
            let discarded = change.state == "discarded";
            let parent = if discarded {
                match previous {
                    Some(before) if before.state == "discarded" => before.seq,
                    _ => last_kept,
                }
            } else {
                last_kept
            };
            if !discarded {
                last_kept = change.seq;
            }
            if change.state == "applied" {
                head = change.seq;
            }
            let label = names.label(change);
            self.run(
                "INSERT INTO change (seq, id, parent, at, who, label, state, visited)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?1)",
                params![
                    change.seq,
                    change.id,
                    (parent > 0).then_some(parent),
                    change.at,
                    change.who,
                    label,
                    if change.state == "applied" { "applied" } else { "undone" },
                ],
            )?;
            self.run(
                "INSERT INTO edit (change_seq, n, what, object_id, field_id, side, before, after)
                 VALUES (?1, 0, ?2, ?3, ?4, '', ?5, ?6)",
                params![
                    change.seq,
                    change.what,
                    change.object,
                    change.field,
                    to_sql(change.before.as_ref()),
                    to_sql(change.after.as_ref()),
                ],
            )?;
            previous = Some(change);
        }
        Ok(head)
    }

    /// What it takes to put words to a format 1 change: every object's name,
    /// kind label and field label.
    fn names_for_labels(&self) -> Result<Names, String> {
        let objects = self.list(
            "SELECT object.id, kind.label,
                    (SELECT value.value FROM value JOIN field ON field.id = value.field_id
                     WHERE value.object_id = object.id AND field.is_name = 1)
             FROM object JOIN kind ON kind.id = object.kind_id",
            [],
            |row| {
                let name = match from_sql(row.get_ref(2)?) {
                    Some(Value::Text(text)) => text,
                    Some(Value::Number(number)) => number.to_string(),
                    None => String::new(),
                };
                Ok((row.get::<_, String>(0)?, (row.get::<_, String>(1)?, name)))
            },
        )?;
        let fields = self.list("SELECT id, label FROM field", [], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        Ok(Names {
            objects: objects.into_iter().collect(),
            fields: fields.into_iter().collect(),
        })
    }
}

struct Names {
    objects: HashMap<String, (String, String)>,
    fields: HashMap<String, String>,
}

impl Names {
    /// The words format 2 keeps with each change: what it was, and on what.
    fn label(&self, change: &OldChange) -> String {
        let (kind, name) = self
            .objects
            .get(&change.object)
            .cloned()
            .unwrap_or_else(|| ("object".to_string(), String::new()));
        match change.what.as_str() {
            "add" => format!("add {kind} {name}"),
            "delete" => format!("delete {kind} {name}"),
            _ => {
                let field = change
                    .field
                    .as_ref()
                    .and_then(|field| self.fields.get(field))
                    .map_or("a value", String::as_str);
                format!("{field} on {name}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::copy_path;

    #[test]
    fn the_copy_is_named_for_its_format_and_never_replaces_a_file() {
        let folder = std::env::temp_dir().join(format!("storypnt-copy-path-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let story = folder.join("bell.storypnt");
        assert_eq!(copy_path(&story, 1), folder.join("bell.format-1.storypnt"));
        std::fs::write(folder.join("bell.format-1.storypnt"), "taken").unwrap();
        assert_eq!(copy_path(&story, 1), folder.join("bell.format-1-2.storypnt"));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

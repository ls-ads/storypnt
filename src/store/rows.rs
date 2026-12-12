//! Reading and writing the rows of a story file.
//!
//! Each function is one small question or one small edit. None of them opens
//! a transaction: the caller wraps the edits that belong together.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{OptionalExtension, Params, Row, params};

use super::schema::NEW_ID;
use super::{Store, failed};
use crate::model::{Band, Choice, Dial, Field, Id, Kind, Shape, Side, Value};

/// What one edit did. A change is one or more edits, made together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// An object was made, or brought back.
    Add,
    /// An object was hidden.
    Delete,
    /// One value changed from `before` to `after`.
    Set,
    /// A field was held static on one object (1), or let go (0).
    Hold,
    /// An object was locked (1) or unlocked (0).
    Lock,
    /// A kind was added (1) or taken away (0).
    Kind,
    /// A field was added (1) or taken away (0).
    Field,
    /// An option of a choice was added (1) or taken away (0).
    Choice,
    /// A kind's or a field's definition was rewritten: `before` and
    /// `after` are whole definitions, as `store::define` writes them.
    Define,
}

/// One edit of a change, as the `edit` table holds it. `object` is the
/// object for add, delete, set, hold and lock; the kind, field or option
/// for the rest.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub what: What,
    pub object: Id,
    pub field: Option<Id>,
    pub side: Side,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

/// One node of the history tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Its place in this copy's history. Later changes have higher numbers.
    pub seq: i64,
    /// Its parent: the change current when it was made; 0 for the story
    /// as it was made.
    pub parent: i64,
    /// Seconds since 1970, UTC.
    pub at: i64,
    pub who: String,
    /// Who decided it: the author for a proposal the author applied,
    /// whoever asked for it otherwise. (SAFE-002)
    pub decided: String,
    pub label: String,
    /// On the path from the start to the current change.
    pub applied: bool,
    /// Higher for the change visited more recently: redo follows it.
    pub visited: i64,
}

/// An object as it is stored, without its values.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectRow {
    pub id: Id,
    pub kind: Id,
    pub position: i64,
    pub created: i64,
    pub deleted: bool,
    pub locked: bool,
}

/// One value as it is stored.
#[derive(Clone, Debug, PartialEq)]
pub struct ValueRow {
    pub object: Id,
    pub field: Id,
    pub side: Side,
    pub value: Value,
}

impl What {
    pub fn as_str(self) -> &'static str {
        match self {
            What::Add => "add",
            What::Delete => "delete",
            What::Set => "set",
            What::Hold => "hold",
            What::Lock => "lock",
            What::Kind => "kind",
            What::Field => "field",
            What::Choice => "choice",
            What::Define => "define",
        }
    }

    pub fn parse(text: &str) -> Option<What> {
        Some(match text {
            "add" => What::Add,
            "delete" => What::Delete,
            "set" => What::Set,
            "hold" => What::Hold,
            "lock" => What::Lock,
            "kind" => What::Kind,
            "field" => What::Field,
            "choice" => What::Choice,
            "define" => What::Define,
            _ => return None,
        })
    }
}

pub(super) fn to_sql(value: Option<&Value>) -> Sql {
    match value {
        None => Sql::Null,
        Some(Value::Text(text)) => Sql::Text(text.clone()),
        Some(Value::Number(number)) => Sql::Integer(*number),
    }
}

pub(super) fn from_sql(value: ValueRef<'_>) -> Option<Value> {
    match value {
        ValueRef::Integer(number) => Some(Value::Number(number)),
        ValueRef::Text(bytes) => Some(Value::Text(String::from_utf8_lossy(bytes).into_owned())),
        // The program never writes anything else. A file edited by hand to
        // hold a fraction or a blob reads as "not set" rather than failing.
        ValueRef::Null | ValueRef::Real(_) | ValueRef::Blob(_) => None,
    }
}

/// Seconds since 1970, UTC. A clock set before 1970 gives 0, not a crash.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

fn read_kind(row: &Row<'_>) -> rusqlite::Result<Kind> {
    Ok(Kind {
        id: Id(row.get(0)?),
        key: row.get(1)?,
        label: row.get(2)?,
        plural: row.get(3)?,
        built_in: row.get(4)?,
        folded: row.get(5)?,
        single: row.get(6)?,
    })
}

const KIND_COLUMNS: &str = "id, key, label, plural, built_in, folded, single";

fn read_change(row: &Row<'_>) -> rusqlite::Result<Change> {
    let state: String = row.get(6)?;
    Ok(Change {
        seq: row.get(0)?,
        parent: row.get::<_, Option<i64>>(1)?.unwrap_or(0),
        at: row.get(2)?,
        who: row.get(3)?,
        label: row.get(4)?,
        visited: row.get(5)?,
        applied: state == "applied",
        decided: row.get(7)?,
    })
}

const CHANGE_COLUMNS: &str = "seq, parent, at, who, label, visited, state, decided";

/// One move through the history, as `move` keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub seq: i64,
    pub at: i64,
    pub actor: String,
    pub message: String,
    /// The change the story stood at before, and after; 0 for none.
    pub left: i64,
    pub reached: i64,
    /// The newest change there was when it was made: every change up to
    /// it came before the move, every later one after.
    pub newest: i64,
}

fn read_object(row: &Row<'_>) -> rusqlite::Result<ObjectRow> {
    Ok(ObjectRow {
        id: Id(row.get(0)?),
        kind: Id(row.get(1)?),
        position: row.get(2)?,
        created: row.get(3)?,
        deleted: row.get(4)?,
        locked: row.get(5)?,
    })
}

const OBJECT_COLUMNS: &str = "id, kind_id, position, created, deleted, locked";

/// A value as stored, from `object_id, field_id, side, value`; `None` for
/// a stored value no field could hold.
fn read_value(row: &Row<'_>) -> rusqlite::Result<Option<ValueRow>> {
    let value = from_sql(row.get_ref(3)?);
    Ok(match value {
        Some(value) => Some(ValueRow {
            object: Id(row.get(0)?),
            field: Id(row.get(1)?),
            side: Side::parse(&row.get::<_, String>(2)?),
            value,
        }),
        None => None,
    })
}

/// A field as its row stores it, before its bands and options are joined on.
struct FieldRow {
    kind: Id,
    field: Field,
    shape: String,
    range: (Option<i64>, Option<i64>, Option<i64>),
    target: Option<Id>,
}

fn read_field(row: &Row<'_>) -> rusqlite::Result<FieldRow> {
    Ok(FieldRow {
        kind: Id(row.get(1)?),
        field: Field {
            id: Id(row.get(0)?),
            key: row.get(2)?,
            label: row.get(3)?,
            hint: row.get(4)?,
            is_name: row.get(6)?,
            shape: Shape::Line,
            built_in: row.get(7)?,
            each_way: row.get(12)?,
            content: row.get(13)?,
            ceiling: row.get(14)?,
            hidden: row.get(15)?,
            start: from_sql(row.get_ref(16)?),
        },
        shape: row.get(5)?,
        range: (row.get(8)?, row.get(9)?, row.get(10)?),
        target: row.get::<_, Option<String>>(11)?.map(Id),
    })
}

const FIELD_COLUMNS: &str = "id, kind_id, key, label, hint, type, is_name, built_in, low, high, step, target, \
                             each_way, content, ceiling, hidden, start";

/// Give a field row its shape, from the bands and options already read.
fn shaped(row: FieldRow, bands: &mut HashMap<Id, Vec<Band>>, choices: &mut HashMap<Id, Vec<Choice>>) -> (Id, Field) {
    let FieldRow {
        kind,
        mut field,
        shape,
        range,
        target,
    } = row;
    field.shape = match (shape.as_str(), range) {
        ("dial", (Some(low), Some(high), Some(step))) => Shape::Dial(Dial {
            low,
            high,
            step,
            bands: bands.remove(&field.id).unwrap_or_default(),
        }),
        ("number", _) => Shape::Number,
        ("choice", _) => Shape::Choice(choices.remove(&field.id).unwrap_or_default()),
        ("prose", _) => Shape::Prose,
        ("tags", _) => Shape::Tags,
        ("ref", _) => Shape::Ref(target),
        ("refs", _) => Shape::Refs(target),
        ("flag", _) => Shape::Flag,
        ("when", _) => Shape::When,
        ("field", _) => Shape::Field,
        ("order", _) => Shape::Order,
        _ => Shape::Line,
    };
    (kind, field)
}

impl Store {
    // The three ways the store asks SQLite anything, for this module and the
    // ones beside it: every row, the first row, or no rows back.

    pub(super) fn list<T>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>, String> {
        let mut statement = self.conn.prepare_cached(sql).map_err(failed)?;
        statement
            .query_map(params, read)
            .map_err(failed)?
            .collect::<rusqlite::Result<Vec<T>>>()
            .map_err(failed)
    }

    pub(super) fn first<T>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Option<T>, String> {
        let mut statement = self.conn.prepare_cached(sql).map_err(failed)?;
        statement.query_row(params, read).optional().map_err(failed)
    }

    pub(super) fn run(&self, sql: &str, params: impl Params) -> Result<usize, String> {
        let mut statement = self.conn.prepare_cached(sql).map_err(failed)?;
        statement.execute(params).map_err(failed)
    }

    /// A number that changes whenever another connection commits a change
    /// to the file, so a process can tell its picture of the story is old.
    pub fn data_version(&self) -> Result<i64, String> {
        self.conn
            .pragma_query_value(None, "data_version", |row| row.get(0))
            .map_err(failed)
    }

    // ---- reading the story ----

    /// Every kind that has not been taken away, in the order the story lists them.
    pub fn kinds(&self) -> Result<Vec<Kind>, String> {
        self.list(
            &format!("SELECT {KIND_COLUMNS} FROM kind WHERE deleted = 0 ORDER BY position, id"),
            [],
            read_kind,
        )
    }

    /// One kind, and whether it has been taken away.
    pub fn kind(&self, kind: &Id) -> Result<Option<(Kind, bool)>, String> {
        self.first(
            &format!("SELECT {KIND_COLUMNS}, deleted FROM kind WHERE id = ?1"),
            [kind.as_str()],
            |row| Ok((read_kind(row)?, row.get::<_, bool>(7)?)),
        )
    }

    pub fn kind_by_key(&self, key: &str) -> Result<Option<Kind>, String> {
        self.first(
            &format!("SELECT {KIND_COLUMNS} FROM kind WHERE key = ?1"),
            [key],
            read_kind,
        )
    }

    /// Every field still in use, kind by kind, in sheet order, each with
    /// its bands or options.
    pub fn fields(&self) -> Result<Vec<(Id, Field)>, String> {
        let mut bands: HashMap<Id, Vec<Band>> = HashMap::new();
        for (field, band) in self.list(
            "SELECT field_id, low, high, words FROM band ORDER BY field_id, low",
            [],
            |row| {
                Ok((
                    Id(row.get(0)?),
                    Band {
                        low: row.get(1)?,
                        high: row.get(2)?,
                        words: row.get(3)?,
                    },
                ))
            },
        )? {
            bands.entry(field).or_default().push(band);
        }
        let mut choices: HashMap<Id, Vec<Choice>> = HashMap::new();
        for (field, choice) in self.list(
            "SELECT field_id, id, label FROM choice WHERE deleted = 0 ORDER BY field_id, position, id",
            [],
            |row| {
                Ok((
                    Id(row.get(0)?),
                    Choice {
                        id: Id(row.get(1)?),
                        label: row.get(2)?,
                    },
                ))
            },
        )? {
            choices.entry(field).or_default().push(choice);
        }
        let rows = self.list(
            &format!(
                "SELECT {FIELD_COLUMNS} FROM field WHERE deleted = 0
                 ORDER BY (SELECT position FROM kind WHERE kind.id = field.kind_id), position, id"
            ),
            [],
            read_field,
        )?;
        Ok(rows
            .into_iter()
            .map(|row| shaped(row, &mut bands, &mut choices))
            .collect())
    }

    /// One field, its kind, and whether it has been taken away.
    pub fn field(&self, field: &Id) -> Result<Option<(Id, Field, bool)>, String> {
        let Some(row) = self.first(
            &format!("SELECT {FIELD_COLUMNS}, deleted FROM field WHERE id = ?1"),
            [field.as_str()],
            |row| Ok((read_field(row)?, row.get::<_, bool>(17)?)),
        )?
        else {
            return Ok(None);
        };
        let (row, deleted) = row;
        let mut bands = HashMap::new();
        bands.insert(field.clone(), self.bands(field)?);
        let mut choices = HashMap::new();
        choices.insert(field.clone(), self.choices(field)?);
        let (kind, field) = shaped(row, &mut bands, &mut choices);
        Ok(Some((kind, field, deleted)))
    }

    pub(super) fn bands(&self, field: &Id) -> Result<Vec<Band>, String> {
        self.list(
            "SELECT low, high, words FROM band WHERE field_id = ?1 ORDER BY low",
            [field.as_str()],
            |row| {
                Ok(Band {
                    low: row.get(0)?,
                    high: row.get(1)?,
                    words: row.get(2)?,
                })
            },
        )
    }

    /// The options of a choice still offered, in order.
    pub(super) fn choices(&self, field: &Id) -> Result<Vec<Choice>, String> {
        self.list(
            "SELECT id, label FROM choice WHERE field_id = ?1 AND deleted = 0 ORDER BY position, id",
            [field.as_str()],
            |row| {
                Ok(Choice {
                    id: Id(row.get(0)?),
                    label: row.get(1)?,
                })
            },
        )
    }

    /// The label of an option, taken away or not.
    pub fn choice_label(&self, choice: &Id) -> Result<Option<String>, String> {
        self.first("SELECT label FROM choice WHERE id = ?1", [choice.as_str()], |row| {
            row.get(0)
        })
    }

    /// Every object that has not been deleted, in no particular order: a
    /// `World` puts them in order itself.
    pub fn objects(&self) -> Result<Vec<ObjectRow>, String> {
        self.list(
            &format!("SELECT {OBJECT_COLUMNS} FROM object WHERE deleted = 0"),
            [],
            read_object,
        )
    }

    /// One object, deleted or not.
    pub fn object(&self, object: &Id) -> Result<Option<ObjectRow>, String> {
        self.first(
            &format!("SELECT {OBJECT_COLUMNS} FROM object WHERE id = ?1"),
            [object.as_str()],
            read_object,
        )
    }

    /// The objects hidden in the same change that last hid `object`, and
    /// hidden still: what an event took with it when it was deleted.
    pub fn deleted_with(&self, object: &Id) -> Result<Vec<Id>, String> {
        self.list(
            "SELECT DISTINCT other.object_id
             FROM edit AS other JOIN object ON object.id = other.object_id
             WHERE other.what = 'delete' AND object.deleted = 1 AND other.object_id <> ?1
               AND other.change_seq = (
                   SELECT MAX(mine.change_seq) FROM edit AS mine
                   JOIN change ON change.seq = mine.change_seq
                   WHERE mine.what = 'delete' AND mine.object_id = ?1 AND change.state = 'applied')",
            [object.as_str()],
            |row| Ok(Id(row.get(0)?)),
        )
    }

    /// Every value in the file, deleted objects' too: reading the lot in one
    /// pass and keeping those of the objects wanted is much quicker on a big
    /// story than asking the file to look up each value's object.
    pub fn values(&self) -> Result<Vec<ValueRow>, String> {
        let found = self.list("SELECT object_id, field_id, side, value FROM value", [], read_value)?;
        Ok(found.into_iter().flatten().collect())
    }

    /// Every value one object holds.
    pub fn values_of(&self, object: &Id) -> Result<Vec<ValueRow>, String> {
        let found = self.list(
            "SELECT object_id, field_id, side, value FROM value WHERE object_id = ?1",
            [object.as_str()],
            read_value,
        )?;
        Ok(found.into_iter().flatten().collect())
    }

    /// What one object holds for one field, or `None` if it was never set.
    pub fn value(&self, object: &Id, field: &Id, side: Side) -> Result<Option<Value>, String> {
        let found = self.first(
            "SELECT value FROM value WHERE object_id = ?1 AND field_id = ?2 AND side = ?3",
            [object.as_str(), field.as_str(), side.as_str()],
            |row| Ok(from_sql(row.get_ref(0)?)),
        )?;
        Ok(found.flatten())
    }

    /// Every (object, field) held static, deleted objects' too, as `values`.
    pub fn held(&self) -> Result<Vec<(Id, Id)>, String> {
        self.list("SELECT object_id, field_id FROM held", [], |row| {
            Ok((Id(row.get(0)?), Id(row.get(1)?)))
        })
    }

    /// The fields held static on one object.
    pub fn held_of(&self, object: &Id) -> Result<Vec<Id>, String> {
        self.list(
            "SELECT field_id FROM held WHERE object_id = ?1",
            [object.as_str()],
            |row| Ok(Id(row.get(0)?)),
        )
    }

    pub fn is_held(&self, object: &Id, field: &Id) -> Result<bool, String> {
        Ok(self
            .first(
                "SELECT 1 FROM held WHERE object_id = ?1 AND field_id = ?2",
                [object.as_str(), field.as_str()],
                |_| Ok(()),
            )?
            .is_some())
    }

    // ---- the history tree ----

    /// The change the story currently stands at; 0 before the first.
    pub fn head(&self) -> Result<i64, String> {
        let head = self.meta("head")?;
        Ok(head.and_then(|text| text.parse().ok()).unwrap_or(0))
    }

    pub fn set_head(&self, seq: i64) -> Result<(), String> {
        self.set_meta("head", &seq.to_string())
    }

    /// Record a move through the history. (CLI-011)
    pub fn insert_move(&self, actor: &str, message: &str, left: i64, reached: i64) -> Result<i64, String> {
        self.first(
            "INSERT INTO move (at, actor, message, left_at, reached, newest)
             VALUES (?1, ?2, ?3, ?4, ?5, (SELECT COALESCE(MAX(seq), 0) FROM change)) RETURNING seq",
            params![now(), actor, message, left, reached],
            |row| row.get::<_, i64>(0),
        )?
        .ok_or_else(|| "the story file did not number the move".to_string())
    }

    /// Every move through the history, oldest first.
    pub fn moves(&self) -> Result<Vec<Move>, String> {
        self.list(
            "SELECT seq, at, actor, message, left_at, reached, newest FROM move ORDER BY seq",
            [],
            |row| {
                Ok(Move {
                    seq: row.get(0)?,
                    at: row.get(1)?,
                    actor: row.get(2)?,
                    message: row.get(3)?,
                    left: row.get(4)?,
                    reached: row.get(5)?,
                    newest: row.get(6)?,
                })
            },
        )
    }

    /// A number every change and every move through the history raises,
    /// and nothing lowers: an edit made on an earlier one is refused, even
    /// after a revert has brought the story back to a change it stood at
    /// before. (AGENT-016, CLI-011)
    pub fn story_version(&self) -> Result<i64, String> {
        self.first(
            "SELECT (SELECT COUNT(*) FROM change) + (SELECT COUNT(*) FROM move)",
            [],
            |row| row.get::<_, i64>(0),
        )
        .map(Option::unwrap_or_default)
    }

    /// Every change, on every branch, oldest first.
    pub fn changes(&self) -> Result<Vec<Change>, String> {
        self.list(
            &format!("SELECT {CHANGE_COLUMNS} FROM change ORDER BY seq"),
            [],
            read_change,
        )
    }

    pub fn change(&self, seq: i64) -> Result<Option<Change>, String> {
        self.first(
            &format!("SELECT {CHANGE_COLUMNS} FROM change WHERE seq = ?1"),
            [seq],
            read_change,
        )
    }

    /// The changes made on `seq` (on the story as made, for 0), oldest first.
    pub fn children(&self, seq: i64) -> Result<Vec<Change>, String> {
        if seq == 0 {
            self.list(
                &format!("SELECT {CHANGE_COLUMNS} FROM change WHERE parent IS NULL ORDER BY seq"),
                [],
                read_change,
            )
        } else {
            self.list(
                &format!("SELECT {CHANGE_COLUMNS} FROM change WHERE parent = ?1 ORDER BY seq"),
                [seq],
                read_change,
            )
        }
    }

    /// Every change with nothing made on it: where each branch ends.
    pub fn leaves(&self) -> Result<Vec<Change>, String> {
        self.list(
            &format!(
                "SELECT {CHANGE_COLUMNS} FROM change AS c
                 WHERE NOT EXISTS (SELECT 1 FROM change AS d WHERE d.parent = c.seq)
                 ORDER BY seq"
            ),
            [],
            read_change,
        )
    }

    /// Where redo goes from `seq` (0: the story as made): of the changes
    /// made on it, the one visited last. `None` at the end of a branch.
    pub fn redo_from(&self, seq: i64) -> Result<Option<i64>, String> {
        let get = |row: &Row<'_>| row.get(0);
        if seq == 0 {
            self.first(
                "SELECT seq FROM change WHERE parent IS NULL ORDER BY visited DESC, seq DESC LIMIT 1",
                [],
                get,
            )
        } else {
            self.first(
                "SELECT seq FROM change WHERE parent = ?1 ORDER BY visited DESC, seq DESC LIMIT 1",
                [seq],
                get,
            )
        }
    }

    /// The shape of the whole tree: each change's number, its parent's (0:
    /// the story as made) and when it was last visited.
    pub fn tree(&self) -> Result<Vec<(i64, i64, i64)>, String> {
        self.list("SELECT seq, COALESCE(parent, 0), visited FROM change", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
    }

    pub fn newest_seq(&self) -> Result<i64, String> {
        Ok(self
            .first("SELECT MAX(seq) FROM change", [], |row| row.get::<_, Option<i64>>(0))?
            .flatten()
            .unwrap_or(0))
    }

    /// The edits of one change, in the order they were made.
    pub fn edits(&self, seq: i64) -> Result<Vec<Edit>, String> {
        self.list(
            "SELECT what, object_id, field_id, side, before, after FROM edit
             WHERE change_seq = ?1 ORDER BY n",
            [seq],
            |row| {
                let what: String = row.get(0)?;
                Ok(Edit {
                    // The table's CHECK allows only the words `parse` knows.
                    what: What::parse(&what).unwrap_or(What::Set),
                    object: Id(row.get(1)?),
                    field: row.get::<_, Option<String>>(2)?.map(Id),
                    side: Side::parse(&row.get::<_, String>(3)?),
                    before: from_sql(row.get_ref(4)?),
                    after: from_sql(row.get_ref(5)?),
                })
            },
        )
    }

    /// Write a change made on `parent`, with its edits, as applied and as
    /// the one visited last. Gives back its number.
    pub fn insert_change(
        &self,
        parent: i64,
        (who, decided): (&str, &str),
        label: &str,
        edits: &[Edit],
    ) -> Result<i64, String> {
        let seq = self.first(
            &format!(
                "INSERT INTO change (id, parent, at, who, label, state, visited, decided)
                 VALUES ({NEW_ID}, ?1, ?2, ?3, ?4, 'applied',
                         (SELECT COALESCE(MAX(visited), 0) + 1 FROM change), ?5)
                 RETURNING seq"
            ),
            params![(parent > 0).then_some(parent), now(), who, label, decided],
            |row| row.get::<_, i64>(0),
        )?;
        let seq = seq.ok_or("the story file did not number the change")?;
        for (n, edit) in edits.iter().enumerate() {
            self.run(
                "INSERT INTO edit (change_seq, n, what, object_id, field_id, side, before, after)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    seq,
                    n as i64,
                    edit.what.as_str(),
                    edit.object.as_str(),
                    edit.field.as_ref().map(Id::as_str),
                    edit.side.as_str(),
                    to_sql(edit.before.as_ref()),
                    to_sql(edit.after.as_ref()),
                ],
            )?;
        }
        Ok(seq)
    }

    /// Record that a change was undone or redone.
    pub fn mark(&self, seq: i64, applied: bool) -> Result<(), String> {
        self.run(
            "UPDATE change SET state = ?2 WHERE seq = ?1",
            params![seq, if applied { "applied" } else { "undone" }],
        )?;
        Ok(())
    }

    /// Make `seq` the change visited most recently, so redo follows it.
    pub fn visit(&self, seq: i64) -> Result<(), String> {
        self.run(
            "UPDATE change SET visited = (SELECT MAX(visited) + 1 FROM change) WHERE seq = ?1",
            [seq],
        )?;
        Ok(())
    }

    // ---- writing: only ever called inside `Store::transaction` ----

    /// Add an object of `kind` at the end of its list, and give back its id.
    pub fn insert_object(&self, kind: &Id) -> Result<Id, String> {
        let id = self.new_id()?;
        self.insert_object_as(kind, &Id(id.clone()))?;
        Ok(Id(id))
    }

    /// Add an object of `kind` with an id chosen beforehand: one a proposal
    /// named when it was made. (D-017)
    pub fn insert_object_as(&self, kind: &Id, id: &Id) -> Result<(), String> {
        self.run(
            "INSERT INTO object (id, kind_id, position, created)
             VALUES (?1, ?2, (SELECT COALESCE(MAX(position), 0) + 1 FROM object WHERE kind_id = ?2), ?3)",
            params![id.as_str(), kind.as_str(), now()],
        )?;
        Ok(())
    }

    /// Set what an object holds for a field; `None` removes the value.
    pub fn put_value(&self, object: &Id, field: &Id, side: Side, value: Option<&Value>) -> Result<(), String> {
        match value {
            None => self.run(
                "DELETE FROM value WHERE object_id = ?1 AND field_id = ?2 AND side = ?3",
                [object.as_str(), field.as_str(), side.as_str()],
            )?,
            Some(_) => self.run(
                "INSERT INTO value (object_id, field_id, side, value) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (object_id, field_id, side) DO UPDATE SET value = excluded.value",
                params![object.as_str(), field.as_str(), side.as_str(), to_sql(value)],
            )?,
        };
        Ok(())
    }

    /// Hide an object, or bring a hidden one back.
    pub fn set_deleted(&self, object: &Id, deleted: bool) -> Result<(), String> {
        self.run(
            "UPDATE object SET deleted = ?2 WHERE id = ?1",
            params![object.as_str(), deleted],
        )?;
        Ok(())
    }

    pub fn set_locked(&self, object: &Id, locked: bool) -> Result<(), String> {
        self.run(
            "UPDATE object SET locked = ?2 WHERE id = ?1",
            params![object.as_str(), locked],
        )?;
        Ok(())
    }

    /// Hold a field static on one object, or let it go.
    pub fn set_held(&self, object: &Id, field: &Id, held: bool) -> Result<(), String> {
        if held {
            self.run(
                "INSERT OR IGNORE INTO held (object_id, field_id) VALUES (?1, ?2)",
                [object.as_str(), field.as_str()],
            )?;
        } else {
            self.run(
                "DELETE FROM held WHERE object_id = ?1 AND field_id = ?2",
                [object.as_str(), field.as_str()],
            )?;
        }
        Ok(())
    }

    pub fn set_kind_deleted(&self, kind: &Id, deleted: bool) -> Result<(), String> {
        self.run(
            "UPDATE kind SET deleted = ?2 WHERE id = ?1",
            params![kind.as_str(), deleted],
        )?;
        Ok(())
    }

    pub fn set_field_deleted(&self, field: &Id, deleted: bool) -> Result<(), String> {
        self.run(
            "UPDATE field SET deleted = ?2 WHERE id = ?1",
            params![field.as_str(), deleted],
        )?;
        Ok(())
    }

    pub fn set_choice_deleted(&self, choice: &Id, deleted: bool) -> Result<(), String> {
        self.run(
            "UPDATE choice SET deleted = ?2 WHERE id = ?1",
            params![choice.as_str(), deleted],
        )?;
        Ok(())
    }

    /// Add a kind of the author's own at the end of the list. It starts
    /// with nothing but a field that names its objects.
    pub fn insert_kind(&self, key: &str, label: &str, plural: &str) -> Result<(Id, Id), String> {
        let kind = self.new_id()?;
        self.run(
            "INSERT INTO kind (id, key, label, plural, position, built_in)
             VALUES (?1, ?2, ?3, ?4, (SELECT COALESCE(MAX(position), 0) + 1 FROM kind), 0)",
            params![kind, key, label, plural],
        )?;
        let kind = Id(kind);
        let name = self.insert_field(&kind, "name", "name", "what the story calls it", "line", true)?;
        Ok((kind, name))
    }

    /// Add a field of the author's own at the end of a kind's sheet. A dial
    /// starts at 0 to 10, in steps of one, with no words yet.
    pub fn insert_field(
        &self,
        kind: &Id,
        key: &str,
        label: &str,
        hint: &str,
        shape: &str,
        is_name: bool,
    ) -> Result<Id, String> {
        let field = self.new_id()?;
        let range = (shape == "dial").then_some((0, 10, 1));
        self.run(
            "INSERT INTO field (id, kind_id, key, label, hint, type, is_name, position, built_in, low, high, step)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7,
                     (SELECT COALESCE(MAX(position), 0) + 1 FROM field WHERE kind_id = ?2), 0, ?8, ?9, ?10)",
            params![
                field,
                kind.as_str(),
                key,
                label,
                hint,
                shape,
                is_name,
                range.map(|(low, _, _)| low),
                range.map(|(_, high, _)| high),
                range.map(|(_, _, step)| step),
            ],
        )?;
        Ok(Id(field))
    }

    /// Whether a kind already has a field with this key, in use or not.
    pub fn field_key_taken(&self, kind: &Id, key: &str) -> Result<bool, String> {
        Ok(self
            .first(
                "SELECT 1 FROM field WHERE kind_id = ?1 AND key = ?2",
                [kind.as_str(), key],
                |_| Ok(()),
            )?
            .is_some())
    }

    pub fn kind_key_taken(&self, key: &str) -> Result<bool, String> {
        Ok(self
            .first("SELECT 1 FROM kind WHERE key = ?1", [key], |_| Ok(()))?
            .is_some())
    }

    pub(super) fn new_id(&self) -> Result<String, String> {
        let id = self.first(&format!("SELECT {NEW_ID}"), [], |row| row.get::<_, String>(0))?;
        id.ok_or_else(|| "the story file could not make an id".to_string())
    }

    // ---- facts about the file ----

    pub fn meta(&self, key: &str) -> Result<Option<String>, String> {
        self.first("SELECT value FROM meta WHERE key = ?1", [key], |row| row.get(0))
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        self.run(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    /// Give a new story file its identity: an id that every copy of the file
    /// keeps, which is what will let two copies be recognised as the same
    /// story, and the program that made it.
    pub(super) fn write_identity(&self) -> Result<(), String> {
        let id = self.new_id()?;
        self.keep_identity(&id)
    }

    /// Give a new file the identity of the story it holds: `id`, kept from
    /// the story it was read back from (FILE-009), or new. Its history
    /// starts empty either way.
    pub(super) fn keep_identity(&self, id: &str) -> Result<(), String> {
        self.set_meta("story_id", id)?;
        self.set_meta("made_with", concat!("storypnt ", env!("CARGO_PKG_VERSION")))?;
        self.set_head(0)
    }
}

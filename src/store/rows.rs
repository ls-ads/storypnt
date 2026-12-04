//! Reading and writing the rows of a story file.
//!
//! Each function is one small question or one small edit. None of them opens
//! a transaction: the caller wraps the edits that belong together.

use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{OptionalExtension, Params, Row, params};

use super::builtin::{self, ShapeSeed};
use super::schema::NEW_ID;
use super::{Store, failed};
use crate::model::{Band, Choice, Dial, Entry, Field, Id, Kind, Shape, Value};

/// What a change did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    /// An object was made. The entry's field and `after` hold its name.
    Add,
    /// An object was hidden.
    Delete,
    /// One value changed from `before` to `after`.
    Set,
}

/// Whether a change is in force.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Applied,
    /// Taken back; redo can bring it back.
    Undone,
    /// Taken back, and then something else was changed, so redo no longer
    /// reaches it. It stays in the log as history.
    Discarded,
}

/// One entry of the change log.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Its place in this copy's log. Later changes have higher numbers.
    pub seq: i64,
    pub what: What,
    pub object: Id,
    pub field: Option<Id>,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

impl What {
    fn as_str(self) -> &'static str {
        match self {
            What::Add => "add",
            What::Delete => "delete",
            What::Set => "set",
        }
    }

    fn parse(text: &str) -> Option<What> {
        match text {
            "add" => Some(What::Add),
            "delete" => Some(What::Delete),
            "set" => Some(What::Set),
            _ => None,
        }
    }
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            State::Applied => "applied",
            State::Undone => "undone",
            State::Discarded => "discarded",
        }
    }
}

fn to_sql(value: Option<&Value>) -> Sql {
    match value {
        None => Sql::Null,
        Some(Value::Text(text)) => Sql::Text(text.clone()),
        Some(Value::Number(number)) => Sql::Integer(*number),
    }
}

fn from_sql(value: ValueRef<'_>) -> Option<Value> {
    match value {
        ValueRef::Integer(number) => Some(Value::Number(number)),
        ValueRef::Text(bytes) => Some(Value::Text(String::from_utf8_lossy(bytes).into_owned())),
        // The program never writes anything else. A file edited by hand to
        // hold a fraction or a blob reads as "not set" rather than failing.
        ValueRef::Null | ValueRef::Real(_) | ValueRef::Blob(_) => None,
    }
}

fn now() -> i64 {
    // Seconds since 1970, UTC. A clock set before 1970 gives 0, not a crash.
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
    })
}

fn read_change(row: &Row<'_>) -> rusqlite::Result<Change> {
    let what: String = row.get(1)?;
    Ok(Change {
        seq: row.get(0)?,
        // The table's CHECK allows only the three words `parse` knows.
        what: What::parse(&what).unwrap_or(What::Set),
        object: Id(row.get(2)?),
        field: row.get::<_, Option<String>>(3)?.map(Id),
        before: from_sql(row.get_ref(4)?),
        after: from_sql(row.get_ref(5)?),
    })
}

const CHANGE_COLUMNS: &str = "seq, what, object_id, field_id, before, after";

impl Store {
    fn list<T>(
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

    fn first<T>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Option<T>, String> {
        let mut statement = self.conn.prepare_cached(sql).map_err(failed)?;
        statement.query_row(params, read).optional().map_err(failed)
    }

    fn run(&self, sql: &str, params: impl Params) -> Result<usize, String> {
        let mut statement = self.conn.prepare_cached(sql).map_err(failed)?;
        statement.execute(params).map_err(failed)
    }

    // ---- reading ----

    /// Every kind, in the order the story lists them.
    pub fn kinds(&self) -> Result<Vec<Kind>, String> {
        self.list(
            "SELECT id, key, label, plural FROM kind ORDER BY position, id",
            [],
            read_kind,
        )
    }

    /// The objects of one kind that have not been deleted, oldest first.
    pub fn entries(&self, kind: &Id) -> Result<Vec<Entry>, String> {
        self.list(
            "SELECT object.id, value.value
             FROM object
             JOIN field ON field.kind_id = object.kind_id AND field.is_name = 1
             LEFT JOIN value ON value.object_id = object.id AND value.field_id = field.id
             WHERE object.kind_id = ?1 AND object.deleted = 0
             ORDER BY object.position, object.id",
            [kind.as_str()],
            |row| {
                let name = match from_sql(row.get_ref(1)?) {
                    Some(Value::Text(text)) => text,
                    Some(Value::Number(number)) => number.to_string(),
                    None => String::new(),
                };
                Ok(Entry {
                    id: Id(row.get(0)?),
                    name,
                })
            },
        )
    }

    /// The name of one object, deleted or not. Empty if it has none.
    pub fn name_of(&self, object: &Id) -> Result<String, String> {
        let name = self.first(
            "SELECT value.value
             FROM object
             JOIN field ON field.kind_id = object.kind_id AND field.is_name = 1
             JOIN value ON value.object_id = object.id AND value.field_id = field.id
             WHERE object.id = ?1",
            [object.as_str()],
            |row| Ok(from_sql(row.get_ref(0)?)),
        )?;
        Ok(match name.flatten() {
            Some(Value::Text(text)) => text,
            Some(Value::Number(number)) => number.to_string(),
            None => String::new(),
        })
    }

    /// The kind an object belongs to, and whether the object is deleted.
    pub fn kind_of(&self, object: &Id) -> Result<Option<(Kind, bool)>, String> {
        self.first(
            "SELECT kind.id, kind.key, kind.label, kind.plural, object.deleted
             FROM object JOIN kind ON kind.id = object.kind_id
             WHERE object.id = ?1",
            [object.as_str()],
            |row| Ok((read_kind(row)?, row.get::<_, bool>(4)?)),
        )
    }

    pub fn kind(&self, kind: &Id) -> Result<Option<Kind>, String> {
        self.first(
            "SELECT id, key, label, plural FROM kind WHERE id = ?1",
            [kind.as_str()],
            read_kind,
        )
    }

    /// The fields of a kind, in sheet order, each with its bands or options.
    pub fn fields(&self, kind: &Id) -> Result<Vec<Field>, String> {
        let plain = self.list(
            "SELECT id, key, label, hint, is_name, type, low, high, step
             FROM field WHERE kind_id = ?1 ORDER BY position, id",
            [kind.as_str()],
            |row| {
                Ok((
                    Field {
                        id: Id(row.get(0)?),
                        key: row.get(1)?,
                        label: row.get(2)?,
                        hint: row.get(3)?,
                        is_name: row.get(4)?,
                        shape: Shape::Line,
                    },
                    row.get::<_, String>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                    row.get::<_, Option<i64>>(7)?,
                    row.get::<_, Option<i64>>(8)?,
                ))
            },
        )?;

        let mut fields = Vec::with_capacity(plain.len());
        for (mut field, shape, low, high, step) in plain {
            field.shape = match (shape.as_str(), low, high, step) {
                ("dial", Some(low), Some(high), Some(step)) => Shape::Dial(Dial {
                    low,
                    high,
                    step,
                    bands: self.bands(&field.id)?,
                }),
                ("choice", ..) => Shape::Choice(self.choices(&field.id)?),
                _ => Shape::Line,
            };
            fields.push(field);
        }
        Ok(fields)
    }

    /// One field and the kind it belongs to.
    pub fn field(&self, field: &Id) -> Result<Option<(Id, Field)>, String> {
        let Some(kind) = self.first("SELECT kind_id FROM field WHERE id = ?1", [field.as_str()], |row| {
            row.get::<_, String>(0)
        })?
        else {
            return Ok(None);
        };
        let kind = Id(kind);
        let found = self.fields(&kind)?.into_iter().find(|candidate| candidate.id == *field);
        Ok(found.map(|field| (kind, field)))
    }

    fn bands(&self, field: &Id) -> Result<Vec<Band>, String> {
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

    fn choices(&self, field: &Id) -> Result<Vec<Choice>, String> {
        self.list(
            "SELECT id, label FROM choice WHERE field_id = ?1 ORDER BY position, id",
            [field.as_str()],
            |row| {
                Ok(Choice {
                    id: Id(row.get(0)?),
                    label: row.get(1)?,
                })
            },
        )
    }

    /// Every value one object holds, as (field, value) pairs.
    pub fn values(&self, object: &Id) -> Result<Vec<(Id, Value)>, String> {
        let found = self.list(
            "SELECT field_id, value FROM value WHERE object_id = ?1",
            [object.as_str()],
            |row| Ok((Id(row.get(0)?), from_sql(row.get_ref(1)?))),
        )?;
        Ok(found
            .into_iter()
            .filter_map(|(field, value)| value.map(|value| (field, value)))
            .collect())
    }

    /// What one object holds for one field, or `None` if it was never set.
    pub fn value(&self, object: &Id, field: &Id) -> Result<Option<Value>, String> {
        let found = self.first(
            "SELECT value FROM value WHERE object_id = ?1 AND field_id = ?2",
            [object.as_str(), field.as_str()],
            |row| Ok(from_sql(row.get_ref(0)?)),
        )?;
        Ok(found.flatten())
    }

    /// The newest change still in force: the one undo takes back.
    pub fn newest_applied(&self) -> Result<Option<Change>, String> {
        self.first(
            &format!("SELECT {CHANGE_COLUMNS} FROM change WHERE state = 'applied' ORDER BY seq DESC LIMIT 1"),
            [],
            read_change,
        )
    }

    /// The oldest change redo can still bring back.
    pub fn oldest_undone(&self) -> Result<Option<Change>, String> {
        self.first(
            &format!("SELECT {CHANGE_COLUMNS} FROM change WHERE state = 'undone' ORDER BY seq LIMIT 1"),
            [],
            read_change,
        )
    }

    // ---- writing: only ever called inside `Store::transaction` ----

    /// Add an object of `kind` at the end of its list, and give back its id.
    pub fn insert_object(&self, kind: &Id) -> Result<Id, String> {
        let id = self.first(
            &format!(
                "INSERT INTO object (id, kind_id, position, created)
                 VALUES ({NEW_ID}, ?1,
                         (SELECT COALESCE(MAX(position), 0) + 1 FROM object WHERE kind_id = ?1), ?2)
                 RETURNING id"
            ),
            params![kind.as_str(), now()],
            |row| row.get::<_, String>(0),
        )?;
        id.map(Id)
            .ok_or_else(|| "the story file did not give the new object an id".to_string())
    }

    /// Set what an object holds for a field; `None` removes the value.
    pub fn put_value(&self, object: &Id, field: &Id, value: Option<&Value>) -> Result<(), String> {
        match value {
            None => self.run(
                "DELETE FROM value WHERE object_id = ?1 AND field_id = ?2",
                [object.as_str(), field.as_str()],
            )?,
            Some(_) => self.run(
                "INSERT INTO value (object_id, field_id, value) VALUES (?1, ?2, ?3)
                 ON CONFLICT (object_id, field_id) DO UPDATE SET value = excluded.value",
                params![object.as_str(), field.as_str(), to_sql(value)],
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

    /// Append a change to the log as applied. Changes that had been undone
    /// can no longer be redone once history has moved on, so they are marked
    /// discarded here, in the same step.
    pub fn log(
        &self,
        who: &str,
        what: What,
        object: &Id,
        field: Option<&Id>,
        before: Option<&Value>,
        after: Option<&Value>,
    ) -> Result<(), String> {
        self.run("UPDATE change SET state = 'discarded' WHERE state = 'undone'", [])?;
        self.run(
            &format!(
                "INSERT INTO change (id, at, who, what, object_id, field_id, before, after, state)
                 VALUES ({NEW_ID}, ?1, ?2, ?3, ?4, ?5, ?6, ?7, 'applied')"
            ),
            params![
                now(),
                who,
                what.as_str(),
                object.as_str(),
                field.map(Id::as_str),
                to_sql(before),
                to_sql(after)
            ],
        )?;
        Ok(())
    }

    /// Record that a change was undone or redone.
    pub fn mark(&self, seq: i64, state: State) -> Result<(), String> {
        self.run(
            "UPDATE change SET state = ?2 WHERE seq = ?1",
            params![seq, state.as_str()],
        )?;
        Ok(())
    }

    /// Write the built-in kinds into a new, empty story file.
    pub(super) fn seed_built_in_kinds(&self) -> Result<(), String> {
        for (position, kind) in builtin::KINDS.iter().enumerate() {
            let kind_id = self.new_id()?;
            self.run(
                "INSERT INTO kind (id, key, label, plural, position, built_in) VALUES (?1, ?2, ?3, ?4, ?5, 1)",
                params![kind_id, kind.key, kind.label, kind.plural, position as i64],
            )?;
            for (position, field) in kind.fields.iter().enumerate() {
                let field_id = self.new_id()?;
                let (shape, is_name, range) = match field.shape {
                    ShapeSeed::Name => ("line", true, None),
                    ShapeSeed::Line => ("line", false, None),
                    ShapeSeed::Dial(_) => (
                        "dial",
                        false,
                        Some((builtin::DIAL_LOW, builtin::DIAL_HIGH, builtin::DIAL_STEP)),
                    ),
                    ShapeSeed::Choice(_) => ("choice", false, None),
                };
                self.run(
                    "INSERT INTO field (id, kind_id, key, label, hint, type, is_name, position, built_in, low, high, step)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, ?9, ?10, ?11)",
                    params![
                        field_id,
                        kind_id,
                        field.key,
                        field.label,
                        field.hint,
                        shape,
                        is_name,
                        position as i64,
                        range.map(|(low, _, _)| low),
                        range.map(|(_, high, _)| high),
                        range.map(|(_, _, step)| step),
                    ],
                )?;
                match field.shape {
                    ShapeSeed::Dial(bands) => {
                        for (low, high, words) in bands {
                            self.run(
                                "INSERT INTO band (field_id, low, high, words) VALUES (?1, ?2, ?3, ?4)",
                                params![field_id, low, high, words],
                            )?;
                        }
                    }
                    ShapeSeed::Choice(labels) => {
                        for (position, label) in labels.iter().enumerate() {
                            self.run(
                                &format!(
                                    "INSERT INTO choice (id, field_id, label, position) VALUES ({NEW_ID}, ?1, ?2, ?3)"
                                ),
                                params![field_id, label, position as i64],
                            )?;
                        }
                    }
                    ShapeSeed::Name | ShapeSeed::Line => {}
                }
            }
        }
        // The story's own id stays the same in every copy of the file, which
        // is what will let two copies be recognised as the same story.
        self.run(
            &format!("INSERT INTO meta (key, value) VALUES ('story_id', {NEW_ID})"),
            [],
        )?;
        self.run(
            "INSERT INTO meta (key, value) VALUES ('made_with', ?1)",
            [concat!("storypnt ", env!("CARGO_PKG_VERSION"))],
        )?;
        Ok(())
    }

    fn new_id(&self) -> Result<String, String> {
        let id = self.first(&format!("SELECT {NEW_ID}"), [], |row| row.get::<_, String>(0))?;
        id.ok_or_else(|| "the story file could not make an id".to_string())
    }
}

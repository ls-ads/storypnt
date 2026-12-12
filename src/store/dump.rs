//! A story's state and the current prose of its scenes as records of text,
//! and a fresh story file filled from them. (FILE-009) The lines and values
//! of the text are `crate::dump`; this is what goes in them.
//!
//! What a dump holds, in this order:
//! - `format 5`, the story file's format, and `story ID`: the story's
//!   own id, which every copy of it keeps (FILE-002), so the story read
//!   back is the same story;
//! - every object, the deleted ones too, kind by kind under the kind's
//!   name: `object ID KIND`, then its `position` and when it was
//!   `created`, then `deleted`, `locked` and `held FIELD` as they apply.
//!   Under that, a value for each field it holds, named by the field's
//!   key, with `ab` or `ba` after it for a field held each way. A choice
//!   is named by its option's label when no other option of the field has
//!   that label, and a field held as a value by its kind's key and its
//!   own: `character.want`. References to objects stay ids, as names need
//!   not be unique;
//! - after each scene, the version of its prose that is current and each
//!   version it was made from, back to the first, with every column but
//!   the version of the state each was drafted under. So the authorship
//!   record (SAFE-009) reads the same in a story read back;
//! - last, as a person rarely needs to read them, every kind, field, band
//!   and option, the deleted ones too, each kind followed by its fields
//!   and each field by its bands and options. Each is a record with a
//!   value for every column of its table that is set and not at the
//!   column's default.
//!
//! A load reads the records in whatever order they come. It counts the
//! words of each version again from its prose, and turns away a value that
//! names no option or field where its field takes one.
//!
//! Left out is what the file keeps of the past: the history of changes,
//! the versions of each scene the current one did not grow from, the
//! versions of the state, the drafts of the book, and proposals and runs. A story read back starts with none
//! of them, as a new story does.

use std::path::Path;

use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{Params, params, params_from_iter};

use super::schema::FORMAT;
use super::{Store, failed};
use crate::dump::{Cell, Record, Writer};

/// The tables written a record to a row, with a value for each column.
/// Objects, their values and the fields they hold static are written their
/// own way, so that they read as the story they are.
const WHOLE_ROWS: [&str; 5] = ["kind", "field", "band", "choice", "version"];

/// The column of a version that names what a dump leaves out: the version
/// of the state it was drafted under. A version read back has none, as one
/// made before state versions existed.
const LEFT_OUT: [&str; 1] = ["state_version"];

/// Said at the top of every dump, for whoever opens it.
const NOTE: &str = "\
A storypnt story written out as text: its kinds, fields and objects, and
the prose of each scene as it stands, with the versions it grew from.
`storypnt load` makes a story file of it again: the same story, under
its own ids. The history, the other versions of the prose, and the numbered
versions and drafts are not in it.";

/// A row as its columns' names and values.
type Row = Vec<(String, Cell)>;

/// One column of a table, and the default it takes when a dump leaves it
/// out.
struct Column {
    name: String,
    default: Option<Cell>,
}

/// A field, as the text names it.
struct FieldName {
    id: String,
    kind: String,
    key: String,
    /// The field's type: line, choice, ref and the rest.
    shape: String,
}

/// The kinds, fields and options of a story: what turns ids into the keys
/// and labels the text names them by, and those back into ids.
struct Names {
    /// Each kind's id and key.
    kinds: Vec<(String, String)>,
    fields: Vec<FieldName>,
    /// Each option's id, its field's id, and its label.
    options: Vec<(String, String, String)>,
}

impl Names {
    fn read(store: &Store) -> Result<Names, String> {
        let kinds: Vec<(String, String)> =
            store.rows("SELECT id, key FROM kind", [], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let fields = store.rows("SELECT id, kind_id, key, type FROM field", [], |row| {
            Ok(FieldName {
                id: row.get(0)?,
                kind: row.get(1)?,
                key: row.get(2)?,
                shape: row.get(3)?,
            })
        })?;
        let options: Vec<(String, String, String)> =
            store.rows("SELECT id, field_id, label FROM choice", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?;
        let keys = kinds
            .iter()
            .map(|(_, key)| key)
            .chain(fields.iter().map(|field| &field.key));
        // Keys are made of letters, digits and underscores (`tools::define`),
        // which is what lets the text use spaces and dots around them.
        if let Some(odd) = keys
            .into_iter()
            .find(|key| key.is_empty() || !key.chars().all(|c| c.is_alphanumeric() || c == '_'))
        {
            return Err(format!(
                "the key {odd:?} holds more than letters, digits and underscores"
            ));
        }
        Ok(Names { kinds, fields, options })
    }

    fn kind_key(&self, id: &str) -> Option<&str> {
        self.kinds
            .iter()
            .find(|(own, _)| own == id)
            .map(|(_, key)| key.as_str())
    }

    fn kind_id(&self, key: &str) -> Option<&str> {
        self.kinds.iter().find(|(_, own)| own == key).map(|(id, _)| id.as_str())
    }

    fn field(&self, id: &str) -> Option<&FieldName> {
        self.fields.iter().find(|field| field.id == id)
    }

    fn field_keyed(&self, kind: &str, key: &str) -> Option<&FieldName> {
        self.fields.iter().find(|field| field.kind == kind && field.key == key)
    }

    /// The option of `field` that has this label, when it is the only one.
    fn option_labelled(&self, field: &str, label: &str) -> Option<&str> {
        let mut found = self
            .options
            .iter()
            .filter(|(_, owner, own)| owner == field && own == label);
        match (found.next(), found.next()) {
            (Some((id, _, _)), None) => Some(id),
            _ => None,
        }
    }

    /// What a name in the text stands for, in a field that holds an option
    /// or a field: the id it is kept as.
    fn named(&self, field: &FieldName, text: &str) -> Option<String> {
        match field.shape.as_str() {
            "choice" => self.option_labelled(&field.id, text).map(String::from),
            "field" => {
                let (kind, key) = text.split_once('.')?;
                let named = self.field_keyed(self.kind_id(kind)?, key)?;
                Some(named.id.clone())
            }
            _ => None,
        }
    }

    /// A value as the text writes it: an option by its label and a field by
    /// its name, where they read back as the same id; anything else as it
    /// is kept.
    fn written(&self, field: &FieldName, value: Cell) -> Result<Cell, String> {
        let Cell::Text(id) = &value else { return Ok(value) };
        let name = match field.shape.as_str() {
            "choice" => self
                .options
                .iter()
                .find(|(own, owner, _)| own == id && owner == &field.id)
                .map(|(_, _, label)| label.clone()),
            "field" => self
                .field(id)
                .and_then(|named| Some(format!("{}.{}", self.kind_key(&named.kind)?, named.key))),
            _ => return Ok(value),
        };
        match name {
            Some(name) if self.named(field, &name).as_ref() == Some(id) => Ok(Cell::Text(name)),
            // Kept as it is, it must not read back as a name for something else.
            _ if self.named(field, id).is_some() => Err(format!(
                "a value of {} reads as the name of something else and cannot be written as text",
                field.key
            )),
            _ => Ok(value),
        }
    }

    /// A value as it is kept, from the text: a name read back as its id.
    /// A choice must name one of its field's options, by label or by id,
    /// and a field held as a value must name a field: anything else would
    /// be kept as a value that nothing in the story can show.
    fn read_back(&self, field: &FieldName, value: &Cell) -> Result<Cell, String> {
        if let Cell::Text(text) = value
            && let Some(id) = self.named(field, text)
        {
            return Ok(Cell::Text(id));
        }
        let (known, wanted) = match (field.shape.as_str(), value) {
            ("choice", Cell::Text(id)) => (
                self.options
                    .iter()
                    .any(|(own, owner, _)| own == id && owner == &field.id),
                "one of its options",
            ),
            ("field", Cell::Text(id)) => (self.field(id).is_some(), "a field, as kind.key"),
            ("choice", Cell::Number(_)) => (false, "one of its options"),
            ("field", Cell::Number(_)) => (false, "a field, as kind.key"),
            _ => (true, ""),
        };
        if known {
            return Ok(value.clone());
        }
        let shown = match value {
            Cell::Text(text) => text.clone(),
            Cell::Number(number) => number.to_string(),
        };
        Err(format!("{} takes {wanted}, and {shown:?} is not", field.key))
    }
}

fn to_sql(cell: &Cell) -> Sql {
    match cell {
        Cell::Number(number) => Sql::Integer(*number),
        Cell::Text(text) => Sql::Text(text.clone()),
    }
}

/// The value of a row's column, as text.
fn text_in<'a>(row: &'a Row, column: &str) -> &'a str {
    row.iter()
        .find_map(|(name, cell)| match cell {
            Cell::Text(text) if name == column => Some(text.as_str()),
            _ => None,
        })
        .unwrap_or("")
}

/// An id or key used as a word of a record's first line, which may hold
/// no space.
fn word(text: &str) -> Result<&str, String> {
    if text.is_empty() || text.contains(char::is_whitespace) {
        Err(format!("the id {text:?} cannot be written as text"))
    } else {
        Ok(text)
    }
}

impl Store {
    /// The whole story as text: see the comment at the top of this module.
    /// It is read at one moment, so a change made meanwhile is in it whole
    /// or not at all.
    pub fn dump(&self) -> Result<String, String> {
        self.read(Store::write_dump)
    }

    /// Make a new story file at `path` holding the story `text` gives, as
    /// `dump` wrote it. Nothing is made if the text cannot be read whole.
    pub fn load(path: &Path, text: &str) -> Result<Store, String> {
        let records = crate::dump::read(text)?;
        Store::make(path, |store| store.fill_from(&records))
    }

    fn write_dump(&self) -> Result<String, String> {
        let names = Names::read(self)?;
        let id = self.meta("story_id")?.ok_or("the story file has no id of its own")?;
        let mut out = Writer::new();
        out.note(NOTE);
        out.record(&["format", &FORMAT.to_string()]);
        out.record(&["story", word(&id)?]);

        let mut written = Written::default();
        let kind_rows = self.rows_of("SELECT * FROM kind ORDER BY position, id", [])?;
        // The story first, kind by kind; then the kinds and fields it is
        // named by, which a person rarely needs to read.
        for kind in &kind_rows {
            self.write_objects(&mut out, &names, kind, &mut written)?;
        }
        out.note("The kinds of thing in the story, the fields of each kind,\nand the bands and options of each field.");
        let kinds = self.columns("kind")?;
        let fields = self.columns("field")?;
        let bands = self.columns("band")?;
        let choices = self.columns("choice")?;
        for kind in &kind_rows {
            write_row(&mut out, "kind", kind, &kinds)?;
            written.kind += 1;
            let sql = "SELECT * FROM field WHERE kind_id = ?1 ORDER BY position, id";
            for field in self.rows_of(sql, [text_in(kind, "id")])? {
                write_row(&mut out, "field", &field, &fields)?;
                written.field += 1;
                let id = text_in(&field, "id");
                for band in self.rows_of("SELECT * FROM band WHERE field_id = ?1 ORDER BY low", [id])? {
                    write_row(&mut out, "band", &band, &bands)?;
                    written.band += 1;
                }
                let sql = "SELECT * FROM choice WHERE field_id = ?1 ORDER BY position, id";
                for choice in self.rows_of(sql, [id])? {
                    write_row(&mut out, "choice", &choice, &choices)?;
                    written.choice += 1;
                }
            }
        }
        self.check_written(&written)?;
        Ok(out.finish())
    }

    /// The objects of one kind under its name, each with what it holds,
    /// and after each scene its current prose.
    fn write_objects(
        &self,
        out: &mut Writer,
        names: &Names,
        kind_row: &Row,
        written: &mut Written,
    ) -> Result<(), String> {
        let kind = text_in(kind_row, "id");
        let kind_key = names.kind_key(kind).unwrap_or_default();
        let versions = self.columns("version")?;
        let objects = self.rows(
            "SELECT id, position, created, deleted, locked FROM object WHERE kind_id = ?1 ORDER BY position, id",
            [kind],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, bool>(3)?,
                    row.get::<_, bool>(4)?,
                ))
            },
        )?;
        if !objects.is_empty() {
            out.note(text_in(kind_row, "plural"));
        }
        for (id, position, created, deleted, locked) in objects {
            let (position, created) = (position.to_string(), created.to_string());
            let mut words = vec![
                "object",
                word(&id)?,
                kind_key,
                "position",
                &position,
                "created",
                &created,
            ];
            if deleted {
                words.push("deleted");
            }
            if locked {
                words.push("locked");
            }
            let held = self.rows(
                "SELECT field.key FROM held JOIN field ON field.id = held.field_id
                 WHERE held.object_id = ?1 AND field.kind_id = ?2 ORDER BY field.position, field.id",
                [&id, kind],
                |row| row.get::<_, String>(0),
            )?;
            for key in &held {
                words.extend(["held", key.as_str()]);
            }
            written.held += held.len();
            out.record(&words);
            written.object += 1;

            let values = self.rows(
                "SELECT value.field_id, value.side, value.value FROM value
                 JOIN field ON field.id = value.field_id
                 WHERE value.object_id = ?1 AND field.kind_id = ?2
                 ORDER BY field.position, field.id, value.side",
                [&id, kind],
                |row| {
                    let cell = match row.get_ref(2)? {
                        ValueRef::Integer(number) => Some(Cell::Number(number)),
                        ValueRef::Text(text) => Some(Cell::Text(String::from_utf8_lossy(text).into_owned())),
                        // Never written by storypnt, and read by it as not
                        // set (`rows::from_sql`): so it is here too.
                        ValueRef::Null | ValueRef::Real(_) | ValueRef::Blob(_) => None,
                    };
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, cell))
                },
            )?;
            for (field_id, side, cell) in values {
                written.value += 1;
                let (Some(field), Some(cell)) = (names.field(&field_id), cell) else {
                    continue;
                };
                let key = if side.is_empty() {
                    field.key.clone()
                } else {
                    format!("{} {side}", field.key)
                };
                out.value(&key, &names.written(field, cell)?);
            }

            // The current version and each it was made from, oldest first.
            let current = "WITH RECURSIVE line(id) AS (
                               SELECT id FROM version WHERE scene_id = ?1
                                   AND id IN (SELECT value FROM value WHERE object_id = ?1)
                               UNION
                               SELECT version.based_on FROM version JOIN line ON version.id = line.id
                                   WHERE version.based_on IS NOT NULL)
                           SELECT * FROM version WHERE scene_id = ?1 AND id IN line ORDER BY number";
            for version in self.rows_of(current, [&id])? {
                write_row(out, "version", &version, &versions)?;
            }
        }
        Ok(())
    }

    /// A row that belongs to nothing the dump wrote would be lost without a
    /// word: refuse rather than write part of the story.
    fn check_written(&self, written: &Written) -> Result<(), String> {
        for (table, count) in [
            ("kind", written.kind),
            ("field", written.field),
            ("band", written.band),
            ("choice", written.choice),
            ("object", written.object),
            ("value", written.value),
            ("held", written.held),
        ] {
            let held: i64 = self
                .first(&format!("SELECT count(*) FROM {table}"), [], |row| row.get(0))?
                .unwrap_or(0);
            if held != count as i64 {
                return Err(format!(
                    "the story file holds a {table} that belongs to nothing else in it, so it cannot be written out whole"
                ));
            }
        }
        Ok(())
    }

    fn fill_from(&self, records: &[Record]) -> Result<(), String> {
        let Some((first, rest)) = records.split_first() else {
            return Err("there is nothing in it".to_string());
        };
        let older = check_format(first)?;
        let mut story = None;
        let (mut definitions, mut objects, mut versions) = (Vec::new(), Vec::new(), Vec::new());
        for record in rest {
            match record.words[0].as_str() {
                "story" if story.is_some() => return Err(format!("line {}: a second story id", record.line)),
                "story" => story = Some(record),
                "object" => objects.push(record),
                "version" => versions.push(record),
                table if WHOLE_ROWS.contains(&table) => definitions.push(record),
                other => return Err(format!("line {}: a story holds nothing called {other}", record.line)),
            }
        }
        let Some(story) = story else {
            return Err("it names no story: `story ID` should follow its format".to_string());
        };
        let [_, id] = story.words.as_slice() else {
            return Err(format!("line {}: the story is written `story ID`", story.line));
        };
        self.keep_identity(id)?;
        // A field may point at a kind written after it, so what refers to
        // what is checked once all of it is in (`check_references`), not
        // row by row. The setting ends with the transaction.
        self.conn
            .execute_batch("PRAGMA defer_foreign_keys = ON")
            .map_err(failed)?;
        // Names are read from the definitions, so they go in first.
        for record in definitions {
            self.load_row(&record.words[0], record)?;
        }
        let names = Names::read(self)?;
        for record in objects {
            self.load_object(record, &names)?;
        }
        for record in versions {
            self.load_row("version", record)?;
        }
        // A story written out by the storypnt before gets what this one
        // seeds, as an upgrade would give it.
        if older {
            self.seed_built_in("")?;
        }
        self.check_references()
    }

    /// One record of a table written whole, as its row.
    fn load_row(&self, table: &str, record: &Record) -> Result<(), String> {
        let line = record.line;
        let columns = self.columns(table)?;
        let mut names: Vec<&str> = Vec::new();
        let mut values: Vec<Sql> = Vec::new();
        let has_id = columns.iter().any(|column| column.name == "id");
        match (has_id, record.words.as_slice()) {
            (true, [_, id]) => {
                names.push("id");
                values.push(Sql::Text(id.clone()));
            }
            (false, [_]) => {}
            (true, _) => return Err(format!("line {line}: a {table} is written `{table} ID`")),
            (false, _) => return Err(format!("line {line}: a {table} is written `{table}` alone")),
        }
        if table == "version" {
            names.push("state_version");
            values.push(Sql::Integer(0));
        }
        for entry in &record.values {
            let Some(column) = columns.iter().find(|column| {
                column.name == entry.key
                    && column.name != "id"
                    && !(table == "version" && LEFT_OUT.contains(&column.name.as_str()))
            }) else {
                return Err(format!("line {}: a {table} has no {}", entry.line, entry.key));
            };
            if names.contains(&column.name.as_str()) {
                return Err(format!("line {}: {} is given twice", entry.line, entry.key));
            }
            names.push(&column.name);
            values.push(to_sql(&entry.value));
        }
        // A version's words are counted again from its prose, so prose
        // edited in the text needs no count edited beside it.
        if table == "version"
            && let Some(at) = names.iter().position(|name| *name == "text")
            && let Sql::Text(prose) = &values[at]
        {
            let count = Sql::Integer(crate::prose::count_words(prose));
            match names.iter().position(|name| *name == "words") {
                Some(words) => values[words] = count,
                None => {
                    names.push("words");
                    values.push(count);
                }
            }
        }
        // The names are the table's own columns, checked above, so they can
        // stand in the statement.
        let sql = format!(
            "INSERT INTO {table} ({}) VALUES ({})",
            names.join(", "),
            vec!["?"; names.len()].join(", ")
        );
        self.conn
            .execute(&sql, params_from_iter(values))
            .map_err(|error| format!("line {line}: this {table} cannot be kept: {error}"))?;
        Ok(())
    }

    /// One object, with what it holds and holds static.
    fn load_object(&self, record: &Record, names: &Names) -> Result<(), String> {
        let line = record.line;
        let [_, id, kind_key, rest @ ..] = record.words.as_slice() else {
            return Err(format!(
                "line {line}: an object is written `object ID KIND`, then where it stands"
            ));
        };
        let kind = names
            .kind_id(kind_key)
            .ok_or_else(|| format!("line {line}: there is no kind called {kind_key}"))?;
        let field_of = |key: &str| {
            names
                .field_keyed(kind, key)
                .ok_or_else(|| format!("line {line}: a {kind_key} has no field called {key}"))
        };
        let (mut position, mut created, mut deleted, mut locked) = (None, None, false, false);
        let mut held = Vec::new();
        let mut words = rest.iter();
        while let Some(word) = words.next() {
            match word.as_str() {
                "position" | "created" => {
                    let number = words.next().and_then(|number| number.parse::<i64>().ok());
                    let number = number.ok_or_else(|| format!("line {line}: {word} needs a whole number after it"))?;
                    *(if word == "position" {
                        &mut position
                    } else {
                        &mut created
                    }) = Some(number);
                }
                "deleted" => deleted = true,
                "locked" => locked = true,
                "held" => {
                    let key = words
                        .next()
                        .ok_or_else(|| format!("line {line}: held needs a field's key after it"))?;
                    held.push(&field_of(key)?.id);
                }
                other => return Err(format!("line {line}: an object has nothing called {other}")),
            }
        }
        let (Some(position), Some(created)) = (position, created) else {
            return Err(format!(
                "line {line}: an object needs its place and its age: position N created N"
            ));
        };
        let kept = |error: rusqlite::Error| format!("line {line}: this object cannot be kept: {error}");
        self.conn
            .execute(
                "INSERT INTO object (id, kind_id, position, created, deleted, locked) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, kind, position, created, deleted, locked],
            )
            .map_err(kept)?;
        for field in held {
            self.conn
                .execute(
                    "INSERT INTO held (object_id, field_id) VALUES (?1, ?2)",
                    params![id, field],
                )
                .map_err(kept)?;
        }
        for entry in &record.values {
            let (key, side) = entry.key.split_once(' ').unwrap_or((entry.key.as_str(), ""));
            let side = side.trim();
            if !matches!(side, "" | "ab" | "ba") {
                return Err(format!(
                    "line {}: a field held each way is written {key} ab or {key} ba",
                    entry.line
                ));
            }
            let field =
                field_of(key).map_err(|_| format!("line {}: a {kind_key} has no field called {key}", entry.line))?;
            let value = names
                .read_back(field, &entry.value)
                .map_err(|error| format!("line {}: {error}", entry.line))?;
            self.conn
                .execute(
                    "INSERT INTO value (object_id, field_id, side, value) VALUES (?1, ?2, ?3, ?4)",
                    params![id, field.id, side, to_sql(&value)],
                )
                .map_err(|error| format!("line {}: {} cannot be kept: {error}", entry.line, entry.key))?;
        }
        Ok(())
    }

    /// Every reference the tables declare leads to a row: a text naming a
    /// kind, field or object it does not hold is turned away.
    fn check_references(&self) -> Result<(), String> {
        let broken = self.first("SELECT \"table\", parent FROM pragma_foreign_key_check", [], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        match broken {
            Some((table, parent)) => Err(format!("a {table} in it belongs to a {parent} it does not hold")),
            None => Ok(()),
        }
    }

    /// The columns of `table`, in order, with their defaults.
    fn columns(&self, table: &str) -> Result<Vec<Column>, String> {
        self.rows("SELECT name, dflt_value FROM pragma_table_info(?1)", [table], |row| {
            let default: Option<String> = row.get(1)?;
            Ok(Column {
                name: row.get(0)?,
                default: match default.as_deref() {
                    Some("''") => Some(Cell::Text(String::new())),
                    Some(number) => number.parse().ok().map(Cell::Number),
                    None => None,
                },
            })
        })
    }

    /// Every row a query gives, each read by `read`.
    fn rows<T>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>, String> {
        let mut statement = self.conn.prepare_cached(sql).map_err(failed)?;
        let rows = statement.query_map(params, read).map_err(failed)?;
        rows.collect::<Result<_, _>>().map_err(failed)
    }

    /// Every row a query gives, as its columns' names and values. A NULL
    /// is left out, as the text leaves it out.
    fn rows_of(&self, sql: &str, params: impl Params) -> Result<Vec<Row>, String> {
        let mut statement = self.conn.prepare_cached(sql).map_err(failed)?;
        let names: Vec<String> = statement.column_names().map(String::from).collect();
        let mut rows = statement.query(params).map_err(failed)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next().map_err(failed)? {
            let mut cells = Vec::new();
            for (index, name) in names.iter().enumerate() {
                let cell = match row.get_ref(index).map_err(failed)? {
                    ValueRef::Integer(number) => Cell::Number(number),
                    ValueRef::Text(text) => Cell::Text(String::from_utf8_lossy(text).into_owned()),
                    ValueRef::Null | ValueRef::Real(_) | ValueRef::Blob(_) => continue,
                };
                cells.push((name.clone(), cell));
            }
            found.push(cells);
        }
        Ok(found)
    }
}

/// How many rows of each table a dump has written, to be sure it wrote
/// them all.
#[derive(Default)]
struct Written {
    kind: usize,
    field: usize,
    band: usize,
    choice: usize,
    object: usize,
    value: usize,
    held: usize,
}

/// A record of a table written whole: its id on the first line, and a
/// value for each column that is set and not at its default.
fn write_row(out: &mut Writer, table: &str, row: &Row, columns: &[Column]) -> Result<(), String> {
    match row.iter().find(|(name, _)| name == "id") {
        Some((_, Cell::Text(id))) => out.record(&[table, word(id)?]),
        _ => out.record(&[table]),
    }
    for (name, cell) in row {
        let left_out = name == "id" || (table == "version" && LEFT_OUT.contains(&name.as_str()));
        let default = columns
            .iter()
            .find(|column| &column.name == name)
            .and_then(|column| column.default.as_ref());
        if !left_out && default != Some(cell) {
            out.value(name, cell);
        }
    }
    Ok(())
}

/// The oldest format whose text loads with only what the seed adds: from
/// 4 to 5 a built-in field and empty columns came, and from 5 to 6 only
/// the history, which the text does not hold.
const OLDEST_TEXT: i32 = 4;

/// The first record says which format the text is in.
/// Whether the text can be loaded, and if so whether it is of a format
/// before this one, which needs only what the seed adds.
fn check_format(first: &Record) -> Result<bool, String> {
    let format = match first.words.as_slice() {
        [word, number] if word == "format" => number.parse::<i32>().ok(),
        _ => None,
    };
    match format {
        Some(format) if format == FORMAT => Ok(false),
        Some(format) if (OLDEST_TEXT..FORMAT).contains(&format) => Ok(true),
        Some(format) if format > FORMAT => Err(format!(
            "it was written by a newer storypnt (story format {format}; this one reads {FORMAT}). \
             Update storypnt to load it."
        )),
        Some(format) => Err(format!(
            "it is in story format {format}, and this storypnt reads formats {OLDEST_TEXT} to {FORMAT}"
        )),
        None => Err("it is not a story written out by storypnt dump: it does not begin with its format".to_string()),
    }
}

//! Versions: of a scene's prose, of the whole state, and of the whole book.
//! (D-014, D-029)
//!
//! Nothing here is ever changed or removed once written. Which prose version
//! is current is a value of the scene, so it moves with undo like any other.

use std::collections::BTreeMap;

use rusqlite::params;

use super::Store;
use super::rows::{from_sql, now, to_sql};
use super::schema::NEW_ID;
use crate::model::{Id, Side, Value};

/// One version of a scene's prose, without its text.
#[derive(Clone, Debug, PartialEq)]
pub struct VersionRow {
    pub id: Id,
    pub scene: Id,
    /// Its number within the scene: 1, 2, …
    pub number: i64,
    /// `author`, `model` or `agent`.
    pub writer: String,
    /// Which model or agent, if not the author.
    pub name: String,
    pub made: i64,
    /// The state version current when it was made.
    pub state_version: i64,
    /// Of the brief for the scene when it was made; empty for a version
    /// made before storypnt kept briefs.
    pub fingerprint: String,
    pub based_on: Option<Id>,
    pub words: i64,
    pub tokens_in: i64,
    pub tokens_out: i64,
    /// In millionths of a dollar.
    pub cost: i64,
    /// Who made it, as three things kept apart (convention 13.7): the
    /// model as the endpoint or the caller reported it, the profile in
    /// providers.ini (`caller` for the caller's own model), and the actor
    /// that asked: `author`, an agent such as `mcp:claude-code`, or
    /// `storypnt cli`. Empty where it is not known, as before format 5.
    pub model: String,
    pub profile: String,
    pub actor: String,
}

/// What a new prose version is made of.
pub struct NewVersion<'a> {
    pub scene: &'a Id,
    pub text: &'a str,
    pub writer: &'a str,
    pub name: &'a str,
    pub state_version: i64,
    pub brief: &'a str,
    pub fingerprint: &'a str,
    pub based_on: Option<&'a Id>,
    pub words: i64,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub cost: i64,
    pub model: &'a str,
    pub profile: &'a str,
    pub actor: &'a str,
}

/// A numbered version of the state.
#[derive(Clone, Debug, PartialEq)]
pub struct StateVersionRow {
    pub number: i64,
    pub label: String,
    pub made: i64,
    pub who: String,
    /// The change that was current when it was made.
    pub head: i64,
}

/// Where one thing in the state is kept: an object's presence, a value,
/// or a field held static.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    Object(Id),
    Value(Id, Id, Side),
    Held(Id, Id),
}

/// The whole state at one moment: every slot that is filled, and what it
/// holds. An object present holds 1; a field held static holds 1.
pub type Picture = BTreeMap<Slot, Value>;

/// A numbered version of the whole book.
#[derive(Clone, Debug, PartialEq)]
pub struct DraftRow {
    pub number: i64,
    pub label: String,
    pub made: i64,
    pub state_version: i64,
    pub words: i64,
    pub cost: i64,
}

const VERSION_COLUMNS: &str = "id, scene_id, number, writer, name, made, state_version, fingerprint, \
                               based_on, words, tokens_in, tokens_out, cost, model, profile, actor";

fn read_version(row: &rusqlite::Row<'_>) -> rusqlite::Result<VersionRow> {
    Ok(VersionRow {
        id: Id(row.get(0)?),
        scene: Id(row.get(1)?),
        number: row.get(2)?,
        writer: row.get(3)?,
        name: row.get(4)?,
        made: row.get(5)?,
        state_version: row.get(6)?,
        fingerprint: row.get(7)?,
        based_on: row.get::<_, Option<String>>(8)?.map(Id),
        words: row.get(9)?,
        tokens_in: row.get(10)?,
        tokens_out: row.get(11)?,
        cost: row.get(12)?,
        model: row.get(13)?,
        profile: row.get(14)?,
        actor: row.get(15)?,
    })
}

impl Store {
    // ---- prose ----

    /// Keep a new version of a scene's prose, numbered after its last.
    pub fn insert_version(&self, new: &NewVersion<'_>) -> Result<VersionRow, String> {
        let row = self.first(
            &format!(
                "INSERT INTO version (id, scene_id, number, text, writer, name, made, state_version,
                                      brief, fingerprint, based_on, words, tokens_in, tokens_out, cost,
                                      model, profile, actor)
                 VALUES ({NEW_ID}, ?1,
                         (SELECT COALESCE(MAX(number), 0) + 1 FROM version WHERE scene_id = ?1),
                         ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
                 RETURNING {VERSION_COLUMNS}"
            ),
            params![
                new.scene.as_str(),
                new.text,
                new.writer,
                new.name,
                now(),
                new.state_version,
                new.brief,
                new.fingerprint,
                new.based_on.map(Id::as_str),
                new.words,
                new.tokens_in,
                new.tokens_out,
                new.cost,
                new.model,
                new.profile,
                new.actor,
            ],
            read_version,
        )?;
        row.ok_or_else(|| "the story file did not keep the new version".to_string())
    }

    /// Every version of every scene, without their text, oldest first.
    pub fn versions(&self) -> Result<Vec<VersionRow>, String> {
        self.list(
            &format!("SELECT {VERSION_COLUMNS} FROM version ORDER BY scene_id, number"),
            [],
            read_version,
        )
    }

    pub fn version(&self, id: &Id) -> Result<Option<VersionRow>, String> {
        self.first(
            &format!("SELECT {VERSION_COLUMNS} FROM version WHERE id = ?1"),
            [id.as_str()],
            read_version,
        )
    }

    pub fn version_text(&self, id: &Id) -> Result<Option<String>, String> {
        self.first("SELECT text FROM version WHERE id = ?1", [id.as_str()], |row| {
            row.get(0)
        })
    }

    pub fn version_brief(&self, id: &Id) -> Result<Option<String>, String> {
        self.first("SELECT brief FROM version WHERE id = ?1", [id.as_str()], |row| {
            row.get(0)
        })
    }

    /// The text of every scene's current version, by scene, in one query:
    /// a search through all the prose wants it at once, and asking scene
    /// by scene would cost a query each. (PERF-006)
    pub fn current_texts(&self) -> Result<Vec<(Id, String)>, String> {
        self.list(
            "SELECT version.scene_id, version.text FROM value
             JOIN version ON version.id = value.value AND version.scene_id = value.object_id
             WHERE value.field_id IN (SELECT id FROM field WHERE key = 'current')",
            [],
            |row| Ok((Id(row.get(0)?), row.get(1)?)),
        )
    }

    // ---- the state ----

    /// The state as it stands: every object ever made (present or not, so
    /// going back can bring one back), every value, every held field.
    pub fn picture(&self) -> Result<Picture, String> {
        let mut picture = Picture::new();
        for (object, present) in self.list("SELECT id, deleted = 0 FROM object", [], |row| {
            Ok((Id(row.get(0)?), row.get::<_, bool>(1)?))
        })? {
            if present {
                picture.insert(Slot::Object(object), Value::Number(1));
            }
        }
        for (object, field, side, value) in
            self.list("SELECT object_id, field_id, side, value FROM value", [], |row| {
                Ok((
                    Id(row.get(0)?),
                    Id(row.get(1)?),
                    Side::parse(&row.get::<_, String>(2)?),
                    from_sql(row.get_ref(3)?),
                ))
            })?
        {
            if let Some(value) = value {
                picture.insert(Slot::Value(object, field, side), value);
            }
        }
        for (object, field) in self.list("SELECT object_id, field_id FROM held", [], |row| {
            Ok((Id(row.get(0)?), Id(row.get(1)?)))
        })? {
            picture.insert(Slot::Held(object, field), Value::Number(1));
        }
        Ok(picture)
    }

    pub fn state_versions(&self) -> Result<Vec<StateVersionRow>, String> {
        self.list(
            "SELECT number, label, made, who, head FROM state_version ORDER BY number",
            [],
            |row| {
                Ok(StateVersionRow {
                    number: row.get(0)?,
                    label: row.get(1)?,
                    made: row.get(2)?,
                    who: row.get(3)?,
                    head: row.get(4)?,
                })
            },
        )
    }

    /// The state as version `number` held it, rebuilt from the differences
    /// kept for it and every version before it.
    pub fn state_picture(&self, number: i64) -> Result<Picture, String> {
        let deltas = self.list(
            "SELECT what, object_id, field_id, side, value FROM state_delta
             WHERE number <= ?1 ORDER BY number",
            [number],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    Id(row.get(1)?),
                    Id(row.get(2)?),
                    Side::parse(&row.get::<_, String>(3)?),
                    from_sql(row.get_ref(4)?),
                ))
            },
        )?;
        let mut picture = Picture::new();
        for (what, object, field, side, value) in deltas {
            let slot = match what.as_str() {
                "object" => Slot::Object(object),
                "held" => Slot::Held(object, field),
                _ => Slot::Value(object, field, side),
            };
            match value {
                // An object or held field stored as 0 is absent, the same as
                // a cleared value.
                Some(Value::Number(0)) if !matches!(slot, Slot::Value(..)) => {
                    picture.remove(&slot);
                }
                Some(value) => {
                    picture.insert(slot, value);
                }
                None => {
                    picture.remove(&slot);
                }
            }
        }
        Ok(picture)
    }

    /// Keep a new state version: `picture`, stored as what differs from
    /// `before` (the picture of the version before it). Gives back its number.
    pub fn insert_state_version(
        &self,
        label: &str,
        who: &str,
        head: i64,
        before: &Picture,
        picture: &Picture,
    ) -> Result<i64, String> {
        let number = self
            .first("SELECT COALESCE(MAX(number), 0) + 1 FROM state_version", [], |row| {
                row.get::<_, i64>(0)
            })?
            .unwrap_or(1);
        self.run(
            "INSERT INTO state_version (number, label, made, who, head) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![number, label, now(), who, head],
        )?;
        for (slot, value) in differences(before, picture) {
            let (what, object, field, side) = match &slot {
                Slot::Object(object) => ("object", object, "", Side::Both),
                Slot::Value(object, field, side) => ("value", object, field.as_str(), *side),
                Slot::Held(object, field) => ("held", object, field.as_str(), Side::Both),
            };
            let value = match (&slot, value) {
                (Slot::Value(..), value) => value,
                (_, Some(_)) => Some(Value::Number(1)),
                (_, None) => Some(Value::Number(0)),
            };
            self.run(
                "INSERT INTO state_delta (number, what, object_id, field_id, side, value)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    number,
                    what,
                    object.as_str(),
                    field,
                    side.as_str(),
                    to_sql(value.as_ref())
                ],
            )?;
        }
        Ok(number)
    }

    // ---- the book ----

    pub fn insert_draft(
        &self,
        label: &str,
        state_version: i64,
        words: i64,
        cost: i64,
        scenes: &[(Id, Id)],
    ) -> Result<i64, String> {
        let number = self
            .first("SELECT COALESCE(MAX(number), 0) + 1 FROM draft", [], |row| {
                row.get::<_, i64>(0)
            })?
            .unwrap_or(1);
        self.run(
            "INSERT INTO draft (number, label, made, state_version, words, cost) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![number, label, now(), state_version, words, cost],
        )?;
        for (scene, version) in scenes {
            self.run(
                "INSERT INTO draft_scene (draft, scene_id, version_id) VALUES (?1, ?2, ?3)",
                params![number, scene.as_str(), version.as_str()],
            )?;
        }
        Ok(number)
    }

    /// Take away draft `number` and what it held: for a draft an export
    /// made and then could not write.
    pub fn delete_draft(&self, number: i64) -> Result<(), String> {
        self.run("DELETE FROM draft_scene WHERE draft = ?1", [number])?;
        self.run("DELETE FROM draft WHERE number = ?1", [number])?;
        Ok(())
    }

    pub fn drafts(&self) -> Result<Vec<DraftRow>, String> {
        self.list(
            "SELECT number, label, made, state_version, words, cost FROM draft ORDER BY number",
            [],
            |row| {
                Ok(DraftRow {
                    number: row.get(0)?,
                    label: row.get(1)?,
                    made: row.get(2)?,
                    state_version: row.get(3)?,
                    words: row.get(4)?,
                    cost: row.get(5)?,
                })
            },
        )
    }

    /// The version of each scene a draft held, in the order it was kept:
    /// the book's order, for a draft made since that was so.
    pub fn draft_scenes(&self, number: i64) -> Result<Vec<(Id, Id)>, String> {
        self.list(
            "SELECT scene_id, version_id FROM draft_scene WHERE draft = ?1 ORDER BY rowid",
            [number],
            |row| Ok((Id(row.get(0)?), Id(row.get(1)?))),
        )
    }
}

/// Every slot whose content differs between two pictures, with what the
/// second holds there (`None`: empty in the second).
pub fn differences(before: &Picture, after: &Picture) -> Vec<(Slot, Option<Value>)> {
    let mut found = Vec::new();
    for (slot, value) in after {
        if before.get(slot) != Some(value) {
            found.push((slot.clone(), Some(value.clone())));
        }
    }
    for slot in before.keys() {
        if !after.contains_key(slot) {
            found.push((slot.clone(), None));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn differences_list_what_was_added_changed_and_taken_away() {
        let ada = Id::new("ada");
        let warmth = Id::new("warmth");
        let mut before = Picture::new();
        before.insert(Slot::Object(ada.clone()), Value::Number(1));
        before.insert(Slot::Value(ada.clone(), warmth.clone(), Side::Both), Value::Number(3));
        let mut after = before.clone();
        after.insert(Slot::Value(ada.clone(), warmth.clone(), Side::Both), Value::Number(6));
        after.remove(&Slot::Object(ada.clone()));
        let found = differences(&before, &after);
        assert_eq!(
            found,
            vec![
                (Slot::Object(ada.clone()), None),
                (Slot::Value(ada, warmth, Side::Both), Some(Value::Number(6))),
            ]
        );
        assert!(differences(&after, &after).is_empty());
    }
}

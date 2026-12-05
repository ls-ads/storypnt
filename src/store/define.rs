//! A kind's or a field's definition as one piece of text, for the history.
//!
//! When the author rewrites a definition (a field's label, its range, the
//! words of its bands, its options), the change records the whole definition
//! before and after, in this form. Undo writes the old text back. The form
//! names options by id, so an option renamed is the same option, and objects
//! that hold it follow the new name.
//!
//! One setting per line, its parts separated by tabs:
//!
//! ```text
//! label    courage
//! hint     how far they will go when afraid
//! range    0  10  1
//! band     0  2   hides from it
//! option   <id>   protagonist
//! target   <kind id>
//! each_way 1
//! content  sex
//! ceiling  1
//! ```
//!
//! A kind has only `label` and `plural`. Labels, hints and words never hold
//! a tab or a line break: `tools` turns those into spaces first.

use rusqlite::params;

use super::Store;
use super::schema::NEW_ID;
use crate::model::{Id, Shape};

impl Store {
    /// The definition of a field as it stands, in the form above.
    pub fn field_definition(&self, field: &Id) -> Result<String, String> {
        let (_, found, _) = self.field(field)?.ok_or("that field is not in this story")?;
        let mut lines = vec![format!("label\t{}", found.label), format!("hint\t{}", found.hint)];
        match &found.shape {
            Shape::Dial(dial) => {
                lines.push(format!("range\t{}\t{}\t{}", dial.low, dial.high, dial.step));
                for band in &dial.bands {
                    lines.push(format!("band\t{}\t{}\t{}", band.low, band.high, band.words));
                }
            }
            Shape::Choice(options) => {
                for option in options {
                    lines.push(format!("option\t{}\t{}", option.id, option.label));
                }
            }
            Shape::Ref(Some(target)) | Shape::Refs(Some(target)) => {
                lines.push(format!("target\t{target}"));
            }
            _ => {}
        }
        if found.each_way {
            lines.push("each_way\t1".to_string());
        }
        if let Some(content) = &found.content {
            lines.push(format!("content\t{content}"));
        }
        if found.ceiling {
            lines.push("ceiling\t1".to_string());
        }
        Ok(lines.join("\n"))
    }

    /// Make a field's definition what `text` says, as `field_definition`
    /// writes it. Settings the text leaves out are cleared.
    pub fn apply_field_definition(&self, field: &Id, text: &str) -> Result<(), String> {
        let mut label = None;
        let mut hint = String::new();
        let mut range = None;
        let mut bands = Vec::new();
        let mut options = Vec::new();
        let mut target = None;
        let mut each_way = false;
        let mut content = None;
        let mut ceiling = false;
        for line in text.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.as_slice() {
                ["label", value] => label = Some(value.to_string()),
                ["hint", value] => hint = value.to_string(),
                ["range", low, high, step] => range = Some((number(low)?, number(high)?, number(step)?)),
                ["band", low, high, words] => bands.push((number(low)?, number(high)?, words.to_string())),
                ["option", id, label] => options.push((id.to_string(), label.to_string())),
                ["target", kind] => target = Some(kind.to_string()),
                ["each_way", "1"] => each_way = true,
                ["content", key] => content = Some(key.to_string()),
                ["ceiling", "1"] => ceiling = true,
                [""] => {}
                _ => {
                    return Err(format!(
                        "a field definition in the history has a line it cannot read: {line}"
                    ));
                }
            }
        }
        let label = label.ok_or("a field definition in the history has no label")?;

        self.run(
            "UPDATE field SET label = ?2, hint = ?3, target = ?4, each_way = ?5, content = ?6, ceiling = ?7
             WHERE id = ?1",
            params![field.as_str(), label, hint, target, each_way, content, ceiling],
        )?;
        if let Some((low, high, step)) = range {
            self.run(
                "UPDATE field SET low = ?2, high = ?3, step = ?4 WHERE id = ?1 AND type = 'dial'",
                params![field.as_str(), low, high, step],
            )?;
            self.run("DELETE FROM band WHERE field_id = ?1", [field.as_str()])?;
            for (low, high, words) in bands {
                self.run(
                    "INSERT INTO band (field_id, low, high, words) VALUES (?1, ?2, ?3, ?4)",
                    params![field.as_str(), low, high, words],
                )?;
            }
        }
        let is_choice = self
            .first(
                "SELECT type = 'choice' FROM field WHERE id = ?1",
                [field.as_str()],
                |row| row.get::<_, bool>(0),
            )?
            .unwrap_or(false);
        if is_choice {
            // Every option not listed is taken away; every one listed is
            // offered, in the order given, under the label given.
            self.run("UPDATE choice SET deleted = 1 WHERE field_id = ?1", [field.as_str()])?;
            for (position, (id, label)) in options.iter().enumerate() {
                self.run(
                    "INSERT INTO choice (id, field_id, label, position, deleted) VALUES (?1, ?2, ?3, ?4, 0)
                     ON CONFLICT (id) DO UPDATE SET label = excluded.label, position = excluded.position, deleted = 0",
                    params![id, field.as_str(), label, position as i64],
                )?;
            }
        }
        Ok(())
    }

    /// A new id for an option a definition is about to add.
    pub fn new_choice_id(&self) -> Result<Id, String> {
        let id = self.first(&format!("SELECT {NEW_ID}"), [], |row| row.get::<_, String>(0))?;
        id.map(Id)
            .ok_or_else(|| "the story file could not make an id".to_string())
    }

    /// The definition of a kind: its two names.
    pub fn kind_definition(&self, kind: &Id) -> Result<String, String> {
        let (found, _) = self.kind(kind)?.ok_or("that kind is not in this story")?;
        Ok(format!("label\t{}\nplural\t{}", found.label, found.plural))
    }

    pub fn apply_kind_definition(&self, kind: &Id, text: &str) -> Result<(), String> {
        let mut label = None;
        let mut plural = None;
        for line in text.lines() {
            match line.split('\t').collect::<Vec<_>>().as_slice() {
                ["label", value] => label = Some(value.to_string()),
                ["plural", value] => plural = Some(value.to_string()),
                [""] => {}
                _ => {
                    return Err(format!(
                        "a kind definition in the history has a line it cannot read: {line}"
                    ));
                }
            }
        }
        let (Some(label), Some(plural)) = (label, plural) else {
            return Err("a kind definition in the history is missing a name".to_string());
        };
        self.run(
            "UPDATE kind SET label = ?2, plural = ?3 WHERE id = ?1",
            params![kind.as_str(), label, plural],
        )?;
        Ok(())
    }
}

fn number(text: &str) -> Result<i64, String> {
    text.parse()
        .map_err(|_| format!("a definition in the history holds {text} where a number belongs"))
}

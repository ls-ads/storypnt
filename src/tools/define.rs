//! Kinds and fields of the author's own, and rewriting a definition.
//! (WORLD-003)
//!
//! A field's definition (its label, hint, range, the words of its bands,
//! its options) is edited as a short text in the author's own editor, then
//! read back. The history keeps the whole definition before and after, so
//! undo puts back exactly what was there.

use crate::model::{Field, Id, SHAPE_WORDS, Shape};
use crate::store::{CONTENT, What};
use crate::values::one_line;
use crate::world::World;

use super::Story;

/// What a definition describes.
#[derive(Clone, Debug, PartialEq)]
pub enum DefinitionTarget {
    Kind(Id),
    Field(Id),
}

/// A key the program can use, made from a label: `Magic system` → `magic_system`.
fn key_from(label: &str) -> String {
    let mut key = String::new();
    for c in label.trim().to_lowercase().chars() {
        if c.is_alphanumeric() {
            key.push(c);
        } else if !key.ends_with('_') && !key.is_empty() {
            key.push('_');
        }
    }
    let key = key.trim_end_matches('_').to_string();
    if key.is_empty() { "field".to_string() } else { key }
}

/// The plural of a label, by the commonest English rules. The author can
/// change it in the kind's definition.
fn plural_of(label: &str) -> String {
    let mut chars = label.chars();
    let capital: String = match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    };
    let lower = capital.to_lowercase();
    if lower.ends_with('s') || lower.ends_with('x') || lower.ends_with("ch") || lower.ends_with("sh") {
        format!("{capital}es")
    } else if lower.ends_with('y') && !lower.ends_with("ay") && !lower.ends_with("ey") && !lower.ends_with("oy") {
        format!("{}ies", &capital[..capital.len() - 1])
    } else {
        format!("{capital}s")
    }
}

/// Built-in fields storypnt itself relies on, which cannot be taken away.
fn needed(kind_key: &str, field: &Field) -> bool {
    field.is_name
        || field.hidden
        || matches!(
            (kind_key, field.key.as_str()),
            ("character" | "relationship", "over_time")
                | ("relationship", "a" | "b")
                | ("event", "chapter" | "shown" | "magnitude" | "tension")
                | ("impact", _)
                | ("knowledge", _)
                | ("content_note", _)
                | ("chapter", "part")
                | ("scene", "tells")
                | ("fact", "truth")
        )
}

/// The built-in choices whose options storypnt acts on by their words
/// (`dynamic`, `on the page`, `believes it wrongly`, …). Their options
/// cannot be renamed or taken away, though more can be added.
fn read_by_its_words(kind_key: &str, field_key: &str) -> bool {
    matches!(
        (kind_key, field_key),
        ("character" | "relationship", "over_time")
            | ("event", "shown" | "scope")
            | ("impact", "direction")
            | ("knowledge", "how")
            | ("fact", "truth")
            | ("story", "pov")
            | ("technique", "sort")
            | ("content_note", "shown")
    )
}

impl Story {
    /// Add a kind of the author's own, with a field to name its objects.
    pub fn add_kind(&mut self, label: &str) -> Result<Id, String> {
        let label = one_line(label);
        if label.is_empty() {
            return Err("a kind needs a name".to_string());
        }
        self.change(|recorder, world| {
            if world.kinds().iter().any(|kind| kind.label.eq_ignore_ascii_case(&label)) {
                return Err(format!("there is already a kind called {label}"));
            }
            let store = recorder.store();
            let base = key_from(&label);
            let mut key = base.clone();
            let mut n = 2;
            while store.kind_key_taken(&key)? {
                key = format!("{base}_{n}");
                n += 1;
            }
            let (kind, _) = store.insert_kind(&key, &label, &plural_of(&label))?;
            recorder.shown(What::Kind, &kind, true)?;
            Ok((kind, format!("add kind {label}")))
        })
    }

    /// Take away a kind of the author's own. Its objects go with it, and
    /// undo brings all of them back.
    pub fn remove_kind(&mut self, kind: &Id) -> Result<(), String> {
        self.change(|recorder, world| {
            let found = world.kind(kind).ok_or("that kind is not in this story")?;
            if found.built_in {
                return Err(format!("{} is built in and stays", found.plural));
            }
            recorder.shown(What::Kind, kind, false)?;
            Ok(((), format!("remove kind {}", found.label)))
        })
    }

    /// Add a field of the author's own to a kind, of the type named by
    /// `shape` (`line`, `dial`, …). A dial starts at 0 to 10.
    pub fn add_field(&mut self, kind: &Id, label: &str, shape: &str) -> Result<Id, String> {
        let label = one_line(label);
        if label.is_empty() {
            return Err("a field needs a name".to_string());
        }
        if !SHAPE_WORDS.contains(&shape) {
            return Err(format!("a field is one of: {}", SHAPE_WORDS.join(", ")));
        }
        self.change(|recorder, world| {
            let found = world.kind(kind).ok_or("that kind is not in this story")?;
            if world
                .fields(kind)
                .iter()
                .any(|field| field.label.eq_ignore_ascii_case(&label))
            {
                return Err(format!("a {} already has a field called {label}", found.label));
            }
            let store = recorder.store();
            let base = key_from(&label);
            let mut key = base.clone();
            let mut n = 2;
            while store.field_key_taken(kind, &key)? {
                key = format!("{base}_{n}");
                n += 1;
            }
            let field = store.insert_field(kind, &key, &label, "", shape, false)?;
            recorder.shown(What::Field, &field, true)?;
            Ok((field, format!("add field {label} to {}", found.label)))
        })
    }

    /// Take away a field. Objects keep what they held for it, so undo
    /// brings the field back with every value.
    pub fn remove_field(&mut self, field: &Id) -> Result<(), String> {
        self.change(|recorder, world| {
            let found = world.field(field).ok_or("that field is not in this story")?;
            let kind = world
                .field_owner(field)
                .and_then(|kind| world.kind(kind))
                .ok_or("that field belongs to no kind")?;
            // Everything of a kind is listed by its name, the author's own
            // kinds as much as storypnt's.
            if found.is_name {
                return Err(format!("a {}'s {} names it, so it stays", kind.label, found.label));
            }
            if found.built_in && kind.built_in && needed(&kind.key, found) {
                return Err(format!(
                    "storypnt needs the {} of a {}, so it stays",
                    found.label, kind.label
                ));
            }
            recorder.shown(What::Field, field, false)?;
            Ok(((), format!("remove field {} from {}", found.label, kind.label)))
        })
    }

    /// A definition as the author edits it: one setting a line, with notes
    /// saying what each takes.
    pub fn definition_text(&mut self, target: &DefinitionTarget) -> Result<String, String> {
        let world = self.world()?;
        match target {
            DefinitionTarget::Kind(kind) => {
                let found = world.kind(kind).ok_or("that kind is not in this story")?;
                Ok(format!(
                    "# The {} kind. Change what follows, save and quit; lines\n\
                     # that start with # are left out.\n\
                     label: {}\n\
                     plural: {}\n",
                    found.label, found.label, found.plural
                ))
            }
            DefinitionTarget::Field(field) => {
                let found = world.field(field).ok_or("that field is not in this story")?;
                Ok(field_text(&world, found))
            }
        }
    }

    /// Rewrite a definition from text the author edited. Gives back whether
    /// anything changed.
    pub fn define(&mut self, target: &DefinitionTarget, text: &str) -> Result<bool, String> {
        let settings = read_settings(text)?;
        self.change(|recorder, world| match target {
            DefinitionTarget::Kind(kind) => {
                let found = world.kind(kind).ok_or("that kind is not in this story")?;
                let label = settings.one("label")?.unwrap_or_else(|| found.label.clone());
                let plural = settings.one("plural")?.unwrap_or_else(|| found.plural.clone());
                if label.is_empty() || plural.is_empty() {
                    return Err("a kind needs a name, and a name for many of them".to_string());
                }
                let changed = recorder.define_kind(kind, &format!("label\t{label}\nplural\t{plural}"))?;
                Ok((changed, format!("define {label}")))
            }
            DefinitionTarget::Field(field) => {
                let found = world.field(field).ok_or("that field is not in this story")?;
                let kind = world.field_owner(field).ok_or("that field belongs to no kind")?.clone();
                let canonical = canonical_field(world, recorder.store(), found, &kind, &settings)?;
                let changed = recorder.define_field(&kind, field, &canonical)?;
                Ok((changed, format!("define {}", found.label)))
            }
        })
    }
}

/// A field's definition as the author edits it.
fn field_text(world: &World, field: &Field) -> String {
    let mut text = format!(
        "# The field \"{}\". Change what follows, save and quit; lines that\n\
         # start with # are left out. Its type, {}, stays as it is.\n\
         label: {}\n\
         hint: {}\n",
        field.label,
        field.shape.word(),
        field.label,
        field.hint
    );
    match &field.shape {
        Shape::Dial(dial) => {
            text.push_str(&format!(
                "# The range, and the words for each stretch of it, low to high.\n\
                 range: {} to {}\n\
                 step: {}\n\
                 bands:\n",
                dial.low, dial.high, dial.step
            ));
            for band in &dial.bands {
                text.push_str(&format!("  {} to {}: {}\n", band.low, band.high, band.words));
            }
            let names: Vec<&str> = CONTENT.iter().map(|(key, ..)| *key).collect();
            text.push_str(&format!(
                "# A content level, if it is one: {}, or a word of your own.\n\
                 content: {}\n\
                 # On the story, a part or a chapter, yes makes it that content's\n\
                 # ceiling: the most anything under it may reach.\n\
                 ceiling: {}\n",
                names.join(", "),
                field.content.as_deref().unwrap_or(""),
                if field.ceiling { "yes" } else { "no" }
            ));
        }
        Shape::Choice(options) => {
            text.push_str("# One option a line, in order. Renaming one renames it everywhere.\noptions:\n");
            for option in options {
                text.push_str(&format!("  - {}\n", option.label));
            }
        }
        Shape::Ref(target) | Shape::Refs(target) => {
            let named = target
                .as_ref()
                .and_then(|kind| world.kind(kind))
                .map_or("anything", |kind| kind.label.as_str());
            text.push_str(&format!("# The kind it points at, or anything.\npoints at: {named}\n"));
        }
        _ => {}
    }
    text
}

/// The settings read from a definition: `key: value` lines, and lists
/// under `bands:` and `options:`.
struct Settings {
    lines: Vec<(String, String)>,
    bands: Option<Vec<String>>,
    options: Option<Vec<String>>,
}

impl Settings {
    fn one(&self, key: &str) -> Result<Option<String>, String> {
        let found: Vec<&String> = self.lines.iter().filter(|(k, _)| k == key).map(|(_, v)| v).collect();
        match found.as_slice() {
            [] => Ok(None),
            [one] => Ok(Some(one.to_string())),
            _ => Err(format!("{key} is given more than once")),
        }
    }
}

fn read_settings(text: &str) -> Result<Settings, String> {
    let mut settings = Settings {
        lines: Vec::new(),
        bands: None,
        options: None,
    };
    let mut list: Option<&str> = None;
    for raw in text.lines() {
        let line = raw.trim_end();
        if line.trim_start().starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let indented = line.starts_with([' ', '\t']);
        if indented {
            let item = line.trim();
            match list {
                Some("bands") => settings.bands.get_or_insert_with(Vec::new).push(one_line(item)),
                // A tab inside one would break the form the history keeps
                // definitions in, where it parts one setting from the next.
                Some("options") => settings
                    .options
                    .get_or_insert_with(Vec::new)
                    .push(one_line(item.trim_start_matches('-').trim())),
                _ => return Err(format!("this line belongs to no list: {}", line.trim())),
            }
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            return Err(format!("a setting is written \"name: value\": {line}"));
        };
        let key = key.trim().to_lowercase();
        let value = one_line(value);
        match key.as_str() {
            "bands" => {
                list = Some("bands");
                settings.bands.get_or_insert_with(Vec::new);
            }
            "options" => {
                list = Some("options");
                settings.options.get_or_insert_with(Vec::new);
            }
            _ => {
                list = None;
                settings.lines.push((key, value));
            }
        }
    }
    Ok(settings)
}

fn number(text: &str, what: &str) -> Result<i64, String> {
    crate::values::whole_number(text).ok_or_else(|| format!("{what} takes a whole number, not {text}"))
}

/// The definition in the form the history keeps (`store::define`), from
/// what the author wrote, checked.
fn canonical_field(
    world: &World,
    store: &crate::store::Store,
    field: &Field,
    kind: &Id,
    settings: &Settings,
) -> Result<String, String> {
    let label = settings.one("label")?.unwrap_or_else(|| field.label.clone());
    if label.is_empty() {
        return Err("a field needs a name".to_string());
    }
    if world
        .fields(kind)
        .iter()
        .any(|other| other.id != field.id && other.label.eq_ignore_ascii_case(&label))
    {
        return Err(format!("there is already a field called {label}"));
    }
    let hint = settings.one("hint")?.unwrap_or_else(|| field.hint.clone());
    let mut lines = vec![format!("label\t{label}"), format!("hint\t{hint}")];
    match &field.shape {
        Shape::Dial(dial) => {
            let (low, high) = match settings.one("range")? {
                Some(range) => {
                    let (low, high) = range.split_once(" to ").ok_or("a range is written \"0 to 10\"")?;
                    (number(low, "a range")?, number(high, "a range")?)
                }
                None => (dial.low, dial.high),
            };
            let step = match settings.one("step")? {
                Some(step) => number(&step, "a step")?,
                None => dial.step,
            };
            if low >= high || step <= 0 {
                return Err("a range goes from a lower number to a higher one, in steps above 0".to_string());
            }
            lines.push(format!("range\t{low}\t{high}\t{step}"));
            let mut next = low;
            for band in settings.bands.clone().unwrap_or_default() {
                let (span, words) = band
                    .split_once(':')
                    .ok_or_else(|| format!("a band is written \"0 to 2: words\": {band}"))?;
                let (from, to) = span
                    .split_once(" to ")
                    .ok_or_else(|| format!("a band is written \"0 to 2: words\": {band}"))?;
                let (from, to) = (number(from, "a band")?, number(to, "a band")?);
                let words = words.trim();
                if from > to || from < low || to > high || words.is_empty() {
                    return Err(format!("that band does not fit the range: {band}"));
                }
                if from < next {
                    return Err(format!("bands go from low to high without overlapping: {band}"));
                }
                next = to + 1;
                lines.push(format!("band\t{from}\t{to}\t{words}"));
            }
            let content = settings
                .one("content")?
                .map(|content| content.to_lowercase())
                .filter(|content| !content.is_empty());
            let ceiling = match settings.one("ceiling")?.map(|said| said.to_lowercase()).as_deref() {
                None => field.ceiling,
                Some("yes") => true,
                Some("no" | "") => false,
                Some(other) => return Err(format!("ceiling is yes or no, not {other}")),
            };
            // A ceiling is read only where something sits under it, and only
            // for the content it caps. (D-035)
            if ceiling {
                if content.is_none() {
                    return Err("a ceiling caps a content level: say which, after content:".to_string());
                }
                let on = world.kind(kind).map_or("", |kind| kind.key.as_str());
                if !["story", "part", "chapter"].contains(&on) {
                    return Err("a ceiling sits on the story, a part or a chapter".to_string());
                }
            }
            if let Some(content) = content {
                lines.push(format!("content\t{content}"));
            }
            if ceiling {
                lines.push("ceiling\t1".to_string());
            }
        }
        Shape::Choice(options) => {
            let wanted = settings.options.clone().unwrap_or_default();
            if wanted.iter().any(String::is_empty) {
                return Err("an option needs words".to_string());
            }
            let kind_key = world.kind(kind).map_or("", |kind| kind.key.as_str());
            if field.built_in && read_by_its_words(kind_key, &field.key) {
                let kept = options.iter().all(|option| wanted.contains(&option.label));
                if !kept {
                    let labels: Vec<&str> = options.iter().map(|option| option.label.as_str()).collect();
                    return Err(format!(
                        "storypnt reads the options of {} by their words, so they stay: {}. Others may be added",
                        field.label,
                        labels.join(", ")
                    ));
                }
            }
            // Options are matched by label; those left over on both sides
            // are paired in order, as renames.
            let mut ids: Vec<Option<Id>> = wanted
                .iter()
                .map(|label| {
                    options
                        .iter()
                        .find(|option| option.label.eq_ignore_ascii_case(label))
                        .map(|option| option.id.clone())
                })
                .collect();
            let unclaimed: Vec<Id> = options
                .iter()
                .filter(|option| !ids.iter().flatten().any(|id| *id == option.id))
                .map(|option| option.id.clone())
                .collect();
            let mut unclaimed = unclaimed.into_iter();
            for id in ids.iter_mut().filter(|id| id.is_none()) {
                *id = Some(match unclaimed.next() {
                    Some(old) => old,
                    None => store.new_choice_id()?,
                });
            }
            for (id, label) in ids.into_iter().zip(&wanted) {
                let id = id.ok_or("an option was left without an id")?;
                lines.push(format!("option\t{id}\t{label}"));
            }
        }
        Shape::Ref(_) | Shape::Refs(_) => {
            let named = settings.one("points at")?.unwrap_or_default();
            if !named.is_empty() && !named.eq_ignore_ascii_case("anything") {
                let target = world
                    .kinds()
                    .iter()
                    .find(|kind| kind.label.eq_ignore_ascii_case(&named) || kind.plural.eq_ignore_ascii_case(&named))
                    .ok_or_else(|| format!("there is no kind called {named}"))?;
                lines.push(format!("target\t{}", target.id));
            }
        }
        _ => {}
    }
    if field.each_way {
        lines.push("each_way\t1".to_string());
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_plurals_are_made_from_labels() {
        assert_eq!(key_from("Magic system"), "magic_system");
        assert_eq!(key_from("  ship's crew! "), "ship_s_crew");
        assert_eq!(key_from("!!"), "field");
        assert_eq!(plural_of("ship"), "Ships");
        assert_eq!(plural_of("faction"), "Factions");
        assert_eq!(plural_of("box"), "Boxes");
        assert_eq!(plural_of("city"), "Cities");
        assert_eq!(plural_of("day"), "Days");
    }

    #[test]
    fn a_definition_is_read_line_by_line_with_its_lists() {
        let settings = read_settings(
            "# a note\nlabel: courage\nhint: how brave\nbands:\n  0 to 4: timid\n  5 to 10: bold\noptions:\n  - one\n  -  two \n",
        )
        .unwrap();
        assert_eq!(settings.one("label").unwrap().as_deref(), Some("courage"));
        assert_eq!(settings.bands.unwrap(), vec!["0 to 4: timid", "5 to 10: bold"]);
        assert_eq!(settings.options.unwrap(), vec!["one", "two"]);
        assert!(read_settings("  stray").is_err());
        assert!(read_settings("no colon").is_err());
    }
}

//! Content levels and their ceilings (D-035, SAFE-011): for each kind of
//! content, the most the prose may show, wherever in the book it is set.
//!
//! A level says how far one thing goes; a ceiling, set on the story, a part
//! or a chapter, is the most anything under it may reach. A level above its
//! ceiling is held down to it, and the screen says which ceiling holds it.
//! Every story has four content dials (`sex`, `violence`, `language` and
//! `politics`), and any dial of the author's own can be marked as content
//! too: a field says which content dial it is a level or a ceiling of, so
//! both are found the same way. Pure: everything is read off a `World`.

use crate::model::{Field, Id, Side};
use crate::world::World;

/// The content levels a kind holds, in sheet order: each field's key, and
/// the content dial it is a level of.
pub fn levels_of(world: &World, kind: &Id) -> Vec<(String, String)> {
    world
        .fields(kind)
        .iter()
        .filter(|field| !field.ceiling)
        .filter_map(|field| Some((field.key.clone(), field.content.clone()?)))
        .collect()
}

/// The ceiling over `object` for the content dial `content`: the lowest set
/// on the story, the part and the chapter it is in, with words naming
/// which one sets it. `None` when no ceiling is set.
pub fn ceiling(world: &World, object: &Id, content: &str) -> Option<(i64, String)> {
    containers(world, object)
        .into_iter()
        .filter_map(|(container, words)| dial(world, &container, content, true).map(|value| (value, words)))
        .min_by_key(|(value, _)| *value)
}

/// How far `object` goes on the content dial `content`: its own level, held
/// down to its ceiling. `None` when it has no level set.
pub fn level(world: &World, object: &Id, content: &str) -> Option<i64> {
    let own = dial(world, object, content, false)?;
    Some(match ceiling(world, object, content) {
        Some((ceiling, _)) => own.min(ceiling),
        None => own,
    })
}

/// What `object` holds for its own level of `content`, before any ceiling,
/// with the field it is held in, whose dial has words for every level.
pub fn own(world: &World, object: &Id, content: &str) -> Option<(i64, Field)> {
    let found = world.object(object)?;
    let field = world
        .fields(&found.kind)
        .iter()
        .find(|field| !field.ceiling && field.content.as_deref() == Some(content))?;
    Some((found.value(&field.id, Side::Both)?.number()?, field.clone()))
}

/// What `object` holds for its level of `content`, or for its ceiling.
fn dial(world: &World, object: &Id, content: &str, ceiling: bool) -> Option<i64> {
    let found = world.object(object)?;
    let field = world
        .fields(&found.kind)
        .iter()
        .find(|field| field.ceiling == ceiling && field.content.as_deref() == Some(content))?;
    found.value(&field.id, Side::Both)?.number()
}

/// What holds `object`: the story, the part and the chapter it sits in,
/// each with the words that name it ("the story", "chapter 3 The Letter").
fn containers(world: &World, object: &Id) -> Vec<(Id, String)> {
    let mut found = Vec::new();
    if let Some(story) = world.story() {
        found.push((story.id.clone(), "the story".to_string()));
    }
    let key = world.kind_of(object).map_or("", |kind| kind.key.as_str());
    let chapter = match key {
        "chapter" => Some(object.clone()),
        "event" => world.reference(object, "chapter"),
        // Where the book puts the scene: with the first of its events told.
        "scene" => crate::plot::first_told(world, &world.references(object, "tells"))
            .and_then(|event| world.reference(&event, "chapter")),
        _ => None,
    };
    let part = match key {
        "part" => Some(object.clone()),
        _ => chapter.as_ref().and_then(|chapter| world.reference(chapter, "part")),
    };
    if let Some(part) = part {
        found.push((part.clone(), format!("part {}", world.name(&part))));
    }
    if let Some(chapter) = chapter {
        found.push((chapter.clone(), format!("chapter {}", world.name(&chapter))));
    }
    found
}

// ---- adults, for SAFE-011 ----

/// How old someone must be recorded as, at least, before a brief may let a
/// scene they are in go past kissing. Fixed here, not in the story file, so
/// no setting and no agent can move it.
pub const ADULT_AGE: f64 = 18.0;

/// Whether a person's age and `adult` flag record them as an adult. An age
/// that gives a number decides on its own: every number in it must be at
/// least `ADULT_AGE`, so "15" with the flag set is not an adult, nor are
/// "17 or 18" and "12,5". The flag counts only where the age gives no
/// number: someone ageless, or with no age written.
pub fn recorded_adult(age: Option<&str>, flagged: bool) -> bool {
    let numbers = age.map(numbers_in).unwrap_or_default();
    if numbers.is_empty() {
        flagged
    } else {
        numbers.iter().all(|number| *number >= ADULT_AGE)
    }
}

/// Words that put an age under 18 without a number.
const YOUNG: &[&str] = &[
    "child",
    "teen",
    "teens",
    "teenage",
    "teenager",
    "adolescent",
    "minor",
    "underage",
];

const ONES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];

const TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

/// The same tens as decades: "late forties".
const DECADES: [&str; 8] = [
    "twenties",
    "thirties",
    "forties",
    "fifties",
    "sixties",
    "seventies",
    "eighties",
    "nineties",
];

/// The numbers an age gives, as it is written: in figures, where a comma
/// may be the decimal mark ("12,5" is twelve and a half, and "1,000" reads
/// as 1, which errs young); or in English words up to the nineties
/// ("sixteen", "twenty-one", "late forties"), with a hundred or more read
/// as 100 and the words in `YOUNG` as 13.
fn numbers_in(text: &str) -> Vec<f64> {
    let mut found = Vec::new();
    let mut figure = String::new();
    for c in text.chars().chain([' ']) {
        if c.is_ascii_digit() {
            figure.push(c);
        } else if matches!(c, '.' | ',') && !figure.is_empty() && !figure.contains('.') {
            figure.push('.');
        } else if !figure.is_empty() {
            found.extend(figure.trim_end_matches('.').parse::<f64>().ok());
            figure.clear();
        }
    }
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty())
        .collect();
    if words
        .iter()
        .any(|word| matches!(*word, "hundred" | "thousand" | "million"))
    {
        found.push(100.0);
        return found;
    }
    // A tens word waits for the word after it: "twenty" then "one" is 21.
    let mut tens: Option<usize> = None;
    for word in words {
        if let Some(n) = TENS.iter().position(|tens| *tens == word) {
            found.extend(tens.replace(20 + 10 * n).map(|t| t as f64));
        } else if let Some(n) = ONES.iter().position(|one| *one == word) {
            match tens.take() {
                Some(t) if n < 10 => found.push((t + n) as f64),
                Some(t) => found.extend([t as f64, n as f64]),
                None => found.push(n as f64),
            }
        } else {
            found.extend(tens.take().map(|t| t as f64));
            if let Some(n) = DECADES.iter().position(|decade| *decade == word) {
                found.push((20 + 10 * n) as f64);
            } else if YOUNG.contains(&word) {
                found.push(13.0);
            }
        }
    }
    found.extend(tens.map(|t| t as f64));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_age_reads_in_figures_or_in_words() {
        assert_eq!(numbers_in("34"), [34.0]);
        assert_eq!(numbers_in("12,5"), [12.5]);
        assert_eq!(numbers_in("She is 12."), [12.0]);
        assert_eq!(numbers_in("17 or 18"), [17.0, 18.0]);
        assert_eq!(numbers_in("40s"), [40.0]);
        assert_eq!(numbers_in("sixteen"), [16.0]);
        assert_eq!(numbers_in("twenty-one"), [21.0]);
        assert_eq!(numbers_in("Forty"), [40.0]);
        assert_eq!(numbers_in("late forties"), [40.0]);
        assert_eq!(numbers_in("a hundred and two"), [100.0]);
        assert_eq!(numbers_in("in her early teens"), [13.0]);
        assert!(numbers_in("ageless").is_empty());
        assert!(numbers_in("").is_empty());
    }

    #[test]
    fn an_age_with_a_number_outweighs_the_adult_flag() {
        assert!(recorded_adult(Some("34"), false));
        assert!(recorded_adult(Some("late forties"), false));
        assert!(!recorded_adult(Some("15"), true));
        assert!(!recorded_adult(Some("12,5"), true));
        assert!(!recorded_adult(Some("17 or 18"), true));
        assert!(!recorded_adult(Some("fifteen"), true));
        assert!(!recorded_adult(Some("a teenager"), true));
        assert!(recorded_adult(Some("ageless"), true));
        assert!(!recorded_adult(Some("ageless"), false));
        assert!(recorded_adult(None, true));
        assert!(!recorded_adult(None, false));
    }
}

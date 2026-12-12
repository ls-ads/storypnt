//! Checks of a scene's draft against the story: a name found nowhere in
//! the story, the length against its target, how long its sentences and
//! paragraphs run against theirs, a phrase the story bans, and strong
//! language beyond the scene's level. (CHECK-011, TEXT-010, CHECK-008)
//!
//! The names and the strong language are read as English: a story whose
//! spelling names another language is not checked for them. Pure.

use std::borrow::Cow;
use std::collections::HashSet;

use super::accents::composed;
use super::measure::{measure, median};
use super::words::{NOT_NAMES, strong};
use super::{Check, Finding};
use super::{markup, telling};
use crate::compile::{Book, Spread};
use crate::model::Id;
use crate::prose::{self, Block, is_accent};
use crate::world::{World, thousands};

/// How far a scene may run from its word target, in percent either way,
/// before it is a finding.
pub const LENGTH_TOLERANCE: i64 = 20;

/// Fewer sentences or paragraphs of narration than these say too little
/// about how they run to be held to a target.
const FEWEST_SENTENCES: usize = 10;
const FEWEST_PARAGRAPHS: usize = 4;

/// How many words of the text either side of a name are quoted with it.
const AROUND: usize = 3;

/// The checks of drafts, with what they need from the story read once.
///
/// Words are compared with their apostrophes folded to the straight one,
/// so `O'Brien` in the story is `O’Brien` in a draft, as a model or a
/// smart editor writes it.
pub struct Drafts<'b, 'a> {
    book: &'b Book<'a>,
    /// Every word of every name and every text the story holds, lower case:
    /// a name the author has written anywhere is one the story has.
    known: HashSet<String>,
    /// The words of the names of things in the story, lower case: `Dick`
    /// written with a capital is someone's name, not strong language.
    names: HashSet<String>,
    /// The phrases the story bans, lower case.
    banned: Vec<String>,
    english: bool,
}

impl<'b, 'a> Drafts<'b, 'a> {
    pub fn new(book: &'b Book<'a>) -> Drafts<'b, 'a> {
        let world = book.world();
        let mut known = HashSet::new();
        let mut names = HashSet::new();
        for object in world.all() {
            names.extend(name_words(world.name(&object.id)));
            for (_, _, value) in object.each_value() {
                if let Some(text) = value.text() {
                    known.extend(name_words(text));
                }
            }
        }
        known.extend(names.iter().cloned());
        let story = world.story().map(|story| story.id.clone());
        let banned = story
            .as_ref()
            .and_then(|story| world.text(story, "banned"))
            .map(|text| {
                text.split(',')
                    .map(|phrase| folded(&phrase.trim().to_lowercase()))
                    .filter(|phrase| !phrase.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        // Read as the exports read it, so a spelling of `en-GB` is English
        // here too, as it is on the ebook.
        let english = crate::language::is_english(story.as_ref().and_then(|story| world.text(story, "spelling")));
        Drafts {
            book,
            known,
            names,
            banned,
            english,
        }
    }

    /// Every finding about the draft `text` of the scene at `at`.
    pub fn check(&self, at: usize, text: &str) -> Vec<Finding> {
        let world = self.book.world();
        let Some(slot) = self.book.scenes().get(at) else {
            return Vec::new();
        };
        let scene: Vec<Id> = slot.id().cloned().into_iter().collect();
        let with_italics = pieces_with_italics(text);
        let pieces: Vec<String> = with_italics.iter().map(|(piece, _)| piece.clone()).collect();
        let mut found = Vec::new();
        let finding = |check: Check, about: Vec<Id>, text: String, place: Option<String>| Finding {
            check,
            scene: Some(at),
            about: scene.iter().cloned().chain(about).collect(),
            text,
            place,
        };
        if self.english {
            for (name, times, context) in self.unknown_names(&with_italics) {
                let mut text = match times {
                    1 => format!("\"{name}\" is not a name the story has: \"…{context}…\"."),
                    n => {
                        format!("\"{name}\" is not a name the story has, and comes {n} times; first: \"…{context}…\".")
                    }
                };
                if let Some(whole) = self.longer_name(&name) {
                    text.push_str(&format!(" If it is {whole}, add it to {whole}'s aliases."));
                }
                found.push(finding(Check::Name, Vec::new(), text, Some(context)));
            }
        }
        let measured = measure(text);
        if let Some(target) = self.book.target(at).filter(|target| target.words > 0) {
            // Wide enough for any target a number field holds.
            let off = (i128::from(measured.words) - i128::from(target.words)) * 100 / i128::from(target.words);
            if off.abs() > i128::from(LENGTH_TOLERANCE) {
                let side = if off < 0 { "short" } else { "long" };
                found.push(finding(
                    Check::Length,
                    Vec::new(),
                    format!(
                        "{} words, against a target of about {}: {}% {side}.",
                        thousands(measured.words),
                        thousands(target.words),
                        off.abs()
                    ),
                    None,
                ));
            }
        }
        let targets = self.book.prose_targets(at);
        if let Some(target) = &targets.sentence
            && measured.sentences.len() >= FEWEST_SENTENCES
            && let Some(text) = off_target(world, target, &measured.sentences, "sentences", "words")
        {
            found.push(finding(Check::Sentences, vec![target.set_on.clone()], text, None));
        }
        if let Some(target) = &targets.paragraph
            && measured.paragraphs.len() >= FEWEST_PARAGRAPHS
            && let Some(text) = off_target(world, target, &measured.paragraphs, "paragraphs", "sentences")
        {
            found.push(finding(Check::Paragraphs, vec![target.set_on.clone()], text, None));
        }
        let lower: Vec<String> = pieces.iter().map(|piece| folded(&piece.to_lowercase())).collect();
        for phrase in &self.banned {
            let times: usize = lower.iter().map(|piece| occurrences(piece, phrase)).sum();
            if times > 0 {
                let text = match times {
                    1 => format!("\"{phrase}\" is used, and the story bans it."),
                    n => format!("\"{phrase}\" is used {n} times, and the story bans it."),
                };
                found.push(finding(Check::Banned, Vec::new(), text, Some(phrase.clone())));
            }
        }
        if self.english
            && let Some((text, first)) = self.strong_language(at, &pieces)
        {
            found.push(finding(Check::Language, Vec::new(), text, Some(first)));
        }
        if self.english {
            found.extend(telling::check(self.book, at, text));
        }
        // Marks are the same in every language, so this runs for all.
        for stray in markup::stray_marks(text) {
            let times = match stray.times {
                1 => String::new(),
                n => format!(", {n} times"),
            };
            let text = format!(
                "{} in the prose{times}, which the book would print as they are: {}. First: \"{}\".",
                stray.what, stray.instead, stray.first
            );
            let place = stray.first.trim_end_matches('…').to_string();
            found.push(finding(Check::Markup, Vec::new(), text, Some(place)));
        }
        found
    }

    /// The capitalised words that are not at the start of a sentence and
    /// not a word of anything the story holds: each once, in the order
    /// first met, with how often it comes and the words around it there.
    fn unknown_names(&self, pieces: &[(String, Vec<usize>)]) -> Vec<(String, usize, String)> {
        let mut found: Vec<(String, usize, String)> = Vec::new();
        for (piece, italics) in pieces {
            let words = words_of(piece);
            for (n, word) in words.iter().enumerate() {
                if word.starts_sentence
                    || !is_capitalised(&word.text)
                    || opens_italics_after_dash(piece, italics, word.start)
                {
                    continue;
                }
                let name = bare(&word.text);
                let known = name
                    .split('-')
                    .filter(|part| !part.is_empty())
                    .all(|part| self.is_known(&folded(&part.to_lowercase())));
                if known {
                    continue;
                }
                match found.iter_mut().find(|(seen, ..)| *seen == name) {
                    Some(seen) => seen.1 += 1,
                    None => {
                        // The words around it as written, stops and all.
                        let from = words[n.saturating_sub(AROUND)].start;
                        let to = words[(n + AROUND).min(words.len() - 1)].end;
                        found.push((name, 1, piece[from..to].to_string()));
                    }
                }
            }
        }
        found
    }

    /// The name of a character `name` may be short for, when one of its
    /// words begins with it (`Cass` of Cassian): a hint for the finding,
    /// never a reason to pass the word, since a typo would pass as well.
    fn longer_name(&self, name: &str) -> Option<String> {
        let short = folded(&name.to_lowercase());
        if short.chars().count() < 3 {
            return None;
        }
        let world = self.book.world();
        world
            .objects_of_key("character")
            .into_iter()
            .map(|character| world.name(&character.id).to_string())
            .find(|whole| {
                name_words(whole)
                    .iter()
                    .any(|word| word.len() > short.len() && word.starts_with(&short))
            })
    }

    fn is_known(&self, word: &str) -> bool {
        self.known.contains(word) || NOT_NAMES.contains(&word)
    }

    /// The strong language the scene uses beyond the most its level
    /// allows: each word with its band and how often it comes, and the
    /// first of them. `None` when it uses none, or no level reaches the
    /// scene.
    fn strong_language(&self, at: usize, pieces: &[String]) -> Option<(String, String)> {
        let limit = self.book.content_limit(at, "language")?;
        let mut used: Vec<(String, i64, usize)> = Vec::new();
        for piece in pieces {
            for word in words_of(piece) {
                let lower = folded(&bare(&word.text).to_lowercase());
                let Some(band) = strong(&lower).filter(|band| *band > limit.level) else {
                    continue;
                };
                if is_capitalised(&word.text) && self.names.contains(&lower) {
                    continue;
                }
                match used.iter_mut().find(|(seen, ..)| *seen == lower) {
                    Some(seen) => seen.2 += 1,
                    None => used.push((lower, band, 1)),
                }
            }
        }
        if used.is_empty() {
            return None;
        }
        let listed: Vec<String> = used
            .iter()
            .map(|(word, band, times)| {
                let band = match band {
                    1 => "mild",
                    2 => "moderate",
                    _ => "strong",
                };
                match times {
                    1 => format!("\"{word}\" ({band})"),
                    n => format!("\"{word}\" ({band}, {n} times)"),
                }
            })
            .collect();
        let said = format!(
            "Strong language past the level set by {}, {} ({}): {}.",
            limit.from,
            limit.level,
            limit.words,
            listed.join(", ")
        );
        Some((said, used[0].0.clone()))
    }
}

/// The text of a draft in pieces a sentence cannot run across: each
/// paragraph, each paragraph of a quoted block, each line of verse.
pub(super) fn pieces(text: &str) -> Vec<String> {
    pieces_with_italics(text).into_iter().map(|(piece, _)| piece).collect()
}

/// `pieces`, each with where in it, in bytes, a run of italics begins.
fn pieces_with_italics(text: &str) -> Vec<(String, Vec<usize>)> {
    let read = |spans: &[prose::Span]| {
        let mut plain = String::new();
        let mut opens = Vec::new();
        for span in spans {
            if span.emphasis {
                opens.push(plain.len());
            }
            plain.push_str(&span.text);
        }
        (plain, opens)
    };
    let mut found = Vec::new();
    for block in prose::parse(text) {
        match block {
            Block::Paragraph(spans) => found.push(read(&spans)),
            Block::Quote(paragraphs) | Block::Verse(paragraphs) => {
                found.extend(paragraphs.iter().map(|spans| read(spans)));
            }
            Block::SceneBreak => {}
        }
    }
    found.retain(|(piece, _)| !piece.trim().is_empty());
    found
}

/// Whether the word at `start` of `piece` opens italics right after a dash:
/// `—*Duck*—`, a cry or a thought set in, whose capital says nothing.
fn opens_italics_after_dash(piece: &str, opens: &[usize], start: usize) -> bool {
    opens.contains(&start) && piece[..start].trim_end().ends_with(['—', '–'])
}

/// A word as written, and whether a sentence or a speech starts with it,
/// where a capital says nothing.
pub(super) struct Word {
    pub(super) text: String,
    pub(super) starts_sentence: bool,
    /// Where it is in its piece, in bytes.
    pub(super) start: usize,
    pub(super) end: usize,
}

/// The words of one piece, each with whether it starts a sentence: the
/// first, and any after an end of sentence, a colon or an opening quote.
pub(super) fn words_of(piece: &str) -> Vec<Word> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut start = 0;
    let mut starts = true;
    let mut between = String::new();
    let chars: Vec<(usize, char)> = piece.char_indices().collect();
    for (n, (at, c)) in chars.iter().copied().enumerate() {
        let inside = (APOSTROPHES.contains(&c) || c == '-')
            && !current.is_empty()
            && chars.get(n + 1).is_some_and(|(_, next)| next.is_alphanumeric());
        // An accent written apart from its letter is part of its word.
        if c.is_alphanumeric() || inside || (is_accent(c) && !current.is_empty()) {
            if current.is_empty() {
                start = at;
                if !words.is_empty() {
                    // A quote right before the word opens a speech; one
                    // with a space after it closed one, and says nothing.
                    starts = between.contains(['.', '!', '?', '…', ':']) || between.ends_with(['“', '"', '‘', '\'']);
                }
            }
            current.push(c);
            between.clear();
        } else {
            if !current.is_empty() {
                words.push(Word {
                    text: std::mem::take(&mut current),
                    starts_sentence: starts,
                    start,
                    end: at,
                });
            }
            between.push(c);
        }
    }
    if !current.is_empty() {
        words.push(Word {
            text: current,
            starts_sentence: starts,
            start,
            end: piece.len(),
        });
    }
    words
}

/// Whether a word is written as a name the story knows may be: a capital
/// first, all in capitals too, as `AJ`. A letter alone is a word, as `I`
/// and `A` are, and not a name.
pub(super) fn written_as_name(word: &str) -> bool {
    let mut letters = word.chars().filter(|c| c.is_alphabetic());
    letters.next().is_some_and(char::is_uppercase) && letters.next().is_some()
}

/// Whether a word is written with a capital and is not all capitals,
/// which is shouting or an abbreviation rather than a name.
pub(super) fn is_capitalised(word: &str) -> bool {
    let mut letters = word.chars().filter(|c| c.is_alphabetic());
    let Some(first) = letters.next() else { return false };
    let rest: Vec<char> = letters.collect();
    first.is_uppercase() && !rest.is_empty() && !rest.iter().all(|c| c.is_uppercase())
}

/// A word without the possessive on its end: `Ada's` is `Ada`, whichever
/// apostrophe it is written with.
pub(super) fn bare(word: &str) -> String {
    for apostrophe in APOSTROPHES {
        for ending in [format!("{apostrophe}s"), apostrophe.to_string()] {
            if let Some(stem) = word.strip_suffix(ending.as_str())
                && !stem.is_empty()
            {
                return stem.to_string();
            }
        }
    }
    word.to_string()
}

/// The words of a name or a text, lower case, bare and folded, for
/// knowing a name when it is met; a hyphened name gives each of its parts.
pub(super) fn name_words(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_alphanumeric() || APOSTROPHES.contains(&c) || is_accent(c)))
        .filter(|word| !word.is_empty())
        .map(|word| folded(&bare(word).to_lowercase()))
        .collect()
}

/// The marks written as an apostrophe: the straight one, the curly one,
/// and the letter apostrophe some keyboards give.
const APOSTROPHES: [char; 3] = ['\'', '’', 'ʼ'];

/// `text` as words are compared: every apostrophe the straight one, and
/// every letter written with its accent apart the one letter they make.
pub(super) fn folded(text: &str) -> String {
    let straight = text.replace(APOSTROPHES, "'");
    match composed(&straight) {
        Cow::Borrowed(_) => straight,
        Cow::Owned(made) => made,
    }
}

/// How often `phrase` comes in `text` as words of its own, not inside
/// longer ones. Both are lower case.
fn occurrences(text: &str, phrase: &str) -> usize {
    let mut times = 0;
    let mut from = 0;
    while let Some(found) = text[from..].find(phrase) {
        let start = from + found;
        let end = start + phrase.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        if !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric) {
            times += 1;
        }
        from = start + phrase.chars().next().map_or(1, char::len_utf8);
    }
    times
}

/// Where a sentence or paragraph target was set, in words.
fn set_on(world: &World, object: &Id) -> String {
    match world.kind_of(object).map(|kind| kind.key.as_str()) {
        Some("story") => "the story".to_string(),
        Some("scene") => "this scene".to_string(),
        Some(kind) => format!("the {kind} \"{}\"", world.name(object)),
        None => "the story".to_string(),
    }
}

/// What to say when `lengths` miss their target: when the typical one is
/// further from it than the spread, or, where the author set a spread,
/// when fewer than half fall within it. (D-032)
fn off_target(world: &World, target: &Spread, lengths: &[usize], what: &str, unit: &str) -> Option<String> {
    let typical = median(lengths)? as i64;
    let tolerance = target.spread.unwrap_or((target.typical / 4).max(1));
    let within = lengths
        .iter()
        .filter(|length| (**length as i64 - target.typical).abs() <= tolerance)
        .count();
    let share = within * 100 / lengths.len();
    let wide = (typical - target.typical).abs() > tolerance;
    let scattered = target.spread.is_some() && within * 2 < lengths.len();
    if !wide && !scattered {
        return None;
    }
    let unit = if typical == 1 { unit.trim_end_matches('s') } else { unit };
    let mut text = format!(
        "Narration's {what} run to {typical} {unit} typically, against about {} set on {}",
        target.typical,
        set_on(world, &target.set_on)
    );
    if let Some(spread) = target.spread {
        text.push_str(&format!(", most within {spread} of that"));
    }
    text.push_str(&format!(": {share}% of {} are within {tolerance}.", lengths.len()));
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_after_an_end_or_an_opening_quote_starts_a_sentence() {
        let words = words_of("The quay fell. Ada ran: Bram followed. She said, “Come here,” to Bram's dog.");
        let starts: Vec<(&str, bool)> = words
            .iter()
            .map(|word| (word.text.as_str(), word.starts_sentence))
            .collect();
        assert_eq!(starts[0], ("The", true));
        assert_eq!(starts[3], ("Ada", true));
        assert_eq!(starts[5], ("Bram", true));
        assert_eq!(starts[9], ("Come", true));
        assert_eq!(starts[12], ("Bram's", false));
    }

    #[test]
    fn a_name_is_bare_of_its_possessive_and_capitals_are_not_shouting() {
        assert_eq!(bare("Ada's"), "Ada");
        assert_eq!(bare("Vales’"), "Vales");
        assert!(is_capitalised("Marcus"));
        assert!(!is_capitalised("STOP"));
        assert!(!is_capitalised("I"));
        assert!(!is_capitalised("quay"));
    }

    #[test]
    fn a_phrase_counts_only_as_words_of_its_own() {
        assert_eq!(occurrences("a sigh. she sighed. a sigh", "a sigh"), 2);
        assert_eq!(occurrences("in the end the bend", "the end"), 1);
        assert_eq!(occurrences("nothing here", "the end"), 0);
    }
}

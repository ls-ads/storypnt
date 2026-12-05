//! One search over the whole story: every object's name, the values on its
//! sheet, and the current prose of every scene. (PERF-006)
//!
//! `/` looks through the pane in focus; `:find` looks everywhere and lists
//! what it finds. Both match alike: case is ignored unless what is looked
//! for has a capital letter in it, as with vim's `smartcase`; and a curly
//! quote matches a straight one, as a model writes `’` where the author
//! types `'`.
//!
//! Prose is searched as it reads, not as it is kept: the lines of a
//! paragraph run together and its emphasis marks are gone, so a phrase
//! seen on the page is found whatever line breaks or marks lie inside it.
//! Text values are read with their line breaks as spaces, for the same
//! reason. A choice is searched by the words of its option. References,
//! numbers, dials and yes-or-no are not words, and are not searched: a
//! reference is found under the name of what it points to. Pure.

use std::borrow::Cow;

use crate::model::{Field, Id, Shape, Side};
use crate::prose::{self, Block, Span};
use crate::world::World;

/// Where in an object something was found.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// Its own name.
    Name,
    /// What it holds for a field, on one side.
    Field(Id, Side),
    /// A scene's current prose.
    Prose,
}

/// A name, a value or a scene that holds what was looked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub object: Id,
    pub place: Place,
    /// The words around the first match, on one line.
    pub excerpt: String,
    /// How many times it is there.
    pub count: usize,
}

/// Whether `text` holds `pattern`, matched as `/` and `:find` match.
pub fn matches(text: &str, pattern: &str) -> bool {
    Needle::new(pattern).is_some_and(|needle| needle.fold(text).contains(needle.text.as_str()))
}

/// How many times `text` holds `pattern`, matched as `matches` matches,
/// none overlapping.
pub fn count(text: &str, pattern: &str) -> usize {
    Needle::new(pattern).map_or(0, |needle| needle.fold(text).matches(needle.text.as_str()).count())
}

/// Everything in the story that holds `pattern`: first the objects whose
/// names hold it, then the values, both kind by kind as World lists them;
/// last the scenes whose prose holds it, in the order of `prose`, which
/// gives each scene's current text.
pub fn search(world: &World, prose: &[(Id, String)], pattern: &str) -> Vec<Found> {
    let Some(needle) = Needle::new(pattern) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    let mut values = Vec::new();
    for kind in world.kinds() {
        let fields: Vec<&Field> = world
            .fields(&kind.id)
            .iter()
            .filter(|field| !field.hidden && is_words(&field.shape))
            .collect();
        for object in world.objects_of(&kind.id) {
            for field in &fields {
                let sides: &[Side] = if field.each_way {
                    &[Side::AB, Side::BA]
                } else {
                    &[Side::Both]
                };
                for side in sides {
                    let Some(value) = object.value(&field.id, *side) else {
                        continue;
                    };
                    let text = one_line(&world.shown(field, value));
                    let Some(found) = needle.find_in(&text) else {
                        continue;
                    };
                    let (place, list) = if field.is_name {
                        (Place::Name, &mut names)
                    } else {
                        (Place::Field(field.id.clone(), *side), &mut values)
                    };
                    list.push(Found {
                        object: object.id.clone(),
                        place,
                        excerpt: found.excerpt,
                        count: found.count,
                    });
                }
            }
        }
    }
    let mut all = names;
    all.append(&mut values);
    for (scene, text) in prose {
        if let Some(found) = needle.find_in(&as_read(text)) {
            all.push(Found {
                object: scene.clone(),
                place: Place::Prose,
                excerpt: found.excerpt,
                count: found.count,
            });
        }
    }
    all
}

/// Whether a field holds words to search: text of any sort, or a choice,
/// whose option's words are what the sheet shows.
fn is_words(shape: &Shape) -> bool {
    matches!(
        shape,
        Shape::Line | Shape::Prose | Shape::Tags | Shape::When | Shape::Choice(_)
    )
}

/// Text with every run of spaces and line breaks made one space, so that a
/// phrase is found across the place a line was broken.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A scene's prose as a reader sees it: each paragraph, quoted paragraph
/// and line of verse on a line of its own, without its marks. A match
/// never runs from one line into the next, so it never joins words the
/// page keeps apart.
fn as_read(text: &str) -> String {
    let mut read = String::with_capacity(text.len());
    let mut line = |spans: &[Span]| {
        if !read.is_empty() {
            read.push('\n');
        }
        for span in spans {
            read.push_str(&span.text);
        }
    };
    for block in prose::parse(text) {
        match &block {
            Block::Paragraph(spans) => line(spans),
            Block::Quote(paragraphs) | Block::Verse(paragraphs) => paragraphs.iter().for_each(|spans| line(spans)),
            Block::SceneBreak => {}
        }
    }
    read
}

/// What is looked for, made ready once for every text it is looked for in.
struct Needle {
    /// In lower case, unless case counts.
    text: String,
    /// It has a capital letter in it, so case counts.
    exact: bool,
}

/// What a text held: how often, and the words around the first match.
struct Hit {
    count: usize,
    excerpt: String,
}

impl Needle {
    fn new(pattern: &str) -> Option<Needle> {
        if pattern.is_empty() {
            return None;
        }
        let exact = pattern.chars().any(char::is_uppercase);
        let text = folded(pattern, exact);
        Some(Needle { text, exact })
    }

    /// `text` as this needle compares it.
    fn fold<'a>(&self, text: &'a str) -> Cow<'a, str> {
        if self.exact && !text.chars().any(|c| straight(c) != c) {
            Cow::Borrowed(text)
        } else {
            Cow::Owned(folded(text, self.exact))
        }
    }

    fn find_in(&self, text: &str) -> Option<Hit> {
        let folded = self.fold(text);
        let start = folded.find(&self.text)?;
        let count = folded.matches(self.text.as_str()).count();
        let start_in_text = unfolded(text, start, self.exact);
        let end_in_text = unfolded(text, start + self.text.len(), self.exact);
        // Only the line the match is on: a paragraph, in prose.
        let line_start = text[..start_in_text].rfind('\n').map_or(0, |at| at + 1);
        let line_end = text[end_in_text..].find('\n').map_or(text.len(), |at| end_in_text + at);
        let line = &text[line_start..line_end];
        Some(Hit {
            count,
            excerpt: excerpt(line, start_in_text - line_start, end_in_text - line_start),
        })
    }
}

/// `text` as a search compares it: its curly quotes straight, and in
/// lower case unless case counts.
fn folded(text: &str, exact: bool) -> String {
    let mut folded = String::with_capacity(text.len());
    for c in text.chars().map(straight) {
        if exact {
            folded.push(c);
        } else {
            folded.extend(c.to_lowercase());
        }
    }
    folded
}

/// A curly quote as the straight one it stands for; any other character
/// as it is.
fn straight(c: char) -> char {
    match c {
        '\u{2018}' | '\u{2019}' | '\u{201B}' | '\u{02BC}' => '\'',
        '\u{201C}' | '\u{201D}' | '\u{201F}' => '"',
        other => other,
    }
}

/// The place in `text` that `at`, a place in its folded form, stands for.
/// A letter folded can be longer or shorter than the letter it comes
/// from, and so can a quote, so the two are walked together.
fn unfolded(text: &str, at: usize, exact: bool) -> usize {
    let mut folded = 0;
    for (place, c) in text.char_indices() {
        if folded >= at {
            return place;
        }
        let c = straight(c);
        folded += match exact {
            true => c.len_utf8(),
            false => c.to_lowercase().map(char::len_utf8).sum::<usize>(),
        };
    }
    text.len()
}

/// About how many letters of the text before a match, and after it, an
/// excerpt shows: enough to know the place again, and to fit a line.
const BEFORE: usize = 25;
const AFTER: usize = 45;

/// The words around a match at `start..end` of `text`, cut at a space where
/// one is near, with `…` where the text goes on.
fn excerpt(text: &str, start: usize, end: usize) -> String {
    let before: Vec<usize> = text[..start].char_indices().map(|(at, _)| at).collect();
    let from = if before.len() <= BEFORE {
        0
    } else {
        let at = before[before.len() - BEFORE];
        text[at..start].find(' ').map_or(at, |space| at + space + 1)
    };
    let to = match text[end..].char_indices().nth(AFTER) {
        None => text.len(),
        Some((at, _)) => {
            let at = end + at;
            text[end..at].rfind(' ').map_or(at, |space| end + space)
        }
    };
    let mut shown = String::new();
    if from > 0 {
        shown.push('…');
    }
    shown.push_str(text[from..to].trim());
    if to < text.len() {
        shown.push('…');
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_is_ignored_unless_a_capital_is_looked_for() {
        assert!(matches("Ada Voss", "ada"));
        assert!(matches("Ada Voss", "Ada"));
        assert!(!matches("ada voss", "Ada"));
        assert!(!matches("anything", ""));
    }

    #[test]
    fn an_excerpt_is_the_words_around_the_first_match() {
        let needle = Needle::new("bell").unwrap();
        let hit = needle.find_in("The bell rang.").unwrap();
        assert_eq!((hit.count, hit.excerpt.as_str()), (1, "The bell rang."));

        let long = "On the quay the fishermen waited all morning for word, and at noon \
                    the bell in the harbour tower rang twice, which it had not done since \
                    the year of the great storm, and every bell in town answered it.";
        let hit = needle.find_in(long).unwrap();
        assert_eq!(hit.count, 2);
        assert_eq!(
            hit.excerpt,
            "…word, and at noon the bell in the harbour tower rang twice, which it…"
        );
    }

    #[test]
    fn a_match_is_found_where_lower_case_changes_the_length_of_letters() {
        // `İ` is two bytes and its lower case three: what comes after it
        // must still be cut from the right place.
        let needle = Needle::new("kale").unwrap();
        let hit = needle.find_in("İstanbul kale").unwrap();
        assert_eq!(hit.excerpt, "İstanbul kale");
        let needle = Needle::new("stanbul").unwrap();
        assert_eq!(needle.find_in("İstanbul").unwrap().excerpt, "İstanbul");
    }

    #[test]
    fn prose_is_searched_as_it_reads() {
        let kept = "The tide came in *slowly*,\nand the quay\nwent under.\n\n> a letter\n> from Mira\n\n***\n\n| salt and\n| stair\n";
        let read = as_read(kept);
        assert_eq!(
            read,
            "The tide came in slowly, and the quay went under.\na letter from Mira\nsalt and\nstair"
        );
        let needle = Needle::new("slowly, and the quay").unwrap();
        assert!(needle.find_in(&read).is_some());
        // Lines of verse are kept apart, as the page keeps them.
        assert!(Needle::new("salt and stair").unwrap().find_in(&read).is_none());
        // The excerpt is the paragraph the match is in, and no other.
        let hit = Needle::new("mira").unwrap().find_in(&read).unwrap();
        assert_eq!(hit.excerpt, "a letter from Mira");
    }
}

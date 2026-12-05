//! What a book carries besides its text: its publishing details, read
//! from the story's publishing sheet (OUT-005); the language it is written
//! in; and the content notes a reader may be shown (OUT-011).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::model::Id;
use crate::world::World;

/// The book's publishing details, each as the author set it, or empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub author: Option<String>,
    pub subtitle: Option<String>,
    pub contributors: Vec<Contributor>,
    pub series: Option<String>,
    pub series_number: Option<i64>,
    pub description: Option<String>,
    pub publisher: Option<String>,
    pub isbn_ebook: Option<String>,
    pub isbn_print: Option<String>,
    pub categories: Vec<String>,
    pub keywords: Vec<String>,
    pub rights: Option<String>,
    pub ai_use: Option<String>,
    pub dedication: Option<String>,
    pub acknowledgements: Option<String>,
    pub about: Option<String>,
    pub notes_at: NotesAt,
    pub contact: Option<String>,
}

/// Someone credited beside the author, and what they did, as the author
/// wrote it: `Ana Ruiz, translator`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contributor {
    pub name: String,
    pub role: Option<String>,
}

/// Where an ebook lists its content notes. (OUT-011)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotesAt {
    Front,
    /// At the back, and the front of the book says they are there.
    Back,
    #[default]
    Nowhere,
}

/// A topic the book's content notes name, how far the book goes with it
/// at most, and the chapters that hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookNote {
    pub topic: String,
    pub shown: Option<String>,
    /// Each chapter's place among the chapters set out, from 0.
    pub chapters: Vec<usize>,
}

impl Details {
    /// The details on the story's publishing sheet; all empty for a story
    /// that has none.
    pub fn of(world: &World) -> Details {
        let Some(sheet) = world.objects_of_key("publishing").into_iter().next() else {
            return Details::default();
        };
        let id = &sheet.id;
        let text = |key: &str| {
            world
                .text(id, key)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
        };
        let tags = |key: &str| -> Vec<String> {
            world
                .text(id, key)
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|tag| !tag.is_empty())
                .map(str::to_string)
                .collect()
        };
        Details {
            author: text("name"),
            subtitle: text("subtitle"),
            contributors: world
                .text(id, "contributors")
                .unwrap_or_default()
                .lines()
                .filter_map(Contributor::read)
                .collect(),
            series: text("series"),
            series_number: world.number(id, "series_number"),
            description: text("description"),
            publisher: text("publisher"),
            isbn_ebook: text("isbn_ebook"),
            isbn_print: text("isbn_print"),
            categories: tags("categories"),
            keywords: tags("keywords"),
            rights: text("rights"),
            ai_use: text("ai_use"),
            dedication: text("dedication"),
            acknowledgements: text("acknowledgements"),
            about: text("about"),
            notes_at: match world.choice(id, "content_notes") {
                Some("at the front") => NotesAt::Front,
                Some("at the back") => NotesAt::Back,
                _ => NotesAt::Nowhere,
            },
            contact: text("contact"),
        }
    }

    /// The surname a manuscript's running head carries: the last word of
    /// the first line of the contact block, which is the author's legal
    /// name, or else of the name the book is published under.
    pub fn surname(&self) -> Option<String> {
        let name = self
            .contact
            .as_deref()
            .and_then(|contact| contact.lines().map(str::trim).find(|line| !line.is_empty()))
            .or(self.author.as_deref())?;
        name.split_whitespace().last().map(str::to_string)
    }
}

impl Contributor {
    /// A line of the contributors field: a name, then after its last comma
    /// what they did.
    fn read(line: &str) -> Option<Contributor> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        match line.rsplit_once(',') {
            Some((name, role)) if !name.trim().is_empty() && !role.trim().is_empty() => Some(Contributor {
                name: name.trim().to_string(),
                role: Some(role.trim().to_lowercase()),
            }),
            _ => Some(Contributor {
                name: line.trim_end_matches(',').trim().to_string(),
                role: None,
            }),
        }
    }

    /// The MARC relator code EPUB names a role by, for the roles a book
    /// commonly credits; `None` for any other, which is then credited
    /// without one.
    pub fn marc(&self) -> Option<&'static str> {
        let role = self.role.as_deref()?;
        let code = match role {
            "author" | "co-author" | "coauthor" => "aut",
            "translator" | "translated by" => "trl",
            "illustrator" | "illustrations" | "illustrated by" => "ill",
            "editor" | "edited by" => "edt",
            "cover" | "cover design" | "cover designer" | "cover artist" | "cover art" => "cov",
            "introduction" | "foreword" | "preface" => "aui",
            "afterword" => "aft",
            "narrator" | "read by" => "nrt",
            "photographer" | "photographs" | "photography" => "pht",
            "designer" | "book designer" => "dsr",
            _ => return None,
        };
        Some(code)
    }
}

/// The language the book is written in, as a BCP 47 tag (`en-GB`), read
/// from the story's spelling, which the author may write as a tag or as
/// words (`English (UK)`). `None` when it names no language storypnt knows.
pub fn lang_of(world: &World) -> Option<String> {
    let spelling = world.story().and_then(|story| world.text(&story.id, "spelling"))?;
    language_tag(spelling)
}

fn language_tag(spelling: &str) -> Option<String> {
    let typed = spelling.trim();
    if is_tag(typed) {
        return Some(typed.to_string());
    }
    let lower = typed.to_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    // A phrase is looked for whole, a short code as a word of its own (so
    // `us` is not found in `Australia`), and a longer word as the start of
    // one (`canad` in `Canadian`).
    let has = |word: &str| {
        if word.contains(' ') {
            lower.contains(word)
        } else if word.len() <= 3 {
            tokens.contains(&word)
        } else {
            tokens.iter().any(|token| token.starts_with(word))
        }
    };
    // A country in the words narrows the language: English (UK).
    let region = |pairs: &[(&str, &'static str)]| pairs.iter().find(|(word, _)| has(word)).map(|(_, tag)| *tag);
    let tag = if has("english") || has("british") || has("american") {
        region(&[
            ("uk", "en-GB"),
            ("british", "en-GB"),
            ("brit", "en-GB"),
            ("united kingdom", "en-GB"),
            ("us", "en-US"),
            ("american", "en-US"),
            ("united states", "en-US"),
            ("canad", "en-CA"),
            ("austral", "en-AU"),
            ("zealand", "en-NZ"),
            ("ireland", "en-IE"),
            ("irish", "en-IE"),
            ("india", "en-IN"),
            ("south africa", "en-ZA"),
        ])
        .unwrap_or("en")
    } else if has("french") || has("français") || has("francais") {
        region(&[("canad", "fr-CA"), ("québec", "fr-CA"), ("quebec", "fr-CA")]).unwrap_or("fr")
    } else if has("portuguese") || has("português") || has("portugues") {
        region(&[("brazil", "pt-BR"), ("brasil", "pt-BR")]).unwrap_or("pt")
    } else if has("spanish") || has("español") || has("espanol") || has("castellano") {
        region(&[("mexic", "es-MX"), ("latin", "es-419")]).unwrap_or("es")
    } else {
        const NAMED: &[(&str, &str)] = &[
            ("german", "de"),
            ("deutsch", "de"),
            ("italian", "it"),
            ("italiano", "it"),
            ("dutch", "nl"),
            ("nederlands", "nl"),
            ("swedish", "sv"),
            ("svenska", "sv"),
            ("danish", "da"),
            ("dansk", "da"),
            ("norwegian", "nb"),
            ("norsk", "nb"),
            ("finnish", "fi"),
            ("suomi", "fi"),
            ("polish", "pl"),
            ("polski", "pl"),
            ("catalan", "ca"),
            ("català", "ca"),
        ];
        NAMED.iter().find(|(word, _)| has(word)).map(|(_, tag)| *tag)?
    };
    Some(tag.to_string())
}

/// Whether `text` is written as a language tag: two or three letters,
/// then any parts after hyphens (`en`, `en-GB`, `es-419`, `zh-Hant`).
pub(super) fn is_tag(text: &str) -> bool {
    let mut parts = text.split('-');
    let first = parts.next().unwrap_or_default();
    (2..=3).contains(&first.len())
        && first.chars().all(|c| c.is_ascii_alphabetic())
        && parts.all(|part| (2..=8).contains(&part.len()) && part.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// The topics the content notes on what the book sets out name, each once,
/// with how far it is shown at most and the chapters that hold it, in
/// alphabetical order. `set_out` holds the scenes and events of every scene that is in
/// the book, each with its chapter's place among the chapters set out.
pub fn book_notes(world: &World, set_out: &HashMap<Id, usize>) -> Vec<BookNote> {
    let strength = |shown: Option<&str>| match shown {
        Some("in detail") => 3,
        Some("on the page") => 2,
        Some("only mentioned") => 1,
        _ => 0,
    };
    let mut topics: BTreeMap<String, (Option<&str>, BTreeSet<usize>)> = BTreeMap::new();
    for note in world.objects_of_key("content_note") {
        let Some(topic) = world.reference(&note.id, "topic") else {
            continue;
        };
        let Some(chapter) = world.reference(&note.id, "on").and_then(|on| set_out.get(&on)) else {
            continue;
        };
        let name = world.name(&topic).trim().to_string();
        if name.is_empty() {
            continue;
        }
        let shown = world.choice(&note.id, "shown");
        let (most, chapters) = topics.entry(name).or_insert((shown, BTreeSet::new()));
        if strength(shown) > strength(*most) {
            *most = shown;
        }
        chapters.insert(*chapter);
    }
    topics
        .into_iter()
        .map(|(topic, (shown, chapters))| BookNote {
            topic,
            shown: shown.map(str::to_string),
            chapters: chapters.into_iter().collect(),
        })
        .collect()
}

/// The UUID an ebook with no ISBN is known by: made from the random ids
/// of the story's own sheet and its publishing sheet, so it is the same
/// at every export of the story and no other story's. (OUT-005)
pub fn book_uuid(world: &World) -> String {
    let story = world.story().map(|story| story.id.to_string()).unwrap_or_default();
    let sheet = world
        .objects_of_key("publishing")
        .first()
        .map(|sheet| sheet.id.to_string())
        .unwrap_or_default();
    let seed = format!("{story}{sheet}");
    let mut bytes = [0u8; 16];
    let hex: Vec<u8> = (0..seed.len() / 2)
        .filter_map(|at| seed.get(at * 2..at * 2 + 2))
        .filter_map(|pair| u8::from_str_radix(pair, 16).ok())
        .collect();
    if hex.len() == 16 && seed.len() == 32 {
        bytes.copy_from_slice(&hex);
    } else {
        // Ids storypnt did not make as hex are folded in instead.
        for (at, byte) in seed.bytes().enumerate() {
            bytes[at % 16] = bytes[at % 16].rotate_left(3) ^ byte;
        }
    }
    // Marked as a random UUID: version 4, and the variant of RFC 4122.
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// Whether `isbn` is an ISBN whose check digit is right: thirteen digits,
/// or ten with an X allowed last, with hyphens and spaces ignored.
pub fn isbn_checks(isbn: &str) -> bool {
    let digits: Vec<char> = isbn.chars().filter(|c| !matches!(c, '-' | ' ')).collect();
    match digits.len() {
        13 if digits.iter().all(char::is_ascii_digit) => {
            let sum: u32 = digits
                .iter()
                .enumerate()
                .map(|(at, c)| c.to_digit(10).unwrap_or(0) * if at % 2 == 0 { 1 } else { 3 })
                .sum();
            sum.is_multiple_of(10)
        }
        10 => {
            let mut sum = 0;
            for (at, c) in digits.iter().enumerate() {
                let value = match c {
                    'X' | 'x' if at == 9 => 10,
                    c => match c.to_digit(10) {
                        Some(value) => value,
                        None => return false,
                    },
                };
                sum += value * (10 - at as u32);
            }
            sum.is_multiple_of(11)
        }
        _ => false,
    }
}

/// An ISBN with only its digits (and a final X), as an identifier wants it.
pub fn isbn_digits(isbn: &str) -> String {
    isbn.chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, 'X' | 'x'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_is_read_from_a_tag_or_from_words() {
        let tag = |text: &str| language_tag(text);
        assert_eq!(tag("en-GB").as_deref(), Some("en-GB"));
        assert_eq!(tag("es-419").as_deref(), Some("es-419"));
        assert_eq!(tag("English (UK)").as_deref(), Some("en-GB"));
        assert_eq!(tag("English (US)").as_deref(), Some("en-US"));
        assert_eq!(tag("British English").as_deref(), Some("en-GB"));
        assert_eq!(tag("English").as_deref(), Some("en"));
        assert_eq!(tag("English (Australia)").as_deref(), Some("en-AU"));
        assert_eq!(tag("Brazilian Portuguese").as_deref(), Some("pt-BR"));
        assert_eq!(tag("français").as_deref(), Some("fr"));
        assert_eq!(tag("Deutsch").as_deref(), Some("de"));
        assert_eq!(tag("Klingon"), None);
        assert_eq!(tag(""), None);
    }

    #[test]
    fn a_contributor_is_a_name_and_what_they_did() {
        let read = |line: &str| Contributor::read(line);
        let ana = read("Ana Ruiz, Translator").unwrap();
        assert_eq!(
            (ana.name.as_str(), ana.role.as_deref()),
            ("Ana Ruiz", Some("translator"))
        );
        assert_eq!(ana.marc(), Some("trl"));
        let junior = read("Sam Lee, Jr., cover design").unwrap();
        assert_eq!(junior.name, "Sam Lee, Jr.");
        assert_eq!(junior.marc(), Some("cov"));
        let plain = read("Jo Park").unwrap();
        assert_eq!((plain.marc(), plain.role), (None, None));
        assert_eq!(read("Kit, juggler").unwrap().marc(), None);
        assert_eq!(read("  "), None);
    }

    #[test]
    fn an_isbn_is_checked_by_its_last_digit() {
        assert!(isbn_checks("978-1-4028-9462-6"));
        assert!(!isbn_checks("978-1-4028-9462-7"));
        assert!(isbn_checks("0-306-40615-2"));
        assert!(isbn_checks("0-8044-2957-X"));
        assert!(!isbn_checks("12345"));
        assert_eq!(isbn_digits("978-1-4028-9462-6"), "9781402894626");
    }
}

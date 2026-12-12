//! Checks of how a draft tells its scene, against how the story says it
//! is told: the tense and the person of the narration, the point-of-view
//! character named in it, who speaks in it against who the events it
//! tells hold, and phrases it comes back to again and again. (CHECK-011)
//!
//! Read as English, as the names are. Speech, and thought set in italics,
//! are kept apart from the narration: a tense or a person is the
//! narration's, and a character may say what they like. Pure.

use std::collections::{HashMap, HashSet};

use super::draft::{Word, bare, folded, name_words, words_of, written_as_name};
use super::measure;
use super::{Check, Finding};
use crate::compile::Book;
use crate::model::Id;
use crate::prose::{self, Block, Span};
use crate::world::World;

/// Common verbs in the past, and the same in the present: enough to tell
/// which tense narration is in, which is all that is asked of them.
const PAST: &[&str] = &[
    "was", "were", "had", "did", "said", "went", "came", "looked", "felt", "knew", "thought", "saw", "took", "made",
    "turned", "asked", "told", "seemed", "stood", "sat",
];
const PRESENT: &[&str] = &[
    "is", "are", "am", "has", "does", "says", "goes", "comes", "looks", "feels", "knows", "thinks", "sees", "takes",
    "makes", "turns", "asks", "tells", "seems", "stands", "sits", "it's", "that's", "there's", "he's", "she's",
];

/// Fewer words of the other tense than this say too little to go on.
const FEWEST_TENSE_WORDS: usize = 12;

/// Narration of fewer words than this says too little about its person.
const FEWEST_NARRATION_WORDS: usize = 200;

/// How often `I` may come in narration told in the third person before it
/// is a finding: a thought left out of italics now and then is no mistake.
const MOST_STRAY_I: usize = 4;

/// `mine` is left out: in narration it is a pit more often than the
/// narrator's own, and narration in the first person says `my` as well.
const FIRST_PERSON: &[&str] = &["i", "me", "my", "myself", "i'm", "i'd", "i'll", "i've"];
const SECOND_PERSON: &[&str] = &[
    "you", "your", "yours", "yourself", "you're", "you'd", "you'll", "you've",
];

/// Words that say someone speaks, as in `Oswin said` or `said Oswin`.
const SPEAKING: &[&str] = &[
    "said",
    "says",
    "asked",
    "asks",
    "replied",
    "replies",
    "answered",
    "answers",
    "whispered",
    "whispers",
    "shouted",
    "shouts",
    "called",
    "calls",
    "muttered",
    "mutters",
    "cried",
    "cries",
    "snapped",
    "snaps",
    "added",
    "adds",
];

/// A phrase is this many words, and comes this often in one scene before
/// it is a finding; at most this many are named for a scene.
const PHRASE_WORDS: usize = 4;
const MOST_TIMES: usize = 3;
const MOST_PHRASES: usize = 3;

/// Words too common to make a phrase worth naming: a phrase needs two
/// words that are not among them.
const COMMON: &[&str] = &[
    "a", "about", "after", "all", "an", "and", "as", "at", "back", "be", "been", "but", "by", "could", "did", "do",
    "down", "for", "from", "had", "has", "have", "he", "her", "him", "his", "i", "if", "in", "into", "is", "it", "its",
    "just", "me", "my", "no", "not", "of", "on", "one", "or", "out", "over", "she", "so", "than", "that", "the",
    "their", "them", "then", "there", "they", "this", "to", "up", "was", "we", "were", "what", "when", "which", "who",
    "with", "would", "you", "your",
];

/// How many words either side of a word are quoted with it.
const AROUND: usize = 3;

/// Every finding about how the draft `text` tells the scene at `at`.
pub fn check(book: &Book, at: usize, text: &str) -> Vec<Finding> {
    let world = book.world();
    let Some(slot) = book.scenes().get(at) else {
        return Vec::new();
    };
    let scene: Vec<Id> = slot.id().cloned().into_iter().collect();
    let finding = |check: Check, about: Vec<Id>, text: String, place: Option<String>| Finding {
        check,
        scene: Some(at),
        about: scene.iter().cloned().chain(about).collect(),
        text,
        place,
    };
    let story: Vec<Id> = world.story().map(|story| story.id.clone()).into_iter().collect();
    let mode = story.first().and_then(|story| world.choice(story, "pov"));
    let blocks = prose::parse(text);
    let narration = narration(&blocks);
    let pieces = super::draft::pieces(text);
    let mut found = Vec::new();

    let tense = story.first().and_then(|story| world.choice(story, "tense"));
    if let Some(said) = tense_against(&narration, tense) {
        found.push(finding(Check::Tense, story.clone(), said, None));
    }
    let person = Person::count(&narration.concat());
    if let Some((said, place)) = person.against(mode) {
        found.push(finding(Check::Person, story.clone(), said, place));
    }

    // Seen through a character's eyes, told in the third person: the
    // character is named in it.
    let pov = slot.scene.as_ref().and_then(|scene| world.reference(scene, "pov"));
    if let Some(pov) = &pov
        && !matches!(mode, Some("first person" | "second person"))
        && person.first <= MOST_STRAY_I
        && !named_in(&known_by(world, pov), &pieces)
    {
        let name = world.name(pov);
        let said = format!("The scene is seen through the eyes of {name}, who is not named in it.");
        found.push(finding(Check::Viewpoint, vec![pov.clone()], said, None));
    }

    // Who speaks, against who the plan puts in the scene: the characters
    // of its events and its point of view. A plan that names nobody says
    // nothing of who is there.
    let present: HashSet<Id> = slot
        .events
        .iter()
        .flat_map(|event| world.references(event, "who"))
        .chain(pov)
        .collect();
    // Who speaks though dead when the scene begins. (CHECK-011)
    let lives = super::alive::Lives::new(world, &crate::plot::telling(world));
    let spoken = speakers(&cast(world), &pieces);
    let mut speaking: Vec<Id> = Vec::new();
    for (speaker, _) in &spoken {
        if !speaking.contains(speaker) {
            speaking.push(speaker.clone());
        }
    }
    for dead in lives.dead_among(&speaking, &slot.events) {
        let around = spoken
            .iter()
            .find(|(speaker, _)| *speaker == dead)
            .map(|(_, around)| around.clone())
            .unwrap_or_default();
        let said = format!(
            "{} speaks here, \"…{around}…\", but has died before the scene.",
            world.name(&dead)
        );
        found.push(finding(Check::DeadSpeaks, vec![dead], said, Some(around)));
    }
    if !present.is_empty() {
        for (speaker, around) in spoken {
            if present.contains(&speaker) {
                continue;
            }
            let said = format!(
                "{} speaks here, \"…{around}…\", and is in none of the events the scene tells.",
                world.name(&speaker)
            );
            found.push(finding(Check::Speaker, vec![speaker], said, Some(around)));
        }
    }

    for (phrase, times) in repeated(&paragraphs(&blocks), &name_words_of(world)) {
        let said = format!("\"{phrase}\" comes {times} times.");
        found.push(finding(Check::Repeated, Vec::new(), said, Some(phrase)));
    }
    found
}

/// The narration of a draft, paragraph by paragraph: each run of it
/// between speeches. Quoted blocks and verse are documents and songs in
/// the story, not its telling, so they are left out.
fn narration(blocks: &[Block]) -> Vec<Vec<String>> {
    let mut paragraphs = Vec::new();
    for block in blocks {
        if let Block::Paragraph(spans) = block {
            let runs = narration_of(spans);
            if !runs.is_empty() {
                paragraphs.push(runs);
            }
        }
    }
    paragraphs
}

/// The draft's own paragraphs as plain text, speech and all. Its quoted
/// blocks and verse are left out, as from its narration: a song comes back
/// to its refrain, as songs do.
fn paragraphs(blocks: &[Block]) -> Vec<String> {
    let mut found = Vec::new();
    for block in blocks {
        if let Block::Paragraph(spans) = block {
            found.push(prose::plain(spans));
        }
    }
    found
}

/// A paragraph's narration: what it says outside quotation marks and
/// italics, each run apart, so no words join across a speech left out.
/// Speech is read as the sentence measure reads it, and a speech still
/// open at the paragraph's end runs to it, as one continued in the next
/// paragraph does.
fn narration_of(spans: &[Span]) -> Vec<String> {
    let mut runs = Vec::new();
    let mut run = String::new();
    // The mark that closes the speech now open.
    let mut closing: Option<char> = None;
    for span in spans {
        if span.emphasis {
            // Thought in italics, or a word stressed: not the narration's.
            end_run(&mut runs, &mut run);
            continue;
        }
        let chars: Vec<char> = span.text.chars().collect();
        for (n, &c) in chars.iter().enumerate() {
            let before = n.checked_sub(1).map(|at| chars[at]);
            let after = chars.get(n + 1).copied();
            match closing {
                Some(closer) => {
                    if measure::closes(c, closer, after) {
                        closing = None;
                    }
                }
                None => match measure::opens(c, before) {
                    Some(closer) => {
                        closing = Some(closer);
                        end_run(&mut runs, &mut run);
                    }
                    None => run.push(c),
                },
            }
        }
    }
    end_run(&mut runs, &mut run);
    runs
}

fn end_run(runs: &mut Vec<String>, run: &mut String) {
    if !run.trim().is_empty() {
        runs.push(run.trim().to_string());
    }
    run.clear();
}

/// A word as it is compared: lower case, its apostrophes the straight one.
fn plain_word(word: &Word) -> String {
    folded(&word.text.to_lowercase())
}

/// What to say when the narration is told in the other tense from the
/// story's: `None` when it is not, or when too little says which. A scene
/// that opens and closes in the story's tense is told in it, whatever it
/// tells between: a memory told in the past, in a story told in the
/// present, is a flashback, not a slip.
fn tense_against(narration: &[Vec<String>], tense: Option<&str>) -> Option<String> {
    let (ours, theirs, our_name, their_name) = match tense? {
        "past" => (PAST, PRESENT, "past", "present"),
        "present" => (PRESENT, PAST, "present", "past"),
        _ => return None,
    };
    let mut ours_count = 0;
    let mut theirs_count: HashMap<&str, usize> = HashMap::new();
    // For each paragraph with more words of one tense than of the other,
    // whether that is the story's.
    let mut leans_ours = Vec::new();
    for paragraph in narration {
        let (mut our_words, mut their_words) = (0, 0);
        for word in paragraph.iter().flat_map(|run| words_of(run)) {
            let word = plain_word(&word);
            if ours.contains(&word.as_str()) {
                our_words += 1;
            } else if let Some(theirs) = theirs.iter().find(|theirs| **theirs == word) {
                *theirs_count.entry(theirs).or_default() += 1;
                their_words += 1;
            }
        }
        ours_count += our_words;
        if our_words != their_words {
            leans_ours.push(our_words > their_words);
        }
    }
    if leans_ours.first() == Some(&true) && leans_ours.last() == Some(&true) {
        return None;
    }
    let total: usize = theirs_count.values().sum();
    if total < FEWEST_TENSE_WORDS || total <= ours_count * 2 {
        return None;
    }
    let mut commonest: Vec<(&str, usize)> = theirs_count.into_iter().collect();
    commonest.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let named: Vec<String> = commonest
        .iter()
        .take(2)
        .map(|(word, _)| format!("\"{word}\""))
        .collect();
    Some(format!(
        "Narration is in the {their_name} tense: words such as {} come {total} times in it, against {ours_count} in the {our_name}, and the story is told in the {our_name}.",
        named.join(" and ")
    ))
}

/// The person narration is told in, as its words show it.
struct Person {
    /// Every word of narration.
    words: usize,
    /// `I`, `me`, `my` and the like, and the words around the first.
    first: usize,
    first_around: Option<String>,
    /// `you`, `your` and the like.
    second: usize,
}

impl Person {
    fn count(narration: &[String]) -> Person {
        let mut person = Person {
            words: 0,
            first: 0,
            first_around: None,
            second: 0,
        };
        for run in narration {
            let words = words_of(run);
            for (n, word) in words.iter().enumerate() {
                person.words += 1;
                let plain = plain_word(word);
                if FIRST_PERSON.contains(&plain.as_str()) {
                    person.first += 1;
                    if person.first_around.is_none() {
                        person.first_around = Some(around(run, &words, n));
                    }
                } else if SECOND_PERSON.contains(&plain.as_str()) {
                    person.second += 1;
                }
            }
        }
        person
    }

    /// What to say when narration is told in another person than the
    /// story's point of view, with the words to go to, if there is one
    /// place to show.
    fn against(&self, mode: Option<&str>) -> Option<(String, Option<String>)> {
        let mode = mode?;
        match mode {
            "first person" if self.words >= FEWEST_NARRATION_WORDS && self.first <= 1 => Some((
                format!(
                    "Narration says \"I\" or \"my\" {} in {} words, and the story is told in the first person.",
                    times(self.first),
                    self.words
                ),
                None,
            )),
            "second person" if self.words >= FEWEST_NARRATION_WORDS && self.second <= 1 => Some((
                format!(
                    "Narration says \"you\" {} in {} words, and the story is told in the second person.",
                    times(self.second),
                    self.words
                ),
                None,
            )),
            "close third" | "distant third" | "omniscient" if self.first > MOST_STRAY_I => {
                let around = self.first_around.clone();
                let first = around
                    .as_deref()
                    .map_or(String::new(), |around| format!("; first: \"…{around}…\""));
                Some((
                    format!(
                        "Narration says \"I\" or \"my\" {} times outside speech and italics, and the story is told in {mode}{first}.",
                        self.first
                    ),
                    around,
                ))
            }
            _ => None,
        }
    }
}

fn times(n: usize) -> String {
    match n {
        0 => "nowhere".to_string(),
        1 => "once".to_string(),
        n => format!("{n} times"),
    }
}

/// The words of `text` around its word at `n`, as written.
fn around(text: &str, words: &[Word], n: usize) -> String {
    let from = words[n.saturating_sub(AROUND)].start;
    let to = words[(n + AROUND).min(words.len() - 1)].end;
    text[from..to].to_string()
}

/// The words a character is known by: those of their name and their
/// aliases, lower case.
fn known_by(world: &World, character: &Id) -> HashSet<String> {
    let mut words: HashSet<String> = name_words(world.name(character)).into_iter().collect();
    if let Some(aliases) = world.text(character, "aliases") {
        words.extend(name_words(aliases));
    }
    words
}

/// Whether any of `names` is written, with its capital, in the pieces:
/// in capitals, as `AJ` is, too.
fn named_in(names: &HashSet<String>, pieces: &[String]) -> bool {
    pieces.iter().any(|piece| {
        words_of(piece)
            .iter()
            .any(|word| written_as_name(&word.text) && names.contains(&folded(&bare(&word.text).to_lowercase())))
    })
}

/// Each word that names one character and no other, with the character:
/// a surname two of a family share says nothing of which is meant.
fn cast(world: &World) -> HashMap<String, Id> {
    let mut named: HashMap<String, Vec<Id>> = HashMap::new();
    for character in world.objects_of_key("character") {
        for word in known_by(world, &character.id) {
            let ids = named.entry(word).or_default();
            if !ids.contains(&character.id) {
                ids.push(character.id.clone());
            }
        }
    }
    named
        .into_iter()
        .filter_map(|(word, ids)| match ids.as_slice() {
            [id] => Some((word, id.clone())),
            _ => None,
        })
        .collect()
}

/// The characters who speak in the pieces, each once in the order first
/// met, with the words around where they first do: `Oswin said`, and
/// `said Oswin` after a speech closes.
fn speakers(cast: &HashMap<String, Id>, pieces: &[String]) -> Vec<(Id, String)> {
    let mut found: Vec<(Id, String)> = Vec::new();
    for piece in pieces {
        let words = words_of(piece);
        for (n, word) in words.iter().enumerate() {
            if !written_as_name(&word.text) {
                continue;
            }
            let Some(id) = cast.get(&folded(&bare(&word.text).to_lowercase())) else {
                continue;
            };
            let speaks = |at: usize| {
                words
                    .get(at)
                    .is_some_and(|word| SPEAKING.contains(&plain_word(word).as_str()))
            };
            let before_speaks = n > 0 && speaks(n - 1) && closes_speech(piece, &words, n - 1);
            if !(speaks(n + 1) || before_speaks) || found.iter().any(|(seen, _)| seen == id) {
                continue;
            }
            found.push((id.clone(), around(piece, &words, n)));
        }
    }
    found
}

/// Whether a speech closes just before the word at `n`: `“Wait,” said`.
fn closes_speech(piece: &str, words: &[Word], n: usize) -> bool {
    let from = n.checked_sub(1).map_or(0, |before| words[before].end);
    piece[from..words[n].start].contains(['”', '"', '’'])
}

/// The phrases that come at least `MOST_TIMES` in the pieces, the most
/// often first, each as it was first written, with how often. Phrases are
/// told apart by their words alone, whatever their capitals and the marks
/// between them, and do not run across the end of a sentence; one that
/// runs on from a phrase already named is part of it, and not named again.
fn repeated(pieces: &[String], names: &HashSet<String>) -> Vec<(String, usize)> {
    // Each phrase with how often it comes, when it first came, and its
    // words as written there: what a reader is taken to.
    let mut counted: HashMap<Vec<String>, (usize, usize, String)> = HashMap::new();
    let mut seen = 0;
    for piece in pieces {
        let mut sentence: Vec<Word> = Vec::new();
        for word in words_of(piece) {
            if word.starts_sentence {
                sentence.clear();
            }
            sentence.push(word);
            if sentence.len() >= PHRASE_WORDS {
                let last = &sentence[sentence.len() - PHRASE_WORDS..];
                let phrase: Vec<String> = last.iter().map(plain_word).collect();
                let written = || piece[last[0].start..last[PHRASE_WORDS - 1].end].to_string();
                counted.entry(phrase).or_insert_with(|| (0, seen, written())).0 += 1;
                seen += 1;
            }
        }
    }
    let mut often: Vec<(Vec<String>, usize, usize, String)> = counted
        .into_iter()
        .filter(|(phrase, (times, ..))| {
            // A name said again is the story's place or person, not a
            // habit of the prose: its words do not make a phrase stand out.
            *times >= MOST_TIMES
                && phrase
                    .iter()
                    .filter(|word| !COMMON.contains(&word.as_str()) && !names.contains(word.as_str()))
                    .count()
                    >= 2
        })
        .map(|(phrase, (times, first, written))| (phrase, times, first, written))
        .collect();
    often.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)));
    let mut named: Vec<(String, usize)> = Vec::new();
    // Every phrase named, or running on from one that was: those after it
    // may run on from it in turn, so a whole sentence said again is named
    // once, by its first words.
    let mut covered: Vec<Vec<String>> = Vec::new();
    for (phrase, times, _, written) in often {
        if !covered.iter().any(|other| runs_on(other, &phrase)) {
            if named.len() == MOST_PHRASES {
                break;
            }
            named.push((written, times));
        }
        covered.push(phrase);
    }
    named
}

/// The words of every name in the story, and every alias, lower case:
/// the Hall of Ashes said three times is the place, not a repeated phrase.
fn name_words_of(world: &World) -> HashSet<String> {
    let mut words = HashSet::new();
    for object in world.all() {
        words.extend(name_words(world.name(&object.id)));
        if let Some(aliases) = world.text(&object.id, "aliases") {
            words.extend(name_words(aliases));
        }
    }
    words
}

/// Whether one phrase runs on from the other by a word, as the phrases of
/// a longer one said again do: `shook her head slowly` and `her head
/// slowly and`.
fn runs_on(one: &[String], other: &[String]) -> bool {
    one[1..] == other[..PHRASE_WORDS - 1] || other[1..] == one[..PHRASE_WORDS - 1]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> Vec<Span> {
        vec![Span {
            text: text.to_string(),
            emphasis: false,
        }]
    }

    #[test]
    fn speech_and_italics_are_kept_out_of_the_narration() {
        assert_eq!(
            narration_of(&plain("“I can’t,” she said. “Not today.” The tide turned.")),
            vec!["she said.", "The tide turned."]
        );
        assert_eq!(
            narration_of(&plain("He said \"I will\" and left.")),
            vec!["He said", "and left."]
        );
        // A closing mark inside a word is an apostrophe, not the end.
        assert_eq!(
            narration_of(&plain("‘I don’t know,’ said Bram. The girls’ coats hung.")),
            vec!["said Bram. The girls’ coats hung."]
        );
        let spans = vec![
            Span {
                text: "She thought: ".to_string(),
                emphasis: false,
            },
            Span {
                text: "I am done.".to_string(),
                emphasis: true,
            },
            Span {
                text: " Then she slept.".to_string(),
                emphasis: false,
            },
        ];
        assert_eq!(narration_of(&spans), vec!["She thought:", "Then she slept."]);
    }

    #[test]
    fn a_phrase_said_again_and_again_is_named_once_and_common_words_are_not() {
        let pieces: Vec<String> = [
            "She shook her head slowly. It was as if the sea had gone.",
            "She shook her head slowly. It was as if the sky had gone.",
            "She shook her head slowly, and it was as if nothing had gone.",
        ]
        .iter()
        .map(|piece| piece.to_string())
        .collect();
        // As first written, for the reader to be taken to.
        assert_eq!(
            repeated(&pieces, &HashSet::new()),
            vec![("She shook her head".to_string(), 3)]
        );
    }

    #[test]
    fn a_sentence_said_again_is_one_finding_as_written_with_its_commas() {
        let pieces: Vec<String> = (0..3)
            .map(|n| format!("Day {n} came. The grey tide, rising slowly at the quay, took the boats."))
            .collect();
        // A whole sentence in common: its phrases run on from its first.
        assert_eq!(
            repeated(&pieces, &HashSet::new()),
            vec![("The grey tide, rising".to_string(), 3)]
        );
    }
}

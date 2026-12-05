//! Prose measured: its words, how long its sentences run in words and its
//! paragraphs in sentences. (TEXT-010, D-032)
//!
//! The targets are for narration, so speech is set apart: what is inside
//! quotation marks is not counted into a sentence, and a paragraph with
//! speech in it is dialogue and is left out of the paragraphs. Quoted
//! blocks and verse are someone else's words on the page, and are counted
//! only as words. Pure.

use crate::prose::{self, Block};

/// What a scene's prose measures.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measure {
    pub words: i64,
    /// The length in words of each sentence of narration, in order.
    pub sentences: Vec<usize>,
    /// The length in sentences of each paragraph of narration alone.
    pub paragraphs: Vec<usize>,
}

/// What ends a sentence.
const TERMINAL: &[char] = &['.', '!', '?', '…'];

/// Words a full stop follows without ending the sentence, lower case.
const ABBREVIATIONS: &[&str] = &[
    "mr", "mrs", "ms", "dr", "st", "mt", "jr", "sr", "prof", "capt", "col", "gen", "lt", "sgt", "rev", "no", "vs",
    "etc", "e.g", "i.e", "fr", "hon",
];

/// Measure a scene's prose, as it is kept (TEXT-007).
pub fn measure(text: &str) -> Measure {
    let mut measured = Measure {
        words: prose::count_words(text),
        ..Measure::default()
    };
    for block in prose::parse(text) {
        let Block::Paragraph(spans) = block else { continue };
        let (lengths, spoken) = sentences(&prose::plain(&spans));
        if !spoken && !lengths.is_empty() {
            measured.paragraphs.push(lengths.len());
        }
        measured.sentences.extend(lengths);
    }
    measured
}

/// The sentences of narration in one paragraph, each as its length in
/// words, and whether anyone speaks in it.
fn sentences(paragraph: &str) -> (Vec<usize>, bool) {
    let chars: Vec<char> = paragraph.chars().collect();
    let mut lengths = Vec::new();
    let mut current = String::new();
    // The mark that will close the speech now being read, if any.
    let mut speech: Option<char> = None;
    let mut spoken = false;
    let mut last_spoken = ' ';
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        let before = at.checked_sub(1).map(|i| chars[i]);
        let after = chars.get(at + 1).copied();
        match speech {
            Some(closer) => {
                if closes(c, closer, after) {
                    speech = None;
                    // `“Wait.” Then he left.`: the speech ended a sentence,
                    // and the narration starts another.
                    if TERMINAL.contains(&last_spoken) && next_starts_upper(&chars[at + 1..]) {
                        end(&mut current, &mut lengths);
                    }
                } else if !c.is_whitespace() {
                    last_spoken = c;
                }
            }
            None => {
                if let Some(closer) = opens(c, before) {
                    speech = Some(closer);
                    spoken = true;
                    last_spoken = ' ';
                } else {
                    current.push(c);
                    let ends = after.is_none_or(|next| next.is_whitespace() || next == ')' || next == ']');
                    if TERMINAL.contains(&c) && ends && !(c == '.' && abbreviated(&current)) {
                        end(&mut current, &mut lengths);
                    }
                }
            }
        }
        at += 1;
    }
    end(&mut current, &mut lengths);
    (lengths, spoken)
}

/// The mark that closes speech opened by `c`, if `c` opens speech. A
/// single quote, curly or straight, opens it only where a word could
/// start, since the mark that closes it is an apostrophe inside a word.
pub(super) fn opens(c: char, before: Option<char>) -> Option<char> {
    let word_could_start = before.is_none_or(|b| b.is_whitespace() || "([—–-".contains(b));
    match c {
        '“' => Some('”'),
        '"' => Some('"'),
        '‘' if word_could_start => Some('’'),
        '\'' if word_could_start => Some('\''),
        _ => None,
    }
}

/// Whether `c` closes speech that `closer` closes: a single quote does
/// only where it is not an apostrophe inside a word.
pub(super) fn closes(c: char, closer: char, after: Option<char>) -> bool {
    c == closer && (!matches!(closer, '’' | '\'') || !after.is_some_and(char::is_alphanumeric))
}

/// Whether the next word after `rest` starts with a capital.
fn next_starts_upper(rest: &[char]) -> bool {
    rest.iter()
        .find(|c| c.is_alphanumeric() || "“\"‘'".contains(**c))
        .is_some_and(|c| c.is_uppercase() || "“\"‘'".contains(*c))
}

/// Whether the full stop at the end of `sentence` follows an abbreviation
/// or an initial rather than ending it.
fn abbreviated(sentence: &str) -> bool {
    let word = sentence
        .trim_end_matches('.')
        .rsplit(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("");
    let mut letters = word.chars();
    let initial = matches!((letters.next(), letters.next()), (Some(first), None) if first.is_uppercase());
    initial || ABBREVIATIONS.contains(&word.to_lowercase().as_str())
}

/// Close the sentence being read, if it has any words.
fn end(current: &mut String, lengths: &mut Vec<usize>) {
    let words = prose::count_words(current);
    if words > 0 {
        lengths.push(words as usize);
    }
    current.clear();
}

/// The middle value of `values`: the lower of the two middle ones when
/// there is an even number. `None` for none.
pub fn median(values: &[usize]) -> Option<usize> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted.get(sorted.len().saturating_sub(1) / 2).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narration_is_cut_into_sentences_at_their_ends() {
        let measured = measure("The quay fell. She ran to the stair, and down it!\n\nWho saw? Nobody.");
        assert_eq!(measured.sentences, vec![3, 8, 2, 1]);
        assert_eq!(measured.paragraphs, vec![2, 2]);
        assert_eq!(measured.words, 14);
    }

    #[test]
    fn an_abbreviation_or_an_initial_does_not_end_a_sentence() {
        assert_eq!(
            measure("Mr. Vale met J. Harrow at St. Agnes. Then rain.").sentences,
            vec![8, 2]
        );
    }

    #[test]
    fn speech_is_left_out_of_sentences_and_makes_its_paragraph_dialogue() {
        let measured = measure("“Come in,” she said. “The tea is hot.”\n\nHe stood a while.");
        assert_eq!(measured.sentences, vec![2, 4]);
        assert_eq!(measured.paragraphs, vec![1], "the paragraph with speech is dialogue");
        // A speech that ends a sentence ends the narration's too.
        assert_eq!(measure("He said, “Wait.” Then he left the room.").sentences, vec![2, 5]);
        // An apostrophe inside a word does not close a quotation.
        assert_eq!(measure("She said, ‘Don’t go.’ He went anyway.").sentences, vec![2, 3]);
    }

    #[test]
    fn quoted_blocks_and_verse_are_words_but_not_sentences() {
        let measured = measure("She read it.\n\n> Come at once. All is lost.\n\n| The tide comes in.");
        assert_eq!(measured.sentences, vec![3]);
        assert_eq!(measured.words, 13);
    }

    #[test]
    fn the_median_is_the_middle_value() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[9, 1, 5]), Some(5));
        assert_eq!(median(&[4, 1, 3, 2]), Some(2));
    }
}

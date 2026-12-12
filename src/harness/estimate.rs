//! What a step is expected to take, in tokens and money, worked out here
//! before anything is sent. No vendor is asked to count the tokens: that
//! would send it the story before the author agrees to the run. (SAFE-015,
//! SAFE-016)
//!
//! A brief is measured in characters, which say how many tokens it is
//! well enough. What a model writes is the uncertain part: how long it
//! runs and how much it thinks first. So that is learned from the
//! story's own versions, model by model, once there are enough of them.
//! (D-031)

use crate::provider::{Model, Usage, Wire};
use crate::tools::ModelUse;

/// A scene with no word target is planned at this length.
pub const SCENE_WORDS: u64 = 1_500;

/// Vendors keep nothing shorter than this in a prompt cache, in tokens:
/// a shorter shared part is sent in full every time.
pub const CACHE_MIN: u64 = 1_024;

/// Characters to a word in a brief, its markup and short lines included.
const CHARS_PER_WORD: f64 = 5.0;

/// Room in the estimate of what a model writes: models run past their
/// target as often as short of it.
const OVER: f64 = 1.3;

/// Tokens a model may spend thinking before it writes, or on the few
/// words around the prose, beyond the prose itself.
const AROUND: u64 = 500;

/// A model's own versions teach the estimate once they hold this many
/// tokens written: two or three scenes.
const ENOUGH_TO_LEARN: i64 = 3_000;

/// Tokens a vendor counts for a word of English, before the story's own
/// versions can say: a tokenizer makes an ordinary word one token or a
/// little more, and some newer ones make more.
fn tokens_per_word(wire: Wire) -> f64 {
    match wire {
        Wire::Anthropic => 1.8,
        Wire::OpenAi | Wire::Gemini => 1.35,
        Wire::Compatible | Wire::Agent => 1.5,
    }
}

/// How many tokens a model is expected to count, for what it is sent and
/// for what it writes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ratios {
    /// Tokens for each character sent.
    pub input: f64,
    /// Tokens for each word written, thinking included.
    pub output: f64,
    /// Whether `output` was learned from the story's own versions.
    pub learned: bool,
}

/// The ratios for `model`, learned from what its versions in this story
/// came to where there are enough of them.
pub fn ratios(model: &Model, history: &[ModelUse]) -> Ratios {
    let per_word = tokens_per_word(model.wire);
    let mut ratios = Ratios {
        input: per_word / CHARS_PER_WORD,
        output: per_word,
        learned: false,
    };
    let signature = model.signature();
    if let Some(used) = history.iter().find(|used| used.name == signature)
        && used.tokens_out >= ENOUGH_TO_LEARN
        && used.words > 0
    {
        ratios.output = used.tokens_out as f64 / used.words as f64;
        ratios.learned = true;
    }
    ratios
}

/// Whether a step is the first of its model in the run, which writes the
/// shared part of the brief to the vendor's cache, or a later one, which
/// reads it back. (MODEL-008)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cache {
    Writes,
    Reads,
}

/// What sending `chars` characters, of which the first `stable` are the
/// part every scene shares, and writing `words` words is expected to take.
pub fn usage(ratios: Ratios, chars: usize, stable: usize, cache: Cache, words: u64) -> Usage {
    let input = (chars as f64 * ratios.input).ceil() as u64;
    let shared = (stable as f64 * ratios.input).ceil() as u64;
    let (cache_read, cache_write) = match cache {
        _ if shared < CACHE_MIN => (0, 0),
        Cache::Writes => (0, shared),
        Cache::Reads => (shared, 0),
    };
    Usage {
        input,
        output: written(ratios, words),
        cache_read,
        cache_write,
    }
}

/// Tokens expected for writing `words` words.
pub fn written(ratios: Ratios, words: u64) -> u64 {
    (words as f64 * ratios.output * OVER).ceil() as u64 + AROUND
}

/// Tokens for `words` words of text already written, as a vendor would
/// count them: to measure an answer while it is still arriving.
pub fn counted(ratios: Ratios, words: u64) -> u64 {
    (words as f64 * ratios.output).ceil() as u64
}

/// The characters `words` words of prose run to, for a reading that will
/// be sent the prose once it is written.
pub fn chars_of_words(words: u64) -> usize {
    (words as f64 * CHARS_PER_WORD).ceil() as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::KeySource;

    fn model(wire: Wire) -> Model {
        Model {
            name: "m".to_string(),
            wire,
            id: "some-model".to_string(),
            url: "https://example.test".to_string(),
            command: String::new(),
            vendor: "Vendor".to_string(),
            key: KeySource::None,
            prices: None,
            context: None,
            max_output: None,
            tools: None,
            said: Default::default(),
        }
    }

    #[test]
    fn a_model_with_enough_versions_teaches_the_estimate_how_much_it_writes() {
        let model = model(Wire::Anthropic);
        let few = [ModelUse {
            name: model.signature(),
            versions: 1,
            words: 1_000,
            tokens_out: 2_000,
        }];
        assert!(!ratios(&model, &few).learned);
        let enough = [ModelUse {
            name: model.signature(),
            versions: 3,
            words: 3_000,
            tokens_out: 6_000,
        }];
        let learned = ratios(&model, &enough);
        assert!(learned.learned);
        assert_eq!(learned.output, 2.0);
    }

    #[test]
    fn the_shared_part_is_cached_only_when_it_is_long_enough() {
        let ratios = Ratios {
            input: 0.25,
            output: 1.0,
            learned: false,
        };
        let short = usage(ratios, 8_000, 2_000, Cache::Reads, 1_000);
        assert_eq!((short.input, short.cache_read), (2_000, 0));
        let long = usage(ratios, 8_000, 6_000, Cache::Reads, 1_000);
        assert_eq!((long.cache_read, long.cache_write), (1_500, 0));
        let first = usage(ratios, 8_000, 6_000, Cache::Writes, 1_000);
        assert_eq!((first.cache_read, first.cache_write), (0, 1_500));
        assert_eq!(first.output, 1_300 + AROUND);
    }
}

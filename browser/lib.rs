// Build from repository root with the wasm32-unknown-unknown Rust target installed.
// rustc --edition 2024 --crate-type cdylib --target wasm32-unknown-unknown -C opt-level=z -C panic=abort -C lto=yes -C strip=symbols browser/lib.rs -o storypnt.wasm
// node browser/smoke.mjs storypnt.wasm
#[path = "../src/check/measure.rs"]
mod measure;
#[path = "../src/prose.rs"]
mod prose;

fn analyze(text: &str) -> String {
    if text.trim().is_empty() {
        return "Paste a scene to measure its narration.".into();
    }
    let reading = measure::measure(text);
    let breaks = prose::parse(text)
        .iter()
        .filter(|block| matches!(block, prose::Block::SceneBreak))
        .count();
    let mut out = format!(
        "Words in draft    {}\nScene breaks      {}\n\nNarration\nSentences         {}\nProse paragraphs  {}",
        reading.words,
        breaks,
        reading.sentences.len(),
        reading.paragraphs.len()
    );
    if let Some(median) = measure::median(&reading.sentences) {
        let longest = reading.sentences.iter().copied().max().unwrap_or_default();
        let rhythm = reading
            .sentences
            .iter()
            .take(32)
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(" · ");
        let more = if reading.sentences.len() > 32 { " …" } else { "" };
        out.push_str(&format!(
            "\nMedian length     {median} words\nLongest sentence  {longest} words\n\nWords per sentence\n{rhythm}{more}"
        ));
    }
    out.push_str("\n\nSpeech, block quotes and verse count toward total words only. Paragraphs with speech are excluded from the paragraph count.");
    out
}

#[cfg(test)]
mod browser_tests {
    use super::*;

    #[test]
    fn distinguishes_speech_and_verse_from_narration() {
        let report = analyze("One small bird. It sang.\n\n“Hello!”\n\n***\n\n| Silent skies");
        assert!(report.contains("Words in draft    8"));
        assert!(report.contains("Scene breaks      1"));
        assert!(report.contains("3 · 2"));
    }
}
use std::cell::RefCell;

const LIMIT: usize = 16_384;

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

// SAFETY: This standalone Wasm module owns these four unique export names.
// All arguments are integers. Input and output stay in Rust-owned storage.
#[unsafe(no_mangle)]
pub extern "C" fn clear() {
    INPUT.with_borrow_mut(Vec::clear);
    OUTPUT.with_borrow_mut(Vec::clear);
}

// SAFETY: Unique standalone export as above. No caller pointers.
#[unsafe(no_mangle)]
pub extern "C" fn push(byte: u32) {
    INPUT.with_borrow_mut(|input| {
        if input.len() <= LIMIT {
            // One byte past the limit signals overflow without silently truncating.
            input.push(u8::try_from(byte).unwrap_or(0xff));
        }
    });
}

// SAFETY: Unique standalone export as above. No caller pointers.
#[unsafe(no_mangle)]
pub extern "C" fn run() -> u32 {
    let result = INPUT.with_borrow(|bytes| {
        if bytes.len() > LIMIT {
            return "Keep the input to 16,384 UTF-8 bytes or fewer.".to_owned();
        }
        match std::str::from_utf8(bytes) {
            Ok(input) => analyze(input),
            Err(_) => "Input must be valid UTF-8.".to_owned(),
        }
    });
    let len = result.len();
    OUTPUT.with_borrow_mut(|bytes| *bytes = result.into_bytes());
    len as u32
}

// SAFETY: Unique standalone export as above. Indexing is bounds checked.
#[unsafe(no_mangle)]
pub extern "C" fn get(index: u32) -> u32 {
    OUTPUT.with_borrow(|bytes| bytes.get(index as usize).copied().unwrap_or(0).into())
}

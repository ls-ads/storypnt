//! Places in a document as the protocol gives them, a line and a count of
//! UTF-16 units, and the files documents are, as `file:` URIs. Pure.

use std::path::{Path, PathBuf};

/// The byte offset of a line and UTF-16 column; past the end of a line,
/// its end; past the last line, the end of the text.
pub fn offset(text: &str, line: usize, column: usize) -> usize {
    let mut start = 0;
    for _ in 0..line {
        match text[start..].find('\n') {
            Some(at) => start += at + 1,
            None => return text.len(),
        }
    }
    let end = text[start..].find('\n').map_or(text.len(), |at| start + at);
    let mut units = 0;
    for (at, character) in text[start..end].char_indices() {
        if units >= column {
            return start + at;
        }
        units += character.len_utf16();
    }
    end
}

/// The line and UTF-16 column of a byte offset.
pub fn position(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count();
    let start = before.rfind('\n').map_or(0, |at| at + 1);
    (line, before[start..].encode_utf16().count())
}

/// Whether a character belongs to a word, as a name is matched in prose.
pub fn in_word(character: char) -> bool {
    character.is_alphanumeric() || character == '\'' || character == '’' || character == '-'
}

/// The start of the word that ends at `offset`, for completing it.
pub fn word_start(text: &str, offset: usize) -> usize {
    text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, character)| in_word(*character))
        .last()
        .map_or(offset, |(at, _)| at)
}

/// Each place `name` stands in `text` as whole words, by byte range.
pub fn mentions(text: &str, name: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    if name.is_empty() {
        return found;
    }
    let mut from = 0;
    while let Some(at) = text[from..].find(name) {
        let start = from + at;
        let end = start + name.len();
        let before = text[..start].chars().next_back().is_none_or(|c| !in_word(c));
        let after = text[end..].chars().next().is_none_or(|c| !in_word(c));
        if before && after {
            found.push((start, end));
        }
        from = start + name.chars().next().map_or(1, char::len_utf8);
    }
    found
}

/// Where words stand in `text`, word for word as `words` has them with
/// any spacing between: the first such run, by byte range.
pub fn run_of_words(text: &str, words: &str) -> Option<(usize, usize)> {
    let wanted: Vec<&str> = words.split_whitespace().collect();
    if wanted.is_empty() {
        return None;
    }
    let mut tokens = Vec::new();
    let mut start = None;
    for (at, character) in text.char_indices() {
        match (character.is_whitespace(), start) {
            (false, None) => start = Some(at),
            (true, Some(from)) => {
                tokens.push((from, at));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        tokens.push((from, text.len()));
    }
    tokens.windows(wanted.len()).find_map(|window| {
        let same = window
            .iter()
            .zip(&wanted)
            .all(|((from, to), word)| &text[*from..*to] == *word);
        same.then(|| (window[0].0, window[wanted.len() - 1].1))
    })
}

/// The file a `file:` URI names.
pub fn path_of(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let mut bytes = Vec::new();
    let mut chars = rest.bytes();
    while let Some(byte) = chars.next() {
        if byte == b'%' {
            let high = (chars.next()? as char).to_digit(16)?;
            let low = (chars.next()? as char).to_digit(16)?;
            bytes.push((high * 16 + low) as u8);
        } else {
            bytes.push(byte);
        }
    }
    let path = String::from_utf8(bytes).ok()?;
    // `file:///C:/x` names `C:/x` on Windows.
    let path = match path.as_bytes() {
        [b'/', drive, b':', ..] if cfg!(windows) && drive.is_ascii_alphabetic() => path[1..].to_string(),
        _ => path,
    };
    Some(PathBuf::from(path))
}

/// The `file:` URI of a file.
pub fn uri_of(path: &Path) -> String {
    let whole = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let shown = whole.to_string_lossy().replace('\\', "/");
    // Windows' own long form says nothing an editor needs.
    let shown = shown.strip_prefix("//?/").unwrap_or(&shown);
    let mut uri = String::from(if shown.starts_with('/') { "file://" } else { "file:///" });
    for byte in shown.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(byte as char);
        } else if byte == b':' && uri.len() <= "file:///C".len() {
            uri.push(':');
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_count_utf16_units() {
        let text = "one\nMira’s 😀 lamp\n";
        assert_eq!(offset(text, 1, 0), 4);
        // The emoji is two units and four bytes.
        let lamp = text.find("lamp").unwrap();
        assert_eq!(offset(text, 1, 10), lamp);
        assert_eq!(position(text, lamp), (1, 10));
        assert_eq!(offset(text, 1, 99), text.len() - 1);
        assert_eq!(offset(text, 9, 0), text.len());
    }

    #[test]
    fn a_name_is_found_only_as_whole_words() {
        let text = "Mira met Miranda. Mira left.";
        assert_eq!(mentions(text, "Mira"), [(0, 4), (18, 22)]);
        assert_eq!(word_start(text, 13), 9);
    }

    #[test]
    fn words_are_found_across_line_breaks() {
        let text = "The stair\ngave   way under her.";
        let (from, to) = run_of_words(text, "stair gave way").unwrap();
        assert_eq!(&text[from..to], "stair\ngave   way");
        assert_eq!(run_of_words(text, "gave it"), None);
    }

    #[test]
    fn a_uri_names_its_file() {
        #[cfg(windows)]
        assert_eq!(path_of("file:///C:/a%20b/c.md"), Some(PathBuf::from("C:/a b/c.md")));
        #[cfg(not(windows))]
        assert_eq!(path_of("file:///a%20b/c.md"), Some(PathBuf::from("/a b/c.md")));
        assert_eq!(path_of("untitled:1"), None);
    }
}

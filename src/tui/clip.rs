//! Copying to the system clipboard with the OSC 52 escape sequence, which
//! the terminal acts on: it travels through SSH, where a clipboard program
//! on this machine could not reach the author's. Inside tmux it needs
//! `set -g set-clipboard on`. (NAV-006)

/// The most text sent to the clipboard at once, in bytes. Terminals cap
/// what they take through OSC 52, each at its own size, and drop anything
/// longer without a word. Past this size storypnt says it will not send,
/// rather than say it sent what may well be dropped. (NAV-006)
pub const MOST: usize = 75_000;

/// The escape sequence that asks the terminal to put `text` on the
/// clipboard.
pub fn osc52(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", base64(text.as_bytes()))
}

/// Standard base64, with padding.
pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        // Pack up to three bytes into 24 bits, then give four 6-bit digits.
        let packed = group.iter().fold(0u32, |acc, &b| (acc << 8) | u32::from(b)) << (8 * (3 - group.len()));
        for digit in 0..4 {
            if digit <= group.len() {
                encoded.push(ALPHABET[(packed >> (18 - 6 * digit)) as usize & 63] as char);
            } else {
                encoded.push('=');
            }
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        for (plain, encoded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(plain.as_bytes()), encoded);
        }
    }

    #[test]
    fn the_sequence_is_the_one_terminals_know() {
        assert_eq!(osc52("Ada"), "\x1b]52;c;QWRh\x07");
    }
}

//! Names storypnt makes for files from what the story calls things: a
//! title cleaned down to letters, digits and hyphens, so that nothing read
//! from a story can become a path of its own, or a name that some system
//! will not take. (SAFE-008)

/// The longest a cleaned title runs in a file's name.
const LONGEST: usize = 40;

/// A title as part of a file name: lower-case letters and digits, with a
/// hyphen for each run of anything else, cut short; `scene` if nothing is
/// left.
pub fn file_title(title: &str) -> String {
    let mut cleaned = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            cleaned.push(c.to_ascii_lowercase());
        } else if c != '\'' && c != '’' && !cleaned.is_empty() && !cleaned.ends_with('-') {
            cleaned.push('-');
        }
    }
    let cut: String = cleaned.chars().take(LONGEST).collect();
    let cut = cut.trim_matches('-');
    if cut.is_empty() {
        "scene".to_string()
    } else {
        cut.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_is_cleaned_to_letters_digits_and_hyphens() {
        assert_eq!(file_title("Ada's Letter"), "adas-letter");
        assert_eq!(file_title("../../etc/passwd"), "etc-passwd");
        assert_eq!(file_title("C:\\Windows\\System32"), "c-windows-system32");
        assert_eq!(file_title("Café — au lait!"), "caf-au-lait");
        assert_eq!(file_title("…"), "scene");
        assert_eq!(file_title(&"long ".repeat(20)).len(), 39);
    }
}

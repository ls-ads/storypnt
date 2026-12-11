//! The language a story is written in, read from its `spelling`, which the
//! author may write as a tag (`en-GB`) or in words (`English (UK)`). The
//! exports mark the book with it and set its quotation marks by it, and the
//! checks that read prose as English run only when it is English. Reading
//! it in one place keeps the two from disagreeing about a story. Pure.

/// Countries written alone for the English spoken there.
const COUNTRIES: &[(&str, &str)] = &[
    ("UK", "en-GB"),
    ("GB", "en-GB"),
    ("US", "en-US"),
    ("USA", "en-US"),
    ("CA", "en-CA"),
    ("AU", "en-AU"),
    ("NZ", "en-NZ"),
    ("IE", "en-IE"),
    ("IN", "en-IN"),
    ("ZA", "en-ZA"),
];

/// The language `spelling` names, as a BCP 47 tag (`en-GB`). `None` when
/// it names no language storypnt knows.
pub fn tag(spelling: &str) -> Option<String> {
    // `en_US` is how a locale is written on Unix; a tag takes a hyphen.
    let typed = spelling.trim().replace('_', "-");
    // A country alone, in capitals, as the spelling field's own hint has
    // it (English (UK)): the English of that country. Without this, `UK`
    // would pass for a tag and mark the book as Ukrainian, whose tag is
    // `uk`, and `US` or `GB` would name no language at all.
    if let Some((_, tag)) = COUNTRIES.iter().find(|(country, _)| *country == typed) {
        return Some((*tag).to_string());
    }
    if is_tag(&typed) {
        return Some(typed);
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

/// Whether prose in a story with this `spelling` is read as English: when
/// no spelling is set, or it names English, in words or as a tag.
pub fn is_english(spelling: Option<&str>) -> bool {
    match spelling.map(str::trim) {
        None | Some("") => true,
        Some(spelling) => tag(spelling).is_some_and(|tag| primary(&tag) == "en"),
    }
}

/// The language of a tag, less its country or script: `en` for `en-GB`.
pub fn primary(tag: &str) -> String {
    tag.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase()
}

/// Whether `text` is written as a language tag: two or three letters,
/// then any parts after hyphens (`en`, `en-GB`, `es-419`, `zh-Hant`).
pub fn is_tag(text: &str) -> bool {
    let mut parts = text.split('-');
    let first = parts.next().unwrap_or_default();
    (2..=3).contains(&first.len())
        && first.chars().all(|c| c.is_ascii_alphabetic())
        && parts.all(|part| (2..=8).contains(&part.len()) && part.chars().all(|c| c.is_ascii_alphanumeric()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_is_read_from_a_tag_or_from_words() {
        assert_eq!(tag("en-GB").as_deref(), Some("en-GB"));
        assert_eq!(tag("en_US").as_deref(), Some("en-US"));
        assert_eq!(tag("es-419").as_deref(), Some("es-419"));
        assert_eq!(tag("English (UK)").as_deref(), Some("en-GB"));
        assert_eq!(tag("English (US)").as_deref(), Some("en-US"));
        assert_eq!(tag("British English").as_deref(), Some("en-GB"));
        assert_eq!(tag("English").as_deref(), Some("en"));
        assert_eq!(tag("English (Australia)").as_deref(), Some("en-AU"));
        assert_eq!(tag("Brazilian Portuguese").as_deref(), Some("pt-BR"));
        assert_eq!(tag("français").as_deref(), Some("fr"));
        assert_eq!(tag("Deutsch").as_deref(), Some("de"));
        assert_eq!(tag("Norsk").as_deref(), Some("nb"));
        assert_eq!(tag("UK").as_deref(), Some("en-GB"));
        assert_eq!(tag("US").as_deref(), Some("en-US"));
        // A language's own tag, in small letters, is still that language.
        assert_eq!(tag("uk").as_deref(), Some("uk"));
        assert_eq!(tag("ca").as_deref(), Some("ca"));
        assert_eq!(tag("Klingon"), None);
        assert_eq!(tag(""), None);
    }

    #[test]
    fn english_in_words_or_as_a_tag_is_english() {
        for spelling in [
            "English (UK)",
            "en-GB",
            "en",
            "EN-us",
            "en_US",
            "British",
            "American English",
        ] {
            assert!(is_english(Some(spelling)), "{spelling}");
        }
        // No spelling set reads as English, as most stories are.
        assert!(is_english(None));
        assert!(is_english(Some("  ")));
        for spelling in ["Deutsch", "fr-CA", "Norwegian", "Klingon"] {
            assert!(!is_english(Some(spelling)), "{spelling}");
        }
    }
}

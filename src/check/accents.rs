//! Accents written apart from their letters, as some editors and file
//! systems write them: `e` and then a combining diaeresis, for `ë`. A name
//! is the same name written either way, so words are compared with each
//! letter and its accent made the one letter they stand for. The letters
//! of the Latin alphabets of Europe are made so; any other is compared as
//! it is written. Pure.

use std::borrow::Cow;

use crate::prose::is_accent;

/// Each accent, the letters it is written over or under, and the letter
/// each of them makes with it, in the same order.
const MADE: &[(char, &str, &str)] = &[
    ('\u{300}', "AEINOUaeinou", "ÀÈÌǸÒÙàèìǹòù"), // grave
    ('\u{301}', "ACEGILNORSUYZacegilnorsuyz", "ÁĆÉǴÍĹŃÓŔŚÚÝŹáćéǵíĺńóŕśúýź"), // acute
    ('\u{302}', "ACEGHIJOSUWYaceghijosuwy", "ÂĈÊĜĤÎĴÔŜÛŴŶâĉêĝĥîĵôŝûŵŷ"), // circumflex
    ('\u{303}', "AINOUainou", "ÃĨÑÕŨãĩñõũ"),     // tilde
    ('\u{304}', "AEIOUYaeiouy", "ĀĒĪŌŪȲāēīōūȳ"), // macron
    ('\u{306}', "AEGIOUaegiou", "ĂĔĞĬŎŬăĕğĭŏŭ"), // breve
    ('\u{307}', "ACEGIOZacegoz", "ȦĊĖĠİȮŻȧċėġȯż"), // dot above
    ('\u{308}', "AEIOUYaeiouy", "ÄËÏÖÜŸäëïöüÿ"), // diaeresis
    ('\u{30A}', "AUau", "ÅŮåů"),                 // ring above
    ('\u{30B}', "OUou", "ŐŰőű"),                 // double acute
    (
        '\u{30C}',
        "ACDEGHIKLNORSTUZacdeghijklnorstuz",
        "ǍČĎĚǦȞǏǨĽŇǑŘŠŤǓŽǎčďěǧȟǐǰǩľňǒřšťǔž",
    ), // caron
    ('\u{326}', "STst", "ȘȚșț"),                 // comma below
    ('\u{327}', "CEGKLNRSTcegklnrst", "ÇȨĢĶĻŅŖŞŢçȩģķļņŗşţ"), // cedilla
    ('\u{328}', "AEIOUaeiou", "ĄĘĮǪŲąęįǫų"),     // ogonek
];

/// `text` with each letter and the accent written after it made the one
/// letter they stand for, where there is one.
pub(super) fn composed(text: &str) -> Cow<'_, str> {
    if !text.chars().any(is_accent) {
        return Cow::Borrowed(text);
    }
    let mut made = String::with_capacity(text.len());
    for c in text.chars() {
        match made.chars().next_back().and_then(|letter| letter_with(letter, c)) {
            Some(one) => {
                made.pop();
                made.push(one);
            }
            None => made.push(c),
        }
    }
    Cow::Owned(made)
}

/// The one letter `letter` and `accent` stand for, if there is one.
fn letter_with(letter: char, accent: char) -> Option<char> {
    let (_, letters, made) = MADE.iter().find(|(mark, ..)| *mark == accent)?;
    let at = letters.chars().position(|c| c == letter)?;
    made.chars().nth(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_and_its_accent_written_apart_are_the_one_letter() {
        assert_eq!(composed("Zoe\u{308}"), "Zoë");
        assert_eq!(composed("Franc\u{327}ois Dvor\u{30C}a\u{301}k"), "François Dvořák");
        // Already the one letter, or an accent no letter is made with here.
        assert!(matches!(composed("Zoë"), Cow::Borrowed("Zoë")));
        assert_eq!(composed("q\u{308}"), "q\u{308}");
    }

    #[test]
    fn every_accent_makes_one_letter_with_each_it_is_written_with() {
        for (accent, letters, made) in MADE {
            assert!(is_accent(*accent), "{accent:?}");
            assert_eq!(letters.chars().count(), made.chars().count(), "{accent:?}");
        }
    }
}

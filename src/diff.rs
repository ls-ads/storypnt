//! What differs between two versions of a scene's prose, word by word: what
//! the author reads when comparing them. (TEXT-006)
//!
//! The paragraphs are matched first, so a paragraph left alone is passed
//! over whole; then, where paragraphs differ, their words. Both use the
//! shortest-edit method of Myers (1986), which finds the fewest words to
//! take out and put in. Finding them costs more the more there are, so past
//! `MOST_CHANGES` a passage is compared paragraph by paragraph: one for one
//! if it kept its number of paragraphs, as a scene tightened throughout
//! does, and otherwise each paragraph with the one most like it, found by
//! the same method with "alike" for "the same". A paragraph like none is
//! shown taken out whole or put in whole: it was rewritten.
//!
//! The fewest changes are not always the clearest: two different sentences
//! share a "the". A run of kept words shorter than the changes on both
//! sides of it is shown taken out and put back in with them.
//!
//! Line breaks inside a paragraph are not kept, as prose does not keep them,
//! except before a quoted line or a line of verse, whose shape they are.

use std::collections::HashMap;

/// One word or break of a comparison, and which side it is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub token: Token,
    pub change: Change,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Token {
    Word(String),
    /// A line break kept: before a quoted line or a line of verse.
    Line,
    /// The break between two paragraphs.
    Paragraph,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// In both versions.
    Same,
    /// Only in the older: taken out.
    Gone,
    /// Only in the newer: put in.
    New,
}

/// Past this many words taken out and put in, a passage is not searched
/// further for the words it kept: the search grows with the square of it.
const MOST_CHANGES: usize = 1_000;

/// `old` against `new`, word by word, in the order of reading.
pub fn compare(old: &str, new: &str) -> Vec<Piece> {
    let old = paragraphs(old);
    let new = paragraphs(new);
    let mut pieces = Vec::new();
    let (mut at_old, mut at_new) = (0, 0);
    // Paragraphs taken out and put in since the last one kept: a passage to
    // compare word by word.
    let mut gone: Vec<&[Token]> = Vec::new();
    let mut put: Vec<&[Token]> = Vec::new();
    // Every paragraph pair is compared at most once per step, and a scene
    // has hundreds of paragraphs, not thousands: no cap is needed here.
    let steps = shortest(&old, &new, usize::MAX).unwrap_or_default();
    for step in steps {
        match step {
            Change::Same => {
                passage(&gone, &put, &mut pieces);
                gone.clear();
                put.clear();
                if !pieces.is_empty() {
                    pieces.push(same(Token::Paragraph));
                }
                pieces.extend(old[at_old].iter().cloned().map(same));
                at_old += 1;
                at_new += 1;
            }
            Change::Gone => {
                gone.push(&old[at_old]);
                at_old += 1;
            }
            Change::New => {
                put.push(&new[at_new]);
                at_new += 1;
            }
        }
    }
    passage(&gone, &put, &mut pieces);
    pieces
}

/// How many words were taken out, and how many put in.
pub fn counts(pieces: &[Piece]) -> (usize, usize) {
    let words = |change: Change| {
        pieces
            .iter()
            .filter(|piece| piece.change == change && matches!(piece.token, Token::Word(_)))
            .count()
    };
    (words(Change::Gone), words(Change::New))
}

fn same(token: Token) -> Piece {
    Piece {
        token,
        change: Change::Same,
    }
}

fn piece(token: Token, change: Change) -> Piece {
    Piece { token, change }
}

/// Paragraphs taken out and put in between two kept ones, compared word by
/// word, added to `pieces` with the break that parts them from what is
/// there already.
fn passage(gone: &[&[Token]], put: &[&[Token]], pieces: &mut Vec<Piece>) {
    if gone.is_empty() && put.is_empty() {
        return;
    }
    let joined = |paragraphs: &[&[Token]]| -> Vec<Token> {
        let mut tokens = Vec::new();
        for (n, paragraph) in paragraphs.iter().enumerate() {
            if n > 0 {
                tokens.push(Token::Paragraph);
            }
            tokens.extend(paragraph.iter().cloned());
        }
        tokens
    };
    let (old, new) = (joined(gone), joined(put));
    if !pieces.is_empty() {
        pieces.push(same(Token::Paragraph));
    }
    if let Some(found) = words(&old, &new) {
        pieces.extend(found);
        return;
    }
    // Too much changed to search the passage as one. Revised one for one,
    // its paragraphs are compared in pairs; otherwise each with the one
    // most like it, and one like none was rewritten.
    let pairs: Vec<Change> = if gone.len() == put.len() {
        vec![Change::Same; gone.len()]
    } else {
        let alike = |paragraphs: &[&[Token]]| -> Vec<Alike> {
            paragraphs.iter().map(|paragraph| Alike(paragraph.to_vec())).collect()
        };
        shortest(&alike(gone), &alike(put), usize::MAX).unwrap_or_default()
    };
    let (mut old, mut new) = (gone.iter(), put.iter());
    for (n, step) in pairs.into_iter().enumerate() {
        if n > 0 {
            pieces.push(same(Token::Paragraph));
        }
        match step {
            Change::Same => {
                let (Some(old), Some(new)) = (old.next(), new.next()) else {
                    break;
                };
                match words(old, new) {
                    Some(found) => pieces.extend(found),
                    None => whole(old, new, pieces),
                }
            }
            Change::Gone => whole(old.next().copied().unwrap_or_default(), &[], pieces),
            Change::New => whole(&[], new.next().copied().unwrap_or_default(), pieces),
        }
    }
}

/// A paragraph, equal to another when the two are alike: when at least
/// half the words of the longer are in the shorter. Used to pair the
/// paragraphs of a passage revised throughout.
struct Alike(Vec<Token>);

impl PartialEq for Alike {
    fn eq(&self, other: &Alike) -> bool {
        let longer = self.0.len().max(other.0.len());
        longer > 0 && 2 * shared(&self.0, &other.0) >= longer
    }
}

/// `old` taken out whole, then `new` put in whole, a paragraph apart.
fn whole(old: &[Token], new: &[Token], pieces: &mut Vec<Piece>) {
    pieces.extend(old.iter().map(|token| piece(token.clone(), Change::Gone)));
    if !old.is_empty() && !new.is_empty() {
        pieces.push(same(Token::Paragraph));
    }
    pieces.extend(new.iter().map(|token| piece(token.clone(), Change::New)));
}

/// Two runs of words compared, cleaned up; `None` past `MOST_CHANGES`.
fn words(old: &[Token], new: &[Token]) -> Option<Vec<Piece>> {
    // Words one side has and the other lacks must be taken out or put in,
    // whatever else is: a floor that is quick to count, and spares a
    // search that cannot end in time, or that can find nothing to keep.
    let shared = shared(old, new);
    if old.len() + new.len() - 2 * shared > MOST_CHANGES {
        return None;
    }
    if shared == 0 {
        let mut pieces: Vec<Piece> = old.iter().map(|token| piece(token.clone(), Change::Gone)).collect();
        pieces.extend(new.iter().map(|token| piece(token.clone(), Change::New)));
        return Some(pieces);
    }
    let steps = shortest(old, new, MOST_CHANGES)?;
    let (mut old, mut new) = (old.iter(), new.iter());
    let pieces = steps
        .into_iter()
        .filter_map(|step| {
            let token = match step {
                Change::Same => {
                    new.next();
                    old.next()
                }
                Change::Gone => old.next(),
                Change::New => new.next(),
            };
            Some(piece(token?.clone(), step))
        })
        .collect();
    Some(clean_up(pieces))
}

/// How many of the tokens of `new` can be matched with one of `old`, each
/// used once: the most any comparison of the two can keep.
fn shared(old: &[Token], new: &[Token]) -> usize {
    let mut left: HashMap<&Token, usize> = HashMap::new();
    for token in old {
        *left.entry(token).or_default() += 1;
    }
    let mut shared = 0;
    for token in new {
        if let Some(count) = left.get_mut(token)
            && *count > 0
        {
            *count -= 1;
            shared += 1;
        }
    }
    shared
}

/// A run of tokens kept, or of tokens taken out and put in.
enum Run {
    Kept(Vec<Token>),
    Changed(Vec<Token>, Vec<Token>),
}

/// Each run of kept tokens shorter than the change on each side of it,
/// taken out and put back in with them; each change set out as what it
/// took out, then what it put in. (The rule is the one diff-match-patch
/// calls its semantic clean-up, counted in words.)
fn clean_up(pieces: Vec<Piece>) -> Vec<Piece> {
    let size = |gone: &[Token], new: &[Token]| gone.len().max(new.len());
    let mut runs: Vec<Run> = Vec::new();
    for Piece { token, change } in pieces {
        match (change, runs.last_mut()) {
            (Change::Same, Some(Run::Kept(kept))) => kept.push(token),
            (Change::Same, _) => runs.push(Run::Kept(vec![token])),
            (Change::Gone, Some(Run::Changed(gone, _))) => gone.push(token),
            (Change::New, Some(Run::Changed(_, new))) => new.push(token),
            (Change::Gone, _) => runs.push(Run::Changed(vec![token], Vec::new())),
            (Change::New, _) => runs.push(Run::Changed(Vec::new(), vec![token])),
        }
        // A change that has grown may now outweigh the kept run before it;
        // merged, it may outweigh the kept run before that.
        loop {
            let outweighed = match runs.as_slice() {
                [
                    ..,
                    Run::Changed(gone, new),
                    Run::Kept(kept),
                    Run::Changed(next_gone, next_new),
                ] => kept.len() < size(gone, new) && kept.len() < size(next_gone, next_new),
                _ => false,
            };
            if !outweighed {
                break;
            }
            let (next, kept, before) = (runs.pop(), runs.pop(), runs.pop());
            if let (
                Some(Run::Changed(mut gone, mut new)),
                Some(Run::Kept(kept)),
                Some(Run::Changed(next_gone, next_new)),
            ) = (before, kept, next)
            {
                gone.extend(kept.iter().cloned());
                gone.extend(next_gone);
                new.extend(kept);
                new.extend(next_new);
                runs.push(Run::Changed(gone, new));
            }
        }
    }
    let mut cleaned = Vec::new();
    for run in runs {
        match run {
            Run::Kept(kept) => cleaned.extend(kept.into_iter().map(same)),
            Run::Changed(gone, new) => {
                cleaned.extend(gone.into_iter().map(|token| piece(token, Change::Gone)));
                cleaned.extend(new.into_iter().map(|token| piece(token, Change::New)));
            }
        }
    }
    cleaned
}

/// The text's paragraphs, each as its words and the line breaks it keeps.
fn paragraphs(text: &str) -> Vec<Vec<Token>> {
    let mut paragraphs = Vec::new();
    let mut paragraph: Vec<Token> = Vec::new();
    for line in text.lines() {
        let words = line.split_whitespace();
        let first = line.trim_start();
        if first.is_empty() {
            if !paragraph.is_empty() {
                paragraphs.push(std::mem::take(&mut paragraph));
            }
            continue;
        }
        if !paragraph.is_empty() && (first.starts_with('>') || first.starts_with('|')) {
            paragraph.push(Token::Line);
        }
        paragraph.extend(words.map(|word| Token::Word(word.to_string())));
    }
    if !paragraph.is_empty() {
        paragraphs.push(paragraph);
    }
    paragraphs
}

/// The fewest steps that turn `old` into `new`, each keeping an item,
/// taking one out or putting one in; `None` if that takes more than `most`
/// items out and in.
///
/// Myers' method: step `d` finds, for each diagonal `k` (`x - y`), the
/// furthest point reachable with `d` items out and in, following runs of
/// kept items for free. The furthest points of each step are kept, only
/// those it could reach, to trace the path back from the end.
fn shortest<T: PartialEq>(old: &[T], new: &[T], most: usize) -> Option<Vec<Change>> {
    let (n, m) = (old.len() as isize, new.len() as isize);
    let max = (n + m) as usize;
    let offset = max as isize + 1;
    // `furthest[k + offset]`: the furthest x reached on diagonal k so far.
    let mut furthest = vec![0isize; 2 * max + 3];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    for d in 0..=max.min(most) as isize {
        for k in (-d..=d).step_by(2) {
            let down = k == -d || (k != d && furthest[(k - 1 + offset) as usize] < furthest[(k + 1 + offset) as usize]);
            let mut x = if down {
                furthest[(k + 1 + offset) as usize]
            } else {
                furthest[(k - 1 + offset) as usize] + 1
            };
            let mut y = x - k;
            while x < n && y < m && old[x as usize] == new[y as usize] {
                x += 1;
                y += 1;
            }
            furthest[(k + offset) as usize] = x;
        }
        trace.push(furthest[(offset - d) as usize..=(offset + d) as usize].to_vec());
        if furthest[(n - m + offset) as usize] >= n && (n - m).abs() <= d {
            return Some(trace_back(&trace, n, m));
        }
    }
    None
}

/// The path that `shortest` found, read back from the end.
fn trace_back(trace: &[Vec<isize>], n: isize, m: isize) -> Vec<Change> {
    // Step d's furthest points cover diagonals -d..=d.
    let at = |d: isize, k: isize| trace[d as usize][(k + d) as usize];
    let (mut x, mut y) = (n, m);
    let mut steps = Vec::new();
    for d in (1..trace.len() as isize).rev() {
        let k = x - y;
        let down = k == -d || (k != d && at(d - 1, k - 1) < at(d - 1, k + 1));
        let before = if down { k + 1 } else { k - 1 };
        let before_x = at(d - 1, before);
        let before_y = before_x - before;
        // Where this step's single item out or in landed, before the run
        // of kept items that followed it.
        let landed_x = if down { before_x } else { before_x + 1 };
        for _ in landed_x..x {
            steps.push(Change::Same);
        }
        steps.push(if down { Change::New } else { Change::Gone });
        x = before_x;
        y = before_y;
    }
    // Step 0 is a run of kept items from the start, along the diagonal
    // where x and y are equal.
    for _ in 0..x {
        steps.push(Change::Same);
    }
    steps.reverse();
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The comparison written out: `[-out-]` and `{+in+}`, a paragraph
    /// break as `¶` and a line kept as `/`.
    fn shown(pieces: &[Piece]) -> String {
        let mut out = String::new();
        for piece in pieces {
            let text = match &piece.token {
                Token::Word(word) => word.as_str(),
                Token::Line => "/",
                Token::Paragraph => "¶",
            };
            if !out.is_empty() {
                out.push(' ');
            }
            match piece.change {
                Change::Same => out.push_str(text),
                Change::Gone => out.push_str(&format!("[-{text}-]")),
                Change::New => out.push_str(&format!("{{+{text}+}}")),
            }
        }
        out
    }

    #[test]
    fn the_same_text_differs_nowhere() {
        let text = "The stair gave way.\n\nShe fell.";
        assert_eq!(shown(&compare(text, text)), "The stair gave way. ¶ She fell.");
        assert_eq!(counts(&compare(text, text)), (0, 0));
    }

    #[test]
    fn words_taken_out_and_put_in_are_found_inside_a_paragraph() {
        let pieces = compare("The stair gave way under her.", "The old stair gave way under Mira.");
        assert_eq!(shown(&pieces), "The {+old+} stair gave way under [-her.-] {+Mira.+}");
        assert_eq!(counts(&pieces), (1, 2));
    }

    #[test]
    fn a_paragraph_left_alone_stays_whole_around_one_that_changed() {
        let old = "She ran.\n\nThe stair gave way.\n\nShe fell.";
        let new = "She ran.\n\nThe stair held.\n\nShe fell.";
        assert_eq!(
            shown(&compare(old, new)),
            "She ran. ¶ The stair [-gave-] [-way.-] {+held.+} ¶ She fell."
        );
    }

    #[test]
    fn paragraphs_taken_out_put_in_split_and_joined_show_their_breaks() {
        assert_eq!(shown(&compare("One.\n\nTwo.", "One.")), "One. ¶ [-Two.-]");
        assert_eq!(shown(&compare("Two.", "One.\n\nTwo.")), "{+One.+} ¶ Two.");
        assert_eq!(shown(&compare("One. Two.", "One.\n\nTwo.")), "One. {+¶+} Two.");
        assert_eq!(shown(&compare("One.\n\nTwo.", "One. Two.")), "One. [-¶-] Two.");
        assert!(compare("", "").is_empty());
        assert_eq!(shown(&compare("", "New.")), "{+New.+}");
    }

    #[test]
    fn a_paragraph_rewrapped_is_the_same_paragraph_but_verse_keeps_its_lines() {
        assert_eq!(
            shown(&compare("The stair\ngave way.", "The stair gave\nway.")),
            "The stair gave way."
        );
        assert_eq!(
            shown(&compare(
                "| The tide goes out,\n| the tide comes in.",
                "| The tide goes out,\n| it comes in."
            )),
            "| The tide goes out, / | [-the-] [-tide-] {+it+} comes in."
        );
    }

    #[test]
    fn a_word_two_different_sentences_share_is_not_shown_as_kept() {
        let pieces = compare(
            "She ran down to the quay before anyone else woke.",
            "Nobody had seen the letter that came in the night.",
        );
        assert_eq!(counts(&pieces), (10, 10));
        assert!(pieces.iter().all(|piece| piece.change != Change::Same));
        // A kept run as long as the change beside it stays.
        assert_eq!(
            shown(&compare("She ran to the quay.", "He ran to the stair.")),
            "[-She-] {+He+} ran to the [-quay.-] {+stair.+}"
        );
    }

    #[test]
    fn a_scene_revised_throughout_is_compared_paragraph_by_paragraph() {
        // Three paragraphs of 600 words, every third word changed: too much
        // to search as one passage, little in each paragraph.
        let paragraphs = |changed: bool| -> String {
            (0..3)
                .map(|p| {
                    (0..600)
                        .map(|i| match changed && i % 3 == 0 {
                            true => format!("x{p}_{i}"),
                            false => format!("w{p}_{i}"),
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect::<Vec<_>>()
                .join("\n\n")
        };
        let pieces = compare(&paragraphs(false), &paragraphs(true));
        assert_eq!(counts(&pieces), (600, 600));
        let breaks = pieces.iter().filter(|piece| piece.token == Token::Paragraph).count();
        assert_eq!(breaks, 2);
    }

    #[test]
    fn a_passage_rewritten_past_recognition_is_out_whole_then_in_whole() {
        let old: Vec<String> = (0..3_000).map(|n| format!("a{n}")).collect();
        let new: Vec<String> = (0..3_000).map(|n| format!("b{n}")).collect();
        let started = std::time::Instant::now();
        let pieces = compare(&old.join(" "), &new.join(" "));
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        assert_eq!(counts(&pieces), (3_000, 3_000));
        assert!(pieces[..3_000].iter().all(|piece| piece.change == Change::Gone));
        assert_eq!(pieces[3_000].token, Token::Paragraph);
        assert!(pieces[3_001..].iter().all(|piece| piece.change == Change::New));
    }

    #[test]
    fn the_shortest_path_is_found_whichever_side_is_longer() {
        let steps = |old: &str, new: &str| -> String {
            let old: Vec<char> = old.chars().collect();
            let new: Vec<char> = new.chars().collect();
            shortest(&old, &new, usize::MAX)
                .unwrap()
                .iter()
                .map(|step| match step {
                    Change::Same => '=',
                    Change::Gone => '-',
                    Change::New => '+',
                })
                .collect()
        };
        // Myers' own example: five out and in is the fewest.
        assert_eq!(steps("abcabba", "cbabac").chars().filter(|c| *c != '=').count(), 5);
        assert_eq!(steps("", "ab"), "++");
        assert_eq!(steps("ab", ""), "--");
        assert_eq!(steps("abc", "abc"), "===");
        assert_eq!(steps("abc", "axc"), "=-+=");
    }
}

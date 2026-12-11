//! Marks in a draft that storypnt does not read: bold, underscores,
//! headings and code, as a model trained on Markdown may write them. The
//! prose may carry only *emphasis*, a `***` break, `>` quoted lines and
//! `|` verse; anything else reaches the reader as the bare characters.

/// A mark found, how many times, and the first line it is on.
pub struct Stray {
    pub what: &'static str,
    pub instead: &'static str,
    pub times: usize,
    pub first: String,
}

/// A sort of stray mark: what it is, what to do instead, and how many
/// times a line holds it.
type Sort = (&'static str, &'static str, fn(&str) -> usize);

/// Each sort of mark the prose holds that storypnt would print as it is,
/// in a fixed order, with the first line holding it.
pub fn stray_marks(text: &str) -> Vec<Stray> {
    let sorts: [Sort; 4] = [
        ("bold marks (**)", "use *words* for emphasis", |line| count(line, "**")),
        ("underscores (__)", "use *words* for emphasis", |line| count(line, "__")),
        (
            "a heading (#)",
            "a scene has no headings; a chapter's title is its name",
            |line| usize::from(is_heading(line)),
        ),
        (
            "backticks (`)",
            "the prose has no code; write the words plainly",
            |line| count(line, "`"),
        ),
    ];
    let mut found = Vec::new();
    for (what, instead, times_in) in sorts {
        let mut times = 0;
        let mut first = None;
        for line in text.lines() {
            let line = line.trim();
            // A break inside the scene is three stars alone on a line.
            if line == "***" {
                continue;
            }
            let here = times_in(line);
            if here > 0 {
                times += here;
                first.get_or_insert_with(|| shortened(line));
            }
        }
        if let Some(first) = first {
            found.push(Stray {
                what,
                instead,
                times,
                first,
            });
        }
    }
    found
}

/// How often `mark` comes in `line`, each run of it counted once: `****`
/// is one stray mark, not two.
fn count(line: &str, mark: &str) -> usize {
    let lead = mark.chars().next().unwrap_or(' ');
    line.split(|c| c != lead).filter(|run| run.len() >= mark.len()).count()
}

/// A Markdown heading: one to six `#` at the start of a line, then a space.
fn is_heading(line: &str) -> bool {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    (1..=6).contains(&hashes) && line[hashes..].starts_with(' ')
}

/// A line cut to a length a finding can quote.
fn shortened(line: &str) -> String {
    const MOST: usize = 60;
    match line.char_indices().nth(MOST) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_break_and_emphasis_are_not_stray() {
        assert!(stray_marks("She *ran*.\n\n***\n\nShe stopped.").is_empty());
    }

    #[test]
    fn each_sort_is_counted_once_a_run() {
        let found = stray_marks("## Dawn\n\nShe **ran** and __ran__, `fast`.\n\nAgain **now**.");
        let said: Vec<(&str, usize)> = found.iter().map(|stray| (stray.what, stray.times)).collect();
        assert_eq!(
            said,
            vec![
                ("bold marks (**)", 4),
                ("underscores (__)", 2),
                ("a heading (#)", 1),
                ("backticks (`)", 2)
            ]
        );
        assert_eq!(found[0].first, "She **ran** and __ran__, `fast`.");
    }

    #[test]
    fn a_hash_in_a_sentence_is_no_heading() {
        assert!(stray_marks("She fell # floors.\n#hashtag").is_empty());
    }
}

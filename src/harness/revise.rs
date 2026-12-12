//! Revising a scene rather than writing it again: the model is sent the
//! brief, the scene as it stands and what has changed in the brief since
//! it was written, and sends back only the passages to change, each as
//! the text to find and the text to put in its place. A seam is the same,
//! held to the scene's opening. (D-031)
//!
//! A change is used only if every passage it names is in the scene once,
//! word for word: a revision that cannot be placed is not guessed at, and
//! nothing of it is kept. (MODEL-007)

use super::plan::Action;
use crate::compile::{Brief, Change};
use crate::prose;

/// How much of its opening a seam may rewrite, in words: whole
/// paragraphs, up to about this many.
pub const SEAM_WORDS: u64 = 250;

/// The share of a scene a revision is expected to rewrite.
pub const REVISED_SHARE: f64 = 0.35;

const FIND: &str = "<<<<<<< FIND";
const SPLIT: &str = "=======";
const END: &str = ">>>>>>> END";

/// The headings storypnt adds after a brief to ask for a revision.
const AS_IT_STANDS: &str = "THE SCENE AS IT STANDS";
const OPENING: &str = "THE SCENE'S OPENING AS IT STANDS";
const CHANGED: &str = "WHAT HAS CHANGED IN THE BRIEF SINCE IT WAS WRITTEN";
const NOW: &str = "WHAT TO DO NOW";

/// How a change is to be sent back, and that nothing else is.
fn form() -> String {
    format!(
        "Send back each change as these three marker lines around two passages, and nothing else: \
         no commentary, and no part of the scene that does not change.\n\
         {FIND}\n\
         the passage exactly as it stands, a sentence or more, enough that it is found only once\n\
         {SPLIT}\n\
         the passage as it should now read\n\
         {END}\n\
         If nothing needs to change, send back nothing at all.\n"
    )
}

/// What is sent to write a scene by `action`, as the brief's shared part
/// and the rest, and the words the answer is expected to run to. The plan
/// and the run both ask here, so that the plan counts what the run sends,
/// and the run may write what its plan expects. `current` is the scene's
/// prose as it stands, `kept` the brief that prose was drafted from, and
/// `target` the words the scene is to run to.
pub fn writing(action: Action, brief: &Brief, current: &str, kept: &str, target: u64) -> (String, String, u64) {
    let (stable, varying) = brief.parts();
    match action {
        Action::Seam => (stable, seam_request(&varying, current), SEAM_WORDS),
        Action::Revise => {
            // A share of the scene as it stands, or of its target if that
            // is longer.
            let written = prose::count_words(current).max(0) as u64;
            let words = (written.max(target) as f64 * REVISED_SHARE).ceil() as u64;
            let changes = brief.changes_since(kept);
            (stable, revise_request(&varying, current, &changes), words)
        }
        Action::Draft | Action::Keep | Action::Extract | Action::Check | Action::Outline | Action::Inconsistencies => {
            (stable, varying, target)
        }
    }
}

/// What is sent after the brief's own part to ask for a revision of
/// `text`, written from a brief that has since changed by `changes`.
pub fn revise_request(varying: &str, text: &str, changes: &[Change]) -> String {
    let mut asked = varying.to_string();
    asked.push_str(&format!("\n# {AS_IT_STANDS}\n{}\n", text.trim_end()));
    asked.push_str(&format!("\n# {CHANGED}\n"));
    for change in changes {
        asked.push_str(&format!("{}:\n", change.heading));
        for line in &change.gone {
            asked.push_str(&format!("  no longer: {line}\n"));
        }
        for line in &change.new {
            asked.push_str(&format!("  now: {line}\n"));
        }
    }
    asked.push_str(&format!(
        "\n# {NOW}\nDo not write the scene again. It was written from an earlier brief, and must now fit \
         the brief above. Change only the passages that what has changed reaches, as little as they \
         need, and leave every other word as it is.\n{}",
        form()
    ));
    asked
}

/// What is sent after the brief's own part to ask for a new opening to
/// `text`, the scene before it now ending differently.
pub fn seam_request(varying: &str, text: &str) -> String {
    let mut asked = varying.to_string();
    asked.push_str(&format!("\n# {OPENING}\n{}\n", opening(text).trim_end()));
    asked.push_str(&format!(
        "\n# {NOW}\nDo not write the scene again. The scene before it now ends differently, as BEFORE THIS \
         SCENE says above. Change only this opening, as little as it needs, so that the scene follows \
         on from how the one before now ends. The rest of the scene stays as it is.\n{}",
        form()
    ));
    asked
}

/// The opening of a scene a seam may rewrite: its first paragraphs, whole,
/// up to about `SEAM_WORDS` words, and always the first.
pub fn opening(text: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut words = 0;
    for paragraph in text.split("\n\n") {
        let more = prose::count_words(paragraph).max(0) as u64;
        if !kept.is_empty() && words + more > SEAM_WORDS {
            break;
        }
        words += more;
        kept.push(paragraph);
    }
    kept.join("\n\n")
}

/// A revision applied.
#[derive(Clone, Debug, PartialEq)]
pub struct Revised {
    pub text: String,
    /// How many passages it changed: none when the model found nothing
    /// that needed to.
    pub changes: usize,
}

/// `text` with the changes in `answer` made, or why they cannot be.
pub fn apply(text: &str, answer: &str) -> Result<Revised, String> {
    let blocks = blocks(answer)?;
    if blocks.is_empty() {
        // A model that has nothing to change may say so in a line rather
        // than send nothing; a longer answer is the scene written again,
        // which was not asked for.
        if answer.trim().chars().count() > 200 {
            return Err("the model did not send its changes in the form asked for".to_string());
        }
        return Ok(Revised {
            text: text.to_string(),
            changes: 0,
        });
    }
    let mut revised = text.to_string();
    for (find, replace) in &blocks {
        let found: Vec<usize> = revised.match_indices(find.as_str()).map(|(at, _)| at).collect();
        match found.as_slice() {
            [at] => revised.replace_range(*at..*at + find.len(), replace),
            [] => {
                return Err(format!(
                    "a passage it changed is not in the scene: \"{}\"",
                    shortened(find)
                ));
            }
            _ => {
                return Err(format!(
                    "a passage it changed is in the scene more than once: \"{}\"",
                    shortened(find)
                ));
            }
        }
    }
    Ok(Revised {
        text: revised,
        changes: blocks.len(),
    })
}

/// The passages to find and their replacements, in the order sent.
fn blocks(answer: &str) -> Result<Vec<(String, String)>, String> {
    let answer = answer.replace("\r\n", "\n");
    let mut found = Vec::new();
    let mut lines = answer.lines();
    while let Some(line) = lines.next() {
        if line.trim() != FIND {
            continue;
        }
        let mut find: Vec<&str> = Vec::new();
        let mut replace: Vec<&str> = Vec::new();
        let mut in_replace = false;
        let mut ended = false;
        for line in lines.by_ref() {
            match line.trim() {
                SPLIT if !in_replace => in_replace = true,
                END if in_replace => {
                    ended = true;
                    break;
                }
                _ if in_replace => replace.push(line),
                _ => find.push(line),
            }
        }
        if !ended {
            return Err("the model's changes ended before their last marker".to_string());
        }
        let find = find.join("\n");
        if find.trim().is_empty() {
            return Err("the model sent a change with nothing to find".to_string());
        }
        found.push((find, replace.join("\n")));
    }
    Ok(found)
}

/// The start of a passage, for saying which one.
fn shortened(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() <= 12 {
        return words.join(" ");
    }
    format!("{}…", words[..12].join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = "The tide came in.\n\nAda waited on the quay, the bell in her arms.\n\nBram did not come.";

    #[test]
    fn each_change_replaces_its_passage_and_nothing_else() {
        let answer = format!(
            "{FIND}\nthe bell in her arms.\n{SPLIT}\nthe drowned bell in her arms.\n{END}\n\
             {FIND}\nBram did not come.\n{SPLIT}\nBram came, too late.\n{END}\n"
        );
        let revised = apply(SCENE, &answer).unwrap();
        assert_eq!(revised.changes, 2);
        assert_eq!(
            revised.text,
            "The tide came in.\n\nAda waited on the quay, the drowned bell in her arms.\n\nBram came, too late."
        );
    }

    #[test]
    fn a_passage_not_in_the_scene_or_there_twice_keeps_nothing() {
        let missing = format!("{FIND}\nthe storm broke\n{SPLIT}\nit broke\n{END}\n");
        assert!(apply(SCENE, &missing).unwrap_err().contains("not in the scene"));
        let twice = format!("{FIND}\nthe\n{SPLIT}\na\n{END}\n");
        assert!(apply(SCENE, &twice).unwrap_err().contains("more than once"));
        let cut = format!("{FIND}\nthe bell\n{SPLIT}\nthe drowned bell\n");
        assert!(apply(SCENE, &cut).unwrap_err().contains("before their last marker"));
    }

    #[test]
    fn nothing_to_change_keeps_the_scene_but_a_whole_new_scene_is_refused() {
        assert_eq!(apply(SCENE, "").unwrap().changes, 0);
        assert_eq!(apply(SCENE, "Nothing needs to change.").unwrap().text, SCENE);
        let rewritten = "A whole new scene. ".repeat(20);
        assert!(apply(SCENE, &rewritten).is_err());
    }

    #[test]
    fn the_opening_is_whole_paragraphs_and_at_least_the_first() {
        assert_eq!(opening(SCENE), SCENE);
        let long = format!("{}\n\nSecond.", "word ".repeat(300).trim_end());
        assert_eq!(opening(&long), "word ".repeat(300).trim_end());
    }
}

//! A manuscript the author already has, brought into a story. Every
//! scene of it is kept as the author's own prose, in a chapter, under a
//! part where the manuscript has parts. (OUT-008)
//!
//! Markdown is read by its headings: with one level of heading, each is a
//! chapter; with two or more, the highest are parts and the next are
//! chapters, and any deeper one breaks a scene. Plain text is read by its
//! lines: a short line that starts `Chapter` or `Part` heads one. In both,
//! a line of `***`, `* * *`, `---`, `___` or `#` alone breaks a scene.
//! Reading is pure; `bring_in` writes what was read into a story.

use crate::model::{Id, Side, Value};
use crate::tools::{AUTHOR, Story};

/// A manuscript as read: its parts in order. A book with no parts is one
/// part with no name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manuscript {
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Part {
    pub name: Option<String>,
    pub chapters: Vec<Chapter>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chapter {
    pub name: Option<String>,
    /// Each scene's prose: paragraphs with a blank line between them.
    pub scenes: Vec<String>,
}

/// What was brought in, counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Brought {
    pub parts: usize,
    pub chapters: usize,
    pub scenes: usize,
    pub words: i64,
}

/// One line of a manuscript, as its reader sees it.
enum Line<'t> {
    Part(&'t str),
    Chapter(&'t str),
    Break,
    Text(&'t str),
}

/// Read `text`, as Markdown when `markdown`, else as plain text.
pub fn read(text: &str, markdown: bool) -> Manuscript {
    let text = text.replace("\r\n", "\n");
    let lines: Vec<Line> = if markdown {
        markdown_lines(&text)
    } else {
        text_lines(&text)
    };
    // Plain text with no blank lines has a paragraph to a line.
    let one_per_line = !markdown && !text.trim().contains("\n\n");
    let mut book = Manuscript::default();
    let mut scene = String::new();
    for line in lines {
        match line {
            Line::Part(name) => {
                end_scene(&mut book, &mut scene);
                book.parts.push(Part {
                    name: Some(name.to_string()),
                    chapters: Vec::new(),
                });
            }
            Line::Chapter(name) => {
                end_scene(&mut book, &mut scene);
                part_of(&mut book).chapters.push(Chapter {
                    name: Some(name.to_string()),
                    scenes: Vec::new(),
                });
            }
            Line::Break => end_scene(&mut book, &mut scene),
            Line::Text(text) => {
                if one_per_line && !text.trim().is_empty() && !scene.is_empty() {
                    scene.push('\n');
                }
                scene.push_str(text);
                scene.push('\n');
            }
        }
    }
    end_scene(&mut book, &mut scene);
    // Parts and chapters with nothing in them are headings alone: a
    // title page, a table of contents. They bring nothing.
    for part in &mut book.parts {
        part.chapters.retain(|chapter| !chapter.scenes.is_empty());
    }
    book.parts.retain(|part| !part.chapters.is_empty());
    book
}

/// A Markdown heading's level and its words, if `line` is one.
fn heading(line: &str) -> Option<(usize, &str)> {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    let rest = &line[hashes..];
    (hashes > 0 && hashes <= 6 && rest.starts_with(' ') && !rest.trim().is_empty())
        .then(|| (hashes, rest.trim().trim_end_matches('#').trim()))
}

fn markdown_lines(text: &str) -> Vec<Line<'_>> {
    let level = heading;
    let mut levels: Vec<usize> = text.lines().filter_map(|line| level(line).map(|(n, _)| n)).collect();
    levels.sort_unstable();
    levels.dedup();
    let (parts, chapters) = match levels.as_slice() {
        [] => (None, None),
        [only] => (None, Some(*only)),
        [top, next, ..] => (Some(*top), Some(*next)),
    };
    text.lines()
        .map(|line| match level(line) {
            Some((n, name)) if Some(n) == parts => Line::Part(name),
            Some((n, name)) if Some(n) == chapters => Line::Chapter(name),
            Some(_) => Line::Break,
            None if is_break(line) => Line::Break,
            None => Line::Text(line),
        })
        .collect()
}

fn text_lines(text: &str) -> Vec<Line<'_>> {
    text.lines()
        .map(|line| {
            let trimmed = line.trim();
            let starts = |word: &str| {
                trimmed
                    .get(..word.len())
                    .is_some_and(|start| start.eq_ignore_ascii_case(word))
                    && trimmed[word.len()..].starts_with([' ', '\t'])
            };
            if trimmed.chars().count() <= 60 && starts("part") {
                Line::Part(trimmed)
            } else if trimmed.chars().count() <= 60 && starts("chapter") {
                Line::Chapter(trimmed)
            } else if is_break(line) {
                Line::Break
            } else {
                Line::Text(line)
            }
        })
        .collect()
}

/// A line that breaks a scene, as manuscripts mark one.
fn is_break(line: &str) -> bool {
    let bare: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    matches!(bare.as_str(), "***" | "---" | "___" | "#" | "~~~")
}

/// The part chapters go into: the last, or a nameless one for a book with
/// no parts.
fn part_of(book: &mut Manuscript) -> &mut Part {
    if book.parts.is_empty() {
        book.parts.push(Part::default());
    }
    book.parts.last_mut().expect("there is a part")
}

/// Close the scene being read, if it holds anything.
fn end_scene(book: &mut Manuscript, scene: &mut String) {
    let text = std::mem::take(scene);
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    let part = part_of(book);
    if part.chapters.is_empty() {
        part.chapters.push(Chapter::default());
    }
    let chapter = part.chapters.last_mut().expect("there is a chapter");
    chapter.scenes.push(tidy(text));
}

/// Paragraphs with one blank line between them, and no blank lines more.
fn tidy(text: &str) -> String {
    let mut out = String::new();
    let mut blank = false;
    for line in text.lines() {
        if line.trim().is_empty() {
            blank = true;
            continue;
        }
        if blank && !out.is_empty() {
            out.push_str("\n\n");
        } else if !out.is_empty() {
            out.push('\n');
        }
        blank = false;
        out.push_str(line.trim_end());
    }
    out
}

/// What an event is called when the manuscript gives it no name: the
/// first words of its scene.
fn first_words(scene: &str) -> String {
    let plain: String = scene
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| !matches!(c, '*' | '_' | '`'))
        .collect();
    let sentence = plain
        .split_inclusive(['.', '!', '?'])
        .next()
        .unwrap_or("")
        .trim()
        .trim_end_matches(['.', '!', '?', ',', ';', ':']);
    let words: Vec<&str> = sentence.split_whitespace().collect();
    match words.len() {
        0 => "A scene".to_string(),
        n if n <= 8 => words.join(" "),
        _ => format!("{}…", words[..8].join(" ")),
    }
}

/// Write `book` into `story`, after whatever it tells already: a part and
/// a chapter object for each with a name (a chapter without one is
/// numbered), and for each scene an event told on the page, in its
/// chapter, with the scene's text as the author's prose.
pub fn bring_in(story: &mut Story, book: &Manuscript) -> Result<Brought, String> {
    let world = story.world()?;
    let kind = |key: &str| {
        world
            .kind_by_key(key)
            .map(|kind| kind.id.clone())
            .ok_or(format!("this story has no {key} kind"))
    };
    let field = |kind_key: &str, key: &str| -> Result<Id, String> {
        let kind = kind(kind_key)?;
        world
            .field_by_key(&kind, key)
            .map(|field| field.id.clone())
            .ok_or(format!("a {kind_key} in this story has no {key}"))
    };
    let (part_kind, chapter_kind) = (kind("part")?, kind("chapter")?);
    let (part_of_chapter, chapter_of_event) = (field("chapter", "part")?, field("event", "chapter")?);
    let mut last = crate::plot::telling(&world).last().cloned();
    let mut chapters_before = world.objects_of(&chapter_kind).count();
    let mut brought = Brought::default();
    for part in &book.parts {
        let part_id = match &part.name {
            Some(name) => {
                brought.parts += 1;
                Some(story.add_object(&part_kind, name)?)
            }
            None => None,
        };
        for chapter in &part.chapters {
            chapters_before += 1;
            let name = chapter
                .name
                .clone()
                .unwrap_or_else(|| format!("Chapter {chapters_before}"));
            let chapter_id = story.add_object(&chapter_kind, &name)?;
            brought.chapters += 1;
            if let Some(part_id) = &part_id {
                let value = Value::Text(part_id.as_str().to_string());
                story.set_value(&chapter_id, &part_of_chapter, Side::Both, Some(value))?;
            }
            for scene in &chapter.scenes {
                let event = story.add_event_near(last.as_ref(), true, &first_words(scene))?;
                let value = Value::Text(chapter_id.as_str().to_string());
                story.set_value(&event, &chapter_of_event, Side::Both, Some(value))?;
                story.save_prose(&event, scene, AUTHOR, "")?;
                brought.scenes += 1;
                brought.words += crate::tools::count_words(scene);
                last = Some(event);
            }
        }
    }
    Ok(brought)
}

#[cfg(test)]
mod tests {
    use super::{Chapter, Part, first_words, read};

    fn chapter(name: &str, scenes: &[&str]) -> Chapter {
        Chapter {
            name: Some(name.to_string()),
            scenes: scenes.iter().map(|scene| scene.to_string()).collect(),
        }
    }

    #[test]
    fn markdown_headings_are_chapters_and_rules_break_scenes() {
        let book = read(
            "# Low Water\n\nThe stair gave way.\n\nShe fell.\n\n* * *\n\nMorning came.\n\n# The Letter\n\nIt was forged.\n",
            true,
        );
        assert_eq!(
            book.parts,
            vec![Part {
                name: None,
                chapters: vec![
                    chapter("Low Water", &["The stair gave way.\n\nShe fell.", "Morning came."]),
                    chapter("The Letter", &["It was forged."]),
                ],
            }]
        );
    }

    #[test]
    fn two_levels_of_heading_are_parts_and_chapters() {
        let book = read(
            "# One\n\n## Arrival\n\nShe came.\n\n# Two\n\n## Leaving\n\nShe went.\n",
            true,
        );
        let names: Vec<_> = book.parts.iter().map(|part| part.name.clone()).collect();
        assert_eq!(names, [Some("One".to_string()), Some("Two".to_string())]);
        assert_eq!(book.parts[1].chapters, vec![chapter("Leaving", &["She went."])]);
    }

    #[test]
    fn plain_text_finds_its_chapters_and_a_paragraph_to_a_line_when_unspaced() {
        let book = read(
            "Chapter 1\nShe came.\nShe stayed.\n***\nShe went.\nCHAPTER TWO\nAll over.\n",
            false,
        );
        assert_eq!(
            book.parts[0].chapters,
            vec![
                chapter("Chapter 1", &["She came.\n\nShe stayed.", "She went."]),
                chapter("CHAPTER TWO", &["All over."]),
            ]
        );
    }

    #[test]
    fn text_before_any_heading_is_a_chapter_without_a_name() {
        let book = read("Before it all.\n\n# One\n\nThen.\n", true);
        assert_eq!(book.parts[0].chapters[0].name, None);
        assert_eq!(book.parts[0].chapters[1].name.as_deref(), Some("One"));
    }

    #[test]
    fn a_scene_is_named_by_its_first_words() {
        assert_eq!(first_words("The stair gave way. She fell."), "The stair gave way");
        assert_eq!(
            first_words("*Nobody* on the quay that night had seen the boat come in."),
            "Nobody on the quay that night had seen…"
        );
    }
}

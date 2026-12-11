//! Who wrote the words of the book, scene by scene: what a store, a
//! publisher or a copyright office asks an author to say, answered from
//! the versions the story keeps. Pure. (SAFE-009)
//!
//! A scene's text came about through a line of versions, each kept while
//! the one before it was current. Going along that line from the first,
//! the words a version put in are its writer's, and the words it kept
//! stay with whoever wrote them. Which words were kept is found as a
//! comparison of the two versions shows it, word by word (`diff`).
//!
//! Nothing here makes a machine's share look smaller than it may be
//! (D-022). A few words a model or an agent has in common with the version
//! before it may be words it wrote again rather than kept, so they count
//! as its own; percentages are never rounded to nothing; and a scene that
//! began as a machine's draft is said to have, however little of the
//! draft is left.

use crate::dates::Civil;
use crate::diff::{self, Change, Piece, Token};
use crate::prose::count_words;
use crate::provider::prices::money;
use crate::world::thousands;

/// Fewer than this many words kept in a row by a model or an agent count
/// as its own: a sentence written afresh can share a "the" or a "she
/// said" with the one it replaced.
const SHORTEST_KEPT: usize = 3;

/// How wide the report's lines may be, so that it reads the same in a
/// terminal and in a box on the screen.
const WIDTH: usize = 72;

/// The columns of a share's line besides the name: an indent of two, then
/// two spaces, the words in nine and two spaces, and the share in four.
const SHARE_FIGURES: usize = 2 + 2 + 9 + 2 + 4;

/// How the words are counted, said under every report.
const COUNTED: &str = "How the words are counted: each word is its writer's until a \
                       later version takes it out. A version's new words are its writer's, \
                       and the words it kept stay with whoever wrote them, except that \
                       fewer than three kept in a row by a model or an agent count as its \
                       own, since it may have written them again. Only the versions a \
                       scene's text grew from are counted; any others are listed as not in \
                       the text. A model's or an agent's draft is named here however \
                       little of it is left.";

/// Who wrote a version.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Writer {
    Author,
    /// A model, by its id and vendor: `claude-opus-5-5 (Anthropic)`.
    Model(String),
    /// An agent the author ran, by the name it gave.
    Agent(String),
}

impl Writer {
    /// From a version's record: who wrote it (`author`, `model` or
    /// `agent`), and their name.
    pub fn of(writer: &str, name: &str) -> Writer {
        match writer {
            "author" => Writer::Author,
            "model" => Writer::Model(name.trim().to_string()),
            // Nothing else writes. Were something to, it is not the author.
            _ => Writer::Agent(name.trim().to_string()),
        }
    }

    /// Whether it is a model or an agent.
    pub fn is_machine(&self) -> bool {
        *self != Writer::Author
    }

    /// As the record names it: `the author`, `model claude-opus-5-5
    /// (Anthropic)`, `agent claude-code`.
    pub fn named(&self) -> String {
        match self {
            Writer::Author => "the author".to_string(),
            Writer::Model(name) if name.is_empty() => "a model".to_string(),
            Writer::Model(name) => format!("model {name}"),
            Writer::Agent(name) if name.is_empty() || name == "agent" => "an agent".to_string(),
            // An agent whose own name reads as the author's is kept under
            // `agent NAME` already.
            Writer::Agent(name) if name.starts_with("agent ") => name.clone(),
            Writer::Agent(name) => format!("agent {name}"),
        }
    }
}

/// How many words of a text one writer wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Share {
    pub writer: Writer,
    pub words: usize,
}

/// One version of a scene, as the record lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub number: i64,
    pub writer: Writer,
    /// When it was kept, in seconds since 1970.
    pub made: i64,
    pub words: i64,
    /// The number of the version that was current when it was kept.
    pub based_on: Option<i64>,
    pub tokens_in: i64,
    pub tokens_out: i64,
    /// In millionths of a dollar.
    pub cost: i64,
    /// Whether the scene's text grew from it: it is the current version,
    /// or one in the line before it.
    pub in_text: bool,
}

/// A scene: every version kept of it, and who wrote the words of its text
/// as it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    /// As the book names it.
    pub name: String,
    /// Oldest first.
    pub versions: Vec<Version>,
    /// Who wrote its text as it stands, most words first. Empty when it
    /// has no text.
    pub shares: Vec<Share>,
}

/// The book as it stands, scene by scene in reading order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Book {
    pub title: String,
    pub scenes: Vec<Scene>,
}

/// Where a scene's text came from, in short.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Every version it grew from is the author's.
    AuthorAlone,
    /// It began as the author's, and a model or an agent changed it.
    AuthorChanged,
    /// It began as a model's or an agent's draft, and the author changed
    /// it.
    MachineChanged,
    /// Every version it grew from is a model's or an agent's.
    MachineAlone,
    /// It has no text.
    Empty,
}

impl Origin {
    /// In the order the report counts them.
    const ALL: [Origin; 5] = [
        Origin::AuthorAlone,
        Origin::AuthorChanged,
        Origin::MachineChanged,
        Origin::MachineAlone,
        Origin::Empty,
    ];

    /// As the report says it.
    pub fn described(self) -> &'static str {
        match self {
            Origin::AuthorAlone => "the author's alone",
            Origin::AuthorChanged => "the author's, changed by a model or an agent",
            Origin::MachineChanged => "a model's or an agent's draft, changed by the author",
            Origin::MachineAlone => "a model's or an agent's alone",
            Origin::Empty => "without text",
        }
    }
}

impl Scene {
    /// How many words its text has.
    pub fn words(&self) -> usize {
        self.shares.iter().map(|share| share.words).sum()
    }

    /// Where its text came from, by who wrote the versions it grew from.
    pub fn origin(&self) -> Origin {
        let line: Vec<&Version> = self.versions.iter().filter(|version| version.in_text).collect();
        let Some((first, later)) = line.split_first() else {
            return Origin::Empty;
        };
        let changed_by = |machine: bool| later.iter().any(|version| version.writer.is_machine() == machine);
        match (first.writer.is_machine(), changed_by(!first.writer.is_machine())) {
            (false, false) => Origin::AuthorAlone,
            (false, true) => Origin::AuthorChanged,
            (true, true) => Origin::MachineChanged,
            (true, false) => Origin::MachineAlone,
        }
    }
}

impl Book {
    /// How many words the book has.
    pub fn words(&self) -> usize {
        self.scenes.iter().map(Scene::words).sum()
    }

    /// Who wrote the book's words, most words first.
    pub fn shares(&self) -> Vec<Share> {
        let mut shares = Vec::new();
        for share in self.scenes.iter().flat_map(|scene| &scene.shares) {
            add(&mut shares, &share.writer, share.words);
        }
        sorted(shares)
    }
}

/// Who wrote the words of the newest text in `line`: the versions a
/// scene's text grew from, oldest first, each with its writer and its
/// text. Most words first.
pub fn shares(line: &[(Writer, String)]) -> Vec<Share> {
    let mut owners: Vec<Owned> = Vec::new();
    let mut before = "";
    for (at, (writer, text)) in line.iter().enumerate() {
        let pieces = diff::compare(before, text);
        owners = carried(&pieces, &owners, at, writer.is_machine());
        before = text;
    }
    let mut shares = Vec::new();
    for owned in owners {
        add(&mut shares, &line[owned.by].0, owned.words);
    }
    sorted(shares)
}

/// A word of a text as `diff` splits it (a dash between spaces is one,
/// though it is no word), how many words a reader counts in it, and which
/// version in the line wrote it.
#[derive(Clone, Copy, Debug)]
struct Owned {
    by: usize,
    words: usize,
}

/// Who wrote each word of the newer text `pieces` compares, from who wrote
/// each word of the older. A kept word keeps its writer and a new one is
/// version `at`'s; so is a run of fewer than `SHORTEST_KEPT` kept words,
/// when `at` is a model's or an agent's.
fn carried(pieces: &[Piece], older: &[Owned], at: usize, machine: bool) -> Vec<Owned> {
    let older_all = older;
    let mut older = older.iter().copied();
    let mut newer = Vec::new();
    let mut kept: Vec<Owned> = Vec::new();
    for piece in pieces {
        let Token::Word(word) = &piece.token else { continue };
        let own = Owned {
            by: at,
            words: usize::try_from(count_words(word)).unwrap_or(0),
        };
        match piece.change {
            // A comparison gives the older text's words in order, kept or
            // taken out, so a word kept is the next one of the older.
            Change::Same => kept.push(older.next().unwrap_or(own)),
            Change::Gone => {
                settle(&mut kept, &mut newer, at, machine);
                older.next();
            }
            Change::New => {
                settle(&mut kept, &mut newer, at, machine);
                newer.push(own);
            }
        }
    }
    settle(&mut kept, &mut newer, at, machine);
    moved(pieces, older_all, &mut newer);
    newer
}

/// A paragraph moved, word for word, is shown taken out in one place and
/// put in at another, as a comparison has no moves: give it back the
/// writers it had, so moving a paragraph writes none of it.
fn moved(pieces: &[Piece], older: &[Owned], newer: &mut [Owned]) {
    /// A paragraph's words, where its writers are among the older's or the
    /// newer's, and whether every word of it was taken out (or put in).
    struct Paragraph {
        words: Vec<String>,
        start: usize,
        whole: bool,
    }
    let (mut gone, mut put): (Vec<Paragraph>, Vec<Paragraph>) = (Vec::new(), Vec::new());
    let start = |list: &mut Vec<Paragraph>, at: usize| {
        list.push(Paragraph {
            words: Vec::new(),
            start: at,
            whole: true,
        });
    };
    let (mut at_old, mut at_new) = (0, 0);
    start(&mut gone, 0);
    start(&mut put, 0);
    for piece in pieces {
        match (&piece.token, piece.change) {
            (Token::Paragraph, change) => {
                if change != Change::New {
                    start(&mut gone, at_old);
                }
                if change != Change::Gone {
                    start(&mut put, at_new);
                }
            }
            (Token::Word(word), change) => {
                if change != Change::New
                    && let Some(paragraph) = gone.last_mut()
                {
                    paragraph.words.push(word.clone());
                    paragraph.whole &= change == Change::Gone;
                    at_old += 1;
                }
                if change != Change::Gone
                    && let Some(paragraph) = put.last_mut()
                {
                    paragraph.words.push(word.clone());
                    paragraph.whole &= change == Change::New;
                    at_new += 1;
                }
            }
            _ => {}
        }
    }
    let mut used = vec![false; gone.len()];
    for paragraph in put
        .iter()
        .filter(|paragraph| paragraph.whole && !paragraph.words.is_empty())
    {
        let found = gone
            .iter()
            .enumerate()
            .find(|(n, old)| !used[*n] && old.whole && old.words == paragraph.words);
        let Some((n, old)) = found else { continue };
        used[n] = true;
        let count = paragraph.words.len();
        if let (Some(from), Some(to)) = (
            older.get(old.start..old.start + count),
            newer.get_mut(paragraph.start..paragraph.start + count),
        ) {
            to.copy_from_slice(from);
        }
    }
}

/// A run of kept words joins the newer text: as version `at`'s, if that is
/// a machine's and the run too short to be sure it was kept.
fn settle(kept: &mut Vec<Owned>, newer: &mut Vec<Owned>, at: usize, machine: bool) {
    if machine && kept.len() < SHORTEST_KEPT {
        for word in kept.iter_mut() {
            word.by = at;
        }
    }
    newer.append(kept);
}

fn add(shares: &mut Vec<Share>, writer: &Writer, words: usize) {
    match shares.iter_mut().find(|share| share.writer == *writer) {
        Some(share) => share.words += words,
        None => shares.push(Share {
            writer: writer.clone(),
            words,
        }),
    }
}

/// Most words first; where two are level, the author, then models, then
/// agents, each by name.
fn sorted(mut shares: Vec<Share>) -> Vec<Share> {
    shares.retain(|share| share.words > 0);
    shares.sort_by(|a, b| b.words.cmp(&a.words).then_with(|| a.writer.cmp(&b.writer)));
    shares
}

/// The record of the whole book: who wrote its words, where each scene's
/// text came from, and every version of each scene.
pub fn report(book: &Book) -> String {
    let mut out = format!("Who wrote \"{}\"\n\n", book.title);
    let words = book.words();
    out.push_str(&wrapped(
        &format!(
            "The book as it stands has {} and {}.",
            counted(book.scenes.len(), "scene"),
            counted(words, "word")
        ),
        "",
        "",
    ));
    let shares = book.shares();
    if !shares.is_empty() {
        out.push('\n');
        // Room for a name beside its figures: the indent, two gaps, the
        // words and the share. A longer name goes on lines of its own, and
        // its figures under it, so no line passes WIDTH.
        let room = WIDTH - SHARE_FIGURES;
        let widest = shares
            .iter()
            .map(|share| columns(&share.writer.named()))
            .filter(|width| *width <= room)
            .max()
            .unwrap_or(0);
        for share in &shares {
            let name = share.writer.named();
            let figures = format!(
                "  {:>9}  {:>4}\n",
                counted(share.words, "word"),
                percent(share.words, words)
            );
            if columns(&name) > room {
                out.push_str(&wrapped(&name, "  ", "  "));
                out.push_str(&format!("  {}{figures}", " ".repeat(widest)));
            } else {
                let pad = " ".repeat(widest - columns(&name));
                out.push_str(&format!("  {name}{pad}{figures}"));
            }
        }
    }
    if !book.scenes.is_empty() {
        out.push_str("\nIts scenes:\n");
        for origin in Origin::ALL {
            let scenes = book.scenes.iter().filter(|scene| scene.origin() == origin).count();
            if scenes > 0 {
                out.push_str(&format!("  {scenes:>4}  {}\n", origin.described()));
            }
        }
    }
    out.push('\n');
    out.push_str(&wrapped(COUNTED, "", ""));
    for (at, scene) in book.scenes.iter().enumerate() {
        out.push('\n');
        out.push_str(&wrapped(&format!("Scene {}, \"{}\"", at + 1, scene.name), "", "  "));
        out.push_str(&wrapped(scene.origin().described(), "  ", "    "));
        out.push_str(&about(scene));
    }
    out
}

/// The record of one scene: who wrote its words, and every version of it.
pub fn scene_report(scene: &Scene) -> String {
    let mut out = format!("Who wrote \"{}\"\n\n", scene.name);
    out.push_str(&wrapped(
        &format!("Its text is {}.", scene.origin().described()),
        "",
        "",
    ));
    out.push_str(&about(scene));
    out.push('\n');
    out.push_str(&wrapped(COUNTED, "", ""));
    out
}

/// A scene's words by writer, then each of its versions.
fn about(scene: &Scene) -> String {
    let words = scene.words();
    let mut out = String::new();
    if !scene.shares.is_empty() {
        let shares: Vec<String> = scene
            .shares
            .iter()
            .map(|share| format!("{} {}", share.writer.named(), percent(share.words, words)))
            .collect();
        let line = format!("{}: {}", counted(words, "word"), shares.join(", "));
        out.push_str(&wrapped(&line, "  ", "    "));
    }
    if scene.versions.is_empty() {
        out.push_str("  No version of it has been kept.\n");
    }
    for version in &scene.versions {
        let mut said = format!(
            "{}, {}",
            version.writer.named(),
            counted(usize::try_from(version.words).unwrap_or(0), "word")
        );
        if let Some(number) = version.based_on {
            said.push_str(&format!(", from v{number}"));
        }
        if version.tokens_in > 0 || version.tokens_out > 0 || version.cost > 0 {
            said.push_str(&format!(
                "; {} tokens in and {} out, {}",
                thousands(version.tokens_in),
                thousands(version.tokens_out),
                money(u64::try_from(version.cost).unwrap_or(0))
            ));
        }
        if !version.in_text {
            said.push_str("; not in the text");
        }
        let first = format!("  v{}, {}: ", version.number, Civil::of(version.made).date());
        out.push_str(&wrapped(&said, &first, "      "));
    }
    out
}

/// `n` of a thing, with the number grouped: `1 scene`, `1,204 words`.
fn counted(n: usize, thing: &str) -> String {
    let shown = thousands(i64::try_from(n).unwrap_or(i64::MAX));
    match n {
        1 => format!("{shown} {thing}"),
        _ => format!("{shown} {thing}s"),
    }
}

/// `part` of `whole` in hundredths, rounded, except that some is never
/// shown as none, nor almost all as all: a machine's few words are not
/// rounded away, and neither are the author's.
fn percent(part: usize, whole: usize) -> String {
    if part == 0 || whole == 0 {
        return "0%".to_string();
    }
    if part >= whole {
        return "100%".to_string();
    }
    match (part * 100 + whole / 2) / whole {
        0 => "<1%".to_string(),
        100 => ">99%".to_string(),
        rounded => format!("{rounded}%"),
    }
}

/// `text` in lines no wider than `WIDTH`, broken at spaces: the first line
/// begins with `first` and each after it with `rest`.
fn wrapped(text: &str, first: &str, rest: &str) -> String {
    let mut out = String::new();
    let mut line = first.to_string();
    let mut has_words = false;
    for word in text.split_whitespace() {
        if has_words && columns(&line) + 1 + columns(word) > WIDTH {
            out.push_str(&line);
            out.push('\n');
            line = rest.to_string();
            has_words = false;
        }
        if has_words {
            line.push(' ');
        }
        line.push_str(word);
        has_words = true;
    }
    out.push_str(line.trim_end());
    out.push('\n');
    out
}

/// How many columns `text` takes, near enough for the letters a report
/// holds.
fn columns(text: &str) -> usize {
    text.chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Writer {
        Writer::Model("claude-opus-5-5 (Anthropic)".to_string())
    }

    fn line(versions: &[(Writer, &str)]) -> Vec<(Writer, String)> {
        versions
            .iter()
            .map(|(writer, text)| (writer.clone(), text.to_string()))
            .collect()
    }

    fn share(writer: Writer, words: usize) -> Share {
        Share { writer, words }
    }

    #[test]
    fn the_first_version_is_all_its_writers() {
        let found = shares(&line(&[(model(), "The quay fell into the sea.")]));
        assert_eq!(found, vec![share(model(), 6)]);
    }

    #[test]
    fn the_words_a_version_keeps_stay_with_whoever_wrote_them() {
        let found = shares(&line(&[
            (model(), "The quay fell into the sea."),
            (Writer::Author, "The old quay fell into the sea. All of it went."),
        ]));
        // The model's six words stay its own: the author put in five.
        assert_eq!(found, vec![share(model(), 6), share(Writer::Author, 5)]);

        // A word with its stop changed to a comma is a new word.
        let found = shares(&line(&[
            (model(), "The quay fell at dawn."),
            (Writer::Author, "The quay fell at dawn, slowly."),
        ]));
        assert_eq!(found, vec![share(model(), 4), share(Writer::Author, 2)]);
    }

    #[test]
    fn a_few_words_a_machine_has_in_common_with_the_version_before_are_its_own() {
        let found = shares(&line(&[
            (
                Writer::Author,
                "The quay fell into the sea at dawn and nobody saw it go.",
            ),
            (model(), "The harbour wall gave way at dawn and nobody saw it go."),
        ]));
        // "at dawn and nobody saw it go." is kept, and stays the author's;
        // a lone "The" kept before the change counts as the model's.
        assert_eq!(found, vec![share(Writer::Author, 7), share(model(), 5)]);

        // The author keeping a few of a model's words leaves them the
        // model's: "The", "wall" and "dawn." The rule is for machines'
        // versions only.
        let found = shares(&line(&[
            (model(), "The harbour wall gave way at dawn."),
            (Writer::Author, "The wall held until dawn."),
        ]));
        assert_eq!(found, vec![share(model(), 3), share(Writer::Author, 2)]);
    }

    #[test]
    fn a_word_taken_out_is_no_ones_and_a_dash_is_no_word() {
        let found = shares(&line(&[
            (Writer::Author, "She waited by the stair for an hour."),
            (Writer::Agent("claude-code".to_string()), "She waited — an hour."),
        ]));
        // The agent kept "She waited" and "an hour.", put in a dash, and
        // took out four words; two-word runs it kept count as its own.
        assert_eq!(found, vec![share(Writer::Agent("claude-code".to_string()), 4)]);

        // Cutting a sentence leaves the rest its writer's.
        let found = shares(&line(&[
            (
                Writer::Author,
                "She waited by the stair for an hour. She had said she would.",
            ),
            (
                Writer::Agent("claude-code".to_string()),
                "She waited by the stair for an hour.",
            ),
        ]));
        assert_eq!(found, vec![share(Writer::Author, 8)]);
    }

    #[test]
    fn writers_are_named_as_the_record_names_them() {
        assert_eq!(Writer::of("author", "").named(), "the author");
        assert_eq!(model().named(), "model claude-opus-5-5 (Anthropic)");
        assert_eq!(Writer::of("agent", "claude-code").named(), "agent claude-code");
        assert_eq!(Writer::of("agent", "agent").named(), "an agent");
        assert_eq!(Writer::of("agent", "agent the author").named(), "agent the author");
        // Anything else is not the author's.
        assert!(Writer::of("someone", "x").is_machine());
    }

    #[test]
    fn a_share_is_never_rounded_to_none_or_to_all() {
        assert_eq!(percent(1, 1_000), "<1%");
        assert_eq!(percent(999, 1_000), ">99%");
        assert_eq!(percent(1_000, 1_000), "100%");
        assert_eq!(percent(0, 1_000), "0%");
        assert_eq!(percent(1, 3), "33%");
        assert_eq!(percent(2, 3), "67%");
    }

    #[test]
    fn long_lines_are_broken_at_spaces() {
        let text = "word ".repeat(40);
        let out = wrapped(&text, "  v1: ", "      ");
        let lines: Vec<&str> = out.lines().collect();
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|line| columns(line) <= WIDTH), "{out}");
        assert!(lines[0].starts_with("  v1: word"));
        assert!(lines[1].starts_with("      word"));
    }
}

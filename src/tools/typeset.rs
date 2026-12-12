//! Making the PDF for print: the author's own typst sets the Typst source
//! `export::typst` writes (OUT-004, D-018). storypnt links no typesetter;
//! it runs the one on the author's PATH, as gridpnt runs duckdb.
//!
//! What typst is given, and nothing more:
//!
//! - **One file.** The source is written into a folder of its own, made
//!   for this one run where only this user may enter, and typst is told
//!   that folder is its root, so it can read no other file. The folder is
//!   removed when the run ends, however it ends.
//! - **No story text outside that file.** The command line holds only
//!   typst's switches and the folder's own names, which carry nothing of
//!   the story; nothing is put in its environment.
//! - **The environment every program storypnt starts is left**: what
//!   PASSED names in `provider`, and nothing added. (SAFE-019)
//! - **No network.** The source imports no package, so typst has nothing
//!   to fetch, and it is told to use only the fonts inside itself.
//! - **A time limit.** A run that takes longer is stopped. The PDF is
//!   read back only from a run that ended well, and written to its place
//!   whole, so a stopped run leaves nothing where the book would go.
//! - **Nothing left behind.** A storypnt killed mid-run cannot remove its
//!   folder, so each run first removes any such folder an hour old: no
//!   run lasts that long, and another user's are not this user's to touch.
//! - **Only letters its font has.** Libertinus Serif has Latin, Greek,
//!   Cyrillic and Hebrew letters and no others; a book with letters of any
//!   other script is refused before typst runs, as its pages would show
//!   empty boxes.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use crate::export::typst::FONT;

/// The program, found on PATH.
const TYPST: &str = "typst";

/// How long one book may take to set. A long novel takes seconds.
const LIMIT: Duration = Duration::from_secs(180);

/// A shorter limit, in seconds, so a test can see a run stopped without
/// waiting three minutes. It can only shorten the limit, never lengthen it.
pub const LIMIT_FOR_TESTS: &str = "STORYPNT_TYPST_LIMIT_SECONDS";

fn limit() -> Duration {
    std::env::var(LIMIT_FOR_TESTS)
        .ok()
        .and_then(|seconds| seconds.trim().parse::<u64>().ok())
        .map(Duration::from_secs)
        .filter(|shorter| !shorter.is_zero() && *shorter < LIMIT)
        .unwrap_or(LIMIT)
}

/// A limit as the author is told it.
fn as_told(limit: Duration) -> String {
    match limit.as_secs() {
        seconds if seconds % 60 == 0 => format!("{} minutes", seconds / 60),
        1 => "1 second".to_string(),
        seconds => format!("{seconds} seconds"),
    }
}

/// What the author is told when typst is not there.
pub const ABSENT: &str = "a PDF is made by typst, which is not installed here (or not on PATH): \
install it from typst.app, or export the format typst instead (typst:6x9 for a trim size) \
to get the book's Typst source to set elsewhere";

/// Whether typst is there to run, asked before anything is made for an
/// export: it says its version and stops.
pub fn ready() -> Result<(), String> {
    let mut command = crate::host::command(TYPST);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::provider::reduce_environment(&mut command);
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err(format!(
            "{TYPST} --version failed, so no PDF can be made; {}",
            or_source()
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(ABSENT.to_string()),
        Err(error) => Err(format!("cannot run {TYPST}: {error}; {}", or_source())),
    }
}

fn or_source() -> &'static str {
    "export the format typst to get the book's Typst source instead"
}

/// The PDF typst makes from `source`, dated `made` (seconds since 1970),
/// so one draft always gives the same file.
pub fn pdf(source: &str, made: i64) -> Result<Vec<u8>, String> {
    if let Some(script) = uncovered_script(source) {
        return Err(format!(
            "{FONT}, the font storypnt sets a book in, has no {script} letters, which the book uses, \
             so its pages would show empty boxes. Nothing was written: export the format typst and \
             set it with a font that has them"
        ));
    }
    sweep_leftovers(&std::env::temp_dir());
    let folder = Folder::new().map_err(|error| format!("cannot make a folder for typst: {error}"))?;
    let input = folder.path.join("book.typ");
    let output = folder.path.join("book.pdf");
    std::fs::write(&input, source).map_err(|error| format!("cannot write the book for typst: {error}"))?;
    let mut command = crate::host::command(TYPST);
    command
        .arg("compile")
        .arg("--root")
        .arg(&folder.path)
        .arg("--ignore-system-fonts")
        .arg("--creation-timestamp")
        .arg(made.max(0).to_string())
        .arg(&input)
        .arg(&output)
        .current_dir(&folder.path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    crate::provider::reduce_environment(&mut command);
    let mut child = command.spawn().map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => ABSENT.to_string(),
        _ => format!("cannot run {TYPST}: {error}"),
    })?;
    // What it says goes to a thread of its own, so a long error cannot
    // fill the pipe and hold typst still.
    let mut errors = child.stderr.take();
    let said = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(errors) = errors.as_mut() {
            let _ = errors.take(64 * 1024).read_to_string(&mut text);
        }
        text
    });
    let started = Instant::now();
    let limit = limit();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{TYPST} took more than {} to set the book and was stopped; nothing was written",
                    as_told(limit)
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(error) => {
                let _ = child.kill();
                return Err(format!("cannot wait for {TYPST}: {error}"));
            }
        }
    };
    let said = said.join().unwrap_or_default();
    if !status.success() {
        return Err(format!(
            "{TYPST} could not set the book: {}; nothing was written. Export the format typst to see the source",
            first_error(&said)
        ));
    }
    let made = std::fs::read(&output).map_err(|error| format!("{TYPST} made no PDF: {error}"))?;
    if !names_the_font(&made) {
        return Err(FONTLESS.to_string());
    }
    Ok(made)
}

/// What the author is told when typst set the book without its font.
pub const FONTLESS: &str = "typst set the book without Libertinus Serif, so its pages would have \
no type; a typst built without its own fonts does this. Nothing was written: install typst \
from typst.app, or export the format typst to set the source elsewhere";

/// Whether a PDF holds the book's font. typst names an embedded font
/// without its spaces (`LibertinusSerif-Regular`); a typst with no fonts
/// of its own, told to use none of the system's, sets pages with no type
/// and still ends well, so its PDF is read for the name before it is kept.
fn names_the_font(pdf: &[u8]) -> bool {
    let name = FONT.replace(' ', "");
    pdf.windows(name.len()).any(|window| window == name.as_bytes())
}

/// The first line of typst's complaint, which names what went wrong. The
/// lines after it quote the source, which holds story text, and are left
/// out: a message can reach an agent that may not read the story.
fn first_error(said: &str) -> String {
    let line = said
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("error"))
        .unwrap_or("it gave no reason");
    line.chars().take(200).collect()
}

/// What the author is told of a PDF made: its size, its font, and what it
/// is not.
pub fn told(trim: &str) -> Vec<String> {
    vec![
        format!("set at {trim} in {FONT}, which typst carries and embeds in the PDF"),
        "it is a plain PDF, as Kindle Direct Publishing takes; not PDF/X, which typst cannot make".to_string(),
    ]
}

/// A folder made for one run, where only this user may enter, removed
/// when it is dropped: when the run ends, however it ends.
struct Folder {
    path: PathBuf,
}

static FOLDERS: AtomicU32 = AtomicU32::new(0);

impl Folder {
    fn new() -> std::io::Result<Folder> {
        let mut last = None;
        for _ in 0..8 {
            // Each RandomState is seeded afresh by the system.
            let mut hasher = RandomState::new().build_hasher();
            hasher.write_u32(FOLDERS.fetch_add(1, Ordering::Relaxed));
            let path = std::env::temp_dir().join(format!(
                "storypnt-typst-{}-{:016x}",
                std::process::id(),
                hasher.finish()
            ));
            #[cfg_attr(not(unix), allow(unused_mut))]
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            // `create`, not `create_all`: a folder already there is refused.
            match builder.create(&path) {
                Ok(()) => return Ok(Folder { path }),
                Err(error) => last = Some(error),
            }
        }
        Err(last.unwrap_or_else(|| std::io::Error::other("no folder could be made")))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// How old a run's folder must be before another run takes it for one
/// left behind: far past the longest a run may take.
const LEFT_BEHIND: Duration = Duration::from_secs(60 * 60);

/// Remove from `place` the folders of runs that ended without removing
/// their own, as a killed storypnt does. A folder is taken as left when
/// nothing in it has changed for an hour; one this user may not remove,
/// as another user's, is left as it is.
pub fn sweep_leftovers(place: &Path) {
    for folder in folders_in(place) {
        let changed = |path: &Path| std::fs::metadata(path).and_then(|data| data.modified()).ok();
        let inside: Vec<_> = std::fs::read_dir(&folder)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter_map(|entry| changed(&entry.path()))
                    .collect()
            })
            .unwrap_or_default();
        let last = match inside.into_iter().max() {
            Some(last) => Some(last),
            None => changed(&folder),
        };
        let old = last
            .and_then(|last| last.elapsed().ok())
            .is_some_and(|age| age > LEFT_BEHIND);
        if old {
            let _ = std::fs::remove_dir_all(&folder);
        }
    }
}

/// The first script in `source` whose letters the book's font lacks, by
/// name; None when it has them all. Only letters are weighed: marks and
/// symbols are typst's to fall back on.
pub fn uncovered_script(source: &str) -> Option<&'static str> {
    source
        .chars()
        .filter(|c| c.is_alphabetic() && !font_has(*c))
        .map(script_of)
        .next()
}

/// Whether Libertinus Serif has the letter `c`: Latin, Greek, Cyrillic
/// and Hebrew.
fn font_has(c: char) -> bool {
    matches!(c,
        '\u{0000}'..='\u{02FF}'   // Latin, its extensions, IPA, modifiers
        | '\u{0370}'..='\u{052F}' // Greek, Cyrillic
        | '\u{0590}'..='\u{05FF}' // Hebrew
        | '\u{1D00}'..='\u{1DBF}' // phonetic extensions
        | '\u{1E00}'..='\u{1FFF}' // Latin and Greek extended
        | '\u{2070}'..='\u{218F}' // super- and subscripts, letterlike
        | '\u{2C60}'..='\u{2C7F}' // Latin extended C
        | '\u{A720}'..='\u{A7FF}' // Latin extended D
        | '\u{FB00}'..='\u{FB4F}') // ligatures, Hebrew forms
}

/// The name of the script a letter the font lacks belongs to.
fn script_of(c: char) -> &'static str {
    match c {
        '\u{0530}'..='\u{058F}' => "Armenian",
        '\u{0600}'..='\u{08FF}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}' => "Arabic",
        '\u{0900}'..='\u{0DFF}' => "Indic",
        '\u{0E00}'..='\u{0EFF}' => "Thai or Lao",
        '\u{10A0}'..='\u{10FF}' => "Georgian",
        '\u{1100}'..='\u{11FF}' | '\u{AC00}'..='\u{D7AF}' => "Korean",
        '\u{1200}'..='\u{139F}' => "Ethiopic",
        '\u{3040}'..='\u{30FF}' => "Japanese",
        '\u{3400}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{2FA1F}' => "Chinese",
        _ => "such",
    }
}

/// Where typst's folders are made, for a test to see none is left.
pub fn folders_in(place: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(place)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with("storypnt-typst-"))
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_line_of_a_complaint_is_kept() {
        let said = "error: unexpected argument\n  ┌─ book.typ:9:3\n  │\n9 │   (\"A secret line\", false),\n";
        assert_eq!(first_error(said), "error: unexpected argument");
        assert_eq!(first_error(""), "it gave no reason");
    }

    /// The font's own scripts pass; a book in another is refused by the
    /// script's name, before typst runs. (OUT-004)
    #[test]
    fn a_book_in_a_script_the_font_lacks_is_refused_by_name() {
        assert_eq!(uncovered_script("Ἐν ἀρχῇ, «Привет», שָׁלוֹם, naïve façade — ﬁn"), None);
        assert_eq!(uncovered_script("She said 你好 and left"), Some("Chinese"));
        assert_eq!(uncovered_script("مرحبا"), Some("Arabic"));
        assert_eq!(uncovered_script("★ ☂ 🙂"), None);
        let refused = pdf("#set text(lang: \"zh\")\n雨巷", 0).unwrap_err();
        assert!(
            refused.contains("no Chinese letters") && !refused.contains("雨"),
            "{refused}"
        );
    }

    /// A folder a killed run left is removed by the next run; a folder of
    /// a run under way is not. (OUT-004)
    #[test]
    fn a_folder_a_killed_run_left_is_removed_by_the_next() {
        let place = std::env::temp_dir().join(format!("storypnt-sweep-test-{}", std::process::id()));
        std::fs::create_dir_all(&place).unwrap();
        let left = place.join("storypnt-typst-1-00000000000000aa");
        let busy = place.join("storypnt-typst-2-00000000000000bb");
        for folder in [&left, &busy] {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join("book.typ"), "x").unwrap();
        }
        let hours_ago = std::time::SystemTime::now() - Duration::from_secs(2 * 60 * 60);
        std::fs::File::options()
            .write(true)
            .open(left.join("book.typ"))
            .unwrap()
            .set_modified(hours_ago)
            .unwrap();
        sweep_leftovers(&place);
        let (left_gone, busy_kept) = (!left.exists(), busy.exists());
        let _ = std::fs::remove_dir_all(&place);
        assert!(left_gone && busy_kept, "left gone {left_gone}, busy kept {busy_kept}");
    }

    #[test]
    fn a_folder_is_gone_once_the_run_is_over() {
        let folder = Folder::new().unwrap();
        let path = folder.path.clone();
        std::fs::write(path.join("book.typ"), "x").unwrap();
        drop(folder);
        assert!(!path.exists());
    }
}

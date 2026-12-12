//! `storypnt send`: another program on this machine asks a storypnt that
//! is showing a story to show a scene, plan a draft of it, or list its
//! checks, from a key bound in the author's editor. (EDIT-008, convention 2.3)
//!
//! How it works, with no network: a running terminal view makes a folder
//! of its own in storypnt's state folder, `run/PID`, which only the person
//! can reach, and says in it which story it shows and in which tmux pane.
//! `send` writes a request there as a file, named so it cannot collide,
//! and waits a moment for the reply the view writes beside it. The view
//! looks for requests whenever its loop turns, and at least once a second
//! while idle, so a request costs nothing while none comes.
//!
//! What arrives is treated as the author's own keys would be: a draft is
//! only planned, and waits for the author's yes in the view. Nothing comes
//! back but a line saying what was done, or why not.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

use crate::folders;

/// How long `send` waits for the view to answer: it looks at least once a
/// second, so this is ample unless it is busy with the author's editor.
const ANSWER_WITHIN: Duration = Duration::from_secs(4);

/// How often `send` looks for the answer.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// A view whose folder has not been touched for this long is gone: one
/// that is running touches it at least once a second while idle.
const GONE_AFTER: Duration = Duration::from_secs(60);

/// The most a request may hold: a name or a path, never a manuscript.
const LONGEST: u64 = 4096;

/// What another program may ask for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Go to a scene, an event or any record, by its name or id, or the
    /// scene a working-copy file holds.
    Show(String),
    /// Plan a draft of a scene, for the author's yes.
    Draft(String),
    /// List a scene's findings.
    Check(String),
}

impl Asked {
    /// The words of a request, as `storypnt send` takes them.
    pub fn read(verb: &str, target: &str) -> Option<Asked> {
        let target = target.trim().to_string();
        if target.is_empty() || target.contains('\n') {
            return None;
        }
        match verb {
            "show" => Some(Asked::Show(target)),
            "draft" => Some(Asked::Draft(target)),
            "check" => Some(Asked::Check(target)),
            _ => None,
        }
    }

    /// The request as it is written to a file: the verb and the target on
    /// one line.
    fn line(&self) -> String {
        match self {
            Asked::Show(target) => format!("show {target}"),
            Asked::Draft(target) => format!("draft {target}"),
            Asked::Check(target) => format!("check {target}"),
        }
    }

    fn from_line(line: &str) -> Option<Asked> {
        let (verb, target) = line.trim_end_matches(['\r', '\n']).split_once(' ')?;
        Asked::read(verb, target)
    }

    /// What it is about: a name, an id or a file.
    pub fn target(&self) -> &str {
        match self {
            Asked::Show(target) | Asked::Draft(target) | Asked::Check(target) => target,
        }
    }
}

/// Where the views' folders are kept.
pub fn run_dir() -> Option<PathBuf> {
    folders::state_dir().map(|dir| dir.join("run"))
}

/// A view's own folder, where requests arrive. Dropping it removes the
/// folder, so `send` stops finding this view.
pub struct Inbox {
    folder: PathBuf,
    touched: Instant,
}

/// A request taken from the inbox, to be answered once it is done.
pub struct Request {
    pub asked: Asked,
    reply: PathBuf,
}

impl Inbox {
    /// Open this process's folder in `run`, saying it shows the story at
    /// `story`. Folders of views long gone are cleared away on the way.
    pub fn open(run: &Path, story: &Path) -> Result<Inbox, String> {
        clear_gone(run);
        let folder = run.join(std::process::id().to_string());
        make_private(&folder).map_err(|error| format!("cannot make {}: {error}", folder.display()))?;
        let story = std::fs::canonicalize(story).unwrap_or_else(|_| story.to_path_buf());
        let mut said = format!("story = {}\n", story.display());
        if let Some(pane) = tmux_pane() {
            said.push_str(&format!("tmux_pane = {pane}\n"));
        }
        std::fs::write(folder.join("view"), said)
            .map_err(|error| format!("cannot write in {}: {error}", folder.display()))?;
        Ok(Inbox {
            folder,
            touched: Instant::now(),
        })
    }

    /// The requests waiting, oldest first. Each is taken out of the folder
    /// as it is read; one that cannot be read is answered so at once.
    pub fn take(&mut self) -> Vec<Request> {
        // Said to be alive, so `send` and later views know it is.
        if self.touched.elapsed() >= Duration::from_secs(1) {
            let _ = std::fs::write(self.folder.join("alive"), "");
            self.touched = Instant::now();
        }
        let Ok(entries) = std::fs::read_dir(&self.folder) else {
            return Vec::new();
        };
        let mut waiting: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ending| ending == "request"))
            .collect();
        waiting.sort();
        let mut taken = Vec::new();
        for path in waiting {
            let reply = path.with_extension("reply");
            let read = read_small(&path);
            let _ = std::fs::remove_file(&path);
            match read.as_deref().and_then(Asked::from_line) {
                Some(asked) => taken.push(Request { asked, reply }),
                None => answer_at(&reply, "refused: storypnt could not read the request"),
            }
        }
        taken
    }
}

impl Request {
    /// Tell the program that asked what came of it.
    pub fn answer(&self, said: &str) {
        answer_at(&self.reply, said);
    }
}

impl Drop for Inbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Write an answer whole, so `send` never reads half of one: a file
/// beside it first, then moved into place.
fn answer_at(reply: &Path, said: &str) {
    let part = reply.with_extension("part");
    if std::fs::write(&part, said).is_ok() {
        let _ = std::fs::rename(&part, reply);
    }
}

fn read_small(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > LONGEST {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// Make a folder only the person can enter. On Windows it is inside their
/// own profile, which other people on the machine cannot read.
fn make_private(folder: &Path) -> std::io::Result<()> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

/// Remove the folders of views that have not said they are alive for a
/// long while: left behind by a storypnt that did not close itself.
fn clear_gone(run: &Path) {
    for view in views_in(run) {
        if view.gone() {
            let _ = std::fs::remove_dir_all(&view.folder);
        }
    }
}

/// A view as its folder describes it.
struct View {
    folder: PathBuf,
    pid: u32,
    story: PathBuf,
    tmux_pane: String,
}

impl View {
    /// How long since it last said it was alive.
    fn quiet_for(&self) -> Duration {
        let touched = |name: &str| {
            std::fs::metadata(self.folder.join(name))
                .and_then(|meta| meta.modified())
                .ok()
        };
        let last = touched("alive").or_else(|| touched("view"));
        last.and_then(|last| SystemTime::now().duration_since(last).ok())
            .unwrap_or(Duration::MAX)
    }

    fn gone(&self) -> bool {
        self.quiet_for() > GONE_AFTER
    }

    /// How a person names it with `--to`.
    fn named(&self) -> String {
        format!("pid:{}  ({})", self.pid, self.story.display())
    }
}

fn views_in(run: &Path) -> Vec<View> {
    let Ok(entries) = std::fs::read_dir(run) else {
        return Vec::new();
    };
    let mut views = Vec::new();
    for folder in entries.flatten().map(|entry| entry.path()) {
        let Some(pid) = folder
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.parse().ok())
        else {
            continue;
        };
        let Some(said) = read_small(&folder.join("view")) else {
            continue;
        };
        let field = |key: &str| {
            said.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(name, _)| name.trim() == key)
                .map(|(_, value)| value.trim().to_string())
                .unwrap_or_default()
        };
        views.push(View {
            pid,
            story: PathBuf::from(field("story")),
            tmux_pane: field("tmux_pane"),
            folder,
        });
    }
    views.sort_by_key(|view| view.pid);
    views
}

/// Send `asked` to a running view, and give back what it said of it.
/// `to` picks one where several are running: `pid:NUMBER`, or the story
/// they show, by its file's name or path.
pub fn send(asked: &Asked, to: Option<&str>) -> Result<String, String> {
    let run = run_dir().ok_or("no running storypnt was found")?;
    send_in(&run, asked, to)
}

/// `send`, looking for views in `run`.
pub fn send_in(run: &Path, asked: &Asked, to: Option<&str>) -> Result<String, String> {
    let view = choose(views_in(run).into_iter().filter(|view| !view.gone()).collect(), to)?;
    let name = format!("{:020}-{:016x}", now_nanos(), unguessable());
    let request = view.folder.join(format!("{name}.request"));
    let reply = view.folder.join(format!("{name}.reply"));
    let part = view.folder.join(format!("{name}.sending"));
    let written = std::fs::write(&part, asked.line()).and_then(|()| std::fs::rename(&part, &request));
    written.map_err(|error| format!("could not reach storypnt: {error}"))?;
    let until = Instant::now() + ANSWER_WITHIN;
    while Instant::now() < until {
        if let Some(said) = read_small(&reply) {
            let _ = std::fs::remove_file(&reply);
            return match said.strip_prefix("refused: ") {
                Some(why) => Err(why.to_string()),
                None => Ok(said),
            };
        }
        std::thread::sleep(LOOK_EVERY);
    }
    // Taken back, so a view that comes back to itself later does not act
    // on a request nobody waits for any more.
    let _ = std::fs::remove_file(&request);
    Err("storypnt did not answer: it may be waiting on your editor".to_string())
}

fn choose(mut found: Vec<View>, to: Option<&str>) -> Result<View, String> {
    if let Some(to) = to {
        match to.strip_prefix("pid:").and_then(|pid| pid.parse::<u32>().ok()) {
            Some(pid) => found.retain(|view| view.pid == pid),
            None => {
                let wanted = std::fs::canonicalize(to).unwrap_or_else(|_| PathBuf::from(to));
                found.retain(|view| {
                    view.story == wanted || view.story.file_name().is_some_and(|name| name.to_string_lossy() == to)
                });
            }
        }
    }
    match found.len() {
        0 => {
            return Err(match to {
                Some(to) => format!("no running storypnt shows {to}"),
                None => "no running storypnt was found: open a story with storypnt view first".to_string(),
            });
        }
        1 => return Ok(found.remove(0)),
        _ => {}
    }
    let panes: Vec<&str> = found.iter().map(|view| view.tmux_pane.as_str()).collect();
    if let Some(at) = in_my_window(&panes) {
        return Ok(found.remove(at));
    }
    let mut said = "more than one storypnt is running: choose one with --to".to_string();
    for view in &found {
        said.push_str(&format!("\n  --to {}", view.named()));
    }
    Err(said)
}

fn now_nanos() -> u128 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos())
}

/// A number nobody could guess, so two requests sent at once never share
/// a name. Each RandomState is seeded by the system.
fn unguessable() -> u64 {
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u32(std::process::id());
    hasher.finish()
}

/// This process's tmux pane, as `SERVER:%PANE`: pane ids are unique on
/// their server, wherever the pane is moved.
fn tmux_pane() -> Option<String> {
    let tmux = std::env::var("TMUX").ok()?;
    let server: u32 = tmux.rsplit(',').nth(1)?.parse().ok()?;
    let pane = std::env::var("TMUX_PANE").ok()?;
    pane.strip_prefix('%')?.parse::<u32>().ok()?;
    Some(format!("{server}:{pane}"))
}

/// Of several views, the one in the tmux window `send` runs in, if
/// exactly one is.
fn in_my_window(panes: &[&str]) -> Option<usize> {
    let first = panes.first()?;
    if panes.iter().all(|pane| pane == first) {
        return None;
    }
    let mine = tmux_pane()?;
    let (server, pane) = mine.split_once(':')?;
    // The window is asked for now: the editor may be in another window
    // than the one it was started in.
    let listed = Command::new("tmux")
        .args(["list-panes", "-t", pane, "-F", "#{pid}:#{pane_id}"])
        .output()
        .ok()?;
    if !listed.status.success() {
        return None;
    }
    let window = String::from_utf8(listed.stdout).ok()?;
    if !window.lines().any(|member| member == format!("{server}:{pane}")) {
        return None;
    }
    only_one_in(&window, panes)
}

fn only_one_in(window: &str, panes: &[&str]) -> Option<usize> {
    let mut here = panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| !pane.is_empty() && window.lines().any(|member| member == **pane));
    let (at, _) = here.next()?;
    here.next().is_none().then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_read_back_as_it_was_written() {
        for asked in [
            Asked::Show("The Salt Stair".to_string()),
            Asked::Draft("s1".to_string()),
            Asked::Check("/home/a/copy/01.02-the-seal.md".to_string()),
        ] {
            assert_eq!(Asked::from_line(&asked.line()), Some(asked));
        }
        assert_eq!(Asked::read("delete", "x"), None);
        assert_eq!(Asked::read("show", "  "), None);
        assert_eq!(Asked::read("show", "a\nb"), None);
    }

    #[test]
    fn only_one_view_in_the_window_is_chosen() {
        let window = "17:%1\n17:%2\n17:%3\n";
        let panes = ["29:%1", "", "17:%4", "17:%2"];
        assert_eq!(only_one_in(window, &panes), Some(3));
        assert_eq!(only_one_in(window, &["29:%1", ""]), None);
        assert_eq!(only_one_in(window, &["17:%1", "17:%2"]), None);
    }
}

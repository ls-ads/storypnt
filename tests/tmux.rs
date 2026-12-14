//! storypnt in a real terminal: inside tmux, typed at with real keys.
//! (DIST-004)
//!
//! The other tests draw on a test screen, which never meets a terminal's own
//! way of encoding keys, nor tmux passing them on. These run the built
//! program in a tmux pane, type at it with `send-keys`, and read the screen
//! back with `capture-pane`, the way a person in tmux would use it.
//!
//! They need tmux, so they run only when asked for. CI runs them on Linux
//! and macOS:
//!
//!     cargo test --test tmux -- --ignored
//!
//! Each test starts a tmux server of its own (`-L`) with no configuration,
//! so a tmux the person running the tests has open is never touched.

mod common;

use std::path::Path;
use std::process::Output;
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::Folder;
use storypnt::policy::{Agent, Asked, Powers, Trust};

/// How long anything is given to appear. Generous, because a tmux reading
/// keys from a terminal holds a lone Escape for up to half a second, to see
/// whether more of a sequence follows.
const PATIENCE: Duration = Duration::from_secs(10);

/// One session on a tmux server of the test's own.
struct Tmux {
    server: String,
    session: String,
}

impl Tmux {
    /// A handle on the session `name`, without starting anything.
    fn named(name: &str) -> Tmux {
        Tmux {
            server: format!("storypnt-test-{}-{name}", std::process::id()),
            session: name.to_string(),
        }
    }

    /// Start `command` in a new 100×30 session called `name`.
    fn start(name: &str, command: &str) -> Tmux {
        let tmux = Tmux::named(name);
        let started = tmux.run(&["new-session", "-d", "-s", name, "-x", "100", "-y", "30", command]);
        assert!(
            started.status.success(),
            "tmux would not start: {}",
            String::from_utf8_lossy(&started.stderr)
        );
        tmux
    }

    /// tmux, the real one by its full path: a named exception to the
    /// rule that a test reaches none of the person's programs. Its server,
    /// and so every pane, has the fenced environment, and `sh` for a shell.
    fn run(&self, args: &[&str]) -> Output {
        common::fenced(common::real("tmux").expect("tmux should be installed"))
            .env("SHELL", "/bin/sh")
            .args(["-u", "-L", &self.server, "-f", "/dev/null"])
            .args(args)
            .output()
            .expect("tmux should run; is it installed?")
    }

    /// Type `text` as it stands, one key per character.
    fn type_text(&self, text: &str) {
        // One string per call: some tmuxes put a space between separate
        // arguments, and a space would cancel a count such as the 3 in 3j.
        self.run(&["send-keys", "-t", &self.session, "-l", text]);
    }

    /// Press one named key, such as Enter, Tab, Escape or C-r.
    fn press(&self, key: &str) {
        self.run(&["send-keys", "-t", &self.session, key]);
    }

    /// Paste `text` as a terminal does: marked as a paste when the program
    /// has asked for that, and as plain keys when it has not. tmux turns
    /// each line break into a carriage return on the way, as terminals do.
    #[cfg(unix)]
    fn paste(&self, text: &str) {
        self.run(&["set-buffer", "-b", "test", "--", text]);
        self.run(&["paste-buffer", "-p", "-d", "-b", "test", "-t", &self.session]);
    }

    fn screen(&self) -> String {
        let captured = self.run(&["capture-pane", "-p", "-t", &self.session]);
        String::from_utf8_lossy(&captured.stdout).into_owned()
    }

    /// Wait until `done` is true of the screen, or fail showing the screen.
    fn wait(&self, what: &str, done: impl Fn(&str) -> bool) {
        let started = Instant::now();
        loop {
            let screen = self.screen();
            if done(&screen) {
                return;
            }
            assert!(
                started.elapsed() < PATIENCE,
                "waited {PATIENCE:?} for {what}; the screen shows:\n{screen}"
            );
            sleep(Duration::from_millis(50));
        }
    }

    fn wait_for(&self, text: &str) {
        self.wait(&format!("{text:?} to show"), |screen| screen.contains(text));
    }

    fn wait_for_gone(&self, text: &str) {
        self.wait(&format!("{text:?} to go"), |screen| !screen.contains(text));
    }

    /// Wait for a row of the sheet: the field's label, a gap, then `value`.
    /// The gap tells a row from the prompt line, which reads `label: value`.
    fn wait_for_row(&self, label: &str, value: &str) {
        let gap = format!("{label}  ");
        self.wait(&format!("{label} to read {value:?}"), |screen| {
            screen.lines().any(|line| line.contains(&gap) && line.contains(value))
        });
    }

    /// Wait for the program to end, which ends its session.
    fn wait_for_exit(&self) {
        let started = Instant::now();
        while self.run(&["has-session", "-t", &self.session]).status.success() {
            assert!(
                started.elapsed() < PATIENCE,
                "storypnt did not quit; the screen shows:\n{}",
                self.screen()
            );
            sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Tmux {
    fn drop(&mut self) {
        // This test's session only, never a whole server: if a tmux ever
        // ignored -L, the server would be someone's own.
        let _ = self.run(&["kill-session", "-t", &self.session]);
    }
}

/// Make a story with `storypnt new`, as a person would.
fn make_story(story: &Path) {
    let made = common::storypnt()
        .arg("new")
        .arg(story)
        .output()
        .expect("storypnt should start");
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
}

/// The command line that opens `story`, for tmux to hand to a shell.
fn storypnt_on(story: &Path) -> String {
    format!(
        "{} {}",
        quoted(env!("CARGO_BIN_EXE_storypnt")),
        quoted(&story.display().to_string())
    )
}

/// `text` as one word for a POSIX shell.
#[cfg(unix)]
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// On Windows, tmux is a port that hands commands to its own shell. The
/// paths these tests use have no spaces in them, so they need no quoting.
#[cfg(windows)]
fn quoted(text: &str) -> String {
    text.to_string()
}

#[test]
#[ignore = "needs tmux; CI runs it on Linux and macOS"]
fn an_author_fills_a_story_in_tmux_quits_reopens_and_undoes() {
    let folder = Folder::new();
    let story = folder.file("bell.storypnt");
    make_story(&story);

    // It opens on the story's own sheet; the line below is Characters.
    let tmux = Tmux::start("walk", &storypnt_on(&story));
    tmux.wait_for("bell · story");
    tmux.type_text("j");
    tmux.wait_for("a add a character");

    // Escape leaves a prompt and adds nothing. A lone Escape is the key a
    // terminal is most likely to mangle, since it also starts sequences.
    tmux.type_text("a");
    tmux.wait_for("new character:");
    tmux.press("Escape");
    tmux.wait_for_gone("new character:");

    tmux.type_text("a");
    tmux.wait_for("new character:");
    tmux.type_text("Mira Castellan");
    tmux.press("Enter");
    tmux.wait_for("added character Mira Castellan");

    // A line: want is the tenth field of a character.
    tmux.press("Tab");
    tmux.type_text("9j");
    tmux.wait_for("want: what they are after");
    tmux.press("Enter");
    tmux.type_text("to find her brother");
    tmux.press("Enter");
    tmux.wait_for_row("want", "to find her brother");

    // A dial, nine fields further down, turned with a count.
    tmux.type_text("9j");
    tmux.wait_for("agency: how far");
    tmux.type_text("7l");
    tmux.wait_for_row("agency", "makes things happen");

    // A choice, from the picker: role is the third field.
    tmux.type_text("gg");
    tmux.type_text("2j");
    tmux.press("Enter");
    tmux.wait_for("(not set)");
    tmux.type_text("j");
    tmux.press("Enter");
    tmux.wait_for_row("role", "protagonist");

    // A place, added from the list, and one of its dials. Places is the
    // sixth line: Story, the story, Characters, Mira, Relationships.
    tmux.press("Tab");
    tmux.type_text("6G");
    tmux.wait_for("a add a place");
    tmux.type_text("a");
    tmux.wait_for("new place:");
    tmux.type_text("The Salt Stair");
    tmux.press("Enter");
    tmux.wait_for("added place The Salt Stair");
    tmux.press("Tab");
    tmux.type_text("G");
    tmux.type_text("3l");
    tmux.wait_for_row("strangeness", "a little off");

    // Help opens on the keys of the pane in focus, and a key that does not
    // scroll it closes it.
    tmux.type_text("?");
    tmux.wait_for("keys · sheet");
    tmux.type_text("x");
    tmux.wait_for_gone("keys · sheet");

    // With nothing at work, Ctrl-C ends the session as q does, and
    // leaves the one file. (NAV-008)
    tmux.press("C-c");
    tmux.wait_for_exit();
    assert_eq!(folder.names(), ["bell.storypnt"]);

    // Opened again: undo walks back through what was done, and redo
    // brings it back.
    let again = Tmux::start("walk-again", &storypnt_on(&story));
    again.wait_for("The Salt Stair");
    again.type_text("u");
    again.wait_for("undone: strangeness on The Salt Stair");
    again.type_text("3u");
    again.wait_for("undone 3 changes; the last was agency on Mira Castellan");
    again.press("C-r");
    again.wait_for("redone: agency on Mira Castellan");
    again.type_text("q");
    again.wait_for_exit();
    assert_eq!(folder.names(), ["bell.storypnt"]);
}

/// Only where storypnt asks for pastes to be marked: a Windows console
/// hands them over as keys whatever it is asked.
#[cfg(unix)]
#[test]
#[ignore = "needs tmux; CI runs it on Linux and macOS"]
fn a_paste_goes_into_a_prompt_and_runs_nothing_outside_one() {
    let folder = Folder::new();
    let story = folder.file("paste.storypnt");
    make_story(&story);

    let tmux = Tmux::start("paste", &storypnt_on(&story));
    tmux.wait_for("paste · story");
    tmux.type_text("j");
    tmux.wait_for("a add a character");

    // Read as keys, this would add a character called q.
    tmux.paste("aq\ndd");
    tmux.wait_for("a paste goes only into a prompt");

    tmux.type_text("a");
    tmux.wait_for("new character:");
    tmux.paste("Mira\nCastellan");
    tmux.wait_for("new character: Mira Castellan");
    tmux.press("Enter");
    tmux.wait_for("added character Mira Castellan");

    tmux.type_text("q");
    tmux.wait_for_exit();
    assert_eq!(folder.names(), ["paste.storypnt"]);
}

#[cfg(unix)]
#[test]
#[ignore = "needs tmux; CI runs it on Linux and macOS"]
fn keys_reach_it_through_tmux_inside_tmux() {
    let folder = Folder::new();
    let story = folder.file("nested.storypnt");
    make_story(&story);

    // The outer tmux runs a second tmux, attached, and that one runs
    // storypnt. Every key typed into the outer passes through both, and the
    // inner one reads them as a terminal would, Escape included. TMUX is
    // unset because tmux otherwise refuses to start inside itself.
    // The inner tmux, too, by its full path: the pane's PATH is fenced.
    let inner = Tmux::named("nested-inner");
    let command = format!(
        "unset TMUX; exec {} -u -L {} -f /dev/null new-session -s {} {}",
        quoted(
            &common::real("tmux")
                .expect("tmux should be installed")
                .display()
                .to_string()
        ),
        inner.server,
        inner.session,
        quoted(&storypnt_on(&story))
    );
    let tmux = Tmux::start("nested-outer", &command);
    tmux.wait_for("nested · story");
    add_a_character_and_step_a_dial(&tmux);
    assert_eq!(folder.names(), ["nested.storypnt"]);
}

/// What a person does through a terminal that passes their keys on: open
/// the characters, start a name and take it back with Escape, add one, step
/// a dial, undo and redo, and quit.
#[cfg(unix)]
fn add_a_character_and_step_a_dial(tmux: &Tmux) {
    tmux.type_text("j");
    tmux.wait_for("a add a character");

    tmux.type_text("a");
    tmux.wait_for("new character:");
    tmux.press("Escape");
    tmux.wait_for_gone("new character:");

    tmux.type_text("a");
    tmux.wait_for("new character:");
    tmux.type_text("Nell Varga");
    tmux.press("Enter");
    tmux.wait_for("added character Nell Varga");
    tmux.press("Tab");
    tmux.type_text("18j");
    tmux.type_text("7l");
    tmux.wait_for_row("agency", "makes things happen");
    tmux.type_text("u");
    tmux.wait_for("undone: agency on Nell Varga");
    tmux.press("C-r");
    tmux.wait_for("redone: agency on Nell Varga");

    tmux.type_text("q");
    tmux.wait_for_exit();
}

/// Over SSH, and nested across it: a tmux here runs `ssh -t` to this same
/// machine, where a second tmux runs storypnt, as a person on a server
/// works inside the tmux on their own machine. Keys pass through a tmux,
/// ssh's terminal, and a tmux again. It needs an SSH server on localhost
/// that takes a key made for this test without asking, which CI sets up
/// on Linux and names in STORYPNT_SSH_TEST and STORYPNT_SSH_KEY; anywhere
/// else it does nothing.
#[cfg(unix)]
#[test]
#[ignore = "needs tmux and an SSH server on localhost; CI runs it on Linux"]
fn keys_reach_it_over_ssh_through_tmux_at_both_ends() {
    if std::env::var_os("STORYPNT_SSH_TEST").is_none() {
        // CI on Linux sets it up; a run there without it proves nothing.
        assert!(
            !(cfg!(target_os = "linux") && std::env::var_os("CI").is_some()),
            "CI on Linux should have started an SSH server for this test"
        );
        eprintln!("no SSH server on localhost here: STORYPNT_SSH_TEST is not set");
        return;
    }
    let folder = Folder::new();
    let story = folder.file("remote.storypnt");
    make_story(&story);

    // ssh, like tmux, is real and named by its full path, with a key CI
    // made for this test alone; it is told to read no ssh folder of the
    // person's, and the far side starts with the fenced homes too.
    let key = std::env::var("STORYPNT_SSH_KEY").expect("CI names the test's own key");
    let ssh = common::real("ssh").expect("ssh should be installed");
    let tmux_program = common::real("tmux").expect("tmux should be installed");
    let inner = Tmux::named("remote-inner");
    let remote = format!(
        "unset TMUX; exec /usr/bin/env -i HOME={} SHELL=/bin/sh TERM=\"$TERM\" {} -u -L {} -f /dev/null new-session -s {} {}",
        quoted(&common::sandbox().join("home").display().to_string()),
        quoted(&tmux_program.display().to_string()),
        inner.server,
        inner.session,
        quoted(&storypnt_on(&story))
    );
    let command = format!(
        "exec {} -t -F /dev/null -i {} -o IdentitiesOnly=yes -o IdentityAgent=none -o BatchMode=yes \
         -o UserKnownHostsFile={} -o StrictHostKeyChecking=accept-new localhost {}",
        quoted(&ssh.display().to_string()),
        quoted(&key),
        quoted(&folder.file("known_hosts").display().to_string()),
        quoted(&remote)
    );
    let tmux = Tmux::start("remote-outer", &command);
    tmux.wait_for("remote · story");
    add_a_character_and_step_a_dial(&tmux);
    assert_eq!(folder.names(), ["known_hosts", "remote.storypnt"]);
}

/// An agent's change, made on a connection of its own while the author
/// types nothing, shows within a second or two, and waits in Review.
/// (FILE-005, D-017)
#[test]
#[ignore = "needs tmux; CI runs it on Linux and macOS"]
fn an_agents_change_shows_while_the_author_types_nothing() {
    let folder = Folder::new();
    let story = folder.file("idle.storypnt");
    make_story(&story);

    let tmux = Tmux::start("idle", &storypnt_on(&story));
    tmux.wait_for("idle · story");

    // The agent is told to propose: direct writes are on for a story with
    // nothing set (convention A20), so this test's own file turns them off.
    // Kept apart, so the story's folder holds the story alone.
    let elsewhere = Folder::new();
    let trust = Trust::at(elsewhere.file("trust"));
    let opened = storypnt::tools::Story::open(&story).unwrap();
    let key = storypnt::policy::StoryKey::of(&opened, &story).unwrap();
    drop(opened);
    trust.set_direct(&key, false).unwrap();
    let mut agent = Agent::open(&story, trust, Powers::person()).unwrap();
    agent.call("claude-code");
    let asked = Asked::Add {
        kind: "character".to_string(),
        name: "Oren Vale".to_string(),
    };
    agent.propose(&[asked]).unwrap();
    agent.close().unwrap();
    tmux.wait_for("1 to review");

    tmux.type_text("5gt");
    tmux.wait_for("add character Oren Vale");
    tmux.type_text("ja");
    tmux.wait_for("applied add character Oren Vale");
    tmux.wait_for_gone("to review");

    tmux.type_text("q");
    tmux.wait_for_exit();
    assert_eq!(folder.names(), ["idle.storypnt"]);
}

/// In a real terminal, the commands that are the author's own run as the
/// author: a setting is set, a manuscript comes in as the author's prose,
/// and saved prose is recorded as the person at the terminal. Run from a
/// pipe the first two are refused; tests/cli.rs shows that. (Convention
/// A16, SAFE-020)
#[test]
#[ignore = "needs tmux; CI runs it on Linux and macOS"]
fn at_a_real_terminal_the_authors_own_commands_run_as_the_author() {
    let folder = Folder::new();
    let story = folder.file("bell.storypnt");
    make_story(&story);
    let manuscript = folder.file("bell.md");
    std::fs::write(&manuscript, "# Low Water\n\nThe stair gave way\n").unwrap();
    let program = quoted(env!("CARGO_BIN_EXE_storypnt"));
    let on = quoted(&story.display().to_string());
    let line = format!(
        "{program} settings set {on} genre sea && {program} import {on} {} \
         && {program} save-prose {on} 'The stair gave way' 'It held.' && echo ALL-RAN; read wait",
        quoted(&manuscript.display().to_string())
    );
    let tmux = Tmux::start("author", &line);
    tmux.wait_for("ALL-RAN");

    let mut opened = storypnt::tools::Story::open(&story).unwrap();
    let world = opened.world().unwrap();
    let own = world.story().unwrap().id.clone();
    assert_eq!(world.text(&own, "genre"), Some("sea"));
    let versions = opened.versions().unwrap();
    assert_eq!(versions.len(), 2, "{versions:?}");
    for version in &versions {
        assert_eq!(version.writer, "author", "{version:?}");
    }
    assert_eq!(versions[1].actor, storypnt::tools::AT_TERMINAL);
    let head = opened.head().unwrap();
    let change = opened.history_change(head).unwrap().unwrap();
    assert_eq!(change.decided, storypnt::tools::AUTHOR);
}

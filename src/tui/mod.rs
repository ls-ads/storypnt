//! The terminal view.
//!
//! One loop, one inbox. A thread reads the keyboard and puts what it reads
//! in the inbox; the loop takes it, lets the app act on it, and draws. The
//! loop sleeps in `recv` whenever nothing is happening, so an idle storypnt
//! uses no CPU. (PERF-003)
//!
//! The reader takes turns with the loop: after each batch it waits until
//! the loop says go. That is what lets the loop hand the terminal to the
//! author's editor: while the editor runs, nothing here reads the keyboard,
//! so no key meant for the editor is taken. (EDIT-002)
//!
//! Work that takes time (a model writing, later) will run on its own thread
//! and report through the same inbox, so the keyboard is never waited on.
//! (PERF-002)

mod app;
mod chord;
mod clip;
mod draft;
mod editor;
mod line;
mod overlay;
mod pager;
mod plot;
mod review;
mod sheet;
mod text;
pub mod theme;
mod tree;

use std::io::{IsTerminal, Write};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event};

pub use app::{App, EditRequest, Request, View};
use editor::Outcome;

use crate::policy::Trust;
use crate::tools::Story;
use crate::workcopy::Places;

/// How long the loop sleeps, when nothing happens, before it looks whether
/// another program (an agent) has changed the story. Looking is one
/// question to the story file, so storypnt at rest still costs nothing to
/// speak of, and an agent's work shows within a second.
const LOOK_AGAIN: Duration = Duration::from_secs(1);

/// Everything the loop can be woken by. Only the keyboard and the window so
/// far; workers will add their own messages here.
enum Message {
    /// Input that arrived together: a key, or a held key, or a paste.
    Input(Vec<Event>),
}

/// Show `story`, kept at `path`, in the terminal until the author quits,
/// then close it. `title` is the story's name as shown at the top of the
/// screen.
pub fn run(story: Story, title: String, path: &Path) -> Result<(), String> {
    // Read the story before taking over the screen, so a file that cannot be
    // read fails with a plain line on a normal terminal.
    let mut app = App::new(story, title, theme::load())?;
    app.trusting(Trust::here(), path);
    app.copying(Places::here(), path);

    let outcome = if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        show(&mut app)
    } else {
        Err("showing a story needs a terminal, and this is not one".to_string())
    };

    let closed = app.into_story().close();
    outcome.and(closed)
}

/// Take over the screen, run the loop, and give the screen back whatever
/// happened in between.
fn show(app: &mut App) -> Result<(), String> {
    let mut terminal = ratatui::try_init().map_err(|error| format!("cannot take over the terminal: {error}"))?;
    mark_pastes(true);
    // ratatui's own hook gives the screen back if storypnt panics. This one
    // runs first and stops the marking, so the shell is left as it was.
    let give_back_screen = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        mark_pastes(false);
        give_back_screen(info);
    }));

    let outcome = main_loop(&mut terminal, app);
    mark_pastes(false);
    let restored = ratatui::try_restore().map_err(|error| format!("cannot give the terminal back: {error}"));
    outcome.and(restored)
}

/// Ask the terminal to mark where a paste starts and ends, so that pasted
/// text arrives as text, not as keys that would run as commands. A terminal
/// that does not know the request ignores it, and its pastes arrive as keys,
/// which `App::on_input` allows for.
#[cfg(not(windows))]
fn mark_pastes(on: bool) {
    use ratatui::crossterm::event::{DisableBracketedPaste, EnableBracketedPaste};
    use ratatui::crossterm::execute;

    let mut out = std::io::stdout();
    // If the request cannot even be written, pastes arrive as keys: no worse
    // than a terminal that ignores it.
    let _ = if on {
        execute!(out, EnableBracketedPaste)
    } else {
        execute!(out, DisableBracketedPaste)
    };
}

/// A Windows console hands a paste over as keys whatever it is asked, so
/// there is nothing to ask.
#[cfg(windows)]
fn mark_pastes(_on: bool) {}

fn main_loop(terminal: &mut DefaultTerminal, app: &mut App) -> Result<(), String> {
    let (sender, inbox) = mpsc::channel();
    let (go, wait_for_go) = mpsc::channel();
    // The reader ends when the loop has gone and there is nobody left to
    // send to or to wait for.
    thread::spawn(move || read_input(&sender, &wait_for_go));

    let mut draw = true;
    while !app.quit {
        if draw {
            terminal
                .draw(|frame| app.draw(frame))
                .map_err(|error| format!("cannot draw to the terminal: {error}"))?;
        }
        let message = match inbox.recv_timeout(LOOK_AGAIN) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) => {
                draw = app.look_for_outside_changes();
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return Err("the terminal stopped sending input".to_string()),
        };
        draw = true;
        match message {
            Message::Input(batch) => {
                app.on_input(&batch);
                while let Some(request) = app.take_request() {
                    serve(terminal, app, request)?;
                }
                // Not after quitting: then the keyboard is left alone, for
                // the shell to have back.
                if !app.quit && go.send(()).is_err() {
                    return Err("the terminal stopped sending input".to_string());
                }
            }
        }
    }
    Ok(())
}

/// The reader. It reads one event, then whatever else is already waiting
/// (a held key, a paste), sends them as one batch so that a burst of input
/// costs one redraw, and then waits for the loop's go before reading again.
/// Both waits sleep, so this too costs nothing while idle.
fn read_input(inbox: &Sender<Message>, go: &Receiver<()>) {
    loop {
        let Ok(first) = event::read() else { return };
        let mut batch = vec![first];
        while let Ok(true) = event::poll(Duration::ZERO) {
            match event::read() {
                Ok(input) => batch.push(input),
                Err(_) => break,
            }
        }
        if inbox.send(Message::Input(batch)).is_err() || go.recv().is_err() {
            return;
        }
    }
}

/// Do what only the loop can do, because it owns the terminal.
fn serve(terminal: &mut DefaultTerminal, app: &mut App, request: Request) -> Result<(), String> {
    match request {
        Request::Copy(text) => {
            // OSC 52: the terminal puts the text on the system clipboard. A
            // terminal that does not know the sequence ignores it.
            let mut out = std::io::stdout();
            let _ = out.write_all(clip::osc52(&text).as_bytes()).and_then(|()| out.flush());
        }
        Request::Edit(request) => {
            hand_over()?;
            let outcome = editor::edit(&request.text, request.suffix);
            let taken_back = take_back(terminal);
            // What the editor saved goes to the story before anything else,
            // so it is kept even if the terminal cannot be taken back. Then
            // there is no asking the author whether to keep text saved by an
            // editor that failed: it is kept, and u takes it back.
            match outcome {
                Outcome::Saved(text) => app.edited(request, Ok(text)),
                Outcome::SavedThenFailed { text, .. } if taken_back.is_err() => app.edited(request, Ok(text)),
                Outcome::SavedThenFailed { text, error } => app.edited_then_failed(request, text, error),
                Outcome::Failed(error) => app.edited(request, Err(error)),
            }
            taken_back?;
        }
    }
    Ok(())
}

/// Give the terminal to the author's editor: the screen and keyboard as
/// they were before storypnt started.
fn hand_over() -> Result<(), String> {
    mark_pastes(false);
    ratatui::try_restore().map_err(|error| format!("cannot hand the terminal to the editor: {error}"))
}

/// Take the terminal back once the editor has closed.
fn take_back(terminal: &mut DefaultTerminal) -> Result<(), String> {
    use ratatui::crossterm::execute;
    use ratatui::crossterm::terminal::{EnterAlternateScreen, enable_raw_mode};

    let taken_back = enable_raw_mode().and_then(|()| execute!(std::io::stdout(), EnterAlternateScreen));
    taken_back.map_err(|error| format!("cannot take the terminal back from the editor: {error}"))?;
    mark_pastes(true);
    // The editor drew over everything, and the window may have changed size
    // while it was open: draw the whole screen afresh.
    terminal
        .clear()
        .map_err(|error| format!("cannot draw to the terminal: {error}"))
}

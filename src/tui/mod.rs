//! The terminal view.
//!
//! One loop, one inbox. A thread reads the keyboard and puts each event in
//! the inbox; the loop takes whatever has arrived, lets the app act on it,
//! and draws. The loop sleeps in `recv` whenever nothing is happening, so an
//! idle storypnt uses no CPU. (PERF-003)
//!
//! Work that takes time (a model writing, later) will run on its own thread
//! and report through the same inbox, so the keyboard is never waited on.
//! (PERF-002)

mod app;
mod chord;
mod line;
mod sheet;
mod text;
pub mod theme;
mod tree;

use std::io::IsTerminal;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event};

pub use app::App;

use crate::tools::Story;

/// Everything the loop can be woken by. Only the keyboard and the window so
/// far; workers will add their own messages here.
enum Message {
    Input(Event),
}

/// Show `story` in the terminal until the author quits, then close it.
/// `title` is the story's name as shown at the top of the screen.
pub fn run(story: Story, title: String) -> Result<(), String> {
    // Read the story before taking over the screen, so a file that cannot be
    // read fails with a plain line on a normal terminal.
    let mut app = App::new(story, title, theme::load())?;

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
    // The reader blocks in `event::read`, so it too costs nothing while idle.
    // It ends when the loop has gone and there is nobody left to send to.
    thread::spawn(move || {
        while let Ok(input) = event::read() {
            if sender.send(Message::Input(input)).is_err() {
                break;
            }
        }
    });

    while !app.quit {
        terminal
            .draw(|frame| app.draw(frame))
            .map_err(|error| format!("cannot draw to the terminal: {error}"))?;
        let Some(first) = next(&inbox) else {
            return Err("the terminal stopped sending input".to_string());
        };
        // Take whatever else has already arrived (a held key, a paste) before
        // drawing again, so a burst of input costs one redraw, not one each.
        let burst: Vec<Event> = std::iter::once(first)
            .chain(inbox.try_iter())
            .map(|Message::Input(event)| event)
            .collect();
        app.on_input(&burst);
    }
    Ok(())
}

fn next(inbox: &Receiver<Message>) -> Option<Message> {
    inbox.recv().ok()
}

//! The terminal view.
//!
//! One loop, one inbox. A thread reads the keyboard and puts each event in
//! the inbox; the loop takes one message, lets the app act on it, and draws.
//! The loop sleeps in `recv` whenever nothing is happening, so an idle
//! storypnt uses no CPU. (PERF-003)
//!
//! Work that takes time (a model writing, later) will run on its own thread
//! and report through the same inbox, so the keyboard is never waited on.
//! (PERF-002)

mod app;
mod line;
mod sheet;
mod text;
pub mod theme;
mod tree;

use std::io::IsTerminal;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};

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
    let outcome = main_loop(&mut terminal, app);
    let restored = ratatui::try_restore().map_err(|error| format!("cannot give the terminal back: {error}"));
    outcome.and(restored)
}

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
        handle(app, first);
        // Take whatever else has already arrived (a held key, a paste) before
        // drawing again, so a burst of input costs one redraw, not one each.
        for message in inbox.try_iter() {
            handle(app, message);
        }
    }
    Ok(())
}

fn next(inbox: &Receiver<Message>) -> Option<Message> {
    inbox.recv().ok()
}

fn handle(app: &mut App, message: Message) {
    match message {
        // Windows reports key releases as well as presses; only presses count.
        Message::Input(Event::Key(key)) if key.kind != KeyEventKind::Release => app.on_key(key),
        // A resize needs no handling beyond the redraw every message causes.
        Message::Input(_) => {}
    }
}

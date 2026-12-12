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
//! A run of a model works on a thread of its own and reports through the
//! same inbox, so the keyboard is never waited on. (PERF-002)
//!
//! Requests from another program (`storypnt send`) wait in a folder, and
//! are looked for at every turn of the loop and every idle second.
//! (EDIT-008)

mod app;
mod chord;
mod clip;
mod draft;
pub(crate) mod editor;
mod line;
mod overlay;
mod pager;
mod plan_box;
mod plot;
mod review;
mod run;
mod sheet;
mod talk;
mod text;
pub mod theme;
mod tree;

use std::any::Any;
use std::io::{IsTerminal, Write};
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event};

use crate::config::Configured;
pub use app::{
    App, AskWork, EditRequest, ExportWork, Exporting, Measure, ReadWork, Request, Shown, TalkWork, Then, View, Work,
};
use editor::Outcome;

use crate::harness::talk::{Ended, Heard};
use crate::harness::{self, Report};
use crate::policy::Trust;
use crate::provider::{self, Said};
use crate::tools::{SceneLine, Story};
use crate::workcopy::Places;

/// How long the loop sleeps, when nothing happens, before it looks whether
/// another program (an agent) has changed the story. Looking is one
/// question to the story file, so storypnt at rest still costs nothing to
/// speak of, and an agent's work shows within a second.
const LOOK_AGAIN: Duration = Duration::from_secs(1);

/// How long quitting waits for a run it has stopped to record that it has.
/// Stopping shuts the vendor's connection at once, so this is ample.
const RUN_ENDS_WITHIN: Duration = Duration::from_secs(3);

const INPUT_GONE: &str = "the terminal stopped sending input";

/// Everything the loop can be woken by.
enum Message {
    /// Input that arrived together: a key, or a held key, or a paste.
    Input(Vec<Event>),
    /// The keyboard can no longer be read.
    InputGone,
    /// What a run at work says: a step begun or ended, more of an answer.
    Run(Report),
    /// A run's thread has ended: with an error if the run could not go on.
    RunOver(i64, Result<(), String>),
    /// What a turn of a talk at work says: words, or a tool used.
    Talk(Heard),
    /// A turn's thread has ended: what has been said in the talk now, and
    /// how the turn ended, or why it could not go on.
    TalkOver(i64, Vec<Said>, Result<Ended, String>),
    /// Draft's scenes measured against their briefs, as asked at the
    /// `n`th reload.
    Measured(u64, Result<Vec<SceneLine>, String>),
    /// A report worked out aside: what to show.
    ReadOver(Result<Shown, String>),
    /// The export's thread has ended: what it wrote, or why not.
    ExportOver(Result<Exporting, String>),
    /// The vendors have said their prices, or the time for them is up:
    /// what they said, and what waited on it.
    Asked(Vec<Configured>, Then),
    /// A run's thread failed on a fault in storypnt itself. The loop fails
    /// with it, as it would on a fault of its own.
    RunFault(Box<dyn Any + Send>),
}

/// Show `story`, kept at `path`, in the terminal until the author quits,
/// then close it. `title` is the story's name as shown at the top of the
/// screen.
pub fn run(story: Story, title: String, path: &Path) -> Result<(), String> {
    // Read the story before taking over the screen, so a file that cannot be
    // read fails with a plain line on a normal terminal.
    let (theme, problem) = theme::load();
    let mut app = App::new(story, title, theme)?;
    if let Some(problem) = problem {
        app.warn(format!("{problem}; the default colours are used"));
    }
    app.trusting(Trust::here(), path);
    app.copying(Places::here(), path);
    if let Some(run) = crate::send::run_dir() {
        app.receiving(&run, path);
    }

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

    // A write is made on this thread, so a slow one is said by a watcher
    // of its own. (PERF-002)
    let stop_watching = crate::saving::watch(app.saving(), crate::saving::BOUND, say_saving);
    let outcome = main_loop(&mut terminal, app);
    stop_watching.store(true, std::sync::atomic::Ordering::SeqCst);
    mark_pastes(false);
    let restored = ratatui::try_restore().map_err(|error| format!("cannot give the terminal back: {error}"));
    outcome.and(restored)
}

/// Say on the bottom line that the story is being saved. The view's own
/// thread is inside the write, so nothing else draws meanwhile; once it is
/// out, the view draws itself whole again over this. (PERF-002)
fn say_saving() {
    use ratatui::crossterm::cursor::{MoveTo, RestorePosition, SavePosition};
    use ratatui::crossterm::style::{Attribute, Print, SetAttribute};
    use ratatui::crossterm::{execute, terminal};

    let Ok((_, rows)) = terminal::size() else { return };
    let mut out = std::io::stdout();
    // If it cannot be written, the write still finishes; only the word is lost.
    let _ = execute!(
        out,
        SavePosition,
        MoveTo(0, rows.saturating_sub(1)),
        SetAttribute(Attribute::Reverse),
        Print(" saving… "),
        SetAttribute(Attribute::Reset),
        RestorePosition
    );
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
    let reader = sender.clone();
    thread::spawn(move || read_input(&reader, &wait_for_go));

    let outcome = take_turns(terminal, app, &inbox, &sender, &go);
    let_run_end(app, &inbox);
    let_export_end(app, &inbox);
    outcome
}

/// Wait for something to happen, let the app act on it, and draw, until
/// the author quits.
fn take_turns(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    inbox: &Receiver<Message>,
    sender: &Sender<Message>,
    go: &Sender<()>,
) -> Result<(), String> {
    let mut draw = true;
    while !app.quit {
        // Saving was said over the screen: draw all of it again.
        if app.saving().take_said() {
            terminal
                .clear()
                .map_err(|error| format!("cannot draw to the terminal: {error}"))?;
            draw = true;
        }
        if draw {
            terminal
                .draw(|frame| app.draw(frame))
                .map_err(|error| format!("cannot draw to the terminal: {error}"))?;
        }
        let message = match inbox.recv_timeout(LOOK_AGAIN) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) => {
                draw = app.look_for_outside_changes();
                draw |= app.serve_sent();
                set_going(terminal, app, sender)?;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return Err(INPUT_GONE.to_string()),
        };
        draw = true;
        match message {
            Message::Input(batch) => {
                app.on_input(&batch);
                // Served here and only here, while the reader waits for its
                // go: an editor must have the keyboard to itself.
                while let Some(request) = app.take_request() {
                    serve(terminal, app, request, sender)?;
                }
                // Not after quitting: then the keyboard is left alone, for
                // the shell to have back.
                if !app.quit && go.send(()).is_err() {
                    return Err(INPUT_GONE.to_string());
                }
            }
            Message::InputGone => return Err(INPUT_GONE.to_string()),
            // Reports come at most about thirty times a second, as the
            // harness gathers an answer's text between them, so each one
            // can be drawn.
            Message::Run(report) => app.on_report(report),
            Message::RunOver(run, outcome) => app.run_over(run, outcome),
            Message::Talk(heard) => app.on_heard(heard),
            Message::TalkOver(run, said, ended) => app.talk_over(run, said, ended),
            Message::ExportOver(outcome) => app.export_over(outcome),
            Message::Asked(said, then) => app.vendors_answered(said, then),
            Message::Measured(n, lines) => app.measured(n, lines),
            Message::ReadOver(shown) => app.read_over(shown),
            Message::RunFault(fault) => panic::resume_unwind(fault),
        }
        // Requests from `storypnt send` are looked for at every turn, so
        // one is not kept waiting while the author types. (EDIT-008)
        app.serve_sent();
        set_going(terminal, app, sender)?;
    }
    Ok(())
}

/// Set going the work asked for that needs no terminal, whatever woke the
/// loop: a run's end, say, reloads Draft and asks for it to be measured
/// with no key pressed.
fn set_going(terminal: &mut DefaultTerminal, app: &mut App, sender: &Sender<Message>) -> Result<(), String> {
    while let Some(request) = app.take_background_request() {
        serve(terminal, app, request, sender)?;
    }
    Ok(())
}

/// When storypnt closes with a run still at work, stop the run as Ctrl-c
/// would, and give it a moment to record that it has stopped, so the
/// story does not go on showing it as running. Whatever it finished is
/// kept, and `r` in the Run view carries it on.
fn let_run_end(app: &mut App, inbox: &Receiver<Message>) {
    let Some(run) = app.stop_live_run() else { return };
    let until = Instant::now() + RUN_ENDS_WITHIN;
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        match inbox.recv_timeout(left) {
            Ok(Message::RunOver(ended, _) | Message::TalkOver(ended, ..)) if ended == run => return,
            Ok(_) => {}
            Err(_) => return,
        }
    }
}

/// When storypnt closes while the book is being written, stop it as
/// Ctrl-c would and wait a moment for it to say so, so that no draft is
/// left recorded for a book never written.
fn let_export_end(app: &mut App, inbox: &Receiver<Message>) {
    if !app.stop_export_on_quit() {
        return;
    }
    let until = Instant::now() + RUN_ENDS_WITHIN;
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        match inbox.recv_timeout(left) {
            Ok(Message::ExportOver(_)) | Err(_) => return,
            Ok(_) => {}
        }
    }
}

/// The reader. It reads one event, then whatever else is already waiting
/// (a held key, a paste), sends them as one batch so that a burst of input
/// costs one redraw, and then waits for the loop's go before reading again.
/// Both waits sleep, so this too costs nothing while idle.
fn read_input(inbox: &Sender<Message>, go: &Receiver<()>) {
    loop {
        let Ok(first) = event::read() else {
            // The loop must be told: its inbox stays open while it holds a
            // sender of its own, for runs.
            let _ = inbox.send(Message::InputGone);
            return;
        };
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

/// Do what only the loop can do, because it owns the terminal and the
/// inbox.
fn serve(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    request: Request,
    inbox: &Sender<Message>,
) -> Result<(), String> {
    match request {
        Request::Work(work) => set_to_work(app, work, inbox),
        Request::Talk(work) => set_to_talk(app, *work, inbox),
        Request::Copy(text) => {
            // OSC 52: the terminal puts the text on the system clipboard. A
            // terminal that does not know the sequence ignores it.
            let mut out = std::io::stdout();
            let _ = out.write_all(clip::osc52(&text).as_bytes()).and_then(|()| out.flush());
        }
        Request::Export(work) => set_to_export(app, work, inbox),
        Request::Measure(work) => set_to_measure(work, inbox),
        Request::Read(work) => set_to_read(app, work, inbox),
        Request::Ask(work) => set_to_ask(work, inbox),
        Request::Redraw => terminal
            .clear()
            .map_err(|error| format!("cannot draw to the terminal: {error}"))?,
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

/// Set a run to work on a thread of its own. Everything it says comes back
/// through the inbox, and so does its end, however it ends.
fn set_to_work(app: &mut App, work: Work, inbox: &Sender<Message>) {
    let run = work.run;
    let inbox = inbox.clone();
    let spawned = thread::Builder::new().name(format!("run {run}")).spawn(move || {
        let worked = panic::catch_unwind(AssertUnwindSafe(|| {
            harness::work(
                &work.path,
                run,
                &work.models,
                &work.stop,
                provider::WAIT,
                &mut |report| {
                    // Once the loop has gone there is nobody to tell; the run
                    // still records everything in the story.
                    let _ = inbox.send(Message::Run(report));
                },
            )
        }));
        let _ = match worked {
            Ok(outcome) => inbox.send(Message::RunOver(run, outcome)),
            Err(fault) => inbox.send(Message::RunFault(fault)),
        };
    });
    if let Err(error) = spawned {
        app.run_over(run, Err(format!("it could not be set to work: {error}")));
    }
}

/// Write the book on a thread of its own, so the view goes on answering
/// keys while a long one is set out. (PERF-002)
fn set_to_export(app: &mut App, work: ExportWork, inbox: &Sender<Message>) {
    let inbox = inbox.clone();
    let spawned = thread::Builder::new().name("export".to_string()).spawn(move || {
        let worked = panic::catch_unwind(AssertUnwindSafe(|| work.work()));
        let _ = match worked {
            Ok(outcome) => inbox.send(Message::ExportOver(outcome)),
            Err(fault) => inbox.send(Message::RunFault(fault)),
        };
    });
    if let Err(error) = spawned {
        app.export_over(Err(format!("the book could not be written: {error}")));
    }
}

/// Ask the vendors for their prices on a thread of its own, so the keys
/// never wait on a slow vendor. Should the thread not start, the plan goes
/// ahead with no vendor's word, as when none answers in time. (PERF-002)
fn set_to_ask(work: AskWork, inbox: &Sender<Message>) {
    let (models, then) = (work.models.clone(), work.then.clone());
    let sent = inbox.clone();
    let spawned = thread::Builder::new()
        .name("asking vendors".to_string())
        .spawn(move || {
            let worked = panic::catch_unwind(AssertUnwindSafe(|| work.work()));
            let _ = match worked {
                Ok((said, then)) => sent.send(Message::Asked(said, then)),
                Err(fault) => sent.send(Message::RunFault(fault)),
            };
        });
    if spawned.is_err() {
        let _ = inbox.send(Message::Asked(models, then));
    }
}

/// Measure Draft's scenes against their briefs on a thread of its own:
/// on a long book every brief takes longer to work out than a keystroke
/// may. Should the thread not start, the marks stay as they were.
/// (PERF-002)
fn set_to_measure(work: Measure, inbox: &Sender<Message>) {
    let inbox = inbox.clone();
    let _ = thread::Builder::new().name("measure".to_string()).spawn(move || {
        let worked = panic::catch_unwind(AssertUnwindSafe(|| work.work()));
        let _ = match worked {
            Ok(lines) => inbox.send(Message::Measured(work.n, lines)),
            Err(fault) => inbox.send(Message::RunFault(fault)),
        };
    });
}

/// Work out a report on the whole book on a thread of its own. (PERF-002)
fn set_to_read(app: &mut App, work: ReadWork, inbox: &Sender<Message>) {
    let inbox = inbox.clone();
    let spawned = thread::Builder::new().name("read".to_string()).spawn(move || {
        let worked = panic::catch_unwind(AssertUnwindSafe(|| work.work()));
        let _ = match worked {
            Ok(shown) => inbox.send(Message::ReadOver(shown)),
            Err(fault) => inbox.send(Message::RunFault(fault)),
        };
    });
    if let Err(error) = spawned {
        app.read_over(Err(format!("the book could not be read: {error}")));
    }
}

/// Set a turn of a talk to work on a thread of its own, as a run is. What
/// has been said goes with it, and comes back when it ends, grown by the
/// turn.
fn set_to_talk(app: &mut App, work: TalkWork, inbox: &Sender<Message>) {
    let run = work.turn.run;
    // Kept here too, should the thread not start.
    let said = work.said.clone();
    let inbox = inbox.clone();
    let spawned = thread::Builder::new().name(format!("talk {run}")).spawn(move || {
        let worked = panic::catch_unwind(AssertUnwindSafe(|| {
            let mut said = work.said;
            let ended = harness::talk::take_turn(&work.turn, &mut said, provider::WAIT, &mut |heard| {
                let _ = inbox.send(Message::Talk(heard));
            });
            (said, ended)
        }));
        let _ = match worked {
            Ok((said, ended)) => inbox.send(Message::TalkOver(run, said, ended)),
            Err(fault) => inbox.send(Message::RunFault(fault)),
        };
    });
    if let Err(error) = spawned {
        app.talk_over(run, said, Err(format!("it could not be set to work: {error}")));
    }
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

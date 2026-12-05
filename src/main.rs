use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use storypnt::cli::{self, Command};
use storypnt::export::{FORMATS, Format};
use storypnt::tools::{self, Story};
use storypnt::tui;

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();

    let outcome = match cli::parse(&args) {
        Command::Help => {
            println!("{}", cli::USAGE);
            Ok(())
        }
        Command::Version => {
            println!("storypnt {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Command::New(path) => new_story(&path),
        Command::Open(path) => open_story(&path),
        Command::Mcp(path) => storypnt::mcp::run(&path),
        Command::Check(path) => return check_story(&path),
        Command::Export { story, format, out } => export_story(&story, format.as_deref(), out.as_deref()),
        Command::Usage => {
            eprintln!("{}", cli::USAGE);
            return ExitCode::FAILURE;
        }
    };

    // Every failure is one line that says what went wrong. (CLI-001)
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("storypnt: {error}");
            ExitCode::FAILURE
        }
    }
}

fn new_story(path: &Path) -> Result<(), String> {
    Story::create(path)?.close()?;
    println!("made {}", path.display());
    println!("open it with: storypnt {}", cli::shell_word(path));
    Ok(())
}

fn open_story(path: &Path) -> Result<(), String> {
    let story = Story::open(path).map_err(|error| {
        if is_missing(path) {
            // Say how to make it, in words a shell will take back.
            format!("{error} (make one with: storypnt new {})", cli::shell_word(path))
        } else {
            error
        }
    })?;
    tui::run(story, title_of(path), path)
}

/// A story is known by its file's name, without the ending, until it has
/// a title of its own.
fn title_of(path: &Path) -> String {
    path.file_stem().map_or_else(
        || path.display().to_string(),
        |stem| stem.to_string_lossy().into_owned(),
    )
}

/// Write the book as a file, from the newest draft or one made for it.
/// (OUT-001, TEXT-008)
fn export_story(path: &Path, format: Option<&str>, out: Option<&Path>) -> Result<(), String> {
    let format = match (format, out) {
        (Some(name), _) => {
            Format::named(name).ok_or_else(|| format!("there is no format called {name}: say {FORMATS}"))?
        }
        (None, Some(out)) => Format::of_file(out).unwrap_or(Format::Markdown),
        (None, None) => Format::Markdown,
    };
    tools::ready_to_write(out, format)?;
    let mut story = Story::open(path)?;
    let exported = story.export(format, &title_of(path));
    story.close()?;
    let exported = exported?;
    let place = tools::export_place(path, out, &exported);
    tools::write_export(&place, &exported)?;
    println!("{}", exported.told(&place).join("\n"));
    Ok(())
}

/// Print what the checks find. Finding anything is a failure, so a script
/// or a hook can stop on it; nothing is changed either way. (CHECK-005,
/// CHECK-006)
fn check_story(path: &Path) -> ExitCode {
    let checked = Story::open(path).and_then(|mut story| {
        let checked = story.check()?;
        let world = story.world()?;
        story.close()?;
        Ok((checked, world))
    });
    match checked {
        Ok((checked, world)) => {
            println!(
                "Checked the plan, and the prose of {} of the book's {} scenes.\n",
                checked.drafted, checked.scenes
            );
            print!("{}", storypnt::check::report(&world, &checked.findings));
            if checked.findings.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("storypnt: {error}");
            ExitCode::FAILURE
        }
    }
}

fn is_missing(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
}

use std::path::Path;
use std::process::ExitCode;

use storypnt::cli::{self, Command};
use storypnt::tools::Story;
use storypnt::tui;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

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
    println!("open it with: storypnt {}", path.display());
    Ok(())
}

fn open_story(path: &Path) -> Result<(), String> {
    let story = Story::open(path)?;
    // The story is known on screen by its file's name, without the ending.
    let title = path.file_stem().map_or_else(
        || path.display().to_string(),
        |stem| stem.to_string_lossy().into_owned(),
    );
    tui::run(story, title)
}

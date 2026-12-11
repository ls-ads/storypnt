use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use storypnt::cli::{self, Command};
use storypnt::export::{FORMATS, Format};
use storypnt::harness::{self, Scope};
use storypnt::tools::{self, Piece, Story};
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
        Command::Authorship { story, scene } => authorship(&story, scene.as_deref()),
        Command::Export {
            story,
            format,
            out,
            piece,
        } => export_story(&story, format.as_deref(), out.as_deref(), piece.as_ref()),
        Command::Dump { story, out } => dump_story(&story, out.as_deref()),
        Command::Load { text, out } => load_story(&text, out.as_deref()),
        Command::Config(args) => configure(&args),
        Command::Run(request) => run_story(&request),
        Command::Plan(request) => storypnt::run_cli::plan(&request, &mut std::io::stdout()),
        Command::HelpFor(command) => {
            println!("{}", cli::help_for(&command));
            Ok(())
        }
        // A command that cannot be read is a usage error, told apart from
        // a failure by its own code, as every datapnt tool does. (CLI-007)
        Command::Usage => {
            eprintln!("{}", cli::USAGE);
            return ExitCode::from(2);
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

/// `storypnt config`: questions are asked only of a person at a terminal.
fn configure(args: &[String]) -> Result<(), String> {
    use std::io::IsTerminal;
    let asking = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let mut input = std::io::stdin().lock();
    storypnt::config_cli::run(args, &mut input, &mut std::io::stdout(), asking)
}

/// `storypnt run`: a person is asked for their yes only at a terminal,
/// where the question, on standard error, can be seen and answered.
fn run_story(request: &cli::Run) -> Result<(), String> {
    use std::io::IsTerminal;
    let asking = std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
    let mut input = std::io::stdin().lock();
    storypnt::run_cli::run(
        request,
        &mut input,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
        asking,
    )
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

/// `storypnt authorship`: who wrote the book, or one scene, as a record
/// to keep or to send. (SAFE-009)
fn authorship(path: &Path, scene: Option<&str>) -> Result<(), String> {
    let mut story = Story::open(path)?;
    let report = match scene {
        None => storypnt::authorship::report(&story.authorship(&title_of(path))?),
        Some(name) => {
            let world = story.world()?;
            // Found as `write` finds a scene, so a name means the same to both.
            let words = ["scene".to_string(), name.to_string()];
            let Scope::Scene(target) = harness::scope_named(&world, &words)? else {
                return Err(format!("there is no scene called \"{name}\""));
            };
            match story.scene_authorship(&target)? {
                Some(scene) => storypnt::authorship::scene_report(&scene),
                None => return Err(format!("\"{name}\" is not in the book")),
            }
        }
    };
    story.close()?;
    print!("{report}");
    Ok(())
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
fn export_story(path: &Path, format: Option<&str>, out: Option<&Path>, piece: Option<&Piece>) -> Result<(), String> {
    let format = match (format, out) {
        (Some(name), _) => {
            Format::named(name).ok_or_else(|| format!("there is no format called {name}: say {FORMATS}"))?
        }
        (None, Some(out)) => Format::of_file(out).unwrap_or(Format::Markdown),
        (None, None) => Format::Markdown,
    };
    tools::ready_to_write(out, format)?;
    let mut story = Story::open(path)?;
    let exported = story.export_piece(format, &title_of(path), Some(path), piece);
    story.close()?;
    let exported = exported?;
    let place = tools::export_place(path, out, &exported);
    if let Err(error) = tools::write_export(&place, &exported) {
        // The book was never written, so it is no draft.
        let mut story = Story::open(path)?;
        story.take_back_draft(&exported)?;
        story.close()?;
        return Err(error);
    }
    println!("{}", exported.told(&place).join("\n"));
    Ok(())
}

/// Write the whole story as text, beside it unless told where. (FILE-009)
fn dump_story(path: &Path, out: Option<&Path>) -> Result<(), String> {
    let story = Story::open(path)?;
    let text = story.dump();
    story.close()?;
    let text = text?;
    let place = out.map_or_else(|| cli::dump_path(path), Path::to_path_buf);
    tools::write_whole(&place, &text)?;
    println!("wrote the story as text to {}", place.display());
    println!(
        "read it back into a story with: storypnt load {}",
        cli::shell_word(&place)
    );
    Ok(())
}

/// Make a new story file from text that `dump` wrote. (FILE-009)
fn load_story(text_path: &Path, out: Option<&Path>) -> Result<(), String> {
    let shown = text_path.display();
    let text = std::fs::read_to_string(text_path).map_err(|error| format!("cannot read {shown}: {error}"))?;
    let place = out.map_or_else(|| cli::load_path(text_path), Path::to_path_buf);
    let story = Story::load(&text, &place).map_err(|error| format!("cannot load {shown}: {error}"))?;
    story.close()?;
    println!("made {} from {shown}", place.display());
    println!("open it with: storypnt {}", cli::shell_word(&place));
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
            // A model's reading is shown, but only the checks decide how
            // check exits: a script stops on rules, not on a judgement.
            if !checked.readings.is_empty() {
                print!("\n{}", storypnt::check::readings_report(&world, &checked.readings));
            }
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

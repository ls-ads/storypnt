use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use storypnt::cli::{self, Command};
use storypnt::export::{FORMATS, Format};
use storypnt::status_cli::Told;
use storypnt::tools::{self, Piece, Story};
use storypnt::tui;

use serde_json::json;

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
        Command::Open(path) => open_story(&path),
        Command::Mcp { story, powers } => storypnt::mcp::run(&story, powers),
        Command::Lsp(story) => storypnt::lsp::run(&story),
        Command::Tool(call) => return run_tool(&call),
        // A command that says what it did: in words, or with --json as one
        // object. (CLI-008)
        Command::Json(inner) => told(*inner).map(|told| println!("{}", told.json)),
        command @ (Command::New(_)
        | Command::NewFrom(..)
        | Command::Tools
        | Command::Export { .. }
        | Command::Import { .. }
        | Command::Send { .. }
        | Command::Dump { .. }
        | Command::Upgrade(_)
        | Command::Load { .. }) => told(command).map(|told| println!("{}", told.text)),
        Command::Config(args) => configure(&args),
        Command::Run(request) => run_story(&request),
        Command::Plan(request) => storypnt::run_cli::plan(&request, &mut std::io::stdout()),
        Command::Standard(standard, json) => standard_command(standard, json),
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
        Command::Misused(what) => {
            eprintln!("storypnt: {what}");
            return ExitCode::from(2);
        }
    };

    // Every failure is one line that says what went wrong. (CLI-001)
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        // The words' fault, not the set-up's: a usage error, exit 2.
        // (CLI-007)
        Err(why) if why.starts_with(storypnt::config_cli::MISUSED) => {
            eprintln!("storypnt: {}", &why[storypnt::config_cli::MISUSED.len()..]);
            ExitCode::from(2)
        }
        Err(error) => {
            eprintln!("storypnt: {}", with_fix(error));
            ExitCode::FAILURE
        }
    }
}

/// What a command that says what it did tells: the words a person reads
/// and the object `--json` prints. (CLI-008)
fn told(command: Command) -> Result<Told, String> {
    match command {
        Command::New(path) => new_story(&path),
        Command::NewFrom(path, template) => new_story_from(&path, &template),
        Command::Tools => Ok(tools_list()),
        Command::Version => Ok(Told {
            text: format!("storypnt {}", env!("CARGO_PKG_VERSION")),
            json: json!({ "name": "storypnt", "version": env!("CARGO_PKG_VERSION") }),
        }),
        Command::Export {
            story,
            format,
            out,
            piece,
        } => export_story(&story, format.as_deref(), out.as_deref(), piece.as_ref()),
        Command::Import { story, manuscript } => import_manuscript(&story, &manuscript),
        Command::Send { asked, to } => {
            let said = storypnt::send::send(&asked, to.as_deref())?;
            Ok(Told {
                json: json!({ "status": "sent", "said": said }),
                text: said,
            })
        }
        Command::Dump { story, out } => dump_story(&story, out.as_deref()),
        Command::Upgrade(story) => upgrade_story(&story),
        Command::Load { text, out } => load_story(&text, out.as_deref()),
        Command::Config(args) => Ok(Told {
            text: String::new(),
            json: storypnt::config_cli::run_json(&args)?,
        }),
        _ => Err("--json is for a command that answers, not this one".to_string()),
    }
}

/// The family's standard commands: what each says, in words or, with
/// `--json`, as one object. (CLI-016)
fn standard_command(standard: cli::Standard, json: bool) -> Result<(), String> {
    let told = match standard {
        cli::Standard::View(path) => return open_story(&path),
        cli::Standard::Status(path) => storypnt::status_cli::status(&path)?,
        cli::Standard::Settings { story, set: None } => storypnt::status_cli::settings_show(&story)?,
        cli::Standard::Settings {
            story,
            set: Some((key, value)),
        } => storypnt::status_cli::settings_set(&story, &key, &value)?,
        cli::Standard::Install {
            target,
            story,
            allow,
            run,
        } => {
            let snippet = storypnt::install::snippet(&target, &story, &allow)?;
            match run {
                true => {
                    let folder = std::env::current_dir().map_err(|error| format!("cannot tell the folder: {error}"))?;
                    let done = storypnt::install::run(&snippet, &folder)?;
                    let text = format!(
                        "registered {} with {}",
                        done["registered"].as_str().unwrap_or_default(),
                        done["target"].as_str().unwrap_or_default()
                    );
                    Told { text, json: done }
                }
                false => Told {
                    text: storypnt::install::as_text(&snippet).trim_end().to_string(),
                    json: snippet,
                },
            }
        }
    };
    match json {
        true => println!("{}", told.json),
        false => println!("{}", told.text),
    }
    Ok(())
}

/// `storypnt config`: questions are asked only of a person at a terminal.
fn configure(args: &[String]) -> Result<(), String> {
    use std::io::IsTerminal;
    let asking = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let mut input = std::io::stdin().lock();
    storypnt::config_cli::run(args, &mut input, &mut std::io::stdout(), &mut std::io::stderr(), asking)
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

fn new_story(path: &Path) -> Result<Told, String> {
    Story::create(path)?.close()?;
    Ok(Told {
        text: format!(
            "made {}\nopen it with: storypnt {}",
            path.display(),
            cli::shell_word(path)
        ),
        json: json!({ "made": path.display().to_string() }),
    })
}

/// A new story whose plot starts from a beat template. The template is
/// looked up before the file is made, so a wrong name leaves nothing
/// behind. (FILE-008)
fn new_story_from(path: &Path, template: &str) -> Result<Told, String> {
    let template = storypnt::beats::named(template).ok_or_else(|| storypnt::beats::unknown(template))?;
    let mut story = Story::create(path)?;
    let added = story.add_beats(template, None);
    let closed = story.close();
    let added = added?;
    closed?;
    Ok(Told {
        text: format!(
            "made {} with the {} beats as {} placeholder events\nopen it with: storypnt {}",
            path.display(),
            template.name,
            added.len(),
            cli::shell_word(path)
        ),
        json: json!({ "made": path.display().to_string(), "template": template.name, "events": added.len() }),
    })
}

fn open_story(path: &Path) -> Result<(), String> {
    let story = Story::open(path)?;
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
fn export_story(path: &Path, format: Option<&str>, out: Option<&Path>, piece: Option<&Piece>) -> Result<Told, String> {
    if format == Some(cli::BIBLE) {
        return export_bible(path, out, piece);
    }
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
    Ok(Told {
        text: exported.told(&place).join("\n"),
        json: json!({
            "path": place.display().to_string(),
            "format": exported.format.name(),
            "draft": exported.draft,
            "new_draft": exported.new_draft,
            "scenes": exported.scenes,
            "unwritten": exported.unwritten,
        }),
    })
}

/// Write the story bible, beside the story unless told where. It is no
/// draft of the book, so it makes none. (OUT-007)
fn export_bible(path: &Path, out: Option<&Path>, piece: Option<&Piece>) -> Result<Told, String> {
    if piece.is_some() {
        return Err("the bible is the whole world: --chapter and --part are for the book".to_string());
    }
    let mut story = Story::open(path)?;
    let world = story.world();
    story.close()?;
    let text = storypnt::bible::bible(&*world?, &title_of(path));
    let place = out.map_or_else(|| cli::bible_path(path), Path::to_path_buf);
    tools::write_whole(&place, &text)?;
    Ok(Told {
        text: format!("wrote the story bible to {}", place.display()),
        json: json!({ "path": place.display().to_string(), "format": cli::BIBLE }),
    })
}

/// Bring a manuscript into the story as chapters and scenes. (OUT-008)
fn import_manuscript(path: &Path, manuscript: &Path) -> Result<Told, String> {
    let shown = manuscript.display();
    let bytes = std::fs::read(manuscript).map_err(|error| format!("cannot read {shown}: {error}"))?;
    let ending = manuscript
        .extension()
        .and_then(|ending| ending.to_str())
        .unwrap_or_default()
        .to_lowercase();
    let book = match ending.as_str() {
        "docx" => {
            let text =
                storypnt::manuscript::docx_markdown(&bytes).map_err(|error| format!("cannot read {shown}: {error}"))?;
            storypnt::manuscript::read(&text, true)
        }
        "md" | "markdown" => storypnt::manuscript::read(&String::from_utf8_lossy(&bytes), true),
        _ => storypnt::manuscript::read(&String::from_utf8_lossy(&bytes), false),
    };
    if book.parts.is_empty() {
        return Err(format!("{shown} holds no text to bring in"));
    }
    let mut story = Story::open(path)?;
    let brought = storypnt::manuscript::bring_in(&mut story, &book);
    story.close()?;
    let brought = brought?;
    let parts = match brought.parts {
        0 => String::new(),
        1 => "1 part, ".to_string(),
        n => format!("{n} parts, "),
    };
    Ok(Told {
        // The prose comes in with no records of who and what is in it:
        // the extract task proposes them, for review. (OUT-013)
        text: format!(
            "brought in {parts}{} chapters and {} scenes, {} words, as your own prose\n\
             storypnt extract {} proposes the people, places and events it tells of, for review",
            brought.chapters,
            brought.scenes,
            brought.words,
            path.display()
        ),
        json: json!({
            "parts": brought.parts,
            "chapters": brought.chapters,
            "scenes": brought.scenes,
            "words": brought.words,
        }),
    })
}

/// Write the whole story as text, beside it unless told where. (FILE-009)
/// Open the story, which brings an older one up to this format, and say
/// what came of it. (FILE-003, convention A17)
fn upgrade_story(path: &Path) -> Result<Told, String> {
    let from = Story::older_format(path)?;
    let mut story = Story::open(path)?;
    let notice = story.take_notice();
    story.close()?;
    let format = storypnt::tools::FORMAT;
    let text = match notice {
        Some(notice) => notice,
        None => format!("already story format {format}: nothing to upgrade"),
    };
    Ok(Told {
        text,
        json: json!({ "format": format, "upgraded_from": from }),
    })
}

fn dump_story(path: &Path, out: Option<&Path>) -> Result<Told, String> {
    let story = Story::open(path)?;
    let text = story.dump();
    story.close()?;
    let text = text?;
    let place = out.map_or_else(|| cli::dump_path(path), Path::to_path_buf);
    tools::write_whole(&place, &text)?;
    Ok(Told {
        text: format!(
            "wrote the story as text to {}\nread it back into a story with: storypnt load {}",
            place.display(),
            cli::shell_word(&place)
        ),
        json: json!({ "path": place.display().to_string() }),
    })
}

/// Make a new story file from text that `dump` wrote. (FILE-009)
fn load_story(text_path: &Path, out: Option<&Path>) -> Result<Told, String> {
    let shown = text_path.display();
    let text = std::fs::read_to_string(text_path).map_err(|error| format!("cannot read {shown}: {error}"))?;
    let place = out.map_or_else(|| cli::load_path(text_path), Path::to_path_buf);
    let story = Story::load(&text, &place).map_err(|error| format!("cannot load {shown}: {error}"))?;
    story.close()?;
    Ok(Told {
        text: format!(
            "made {} from {shown}\nopen it with: storypnt {}",
            place.display(),
            cli::shell_word(&place)
        ),
        json: json!({ "made": place.display().to_string() }),
    })
}

/// One of the agent's tools, run for a person or a script. `check` exits
/// with 1 when it finds anything, so a script can stop on it. (CLI-005)
fn run_tool(call: &storypnt::tool_cli::Call) -> ExitCode {
    let mut input = std::io::stdin().lock();
    // The person typing at a terminal is the author; anything else is a
    // script. (Convention A16)
    let call = storypnt::tool_cli::Call {
        at_terminal: std::io::IsTerminal::is_terminal(&std::io::stdin()),
        ..call.clone()
    };
    match storypnt::tool_cli::run(&call, &mut input, &mut std::io::stdout()) {
        Ok(false) => ExitCode::SUCCESS,
        Ok(true) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("storypnt: {}", with_fix(error));
            ExitCode::FAILURE
        }
    }
}

/// `storypnt tools`: each tool's command and what it does, the first
/// sentence of what an agent is told of it.
fn tools_list() -> Told {
    let mut text = String::new();
    let mut items = Vec::new();
    for tool in storypnt::toolbox::manifest() {
        let name = tool["name"].as_str().unwrap_or_default();
        let what = tool["description"].as_str().unwrap_or_default();
        let first = what.split_once(". ").map_or(what, |(first, _)| first);
        let first = first.trim_end_matches('.');
        let command = storypnt::tool_cli::command_of(name);
        text.push_str(&format!("{command:<12} {first}.\n"));
        items.push(json!({ "tool": name, "command": command, "description": what }));
    }
    Told {
        text: text.trim_end().to_string(),
        json: json!({ "items": items, "next_cursor": null }),
    }
}

/// A missing story's error, with how to make it in words a shell will
/// take back, whichever command found it missing.
fn with_fix(error: String) -> String {
    match error.strip_prefix("there is no story at ") {
        Some(path) => format!(
            "{error} (make one with: storypnt new {})",
            cli::shell_word(Path::new(path))
        ),
        None => error,
    }
}

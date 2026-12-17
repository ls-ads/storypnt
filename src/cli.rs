//! The command line: what the arguments ask for.
//!
//! The arguments are read by hand, with no argument-parsing crate. The
//! commands are few, and a plain `match` is easy to read and to test.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::policy::Powers;
use crate::tools::Piece;

/// Printed by `--help`, and as the error for arguments storypnt cannot read.
pub const USAGE: &str = "\
storypnt — a story-writing harness for the terminal

Usage:
  storypnt STORY          open a story
  storypnt new STORY [--template NAME]
                          make a new story file, empty or with its plot
                          started from three-act, five-act, mystery or
                          romance beats
  storypnt status STORY   the story at a glance: scenes, Review, runs
  storypnt settings show STORY
  storypnt settings set STORY KEY VALUE
                          the story's own settings: title, genre, tense...
  storypnt install TARGET [STORY] [--scope user|project] [--allow-content]
        [--deny-direct] [--deny-spend] [--budget DOLLARS] [--print] [--replace]
                          register storypnt mcp with mcp-claude-code or
                          mcp-opencode, once for every story, or with a
                          STORY for that one in this folder; the flags go
                          on its launch line; --print shows what it would
                          do, and --replace replaces one registered
                          differently
  storypnt export STORY [-f|--format FORMAT] [-o|--out PLACE]
        [--chapter NAME | --part NAME]
                          write the book as markdown, chapters, text, html,
                          epub, kindle, docx, pdf or typst; or bible, the
                          world as notes
  storypnt import STORY MANUSCRIPT
                          bring a Markdown, Word or text manuscript in as
                          chapters and scenes
  storypnt send show|draft|check TARGET [--to STORY]
                          hand a scene, by its name, id or working-copy file,
                          to a storypnt already showing the story: go to it,
                          plan its draft, or list its checks
  storypnt upgrade STORY  bring a story made by an older storypnt up to
                          this one's format, keeping a copy as it was
  storypnt dump STORY [-o|--out FILE]
                          write the whole story as one text file, for git
  storypnt load TEXT [-o|--out STORY]
                          make a new story file from what dump wrote
  storypnt run STORY [WHAT] [-m|--model NAME] [--budget DOLLARS]
        [--budget-tokens N] [--no-extract] [--no-check] [--batch] [-y|--yes]
        [--new]           draft with a model, without the terminal view
  storypnt plan STORY [WHAT] [-m|--model NAME] [--budget DOLLARS]
        [--budget-tokens N] [--no-extract] [--no-check] [--batch] [--new]
                          what run would send, to which model, and at what
                          cost, without starting it
  storypnt mcp [STORY] [--allow-content] [--deny-direct] [--deny-spend]
        [--budget DOLLARS] [--budget-tokens N]
                          serve a story to an agent over MCP, on stdio: the
                          one named, or the one at or above the folder it
                          starts in, with what you allowed for that story
  storypnt lsp STORY      a language server for the working copy's files,
                          on stdio, for any editor that speaks LSP
  storypnt tools          the commands below, which are an agent's tools too
  storypnt outline STORY [--cursor CURSOR] [--limit N]
  storypnt kinds STORY [--kind KIND]
  storypnt list STORY [--cursor CURSOR] [--kind KIND] [--limit N]
        [--query QUERY]
  storypnt show STORY OBJECT [--at AT]
  storypnt events STORY [--cursor CURSOR] [--limit N] [--order book|story]
  storypnt brief STORY SCENE
  storypnt prose STORY [--chapter CHAPTER] [--cursor CURSOR] [--limit N]
        [--offset N] [--scene SCENE] [--version N]
  storypnt version list STORY SCENE
  storypnt authorship STORY [--scene SCENE]
  storypnt check STORY [--scene SCENE]
  storypnt proposal add STORY CHANGES [--expect-version N] [--message MESSAGE]
  storypnt save-prose STORY SCENE TEXT [--expect-version N] [--message MESSAGE]
  storypnt proposal list STORY [--cursor CURSOR] [--limit N]
  storypnt proposal apply STORY PROPOSALS... [--expect-version N] [--message MESSAGE]
  storypnt proposal reject STORY PROPOSAL
  storypnt history STORY [--cursor CURSOR] [--limit N]
  storypnt revert STORY [--expect-version N] [--message MESSAGE] [--to N]
  storypnt task list
  storypnt task show TASK
  storypnt world-from-premise STORY [--model MODEL] [--cursor CURSOR]
  storypnt scene draft STORY [SCENE] [--model MODEL] [--cursor CURSOR] [--limit N] [--pending]
  storypnt extract STORY [SCENE] [--model MODEL] [--cursor CURSOR] [--limit N] [--pending]
  storypnt scene check STORY [SCENE] [--model MODEL] [--cursor CURSOR] [--limit N] [--pending]
  storypnt find-inconsistencies STORY [--model MODEL] [--cursor CURSOR]
  storypnt task submit STORY TASK REVISION --model MODEL RESULT [--message MESSAGE]
        [--scene SCENE]
  storypnt --json COMMAND ...
                          the answer as one JSON object, for any command but
                          opening a story and mcp
  storypnt config [COMMAND]
                          the models storypnt may call: config --help says more
  storypnt --help         show this help; COMMAND --help shows one command's
  storypnt --version      show the version

A story is one file, by custom ending in .storypnt. storypnt writes each
change to it at once, so there is nothing to save and nothing to lose by
quitting. Inside, press ? for the keys.

The commands from outline to task submit are the tools an agent is
given over MCP, with the same arguments and the same answers; tools lists
them, and COMMAND --help says what each does. Typed at a terminal, they
are yours, recorded as cli:terminal: prose you save is current, as in
the viewer. Run with anything else on standard input they are a
script's, recorded as cli:script, and a script is held as an agent is:
its prose waits in Review behind yours, and it cannot revert your
changes. Text a command reads from standard input it also reads from
--from FILE, so you need no pipe. proposal apply and proposal reject
decide on what waits, as a and x do in the Review view.

mcp gives an agent no power unless it is granted when the server starts,
and allowed for the story on this machine: --allow-content lets it read
the story's text (without it, it gets ids, kinds, positions and counts),
--allow-direct makes its changes at once and lets it apply and reject
proposals, and --allow-spend lets it start runs within --budget. A power
granted but not allowed stops the server, naming both. config set STORY
--allow content,direct allows them for the story on this machine, after
the story's name is typed at a terminal, and --allow none takes every
power away; config show STORY shows what is allowed. Give an agent the MCP server, not a shell: the commands here
are the author's and hold nothing back.

check prints what it finds and changes nothing; it exits with 1 when it
finds anything, so a script can stop on it. After that, apart, it prints
what a model found reading each scene's current prose in a run, which
does not change how it exits.

export writes the newest draft of the book, or makes one if the book has
changed since, so every file can be traced to a draft. Without --out the
file goes beside the story, named for it and the draft; the format, when
not named, follows the ending of --out, or else is markdown. chapters is a
folder with a Markdown file for each chapter. epub is an ebook for any
reader or store, and kindle the same book as Kindle Direct Publishing
takes it; an ebook's cover is the JPEG or PNG beside the story named for
it, as tides-cover.jpg beside tides.storypnt. docx is a manuscript to
send to agents and editors, in standard manuscript format, with the
contact block from the publishing sheet on its first page. pdf is the
book for print, set by typst, which must be installed; pdf:6x9 names the
trim size, one of 5x8, 5.25x8, 5.5x8.5 (the usual), 6x9, a5 or b; typst
writes the Typst source of that PDF instead, to set elsewhere. --chapter or
--part writes that one alone, from the same draft, in a file named for
its place in the book: tides-draft-3-chapter-2.md. bible is no book: it
writes the world as Markdown notes to read, every object with what its
fields hold and the events in the book's order, as tides-bible.md, and
makes no draft.

authorship counts the words of each scene's text by who wrote them, from
the versions kept, and lists every version with its writer, and a
model's tokens and cost: a record to answer a store or a publisher that
asks what a machine wrote.

run drafts what needs it in WHAT: the book (the default), stale (the
scenes whose story has changed since they were written), or chapter,
part or scene followed by its name. premise instead asks for a starting
state from the story's premise: a cast, places, arcs and events, which
wait in Review until you apply them; inconsistencies has every written
scene read together for where the book contradicts itself. It shows what the run will send,
to which model, and what it is expected to cost, then waits for y; with
--yes it starts without asking, which it must where nobody can be asked.
A run stops at its budget, half as much again as the estimate unless
--budget or --budget-tokens says otherwise. A run that was stopped, or
killed, carries on where it was the next time run is given, unless
--new starts another. Each scene written is then read by a model: for
what it established that the story does not hold, offered in Review,
and against its limits and the records. --no-extract and --no-check
leave those readings out. --batch sends what needs no other step's
output through the vendor's batch service, at about half the price,
answered within a day; the plan says which steps go, and the run waits
for them, or carries on from the batch the next time it is given.

plan shows what run would do, in the same words, and stops there: no
model is asked anything and nothing is spent.

import reads a manuscript you have already written into the story, after
what it tells: in Markdown, a heading is a chapter (with two levels, the
higher are parts); in a Word document (.docx), a heading style; in plain
text, a short line that starts Chapter or Part. A line of ***, * * * or --- breaks a scene. Each scene becomes an
event told on the page, named by its first words, with its text kept as
your prose. Make the story with new first; u takes the import back a
step at a time.

dump writes the story's kinds, fields and objects and the current prose
of each scene, beside the story as STORY.txt unless --out names the file.
load makes a story file of it again: the same story, with the same ids,
named for the text less its .txt unless --out names it. It never
replaces a file. Neither carries the history, the older versions of the
prose, or the numbered states and drafts.

A story file whose name is a command word or starts with a dash is opened
by its path, with its folder in front: storypnt ./new";

/// The format `export` takes for the story bible, which is no book.
pub const BIBLE: &str = "bible";

/// The ending a story file gets when `new` is given a name without one.
pub const EXTENSION: &str = "storypnt";

/// What one run of storypnt was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `--help` or `-h`: print the usage and succeed.
    Help,
    /// `COMMAND --help`: print that command's part of the usage and
    /// succeed. (CLI-007)
    HelpFor(String),
    /// `--version` or `-V`: print the name and the version.
    Version,
    /// `new STORY`: start an empty story at this path.
    New(PathBuf),
    /// `new STORY --template NAME`: a new story whose plot starts from a
    /// beat template's placeholder events. (FILE-008)
    NewFrom(PathBuf, String),
    /// `STORY`: open the story file at this path.
    Open(PathBuf),
    /// `mcp STORY`: serve the story to an agent on standard input and
    /// output. (AGENT-001)
    Mcp { story: Option<PathBuf>, powers: Powers },
    /// `lsp STORY`: the language server, on stdio. (EDIT-006)
    Lsp(PathBuf),
    /// One of the agent's tools, as a command: `outline`, `read`, `check`,
    /// `authorship` and the rest. (CLI-013)
    Tool(crate::tool_cli::Call),
    /// `tools`: the tools, with what each does. (CLI-013)
    Tools,
    /// `export STORY [--format FORMAT] [--out PLACE]`: write the book as a
    /// file. The format is checked when it is used. (OUT-001)
    Export {
        story: PathBuf,
        format: Option<String>,
        out: Option<PathBuf>,
        /// One chapter or part alone, with `--chapter` or `--part`.
        piece: Option<Piece>,
    },
    /// `import STORY MANUSCRIPT`: bring a Markdown, DOCX or text manuscript into
    /// the story as chapters and scenes. (OUT-013)
    Import { story: PathBuf, manuscript: PathBuf },
    /// `send VERB TARGET [--to STORY]`: ask a running terminal view to
    /// show, plan a draft of, or check a scene. (EDIT-008)
    Send {
        asked: crate::send::Asked,
        to: Option<String>,
    },
    /// `upgrade STORY`: bring an older story up to this format, as opening
    /// it would; the MCP server never does, and names this. (FILE-003,
    /// convention A17)
    Upgrade(PathBuf),
    /// `dump STORY [--out FILE]`: write the whole story as text. (FILE-009)
    Dump { story: PathBuf, out: Option<PathBuf> },
    /// `load TEXT [--out STORY]`: make a new story file from that text.
    /// (FILE-009)
    Load { text: PathBuf, out: Option<PathBuf> },
    /// `config [COMMAND]`: the models in `providers.ini`, with the words
    /// after it as given. (CLI-017)
    Config(Vec<String>),
    /// `run STORY [WHAT] [options]`: draft with a model, with no terminal
    /// view. (GEN-010, CLI-002, CLI-014)
    Run(Run),
    /// `plan STORY [WHAT] [flags]`: what `run` would do, and nothing sent.
    Plan(Run),
    /// A command that says what it did, asked for its answer as JSON.
    /// (CLI-008)
    Json(Box<Command>),
    /// The standard commands every datapnt tool has, and whether `--json`
    /// asked for the answer as JSON. (CLI-016)
    Standard(Standard, bool),
    /// Anything else, or nothing at all: print the usage as an error.
    Usage,
    /// A command whose words were read but a value in them cannot be:
    /// say which, as an error of usage. (CLI-007)
    Misused(String),
}

/// What `run` or `plan` was asked: the story, what to draft in it and how.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Run {
    pub story: PathBuf,
    /// What to draft, as typed: empty for the book, or `book`, `stale`,
    /// or `chapter`, `part` or `scene` and a name.
    pub what: Vec<String>,
    pub model: Option<String>,
    /// Every `--model` given, in order: more than one only to compare.
    pub models: Vec<String>,
    /// The budgets as typed: dollars, and tokens.
    pub budget: Option<String>,
    pub budget_tokens: Option<String>,
    /// Start without asking.
    pub yes: bool,
    /// Start a new run even though one stopped before it finished.
    pub new: bool,
    /// Leave out the readings of what each scene established, and of how
    /// it stands against its limits and the records.
    pub no_extract: bool,
    pub no_check: bool,
    /// Send what it can through the vendor's batch service. (MODEL-011)
    pub batch: bool,
    /// The plan, or how the run ended, as one JSON object. (CLI-008)
    pub json: bool,
}

/// The family's standard commands. (CLI-016; convention 4)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standard {
    /// `status STORY`: the story at a glance, from local state.
    Status(PathBuf),
    /// `settings show STORY`, or `settings set STORY KEY VALUE`.
    Settings {
        story: PathBuf,
        set: Option<(String, String)>,
    },
    /// `install TARGET [STORY] [--scope SCOPE] [LAUNCH FLAGS] [--print]
    /// [--replace]`, the launch flags as `storypnt mcp` takes them.
    Install {
        target: String,
        story: Option<PathBuf>,
        flags: Vec<String>,
        scope: Option<String>,
        replace: bool,
        print: bool,
    },
}

/// `send VERB TARGET [--to STORY]`, `--to=STORY` too. A target that is
/// a file is sent by its whole path, as the view may run elsewhere.
fn parse_send(args: &[OsString]) -> Command {
    let mut words = Vec::new();
    let mut to = None;
    let mut rest = args.iter().map(|arg| arg.to_string_lossy().into_owned());
    while let Some(arg) = rest.next() {
        let story = if arg == "--to" {
            rest.next()
        } else if let Some(story) = arg.strip_prefix("--to=") {
            Some(story.to_string())
        } else if arg.starts_with('-') {
            return Command::Usage;
        } else {
            words.push(arg);
            continue;
        };
        match story.filter(|story| !story.is_empty()) {
            Some(story) if to.is_none() => to = Some(story),
            _ => return Command::Usage,
        }
    }
    let [verb, target] = words.as_slice() else {
        return Command::Usage;
    };
    let file = std::path::Path::new(target);
    let target = match file.is_file() {
        true => std::fs::canonicalize(file).map_or(target.clone(), |whole| whole.display().to_string()),
        false => target.clone(),
    };
    crate::send::Asked::read(verb, &target).map_or(Command::Usage, |asked| Command::Send { asked, to })
}

/// What follows `install`: the target and the story, then the launch
/// flags, `--scope`, `--print` and `--replace` in any order.
fn parse_install(args: &[OsString]) -> Option<Standard> {
    let mut words = Vec::new();
    let mut flags: Vec<String> = Vec::new();
    let (mut print, mut replace) = (false, false);
    let mut scope = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let arg = arg.to_str()?;
        match arg {
            "--print" => print = true,
            "--replace" => replace = true,
            "--scope" if scope.is_none() => scope = Some(rest.next()?.to_str()?.to_string()),
            flag if flag.starts_with("--scope=") && scope.is_none() => {
                scope = Some(flag["--scope=".len()..].to_string())
            }
            // The launch flags, as the server spells them, passed on as
            // they are written. (AGENT-030; convention A21)
            "--allow-content" | "--allow-direct" | "--allow-spend" | "--deny-direct" | "--deny-spend" => {
                flags.push(arg.to_string())
            }
            "--budget" | "--budget-tokens" => {
                flags.push(arg.to_string());
                flags.push(rest.next()?.to_str()?.to_string());
            }
            flag if flag.starts_with("--budget=") || flag.starts_with("--budget-tokens=") => {
                flags.push(flag.to_string())
            }
            // The older list, still read: each power its own flag.
            "--allow" => flags.extend(allow_list(rest.next()?.to_str()?)),
            flag if flag.starts_with("--allow=") => flags.extend(allow_list(&flag["--allow=".len()..])),
            flag if flag.starts_with('-') => return None,
            word => words.push(word.to_string()),
        }
    }
    // A launch the server would refuse is refused here, before it is
    // printed or registered.
    let launch: Vec<OsString> = flags.iter().map(OsString::from).collect();
    parse_mcp(&launch)?;
    let (target, story) = match words.as_slice() {
        [target] => (target.clone(), None),
        [target, story] => (target.clone(), Some(PathBuf::from(story))),
        _ => return None,
    };
    Some(Standard::Install {
        target,
        story,
        flags,
        scope,
        replace,
        print,
    })
}

/// `--allow content,direct` as the flags `--allow-content --allow-direct`.
fn allow_list(list: &str) -> Vec<String> {
    list.split(',')
        .filter(|power| !power.is_empty() && *power != "none")
        .map(|power| format!("--allow-{power}"))
        .collect()
}

/// Read the arguments that follow the program's name. They are taken as the
/// operating system gives them, not as text: a file's name need not be valid
/// Unicode, and storypnt must still be able to open it.
pub fn parse(args: &[OsString]) -> Command {
    // --json may stand anywhere, and asks for the answer an agent is
    // given, or for a command that is no tool, what it did as one
    // object. (CLI-008)
    if args.iter().any(|arg| arg == "--json") {
        let rest: Vec<OsString> = args.iter().filter(|arg| *arg != "--json").cloned().collect();
        return match parse(&rest) {
            Command::Tool(call) => Command::Tool(crate::tool_cli::Call { json: true, ..call }),
            Command::Standard(standard, _) => Command::Standard(standard, true),
            Command::Plan(request) => Command::Plan(Run { json: true, ..request }),
            Command::Run(request) => Command::Run(Run { json: true, ..request }),
            Command::Config(args) => Command::Json(Box::new(Command::Config(args))),
            // The commands that say what they did.
            command @ (Command::New(_)
            | Command::NewFrom(..)
            | Command::Tools
            | Command::Version
            | Command::Export { .. }
            | Command::Import { .. }
            | Command::Send { .. }
            | Command::Dump { .. }
            | Command::Upgrade(_)
            | Command::Load { .. }) => Command::Json(Box::new(command)),
            _ => Command::Usage,
        };
    }
    match args {
        [flag] if flag == "--help" || flag == "-h" => Command::Help,
        // A command asked for its help, wherever the flag stands. config
        // reads its own, which says more.
        [group, what, rest @ ..]
            if is_group_command(group, what) && rest.iter().any(|arg| arg == "--help" || arg == "-h") =>
        {
            Command::HelpFor(format!("{} {}", group.to_string_lossy(), what.to_string_lossy()))
        }
        [word, rest @ ..]
            if word != "config" && is_command(word) && rest.iter().any(|arg| arg == "--help" || arg == "-h") =>
        {
            Command::HelpFor(word.to_string_lossy().into_owned())
        }
        [flag] if flag == "--version" || flag == "-V" => Command::Version,
        // A command with a new name is refused, naming it. (CLI-013)
        [group, what, ..] if renamed_command(&[group, what]).is_some() => {
            Command::Misused(renamed_command(&[group, what]).unwrap_or_default())
        }
        [word, ..] if renamed_command(&[word]).is_some() => {
            Command::Misused(renamed_command(&[word]).unwrap_or_default())
        }
        [word, target] if word == "new" && !is_flag(target) => Command::New(new_story_path(target)),
        [word, rest @ ..] if word == "new" => {
            let words: Vec<String> = rest.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
            let (template, target) = match words.as_slice() {
                [flag, name, target] | [target, flag, name] if flag == "--template" => (name.clone(), target),
                [flag, target] | [target, flag] if flag.starts_with("--template=") => {
                    (flag["--template=".len()..].to_string(), target)
                }
                _ => return Command::Usage,
            };
            match template.is_empty() || target.starts_with('-') {
                true => Command::Usage,
                false => Command::NewFrom(new_story_path(OsStr::new(target)), template),
            }
        }
        [word, story] if word == "lsp" && !is_flag(story) => Command::Lsp(PathBuf::from(story)),
        [word, rest @ ..] if word == "mcp" => {
            parse_mcp(rest).map_or(Command::Usage, |(story, powers)| Command::Mcp { story, powers })
        }
        [word] if word == "tools" => Command::Tools,
        [word, story] if word == "status" && !is_flag(story) => {
            Command::Standard(Standard::Status(PathBuf::from(story)), false)
        }
        [word, how, story] if word == "settings" && how == "show" && !is_flag(story) => Command::Standard(
            Standard::Settings {
                story: PathBuf::from(story),
                set: None,
            },
            false,
        ),
        [word, how, story, key, value] if word == "settings" && how == "set" && !is_flag(story) => {
            match (key.to_str(), value.to_str()) {
                (Some(key), Some(value)) => Command::Standard(
                    Standard::Settings {
                        story: PathBuf::from(story),
                        set: Some((key.to_string(), value.to_string())),
                    },
                    false,
                ),
                _ => Command::Usage,
            }
        }
        [word, rest @ ..] if word == "install" => {
            parse_install(rest).map_or(Command::Usage, |install| Command::Standard(install, false))
        }
        [group, what, rest @ ..] if is_group_command(group, what) => {
            let command = format!("{} {}", group.to_string_lossy(), what.to_string_lossy());
            crate::tool_cli::parse(&command, rest).map_or(Command::Usage, Command::Tool)
        }
        [word, rest @ ..] if crate::tool_cli::is_tool(&word.to_string_lossy()) => {
            crate::tool_cli::parse(&word.to_string_lossy(), rest).map_or(Command::Usage, Command::Tool)
        }
        [word, story, manuscript] if word == "import" && !is_flag(story) && !is_flag(manuscript) => Command::Import {
            story: PathBuf::from(story),
            manuscript: PathBuf::from(manuscript),
        },
        [word, rest @ ..] if word == "send" => parse_send(rest),
        [word, rest @ ..] if word == "export" => parse_export(rest),
        [word, story] if word == "upgrade" => Command::Upgrade(PathBuf::from(story)),
        [word, rest @ ..] if word == "dump" => match parse_with_out(rest) {
            Some((story, out)) => Command::Dump { story, out },
            None => Command::Usage,
        },
        [word, rest @ ..] if word == "run" => match parse_run(rest) {
            Some(run) => misread_budget(&run).map_or(Command::Run(run), Command::Misused),
            None => Command::Usage,
        },
        [word, rest @ ..] if word == "plan" => match parse_run(rest) {
            // Nobody is asked anything by a plan, so there is no yes to give.
            Some(run) if !run.yes => misread_budget(&run).map_or(Command::Plan(run), Command::Misused),
            _ => Command::Usage,
        },
        [word, rest @ ..] if word == "config" => {
            Command::Config(rest.iter().map(|arg| arg.to_string_lossy().into_owned()).collect())
        }
        [word, rest @ ..] if word == "load" => match parse_with_out(rest) {
            Some((text, out)) => Command::Load { text, out },
            None => Command::Usage,
        },
        [target] if !is_command(target) && !is_flag(target) => Command::Open(PathBuf::from(target)),
        // A command word alone may be a story's name: say how to open it.
        [word] if is_command(word) => {
            let word = word.to_string_lossy();
            Command::Misused(format!(
                "`{word}` is a command that needs more after it; a story file named {word} opens by its path, storypnt ./{word}"
            ))
        }
        _ => Command::Usage,
    }
}

/// One command's part of the usage: its lines there, and the paragraphs
/// below that say what it does. The text is the usage's own, so the two
/// cannot drift apart.
pub fn help_for(command: &str) -> String {
    // A tool's help is the tool's own, from the table MCP lists.
    if let Some(help) = crate::tool_cli::help(command) {
        return help;
    }
    let start = format!("  storypnt {command}");
    let mut lines: Vec<&str> = Vec::new();
    let mut taking = false;
    for line in USAGE.lines() {
        if line.starts_with(&start) && line[start.len()..].starts_with([' ', '\n']) || line == start {
            taking = true;
        } else if taking && !line.starts_with("        ") {
            taking = false;
        }
        if taking {
            lines.push(line);
        }
    }
    let mut help = format!("Usage:\n{}", lines.join("\n"));
    let lead = format!("{command} ");
    for paragraph in USAGE.split("\n\n").skip(1) {
        if paragraph.lines().any(|line| line.starts_with(&lead)) {
            help.push_str("\n\n");
            help.push_str(paragraph.trim_end());
        }
    }
    help
}

/// What a person is told who gives a command by its old name.
fn renamed_command(words: &[&OsString]) -> Option<String> {
    let old: Vec<String> = words.iter().map(|word| word.to_string_lossy().into_owned()).collect();
    let old = old.join(" ");
    crate::tool_cli::renamed(&old).map(|now| format!("`storypnt {old}` is now `storypnt {now}`"))
}

/// `proposal list` and the like: a group's word, then one of its tools.
fn is_group_command(group: &OsStr, what: &OsStr) -> bool {
    crate::tool_cli::GROUPS.iter().any(|word| group == *word)
        && crate::tool_cli::is_tool(&format!("{} {}", group.to_string_lossy(), what.to_string_lossy()))
}

/// A word that names a command, so a story by that name is opened as
/// `./new`, as the usage says.
fn is_command(arg: &OsStr) -> bool {
    [
        "new", "mcp", "status", "settings", "install", "proposal", "version", "review", "propose", "read", "versions",
        "task", "scene", "tools", "import", "export", "dump", "load", "config", "run", "plan", "upgrade",
    ]
    .iter()
    .any(|word| arg == *word)
        || crate::tool_cli::is_tool(&arg.to_string_lossy())
}

/// What follows `export`: the story, and the format and the place in any
/// order after it.
fn parse_export(args: &[OsString]) -> Command {
    let mut story = None;
    let mut format = None;
    let mut out = None;
    let mut piece = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let (flag, given) = flag_and_value(arg);
        if (flag == "--chapter" || flag == "--part") && piece.is_none() {
            let Some(name) = given.or_else(|| args.next().cloned()) else {
                return Command::Usage;
            };
            let name = name.to_string_lossy().into_owned();
            piece = Some(if flag == "--chapter" {
                Piece::Chapter(name)
            } else {
                Piece::Part(name)
            });
        } else if flag == "--format" || flag == "-f" {
            let Some(name) = given.or_else(|| args.next().cloned()) else {
                return Command::Usage;
            };
            format = Some(name.to_string_lossy().into_owned());
        } else if flag == "--out" || flag == "-o" {
            let Some(path) = given.or_else(|| args.next().cloned()) else {
                return Command::Usage;
            };
            out = Some(PathBuf::from(path));
        } else if is_flag(arg) || story.is_some() {
            return Command::Usage;
        } else {
            story = Some(PathBuf::from(arg));
        }
    }
    if let Some(name) = &format
        && crate::export::Format::named(name).is_none()
        && name != BIBLE
    {
        let said = crate::export::unknown_format(name);
        // bible is a format here alone: the command line's.
        let said = match said.starts_with("there is no format") {
            true => format!("{said}, or bible"),
            false => said,
        };
        return Command::Misused(said);
    }
    match story {
        Some(story) => Command::Export {
            story,
            format,
            out,
            piece,
        },
        None => Command::Usage,
    }
}

/// What is wrong with a run's budgets, if they cannot be read: an error
/// of usage. (CLI-007)
fn misread_budget(run: &Run) -> Option<String> {
    if let Some(budget) = &run.budget
        && crate::provider::prices::read_dollars(budget)
            .filter(|cost| *cost > 0)
            .is_none()
    {
        return Some(format!("--budget takes dollars, such as 5 or 2.50, not {budget}"));
    }
    if let Some(budget) = &run.budget_tokens {
        let digits: String = budget.chars().filter(|c| !matches!(c, ',' | '_')).collect();
        if digits.parse::<u64>().ok().filter(|tokens| *tokens > 0).is_none() {
            return Some(format!("--budget-tokens takes a number of tokens, not {budget}"));
        }
    }
    None
}

/// What follows `run` or `plan`: the story first, then what to draft and the
/// options, in any order.
fn parse_run(args: &[OsString]) -> Option<Run> {
    let mut run = Run::default();
    let mut story = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy().into_owned();
        let (flag, attached) = match text.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag.to_string(), Some(value.to_string())),
            _ => (text.clone(), None),
        };
        let mut value = || {
            attached
                .clone()
                .or_else(|| args.next().map(|arg| arg.to_string_lossy().into_owned()))
        };
        match flag.as_str() {
            "--model" | "-m" => {
                let model = value()?;
                run.models.push(model.clone());
                run.model = Some(model);
            }
            // A value that cannot be read is a usage error, as a flag
            // that cannot be is. (CLI-007)
            "--budget" => run.budget = Some(value()?),
            "--budget-tokens" => run.budget_tokens = Some(value()?),
            "--yes" | "-y" if attached.is_none() => run.yes = true,
            "--new" if attached.is_none() => run.new = true,
            "--no-extract" if attached.is_none() => run.no_extract = true,
            "--no-check" if attached.is_none() => run.no_check = true,
            "--batch" if attached.is_none() => run.batch = true,
            _ if is_flag(arg) => return None,
            _ if story.is_none() => story = Some(PathBuf::from(arg)),
            _ => run.what.push(text),
        }
    }
    story.map(|story| Run { story, ..run })
}

/// What follows `mcp`: the story, and the powers the agent may hold at
/// most. Direct and spend are on unless denied; content only when asked
/// for. A budget is a ceiling on spending, and none means none; a budget
/// on spending denied means nothing, so it is refused. (Convention A20)
fn parse_mcp(args: &[OsString]) -> Option<(Option<PathBuf>, Powers)> {
    let mut story = None;
    let mut powers = Powers::default();
    let (mut allow_direct, mut allow_spend) = (false, false);
    let (mut deny_direct, mut deny_spend) = (false, false);
    let mut budget = None;
    let mut tokens = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let (flag, given) = flag_and_value(arg);
        match flag.to_str().unwrap_or_default() {
            "--allow-content" if given.is_none() && !powers.content => powers.content = true,
            // Already on: accepted, and it changes nothing.
            "--allow-direct" if given.is_none() && !allow_direct => allow_direct = true,
            "--allow-spend" if given.is_none() && !allow_spend => allow_spend = true,
            "--deny-direct" if given.is_none() && !deny_direct => deny_direct = true,
            "--deny-spend" if given.is_none() && !deny_spend => deny_spend = true,
            "--budget" if budget.is_none() => {
                let dollars = given.or_else(|| args.next().cloned())?;
                let cost = crate::provider::prices::read_dollars(dollars.to_str()?).filter(|cost| *cost > 0)?;
                budget = Some(i64::try_from(cost).ok()?);
            }
            "--budget-tokens" if tokens.is_none() => {
                let given = given.or_else(|| args.next().cloned())?;
                let digits: String = given.to_str()?.chars().filter(|c| !matches!(c, ',' | '_')).collect();
                tokens = Some(digits.parse::<u64>().ok().filter(|tokens| *tokens > 0)?);
            }
            _ if is_flag(arg) || story.is_some() => return None,
            _ => story = Some(PathBuf::from(arg)),
        }
    }
    if (allow_direct && deny_direct) || (allow_spend && deny_spend) {
        return None;
    }
    if deny_spend && (budget.is_some() || tokens.is_some()) {
        return None;
    }
    powers.direct = !deny_direct;
    powers.spending = !deny_spend;
    powers.spend = budget;
    powers.spend_tokens = tokens;
    // No story named: the server serves the one at or above the folder it
    // starts in. (AGENT-026)
    Some((story, powers))
}

/// One path, and `--out` with another, in either order.
fn parse_with_out(args: &[OsString]) -> Option<(PathBuf, Option<PathBuf>)> {
    let mut first = None;
    let mut out = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let (flag, given) = flag_and_value(arg);
        if flag == "--out" || flag == "-o" {
            out = Some(PathBuf::from(given.or_else(|| args.next().cloned())?));
        } else if is_flag(arg) || first.is_some() {
            return None;
        } else {
            first = Some(PathBuf::from(arg));
        }
    }
    Some((first?, out))
}

/// Where the story bible goes when not told: beside the story, named for
/// it, so `tides.storypnt` gives `tides-bible.md`.
pub fn bible_path(story: &Path) -> PathBuf {
    let stem = story
        .file_stem()
        .map_or_else(|| "story".into(), |stem| stem.to_os_string());
    let mut name = stem;
    name.push("-bible.md");
    story.with_file_name(name)
}

/// Where `dump` writes when not told: beside the story, its whole name
/// with `.txt` after it, so `tides.storypnt` gives `tides.storypnt.txt`.
pub fn dump_path(story: &Path) -> PathBuf {
    let mut name = story.as_os_str().to_owned();
    name.push(".txt");
    PathBuf::from(name)
}

/// The story `load` makes when not told: the text's name less its `.txt`,
/// ending in `.storypnt`, so `tides.storypnt.txt` gives `tides.storypnt`
/// back and `notes.txt` gives `notes.storypnt`.
pub fn load_path(text: &Path) -> PathBuf {
    let stem = if text.extension().is_some_and(|ending| ending == "txt") {
        text.with_extension("")
    } else {
        text.to_path_buf()
    };
    if stem.extension().is_some_and(|ending| ending == EXTENSION) {
        return stem;
    }
    let mut name = stem.into_os_string();
    name.push(".");
    name.push(EXTENSION);
    PathBuf::from(name)
}

fn is_flag(arg: &OsStr) -> bool {
    arg.as_encoded_bytes().starts_with(b"-")
}

/// A long flag given with its value after `=`, as `--out=book.epub`, split
/// into the two, so every command takes both forms as `run` does. Any
/// other argument comes back whole, with no value; so does `--out=` with
/// nothing after it, which then reads as a flag storypnt does not take.
fn flag_and_value(arg: &OsString) -> (OsString, Option<OsString>) {
    let split = arg
        .to_str()
        .and_then(|text| text.split_once('='))
        .filter(|(flag, value)| flag.starts_with("--") && !value.is_empty());
    match split {
        Some((flag, value)) => (OsString::from(flag), Some(OsString::from(value))),
        None => (arg.clone(), None),
    }
}

/// The path `new` makes: the name as given, with `.storypnt` added when it
/// has no ending of its own, so `storypnt new mybook` makes `mybook.storypnt`.
fn new_story_path(target: &OsStr) -> PathBuf {
    let path = PathBuf::from(target);
    if path.extension().is_none() {
        path.with_extension(EXTENSION)
    } else {
        path
    }
}

/// `path` written so that it can be pasted into a shell as one word: as it
/// is when nothing in it needs quoting, quoted when something does.
pub fn shell_word(path: &Path) -> String {
    let shown = path.display().to_string();
    let plain = |c: char| c.is_alphanumeric() || "._-/+,:@%=".contains(c) || (cfg!(windows) && c == '\\');
    if !shown.is_empty() && shown.chars().all(plain) {
        shown
    } else if cfg!(windows) {
        // Both cmd and PowerShell take double quotes, and a Windows file
        // name cannot hold one.
        format!("\"{shown}\"")
    } else {
        // Inside single quotes a POSIX shell takes everything as it is, but
        // the single quote itself, which is closed, escaped and reopened.
        format!("'{}'", shown.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Command {
        let owned: Vec<OsString> = args.iter().map(OsString::from).collect();
        parse(&owned)
    }

    /// The usage lists every tool's command exactly as the tool's table
    /// gives it, so --help, MCP and the commands cannot disagree. (CLI-013)
    #[test]
    fn the_usage_lists_every_tool_as_its_table_gives_it() {
        // A line carried on below is joined to the line it carries on.
        let joined = USAGE.replace("\n        [", " [");
        for command in crate::tool_cli::commands() {
            let line = crate::tool_cli::usage_line(&command).unwrap();
            assert!(
                joined.lines().any(|usage| usage.trim() == line),
                "the usage does not list {line}"
            );
        }
    }

    #[test]
    fn help_has_a_long_and_a_short_flag() {
        assert_eq!(parsed(&["--help"]), Command::Help);
        assert_eq!(parsed(&["-h"]), Command::Help);
    }

    #[test]
    fn run_takes_what_to_draft_and_its_options_in_any_order() {
        let Command::Run(run) = parsed(&[
            "run",
            "tides",
            "chapter",
            "Low Water",
            "--budget=5",
            "-m",
            "opus",
            "--yes",
        ]) else {
            panic!("not a run");
        };
        assert_eq!(run.story, PathBuf::from("tides"));
        assert_eq!(run.what, ["chapter", "Low Water"]);
        assert_eq!(run.budget.as_deref(), Some("5"));
        assert_eq!(run.model.as_deref(), Some("opus"));
        assert!(run.yes && !run.new);
        assert_eq!(parsed(&["run"]), Command::Usage);
        assert_eq!(parsed(&["run", "tides", "--model"]), Command::Usage);
        assert_eq!(parsed(&["run", "tides", "--fast"]), Command::Usage);
        // The old names are gone, not kept beside the new ones. (CLI-014)
        assert_eq!(parsed(&["run", "tides", "--limit", "5"]), Command::Usage);
    }

    #[test]
    fn plan_takes_what_run_takes_but_no_yes() {
        let Command::Plan(plan) = parsed(&["plan", "tides", "stale", "--budget-tokens", "9000"]) else {
            panic!("not a plan");
        };
        assert_eq!(plan.what, ["stale"]);
        assert_eq!(plan.budget_tokens.as_deref(), Some("9000"));
        assert_eq!(parsed(&["plan", "tides", "--yes"]), Command::Usage);
    }

    #[test]
    fn version_has_a_long_and_a_short_flag() {
        assert_eq!(parsed(&["--version"]), Command::Version);
        assert_eq!(parsed(&["-V"]), Command::Version);
    }

    #[test]
    fn export_takes_one_chapter_or_one_part() {
        let piece = |args: &[&str]| match parsed(args) {
            Command::Export { piece, .. } => piece,
            other => panic!("not an export: {other:?}"),
        };
        assert_eq!(
            piece(&["export", "tides", "--chapter", "The Letter"]),
            Some(Piece::Chapter("The Letter".into()))
        );
        assert_eq!(
            piece(&["export", "--part=Two", "tides"]),
            Some(Piece::Part("Two".into()))
        );
        // One piece at a time.
        assert_eq!(
            parsed(&["export", "tides", "--part", "One", "--chapter", "Two"]),
            Command::Usage
        );
        assert_eq!(parsed(&["export", "tides", "--chapter"]), Command::Usage);
    }

    #[test]
    fn export_takes_its_format_and_place_in_any_order_after_the_story() {
        let export = |story: &str, format: Option<&str>, out: Option<&str>| Command::Export {
            story: PathBuf::from(story),
            format: format.map(str::to_string),
            out: out.map(PathBuf::from),
            piece: None,
        };
        assert_eq!(parsed(&["export", "tides"]), export("tides", None, None));
        assert_eq!(
            parsed(&["export", "tides", "--out", "b.html", "-f", "text"]),
            export("tides", Some("text"), Some("b.html"))
        );
        assert_eq!(
            parsed(&["export", "--format", "html", "tides"]),
            export("tides", Some("html"), None)
        );
        // A long flag takes its value after `=` as well, as `run` does.
        assert_eq!(
            parsed(&["export", "tides", "--format=epub", "--out=b.epub"]),
            export("tides", Some("epub"), Some("b.epub"))
        );
        assert_eq!(parsed(&["export", "tides", "--out="]), Command::Usage);
        assert_eq!(parsed(&["export", "tides", "-f=epub"]), Command::Usage);
        assert_eq!(parsed(&["export"]), Command::Usage);
        assert_eq!(parsed(&["export", "tides", "--out"]), Command::Usage);
        assert_eq!(parsed(&["export", "tides", "other"]), Command::Usage);
        assert_eq!(parsed(&["export", "tides", "--verbose"]), Command::Usage);
        // A story called `export` is opened with its folder in front.
        assert_eq!(parsed(&["./export"]), Command::Open(PathBuf::from("./export")));
    }

    /// There is no `view`: it is refused as any unknown command is, and a
    /// story named as a command is opened by its path. A command word
    /// alone says so in one sentence. (CLI-016; convention 3.2)
    #[test]
    fn there_is_no_view_and_a_story_named_as_a_command_opens_by_its_path() {
        assert_eq!(parsed(&["view", "tides.storypnt"]), Command::Usage);
        assert_eq!(parsed(&["view", "--help"]), Command::Usage);
        assert!(!USAGE.contains("storypnt view"), "{USAGE}");
        assert_eq!(parsed(&["./status"]), Command::Open(PathBuf::from("./status")));
        // A file called view is a story like any other now.
        assert_eq!(parsed(&["view"]), Command::Open(PathBuf::from("view")));
        let Command::Misused(said) = parsed(&["status"]) else {
            panic!("a command word alone is told what to do");
        };
        assert!(said.contains("./status") && !said.contains('\n'), "{said}");
    }

    #[test]
    fn dump_and_load_take_a_path_and_where_to_write() {
        let dump = |story: &str, out: Option<&str>| Command::Dump {
            story: PathBuf::from(story),
            out: out.map(PathBuf::from),
        };
        assert_eq!(parsed(&["upgrade", "tides"]), Command::Upgrade(PathBuf::from("tides")));
        assert!(matches!(parsed(&["upgrade"]), Command::Misused(_)));
        assert_eq!(parsed(&["dump", "tides"]), dump("tides", None));
        assert_eq!(parsed(&["dump", "-o", "t.txt", "tides"]), dump("tides", Some("t.txt")));
        assert_eq!(parsed(&["dump", "tides", "--out=t.txt"]), dump("tides", Some("t.txt")));
        assert_eq!(
            parsed(&["load", "--out=b.storypnt", "tides.txt"]),
            Command::Load {
                text: PathBuf::from("tides.txt"),
                out: Some(PathBuf::from("b.storypnt")),
            }
        );
        assert_eq!(
            parsed(&["load", "tides.txt", "--out", "b.storypnt"]),
            Command::Load {
                text: PathBuf::from("tides.txt"),
                out: Some(PathBuf::from("b.storypnt")),
            }
        );
        for args in [
            &["dump"][..],
            &["load"],
            &["dump", "a", "b"],
            &["load", "a", "--out"],
            &["dump", "a", "-f", "x"],
        ] {
            assert_eq!(parsed(args), Command::Usage, "{args:?}");
        }
        assert_eq!(parsed(&["./dump"]), Command::Open(PathBuf::from("./dump")));
        assert_eq!(
            parsed(&["load"]),
            Command::Usage,
            "a story called load is opened as ./load"
        );
    }

    #[test]
    fn dump_and_load_name_what_they_write_after_what_they_read() {
        assert_eq!(
            dump_path(Path::new("tides.storypnt")),
            PathBuf::from("tides.storypnt.txt")
        );
        assert_eq!(dump_path(Path::new("drafts/tides")), PathBuf::from("drafts/tides.txt"));
        assert_eq!(
            load_path(Path::new("tides.storypnt.txt")),
            PathBuf::from("tides.storypnt")
        );
        assert_eq!(
            load_path(Path::new("drafts/notes.txt")),
            PathBuf::from("drafts/notes.storypnt")
        );
        assert_eq!(load_path(Path::new("tides.dump")), PathBuf::from("tides.dump.storypnt"));
    }

    #[test]
    fn a_bare_name_opens_that_story() {
        assert_eq!(
            parsed(&["mybook.storypnt"]),
            Command::Open(PathBuf::from("mybook.storypnt"))
        );
        // Opening never guesses an ending: the path is used exactly as given.
        assert_eq!(parsed(&["mybook"]), Command::Open(PathBuf::from("mybook")));
        assert_eq!(parsed(&["./new"]), Command::Open(PathBuf::from("./new")));
    }

    #[test]
    fn new_makes_a_story_and_adds_the_ending_when_there_is_none() {
        assert_eq!(
            parsed(&["new", "mybook"]),
            Command::New(PathBuf::from("mybook.storypnt"))
        );
        assert_eq!(
            parsed(&["new", "mybook.storypnt"]),
            Command::New(PathBuf::from("mybook.storypnt"))
        );
        assert_eq!(
            parsed(&["new", "drafts/mybook.db"]),
            Command::New(PathBuf::from("drafts/mybook.db"))
        );
    }

    fn mcp(story: &str, powers: Powers) -> Command {
        Command::Mcp {
            story: Some(PathBuf::from(story)),
            powers,
        }
    }

    #[test]
    fn mcp_serves_a_story_as_it_is_named() {
        assert_eq!(
            parsed(&["mcp", "mybook.storypnt"]),
            mcp("mybook.storypnt", Powers::agent_default())
        );
        // No ending is added: it serves a story, it does not make one.
        assert_eq!(parsed(&["mcp", "mybook"]), mcp("mybook", Powers::agent_default()));
        assert_eq!(parsed(&["./mcp"]), Command::Open(PathBuf::from("./mcp")));
        // With none, it serves the story where it starts. (AGENT-026)
        assert_eq!(
            parsed(&["mcp"]),
            Command::Mcp {
                story: None,
                powers: Powers::agent_default()
            }
        );
        assert_eq!(parsed(&["mcp", "--stdio"]), Command::Usage);
    }

    /// Direct and spend are on with no flag, and are turned off by name;
    /// content is granted by name. A budget is a ceiling, and none is
    /// none. (AGENT-017, convention A20)
    #[test]
    fn mcp_takes_the_powers_it_is_granted() {
        let on = Powers::agent_default();
        assert_eq!(parsed(&["mcp", "tides"]), mcp("tides", on));
        // Asking for what is on already changes nothing.
        let granted = parsed(&["mcp", "--allow-content", "tides", "--allow-direct", "--allow-spend"]);
        assert_eq!(granted, mcp("tides", Powers { content: true, ..on }));
        let denied = parsed(&["mcp", "tides", "--deny-direct", "--deny-spend"]);
        assert_eq!(denied, mcp("tides", Powers::default()));
        let spending = parsed(&["mcp", "tides", "--budget", "2.50"]);
        assert_eq!(
            spending,
            mcp(
                "tides",
                Powers {
                    spend: Some(2_500_000),
                    ..on
                }
            )
        );
        let tokens_only = parsed(&["mcp", "tides", "--allow-spend", "--budget-tokens", "200,000"]);
        assert_eq!(
            tokens_only,
            mcp(
                "tides",
                Powers {
                    spend_tokens: Some(200_000),
                    ..on
                }
            )
        );
        for wrong in [
            &["mcp", "tides", "--deny-spend", "--budget", "5"][..],
            &["mcp", "tides", "--allow-direct", "--deny-direct"],
            &["mcp", "tides", "--allow-spend", "--deny-spend"],
            &["mcp", "tides", "--allow-spend", "--budget-tokens", "many"],
            &["mcp", "tides", "--allow-content", "--allow-content"],
            &["mcp", "tides", "--deny-content"],
            &["mcp", "tides", "--allow-everything"],
            &["mcp", "tides", "--allow-content=yes"],
        ] {
            assert_eq!(parsed(wrong), Command::Usage, "{wrong:?}");
        }
    }

    #[test]
    fn check_and_authorship_are_tools_that_take_a_scene() {
        use crate::tool_cli::Call;
        use serde_json::json;
        let story = PathBuf::from("mybook.storypnt");
        assert_eq!(
            parsed(&["check", "mybook.storypnt"]),
            Command::Tool(Call {
                tool: "check".to_string(),
                story: story.clone(),
                args: json!({}),
                json: false,
                yes: false,
                from: None,
                at_terminal: false,
            })
        );
        assert_eq!(
            parsed(&["authorship", "mybook.storypnt", "--scene", "The stair"]),
            Command::Tool(Call {
                tool: "authorship".to_string(),
                story,
                args: json!({ "scene": "The stair" }),
                json: false,
                yes: false,
                from: None,
                at_terminal: false,
            })
        );
        for word in ["check", "authorship"] {
            assert_eq!(parsed(&[word]), Command::Usage);
            assert_eq!(parsed(&[word, "--all"]), Command::Usage);
            let named = format!("./{word}");
            assert_eq!(parsed(&[&named]), Command::Open(PathBuf::from(&named)));
        }
        assert_eq!(
            parsed(&["authorship", "mybook.storypnt", "scene", "One"]),
            Command::Usage
        );
        assert_eq!(parsed(&["tools"]), Command::Tools);
    }

    #[test]
    fn nothing_and_anything_else_ask_for_the_usage() {
        assert_eq!(parsed(&[]), Command::Usage);
        assert_eq!(parsed(&["--nope"]), Command::Usage);
        // A lower-case `-v` is not the version: only `-V` is, as in cargo and rustc.
        assert_eq!(parsed(&["-v"]), Command::Usage);
        assert_eq!(parsed(&["--help", "extra"]), Command::Usage);
        assert_eq!(parsed(&["new"]), Command::Usage);
        assert_eq!(parsed(&["new", "--force"]), Command::Usage);
        assert_eq!(parsed(&["new", "one", "two"]), Command::Usage);
        assert_eq!(parsed(&["one", "two"]), Command::Usage);
    }

    /// A name that is not valid Unicode, as Linux allows.
    #[cfg(unix)]
    fn not_unicode() -> OsString {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(b"caf\xe9.storypnt".to_vec())
    }

    /// A name that is not valid Unicode, as Windows allows: half of a pair.
    #[cfg(windows)]
    fn not_unicode() -> OsString {
        use std::os::windows::ffi::OsStringExt;
        let mut name: Vec<u16> = "caf".encode_utf16().collect();
        name.push(0xD800);
        name.extend(".storypnt".encode_utf16());
        OsString::from_wide(&name)
    }

    #[test]
    fn a_name_that_is_not_unicode_is_still_a_name() {
        let name = not_unicode();
        assert!(name.to_str().is_none());
        assert_eq!(parse(std::slice::from_ref(&name)), Command::Open(PathBuf::from(&name)));
        assert_eq!(
            parse(&[OsString::from("new"), name.clone()]),
            Command::New(PathBuf::from(&name))
        );
    }

    #[test]
    fn a_path_is_quoted_for_the_shell_only_when_it_needs_it() {
        assert_eq!(shell_word(Path::new("mybook.storypnt")), "mybook.storypnt");
        assert_eq!(
            shell_word(Path::new("drafts/my-book_2.storypnt")),
            "drafts/my-book_2.storypnt"
        );
        if cfg!(windows) {
            assert_eq!(shell_word(Path::new("my book.storypnt")), "\"my book.storypnt\"");
        } else {
            assert_eq!(shell_word(Path::new("my book.storypnt")), "'my book.storypnt'");
            assert_eq!(shell_word(Path::new("Bell's $5.storypnt")), r"'Bell'\''s $5.storypnt'");
        }
    }
}

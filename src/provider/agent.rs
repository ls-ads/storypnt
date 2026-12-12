//! A vendor's own agent program, standing in for a model, so that a paid
//! subscription can draft where the vendor allows it. (MODEL-002, GEN-009,
//! D-009)
//!
//! storypnt starts the program that `command` names in `providers.ini`,
//! unmodified and signed in however its owner signed it in, and talks with
//! it in version 1 of the Agent Client Protocol: JSON-RPC, one message a
//! line, over the program's input and output. storypnt never shows a
//! sign-in and never touches a program's tokens. A program that is not
//! signed in says so, and the author signs in with the program itself.
//!
//! Such a program is a whole agent, with tools of its own, so it is held
//! four ways:
//!
//! - It starts in an empty folder of its own, removed afterwards.
//! - It is told that storypnt reads and writes no files for it and runs no
//!   terminals, and it is given no tool server.
//! - Every request it makes to use a tool is refused.
//! - The vendors' API keys, and the switches that send their programs to
//!   a cloud account, are taken out of its environment, so that it works
//!   on the author's sign-in and never bills by the token, which storypnt
//!   could not count.
//!
//! Some programs still use a few of their tools unasked. Nothing here can
//! stop that, so each such use is reported, with each refusal, in
//! `Answer::tools`. GEN-009 holds less firmly on this route than through
//! an API.
//!
//! Stopping kills the program and everything it started, and its
//! connection to its vendor goes with it. (SAFE-005)

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value as Json, json};

use super::key::shell;
use super::{Answer, Ask, Ending, Failure, Model, SILENT_WAITS, Stop, Usage};

/// The version of the protocol storypnt speaks.
const PROTOCOL: u64 = 1;

/// How often a wait looks at its stop.
const TICK: Duration = Duration::from_millis(100);

/// How long a program has to leave once its input is closed, before it is
/// made to.
const LEAVING: Duration = Duration::from_secs(2);

/// The variables under which a vendor's program charges by the token, not
/// the author's sign-in, out of storypnt's sight: API keys and
/// tokens, and the switches that send a program to a cloud account
/// (Bedrock, Vertex AI, Foundry). None is in PASSED, so none reaches it.
#[cfg(test)]
const BILLED: [&str; 12] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "AWS_BEARER_TOKEN_BEDROCK",
    "OPENAI_API_KEY",
    "CODEX_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_GENAI_USE_VERTEXAI",
    "GOOGLE_GENAI_USE_GCA",
];

/// The only variables a program keeps of those it inherits: what a program needs to start, find its
/// own sign-in and reach the network. Anything else the author keeps in
/// the environment, a key under a name of their own above all, never
/// reaches it; nor does any name in BILLED, which is not here.
/// (SAFE-017)
const PASSED: [&str; 44] = [
    // Where programs and the author's own files are.
    "PATH",
    "PATHEXT",
    "HOME",
    "USER",
    "USERNAME",
    "LOGNAME",
    "SHELL",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
    // Not XDG_RUNTIME_DIR: it holds the session's sockets, the keyring's
    // and the desktop's among them, and no vendor's program needs it to
    // sign in or answer, as each keeps its sign-in in its own folder.
    // What Windows needs to start a program at all.
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "COMMONPROGRAMFILES",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    // Where to write for a moment.
    "TMPDIR",
    "TMP",
    "TEMP",
    // How text is read and shown.
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TERM",
    // Reaching the network as the author's machine does.
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "no_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "NODE_EXTRA_CA_CERTS",
    // Where the vendors' own programs keep their sign-in, when moved.
    "CLAUDE_CONFIG_DIR",
    "CODEX_HOME",
];

/// How many names a new folder for a program is tried under before giving
/// up: each is new and unguessable, so a second try is already unlikely.
const FOLDER_TRIES: u32 = 8;

/// How much of what a program writes to its error output is kept, from
/// the end, for the message when it fails.
const KEPT_ERRORS: usize = 2000;

/// The error code a program answers with when it is not signed in.
const NOT_SIGNED_IN: i64 = -32000;

/// Said before the brief. An agent program is made to work among files and
/// commands, and here only the text of its reply is kept.
const FIRST: &str = "Reply with the text the brief below asks for, written \
out in full in this reply. Use no tools: reading or writing a file, running \
a command and searching will all be refused, and nothing but this reply is \
kept.";

/// Numbers the folders programs start in, within this storypnt.
static FOLDERS: AtomicU32 = AtomicU32::new(0);

/// Ask the program `model` names for `ask`, handing each piece of text to
/// `on_text` as it arrives, until the answer ends or `stop` is pulled.
/// `wait` is how long the program may take to start, and a fifth of how
/// long it may then go quiet.
pub(crate) fn call(
    model: &Model,
    ask: &Ask,
    stop: &Stop,
    wait: Duration,
    on_text: &mut dyn FnMut(&str, &Usage),
) -> Answer {
    let mut turn = Turn::default();
    let (ending, sent) = match Program::start(model) {
        Ok(mut program) => {
            let ended = program.draft(ask, stop, wait, &mut turn, on_text);
            // Stopped means stopped now, with no moment to leave. (SAFE-005)
            program.finish(matches!(ended.0, Ending::Stopped));
            ended
        }
        Err(message) => (failed(message, false), false),
    };
    Answer {
        text: turn.answer(),
        usage: Usage::default(),
        ending,
        sent,
        tools: turn.told(),
        calls: Vec::new(),
        turn: Json::Null,
    }
}

/// Start the program and open a conversation with it, then leave: whether
/// it starts, speaks the protocol and is signed in, for `config check`. No
/// story text is sent, and nothing is asked of the vendor's model.
pub(crate) fn about(model: &Model, wait: Duration) -> Result<String, String> {
    let mut program = Program::start(model)?;
    let mut turn = Turn::default();
    let opened = program.open(&Stop::new(), wait, &mut turn);
    program.finish(false);
    match opened {
        Ok((said, _)) => Ok(said),
        Err(Ending::Failed(failure)) => Err(failure.message),
        Err(_) => Err(format!("{} was stopped", model.command)),
    }
}

fn failed(message: String, before_answer: bool) -> Ending {
    Ending::Failed(Failure { message, before_answer })
}

/// The program a command starts, as a person names it: `npx
/// @scope/claude-agent-acp@1` is `claude-agent-acp`.
pub fn program_name(command: &str) -> String {
    let runners = [
        "npx", "bunx", "pnpx", "uvx", "pipx", "dlx", "exec", "run", "pnpm", "bun", "uv",
    ];
    let words = words(command);
    let word = words
        .iter()
        .map(String::as_str)
        .find(|word| !word.starts_with('-') && !runners.contains(&word.to_ascii_lowercase().as_str()))
        .unwrap_or(command);
    // A path's last part, without a Windows ending.
    let file = word.rsplit(['/', '\\']).next().unwrap_or(word);
    let file = [".exe", ".cmd", ".bat"]
        .iter()
        .find_map(|ending| file.strip_suffix(ending))
        .unwrap_or(file);
    // A package's version: `name@1.2`, but not a scope's `@`.
    match file.rfind('@') {
        Some(at) if at > 0 => file[..at].to_string(),
        _ => file.to_string(),
    }
}

/// The words of a command, as a shell splits them: a quoted word is one
/// word, spaces and all, so a path under `C:\Users\Jane Doe` stays whole.
fn words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in command.chars() {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (Some(_), c) => word.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (None, c) => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

/// Make a new folder for a program to work in: one this call has made, so
/// empty, under a name nobody could have guessed and made first. On Unix
/// only its owner may enter it.
fn new_folder() -> std::io::Result<PathBuf> {
    let mut last = None;
    for _ in 0..FOLDER_TRIES {
        // Each RandomState is seeded afresh by the system.
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u32(FOLDERS.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(format!(
            "storypnt-agent-{}-{:016x}",
            std::process::id(),
            hasher.finish()
        ));
        // Changed only on Unix, to set who may enter.
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        // `create`, not `create_all`: a folder already there is refused.
        match builder.create(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) => last = Some(error),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("no folder could be made")))
}

/// A program, started for one call.
struct Program {
    /// Its name, for messages.
    name: String,
    child: Child,
    input: Option<ChildStdin>,
    /// Each line it writes, as it comes; `None` once its output ends.
    lines: Receiver<Option<String>>,
    /// The end of what it wrote to its error output.
    errors: Arc<Mutex<String>>,
    /// The empty folder it works in.
    folder: PathBuf,
    next_id: u64,
}

/// What the program sent while storypnt waited for an answer.
enum Heard {
    /// The answer to the request: its result, or its error's code and
    /// message.
    Answer(Result<Json, (i64, String)>),
    Stopped,
    /// Nothing came for as long as it may go quiet.
    Quiet,
    /// Its output ended: it has gone.
    Gone,
}

impl Program {
    fn start(model: &Model) -> Result<Program, String> {
        let name = program_name(&model.command);
        let folder = new_folder().map_err(|error| format!("cannot make a folder for {name}: {error}"))?;
        let mut command = shell(&model.command);
        command
            .current_dir(&folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        reduce_environment(&mut command);
        // A group of its own, so that stopping reaches whatever it starts.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                let _ = std::fs::remove_dir_all(&folder);
                return Err(format!("cannot start {name}: {error}"));
            }
        };
        let input = child.stdin.take();
        let (send, lines) = mpsc::channel();
        if let Some(output) = child.stdout.take() {
            std::thread::spawn(move || {
                // Read as bytes: a line that is not UTF-8, as a wrapper
                // writing in a Windows code page may print, is passed over
                // like any other line that is not a message.
                for line in BufReader::new(output).split(b'\n') {
                    let Ok(bytes) = line else { break };
                    let Ok(line) = String::from_utf8(bytes) else {
                        continue;
                    };
                    if send.send(Some(line.trim_end_matches('\r').to_string())).is_err() {
                        return;
                    }
                }
                let _ = send.send(None);
            });
        }
        let errors = Arc::new(Mutex::new(String::new()));
        if let Some(mut said) = child.stderr.take() {
            let errors = Arc::clone(&errors);
            std::thread::spawn(move || {
                let mut buffer = [0u8; 4096];
                while let Ok(n) = said.read(&mut buffer) {
                    if n == 0 {
                        break;
                    }
                    if let Ok(mut kept) = errors.lock() {
                        kept.push_str(&String::from_utf8_lossy(&buffer[..n]));
                        if kept.len() > KEPT_ERRORS * 2 {
                            let mut cut = kept.len() - KEPT_ERRORS;
                            while !kept.is_char_boundary(cut) {
                                cut += 1;
                            }
                            kept.drain(..cut);
                        }
                    }
                }
            });
        }
        Ok(Program {
            name,
            child,
            input,
            lines,
            errors,
            folder,
            next_id: 1,
        })
    }

    /// Open a conversation: say who storypnt is and what it offers, then
    /// start a session in the empty folder. What the program says of
    /// itself, and the session's id; else how the call ends.
    fn open(&mut self, stop: &Stop, wait: Duration, turn: &mut Turn) -> Result<(String, String), Ending> {
        let hello = json!({
            "protocolVersion": PROTOCOL,
            "clientCapabilities": {
                "fs": { "readTextFile": false, "writeTextFile": false },
                "terminal": false,
            },
            "clientInfo": { "name": "storypnt", "version": env!("CARGO_PKG_VERSION") },
        });
        let greeted = self.ask("initialize", hello, stop, wait, turn)?;
        let version = greeted["protocolVersion"].as_u64();
        if version != Some(PROTOCOL) {
            let spoken = version.map_or("another version".to_string(), |n| format!("version {n}"));
            return Err(failed(
                format!(
                    "{} speaks {spoken} of the Agent Client Protocol, and storypnt speaks version {PROTOCOL}",
                    self.name
                ),
                false,
            ));
        }
        let info = &greeted["agentInfo"];
        let said = match (
            info["title"].as_str().or(info["name"].as_str()),
            info["version"].as_str(),
        ) {
            (Some(name), Some(version)) => format!("{name} {version}"),
            (Some(name), None) => name.to_string(),
            _ => self.name.clone(),
        };
        let setup = json!({ "cwd": self.folder.to_string_lossy(), "mcpServers": [] });
        let session = self.ask("session/new", setup, stop, wait, turn)?;
        match session["sessionId"].as_str() {
            Some(id) => Ok((said, id.to_string())),
            None => Err(failed(format!("{} started no session", self.name), false)),
        }
    }

    /// Send `ask` and take in the answer: how it ended, and whether the
    /// brief went to the program.
    fn draft(
        &mut self,
        ask: &Ask,
        stop: &Stop,
        wait: Duration,
        turn: &mut Turn,
        on_text: &mut dyn FnMut(&str, &Usage),
    ) -> (Ending, bool) {
        let session = match self.open(stop, wait, turn) {
            Ok((_, session)) => session,
            Err(ending) => return (ending, false),
        };
        let prompt = json!({
            "sessionId": session,
            "prompt": [
                { "type": "text", "text": FIRST },
                { "type": "text", "text": ask.stable },
                { "type": "text", "text": ask.varying },
            ],
        });
        let id = match self.request("session/prompt", prompt) {
            Ok(id) => id,
            Err(message) => return (failed(message, false), false),
        };
        let quiet = wait * SILENT_WAITS;
        let ending = match self.until_answered(id, stop, quiet, turn, on_text) {
            Heard::Answer(Ok(result)) => match result["stopReason"].as_str() {
                Some("end_turn") => Ending::Finished,
                Some("max_tokens") => Ending::CutOff,
                Some("refusal") => Ending::Refused(format!("{} would not write it", self.name)),
                // storypnt never cancels a turn it waits on (a stop ends the
                // program), so this is the program's own doing, not the
                // author's.
                Some("cancelled") => failed(format!("{} ended its answer itself, unfinished", self.name), true),
                Some("max_turn_requests") => {
                    failed(format!("{} gave up after the most turns it may take", self.name), false)
                }
                other => failed(
                    format!("{} ended its answer without saying how ({other:?})", self.name),
                    false,
                ),
            },
            Heard::Answer(Err((_, message))) => failed(format!("{} failed: {message}", self.name), true),
            Heard::Stopped => Ending::Stopped,
            Heard::Quiet => failed(format!("{} sent nothing for five minutes", self.name), true),
            Heard::Gone => failed(self.gone(), true),
        };
        (ending, true)
    }

    /// Send a request and wait for its answer, before any brief is sent:
    /// its result, or how the call ends.
    fn ask(
        &mut self,
        method: &str,
        params: Json,
        stop: &Stop,
        wait: Duration,
        turn: &mut Turn,
    ) -> Result<Json, Ending> {
        let id = self.request(method, params).map_err(|message| failed(message, false))?;
        match self.until_answered(id, stop, wait, turn, &mut |_, _| {}) {
            Heard::Answer(Ok(result)) => Ok(result),
            Heard::Answer(Err((NOT_SIGNED_IN, _))) => Err(failed(
                format!(
                    "{} is not signed in: sign in with the vendor's own program, then try again",
                    self.name
                ),
                false,
            )),
            Heard::Answer(Err((_, message))) => {
                Err(failed(format!("{} refused {method}: {message}", self.name), false))
            }
            Heard::Stopped => Err(Ending::Stopped),
            Heard::Quiet => Err(failed(
                format!(
                    "{} did not answer: is it started as an Agent Client Protocol agent? Its own documentation names the command",
                    self.name
                ),
                false,
            )),
            Heard::Gone => Err(failed(self.gone(), false)),
        }
    }

    /// Why a program that has gone went, from its last words.
    fn gone(&self) -> String {
        let said = self.errors.lock().map(|kept| kept.clone()).unwrap_or_default();
        let last = said.lines().rev().map(str::trim).find(|line| !line.is_empty());
        match last {
            Some(line) => format!("{} ended before it answered: {line}", self.name),
            None => format!("{} ended before it answered", self.name),
        }
    }

    fn send(&mut self, message: &Json) -> Result<(), String> {
        let mut line = message.to_string();
        line.push('\n');
        let input = self
            .input
            .as_mut()
            .ok_or(format!("{} cannot be written to", self.name))?;
        input
            .write_all(line.as_bytes())
            .and_then(|()| input.flush())
            .map_err(|error| format!("{} stopped listening: {error}", self.name))
    }

    fn request(&mut self, method: &str, params: Json) -> Result<u64, String> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        Ok(id)
    }

    /// Wait for the answer to request `id`, taking in the program's news
    /// and answering its own requests meanwhile.
    fn until_answered(
        &mut self,
        id: u64,
        stop: &Stop,
        quiet: Duration,
        turn: &mut Turn,
        on_text: &mut dyn FnMut(&str, &Usage),
    ) -> Heard {
        let mut heard = Instant::now();
        loop {
            if stop.pulled() {
                return Heard::Stopped;
            }
            let line = match self.lines.recv_timeout(TICK) {
                Ok(Some(line)) => line,
                Ok(None) | Err(RecvTimeoutError::Disconnected) => return Heard::Gone,
                Err(RecvTimeoutError::Timeout) if heard.elapsed() >= quiet => return Heard::Quiet,
                Err(RecvTimeoutError::Timeout) => continue,
            };
            heard = Instant::now();
            // A line that is not a message breaks the protocol; it is
            // passed over rather than taken for one.
            let Ok(message) = serde_json::from_str::<Json>(&line) else {
                continue;
            };
            match (message["method"].as_str(), message.get("id")) {
                (Some(method), Some(asked)) => {
                    let asked = asked.clone();
                    let reply = turn.answer_to(method, &message["params"]);
                    let sent = self.send(&match reply {
                        Ok(result) => json!({ "jsonrpc": "2.0", "id": asked, "result": result }),
                        Err(refusal) => json!({
                            "jsonrpc": "2.0",
                            "id": asked,
                            "error": { "code": -32601, "message": refusal },
                        }),
                    });
                    if sent.is_err() {
                        return Heard::Gone;
                    }
                }
                (Some("session/update"), None) => {
                    if let Some(text) = turn.update(&message["params"]["update"]) {
                        on_text(&text, &Usage::default());
                    }
                }
                (Some(_), None) => {}
                (None, Some(answered)) if answered.as_u64() == Some(id) => {
                    return Heard::Answer(match message.get("error") {
                        Some(error) => Err((
                            error["code"].as_i64().unwrap_or(0),
                            error["message"].as_str().unwrap_or("no reason given").to_string(),
                        )),
                        None => Ok(message.get("result").cloned().unwrap_or(Json::Null)),
                    });
                }
                (None, _) => {}
            }
        }
    }

    /// End the program: close its input, give it a moment to leave unless
    /// it is to go `at_once`, then stop it and all it started, and take
    /// away its folder.
    ///
    /// On Windows the tree is stopped first, while its root still lives:
    /// once the `cmd` at the root has gone, `taskkill` cannot find what it
    /// started, and those programs would run on in the folder.
    fn finish(mut self, at_once: bool) {
        #[cfg(windows)]
        stop_all(&mut self.child);
        drop(self.input.take());
        let leaving = Instant::now();
        while !at_once && leaving.elapsed() < LEAVING {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                break;
            }
            std::thread::sleep(TICK);
        }
        #[cfg(unix)]
        stop_all(&mut self.child);
        #[cfg(windows)]
        if !at_once {
            stop_all(&mut self.child);
        }
        // A stopped program's files are let go a moment after it ends. A
        // stop does not wait for that: the folder goes on a thread of its
        // own, so the run is told at once that the program is gone.
        // (SAFE-005)
        let folder = self.folder.clone();
        let remove = move || {
            let removing = Instant::now();
            while std::fs::remove_dir_all(&folder).is_err() && folder.exists() && removing.elapsed() < LEAVING {
                std::thread::sleep(TICK);
            }
        };
        if at_once {
            if std::thread::Builder::new()
                .name("removing a folder".to_string())
                .spawn(remove)
                .is_err()
            {
                // No thread to spare: remove it here, late rather than never.
                let _ = std::fs::remove_dir_all(&self.folder);
            }
        } else {
            remove();
        }
    }
}

/// Stop a program and every program it started. On Windows a command goes
/// through `cmd`, whose children outlive it unless the whole tree is
/// stopped; elsewhere the program leads a process group of its own.
fn stop_all(child: &mut Child) {
    let id = child.id().to_string();
    #[cfg(windows)]
    let tree = std::process::Command::new("taskkill")
        .args(["/T", "/F", "/PID", &id])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    #[cfg(unix)]
    let tree = std::process::Command::new("kill")
        .args(["-s", "KILL", "--", &format!("-{id}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = tree;
    let _ = child.kill();
    let _ = child.wait();
}

/// One tool call a program reported or asked leave for.
struct Tool {
    id: String,
    title: String,
    kind: String,
    status: String,
    refused: bool,
    /// It was started or finished after storypnt refused it.
    ran_anyway: bool,
}

/// What an answer has brought so far.
#[derive(Default)]
struct Turn {
    /// The message being written, and the last one before it with any
    /// text: a program may say something, try a tool, then answer.
    message: String,
    earlier: String,
    message_id: Option<String>,
    /// A tool was called since the last text, so the next text starts a
    /// new message.
    tool_since: bool,
    tools: Vec<Tool>,
}

impl Turn {
    /// Take in one piece of news: the text it adds, if any.
    fn update(&mut self, update: &Json) -> Option<String> {
        match update["sessionUpdate"].as_str() {
            Some("agent_message_chunk") => {
                let content = &update["content"];
                if content["type"].as_str() != Some("text") {
                    return None;
                }
                let text = content["text"].as_str()?;
                let id = update["messageId"].as_str().map(str::to_string);
                if self.tool_since || (id.is_some() && id != self.message_id) {
                    if !self.message.trim().is_empty() {
                        self.earlier = std::mem::take(&mut self.message);
                    }
                    self.message.clear();
                    self.tool_since = false;
                }
                self.message_id = id;
                self.message.push_str(text);
                Some(text.to_string())
            }
            Some("tool_call" | "tool_call_update") => {
                self.tool_since = true;
                let tool = self.tool(update);
                if let Some(title) = update["title"].as_str() {
                    tool.title = title.to_string();
                }
                if let Some(kind) = update["kind"].as_str() {
                    tool.kind = kind.to_string();
                }
                if let Some(status) = update["status"].as_str() {
                    tool.status = status.to_string();
                    if tool.refused && ran(status) {
                        tool.ran_anyway = true;
                    }
                }
                None
            }
            _ => None,
        }
    }

    /// The tool call an update or a request is about, recorded on first
    /// sight.
    fn tool(&mut self, about: &Json) -> &mut Tool {
        let id = about["toolCallId"].as_str().unwrap_or_default().to_string();
        let at = match self.tools.iter().position(|tool| tool.id == id) {
            Some(at) => at,
            None => {
                self.tools.push(Tool {
                    id,
                    title: "a tool".to_string(),
                    kind: String::new(),
                    status: String::new(),
                    refused: false,
                    ran_anyway: false,
                });
                self.tools.len() - 1
            }
        };
        &mut self.tools[at]
    }

    /// The answer to a request the program makes: leave to use a tool is
    /// refused, and so is anything else, since storypnt offers nothing.
    fn answer_to(&mut self, method: &str, params: &Json) -> Result<Json, String> {
        if method != "session/request_permission" {
            return Err(format!("storypnt offers no {method}"));
        }
        let call = &params["toolCall"];
        let tool = self.tool(call);
        tool.refused = true;
        if let Some(title) = call["title"].as_str() {
            tool.title = title.to_string();
        }
        // Refused this once: never "always", which a program may keep in
        // its own settings, outside this call.
        let options = params["options"].as_array().map(Vec::as_slice).unwrap_or_default();
        let refuse = options
            .iter()
            .find(|option| option["kind"].as_str() == Some("reject_once"))
            .and_then(|option| option["optionId"].as_str());
        Ok(match refuse {
            Some(option) => json!({ "outcome": { "outcome": "selected", "optionId": option } }),
            None => json!({ "outcome": { "outcome": "cancelled" } }),
        })
    }

    /// The text of the answer: the last message with any in it.
    fn answer(&self) -> String {
        if self.message.trim().is_empty() {
            self.earlier.clone()
        } else {
            self.message.clone()
        }
    }

    /// Each tool refused, each one used after it was refused, and each one
    /// used without asking, in order. Used means the program said it
    /// started it, whether it then finished, failed or was still running.
    /// A tool for thinking does nothing outside the program and is left out.
    fn told(&self) -> Vec<String> {
        self.tools
            .iter()
            .filter(|tool| tool.kind != "think")
            .filter_map(|tool| {
                if tool.ran_anyway {
                    Some(format!("refused, but used all the same: {}", tool.title))
                } else if tool.refused {
                    Some(format!("refused: {}", tool.title))
                } else if ran(&tool.status) {
                    Some(format!("used without asking: {}", tool.title))
                } else {
                    None
                }
            })
            .collect()
    }
}

/// Leave `command` only the variables PASSED names: every other variable
/// it would inherit is taken out, and nothing is ever added. Every program
/// storypnt starts for a task gets this: an agent's program, and typst.
/// (SAFE-017, SAFE-019)
pub(crate) fn reduce_environment(command: &mut std::process::Command) {
    for (name, value) in std::env::vars_os() {
        if !passes(&name, &value) {
            command.env_remove(&name);
        }
    }
}

/// Whether a program is left the variable `name`, as it is: one PASSED
/// names, unless it is a proxy whose address carries a user and password,
/// which is taken out whole rather than changed, as nothing is ever
/// added. (SAFE-017, SAFE-019)
fn passes(name: &std::ffi::OsStr, value: &std::ffi::OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    if !PASSED.iter().any(|passed| passed.eq_ignore_ascii_case(name)) {
        return false;
    }
    let proxy = name.eq_ignore_ascii_case("HTTPS_PROXY") || name.eq_ignore_ascii_case("HTTP_PROXY");
    !(proxy && signs_in(&value.to_string_lossy()))
}

/// Whether a proxy address carries a user, and so perhaps a password:
/// `http://user:secret@host:port`.
fn signs_in(address: &str) -> bool {
    let after_scheme = address.split_once("://").map_or(address, |(_, rest)| rest);
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or_default();
    authority.contains('@')
}

/// Whether a tool call's status says the program started it.
fn ran(status: &str) -> bool {
    matches!(status, "in_progress" | "completed" | "failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_variable_that_bills_by_the_token_is_passed() {
        for name in BILLED {
            assert!(!PASSED.iter().any(|passed| passed.eq_ignore_ascii_case(name)), "{name}");
        }
    }

    #[test]
    fn a_proxy_that_signs_in_and_the_session_sockets_are_not_passed() {
        let passes = |name: &str, value: &str| passes(std::ffi::OsStr::new(name), std::ffi::OsStr::new(value));
        assert!(passes("HTTPS_PROXY", "http://proxy.example:3128"));
        assert!(!passes("HTTPS_PROXY", "http://jane:secret@proxy.example:3128"));
        assert!(!passes("http_proxy", "jane:secret@proxy.example:3128"));
        assert!(passes("NO_PROXY", "localhost"));
        assert!(!passes("XDG_RUNTIME_DIR", "/run/user/1000"));
        assert!(passes("PATH", "/usr/bin"));
        assert!(!passes("OPENAI_API_KEY", "x"));
    }

    #[test]
    fn a_program_is_named_for_what_the_command_starts() {
        assert_eq!(program_name("gemini --acp"), "gemini");
        assert_eq!(
            program_name("npx @agentclientprotocol/claude-agent-acp@0.24"),
            "claude-agent-acp"
        );
        assert_eq!(program_name("\"C:\\Tools\\codex-acp.exe\" --quiet"), "codex-acp");
        assert_eq!(program_name("/usr/local/bin/opencode acp"), "opencode");
        assert_eq!(
            program_name("\"C:\\Users\\Jane Doe\\npm\\claude-agent-acp.cmd\" --x"),
            "claude-agent-acp"
        );
    }

    #[test]
    fn the_answer_is_the_last_message_with_text_in_it() {
        let mut turn = Turn::default();
        let chunk = |text: &str, id: &str| json!({ "sessionUpdate": "agent_message_chunk", "messageId": id, "content": { "type": "text", "text": text } });
        turn.update(&chunk("I will write it to a file.", "m1"));
        turn.update(
            &json!({ "sessionUpdate": "tool_call", "toolCallId": "t1", "title": "Write scene.md", "kind": "edit" }),
        );
        turn.update(&chunk("The fog ", "m2"));
        turn.update(&chunk("came in.", "m2"));
        assert_eq!(turn.answer(), "The fog came in.");
        // A tool tried after the answer, with nothing said after it.
        turn.update(&json!({ "sessionUpdate": "tool_call", "toolCallId": "t2", "title": "Read notes", "kind": "read", "status": "completed" }));
        assert_eq!(turn.answer(), "The fog came in.");
    }

    #[test]
    fn leave_to_use_a_tool_is_refused_once_and_reported() {
        let mut turn = Turn::default();
        let asked = json!({
            "sessionId": "s",
            "toolCall": { "toolCallId": "t1", "title": "Run rm -rf ~" },
            "options": [
                { "optionId": "yes", "name": "Allow", "kind": "allow_once" },
                { "optionId": "never", "name": "Never", "kind": "reject_always" },
                { "optionId": "no", "name": "Reject", "kind": "reject_once" },
            ],
        });
        assert_eq!(
            turn.answer_to("session/request_permission", &asked),
            Ok(json!({ "outcome": { "outcome": "selected", "optionId": "no" } }))
        );
        turn.update(&json!({ "sessionUpdate": "tool_call", "toolCallId": "t2", "title": "Read notes.txt", "kind": "read", "status": "completed" }));
        turn.update(&json!({ "sessionUpdate": "tool_call", "toolCallId": "t3", "title": "Plan", "kind": "think", "status": "completed" }));
        assert_eq!(
            turn.told(),
            vec!["refused: Run rm -rf ~", "used without asking: Read notes.txt"]
        );
        // With no way to refuse once, the request is cancelled instead.
        let only_always = json!({ "toolCall": { "toolCallId": "t4" }, "options": [{ "optionId": "never", "kind": "reject_always" }] });
        assert_eq!(
            turn.answer_to("session/request_permission", &only_always),
            Ok(json!({ "outcome": { "outcome": "cancelled" } }))
        );
        assert!(turn.answer_to("fs/read_text_file", &json!({})).is_err());
        assert!(turn.answer_to("terminal/create", &json!({})).is_err());
    }
}

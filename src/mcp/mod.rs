//! `storypnt mcp STORY`: the Model Context Protocol on standard input and
//! output, for whichever agent the author works with. (AGENT-001)
//!
//! Newline-delimited JSON-RPC 2.0, one message to a line, as gridpnt serves
//! it. Two revisions of the protocol are in use at once. In the 2025 ones a
//! client begins with `initialize` and the two sides agree a version. In the
//! 2026 one nothing is agreed: every request names its version, and the
//! client's name, in its `_meta`. Both are served from one process: a
//! request that carries the 2026 `_meta` is answered in that form, and any
//! other as 2025.
//!
//! This face holds a `policy::Agent` and nothing else, so every rule about
//! what agents may do has been kept before a call reaches the story. Nothing
//! is written to standard output but replies: anything else would break
//! the protocol, so a note for a person goes to standard error.

mod found;
mod prompts;

use std::io::{self, BufRead, Write};
use std::path::Path;

use serde_json::{Value as Json, json};

use crate::policy::{Agent, Powers, Trust};
use crate::toolbox as tools;

/// The 2025 revisions, newest first: a client asking for one of these gets
/// it, and one asking for anything else gets the newest.
const LEGACY_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// The revisions served without `initialize`.
const MODERN_VERSIONS: &[&str] = &["2026-07-28"];

/// Where a 2026 request says which revision it speaks.
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CLIENT_KEY: &str = "io.modelcontextprotocol/clientInfo";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";

/// How long a client may keep the lists of tools and prompts: they change
/// only with storypnt itself.
const LIST_TTL_MS: u64 = 3_600_000;

/// JSON-RPC's own error codes, and the protocol's for a revision it does
/// not know.
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const NO_SUCH_METHOD: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const UNSUPPORTED_VERSION: i64 = -32022;

/// Serve the story at `path`, to an agent holding `powers`, until standard
/// input ends. Each power must be allowed for the story on this machine
/// as well, or nothing is served. (AGENT-017)
pub fn run(path: Option<&Path>, powers: Powers) -> Result<(), String> {
    let server = match path {
        Some(path) => pinned(path, powers)?,
        None => unpinned(powers)?,
    };
    serve(server)
}

/// A server started for `path`: the launch flags must all be allowed for
/// it, or it does not start. (AGENT-017)
fn pinned(path: &Path, powers: Powers) -> Result<Server, String> {
    // A story in an older format is not upgraded here: the server starts,
    // and every tool says what the person runs. (Convention A17)
    Ok(match crate::policy::waits_for_upgrade(path)? {
        Some(sentence) => {
            crate::policy::granted_unopened(path, &Trust::here(), powers)?;
            Server::waiting(powers, sentence)
        }
        None => Server::new(Agent::open_granted(path, Trust::here(), powers)?),
    })
}

/// A server registered once for every story (AGENT-026; convention A19):
/// it serves the story at or above the folder the operating system says
/// it was started in, with that story's allowance under the flags in
/// `ceiling`. With nothing to serve it still starts, and every tool says
/// what the person would run. (Convention A17)
fn unpinned(ceiling: Powers) -> Result<Server, String> {
    let path = match found::story_here() {
        found::Found::One(path) => path,
        found::Found::Not(sentence) => return Ok(Server::waiting(Powers::default(), sentence)),
    };
    if let Some(sentence) = crate::policy::waits_for_upgrade(&path)? {
        return Ok(Server::waiting(Powers::default(), sentence));
    }
    let powers = crate::policy::within_allowance(&path, &Trust::here(), ceiling)?;
    Ok(Server::new(Agent::open(&path, Trust::here(), powers)?))
}

/// Answer the agent until it goes, then close the story.
fn serve(mut server: Server) -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    server
        .serve(stdin.lock(), stdout.lock())
        .map_err(|error| format!("the connection to the agent failed: {error}"))?;
    match server.held {
        Held::Ready(agent) => agent.close(),
        Held::Waiting { .. } => Ok(()),
    }
}

/// One agent's connection to one story.
pub struct Server {
    held: Held,
}

/// The story as the server holds it: open for the agent, or waiting for
/// the person to upgrade it, with the sentence every tool answers.
enum Held {
    Ready(Box<Agent>),
    Waiting { powers: Powers, sentence: String },
}

impl Server {
    pub fn new(mut agent: Agent) -> Server {
        // Until the client gives its name, its changes carry this one.
        agent.call("mcp:unknown");
        Server {
            held: Held::Ready(Box::new(agent)),
        }
    }

    /// A server for a story waiting to be upgraded: it opens nothing, and
    /// answers each tool and prompt with `sentence`. (Convention A17)
    pub fn waiting(powers: Powers, sentence: String) -> Server {
        Server {
            held: Held::Waiting { powers, sentence },
        }
    }

    /// The agent, to close it once the connection is over.
    pub fn into_agent(self) -> Agent {
        match self.held {
            Held::Ready(agent) => *agent,
            Held::Waiting { sentence, .. } => panic!("no story is open: {sentence}"),
        }
    }

    fn powers(&self) -> Powers {
        match &self.held {
            Held::Ready(agent) => agent.powers(),
            Held::Waiting { powers, .. } => *powers,
        }
    }

    /// Read requests from `input` and answer them on `output`, until
    /// `input` ends.
    pub fn serve(&mut self, mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
        // Read bytes, not text: a line that is not UTF-8, as a host on a
        // Windows code page may send, gets an error like any line that is
        // not JSON, and the lines after it are still answered.
        let mut line = Vec::new();
        loop {
            line.clear();
            if input.read_until(b'\n', &mut line)? == 0 {
                return Ok(());
            }
            let reply = match std::str::from_utf8(&line) {
                Ok(text) if text.trim().is_empty() => continue,
                Ok(text) => match serde_json::from_str::<Json>(text.trim()) {
                    Ok(message) => self.answer(&message),
                    Err(error) => Some(failure(Json::Null, PARSE_ERROR, &format!("not JSON: {error}"))),
                },
                Err(_) => Some(failure(Json::Null, PARSE_ERROR, "not JSON: the line is not UTF-8")),
            };
            if let Some(reply) = reply {
                serde_json::to_writer(&mut output, &reply).map_err(io::Error::other)?;
                output.write_all(b"\n")?;
                output.flush()?;
            }
        }
    }

    /// The reply to one message, or `None` for a notification, which is
    /// never answered.
    pub fn answer(&mut self, message: &Json) -> Option<Json> {
        if message.is_array() {
            return Some(failure(
                Json::Null,
                INVALID_REQUEST,
                "send one message to a line, not a batch",
            ));
        }
        let id = message.get("id").cloned();
        let Some(method) = message.get("method").and_then(Json::as_str) else {
            return id.map(|id| failure(id, INVALID_REQUEST, "a request needs a method"));
        };
        let id = id?;
        let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
        let meta = params.get("_meta");
        let modern = meta.and_then(|meta| meta.get(VERSION_KEY)).and_then(Json::as_str);
        if let Some(client) = meta.and_then(|meta| meta.get(CLIENT_KEY)) {
            self.take_name(client);
        }
        match modern {
            Some(version) if !MODERN_VERSIONS.contains(&version) => Some(failure_with(
                id,
                UNSUPPORTED_VERSION,
                &format!("storypnt does not speak protocol version {version}"),
                json!({ "supported": MODERN_VERSIONS, "requested": version }),
            )),
            Some(_) => Some(self.modern(id, method, &params)),
            None => Some(self.legacy(id, method, &params)),
        }
    }

    /// The agent says who it is: its changes carry that name, marked as
    /// come over MCP. (AGENT-005, AGENT-022)
    fn take_name(&mut self, client: &Json) {
        if let Some(name) = client.get("name").and_then(Json::as_str)
            && let Held::Ready(agent) = &mut self.held
        {
            agent.call(&format!("mcp:{name}"));
        }
    }

    /// A request in the 2025 manner.
    fn legacy(&mut self, id: Json, method: &str, params: &Json) -> Json {
        match method {
            "initialize" => {
                if let Some(client) = params.get("clientInfo") {
                    self.take_name(client);
                }
                let asked = params.get("protocolVersion").and_then(Json::as_str);
                let version = asked
                    .filter(|asked| LEGACY_VERSIONS.contains(asked))
                    .unwrap_or(LEGACY_VERSIONS[0]);
                success(
                    id,
                    json!({
                        "protocolVersion": version,
                        "capabilities": capabilities(),
                        "serverInfo": server_info(),
                        "instructions": tools::instructions(&self.powers()),
                    }),
                )
            }
            "ping" => success(id, json!({})),
            _ => match self.common(method, params) {
                Ok(result) => success(id, result),
                Err((code, message)) => failure(id, code, &message),
            },
        }
    }

    /// A request in the 2026 manner: each result says it is complete and
    /// who answered, and the lists say how long they may be kept.
    fn modern(&mut self, id: Json, method: &str, params: &Json) -> Json {
        let result = match method {
            "server/discover" => Ok(json!({
                "supportedVersions": MODERN_VERSIONS,
                "capabilities": capabilities(),
                "instructions": tools::instructions(&self.powers()),
                "ttlMs": LIST_TTL_MS,
                "cacheScope": "public",
            })),
            _ => self.common(method, params),
        };
        match result {
            Ok(mut result) => {
                if let Some(fields) = result.as_object_mut() {
                    fields.insert("resultType".to_string(), json!("complete"));
                    fields.insert("_meta".to_string(), json!({ SERVER_KEY: server_info() }));
                    if method.ends_with("/list") {
                        fields.insert("ttlMs".to_string(), json!(LIST_TTL_MS));
                        fields.insert("cacheScope".to_string(), json!("public"));
                    }
                }
                success(id, result)
            }
            Err((code, message)) => failure(id, code, &message),
        }
    }

    /// What both revisions ask the same way.
    fn common(&mut self, method: &str, params: &Json) -> Result<Json, (i64, String)> {
        match method {
            "tools/list" => {
                no_cursor(params)?;
                Ok(json!({ "tools": tools::manifest() }))
            }
            "tools/call" => {
                let name = params
                    .get("name")
                    .and_then(Json::as_str)
                    .ok_or((INVALID_PARAMS, "say which tool: name".to_string()))?;
                let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                if !arguments.is_object() {
                    return Err((INVALID_PARAMS, "a tool's arguments are an object".to_string()));
                }
                let agent = match &mut self.held {
                    Held::Ready(agent) => agent,
                    Held::Waiting { sentence, .. } => {
                        if !tools::manifest().iter().any(|tool| tool["name"] == name) {
                            return Err((INVALID_PARAMS, no_tool(name)));
                        }
                        return Ok(tool_result(Err(sentence.clone())));
                    }
                };
                let outcome = tools::run(agent, name, &arguments).ok_or_else(|| (INVALID_PARAMS, no_tool(name)))?;
                Ok(tool_result(outcome.map(|answer| answer.json)))
            }
            "prompts/list" => {
                no_cursor(params)?;
                Ok(json!({ "prompts": prompts::manifest() }))
            }
            "prompts/get" => {
                let name = params
                    .get("name")
                    .and_then(Json::as_str)
                    .ok_or((INVALID_PARAMS, "say which prompt: name".to_string()))?;
                let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match &self.held {
                    Held::Ready(agent) => {
                        prompts::get(name, &arguments, agent.content()).map_err(|message| (INVALID_PARAMS, message))
                    }
                    Held::Waiting { sentence, .. } => Err((INVALID_PARAMS, sentence.clone())),
                }
            }
            _ => Err((NO_SUCH_METHOD, format!("storypnt does not answer {method}"))),
        }
    }
}

/// The lists fit on one page, so a cursor can only be one storypnt never
/// gave out.
fn no_cursor(params: &Json) -> Result<(), (i64, String)> {
    match params.get("cursor") {
        None | Some(Json::Null) => Ok(()),
        Some(_) => Err((INVALID_PARAMS, "that cursor is not one storypnt gave".to_string())),
    }
}

fn capabilities() -> Json {
    json!({ "tools": {}, "prompts": {} })
}

fn server_info() -> Json {
    json!({ "name": "storypnt", "version": env!("CARGO_PKG_VERSION") })
}

/// A tool's answer, its JSON on one line in a single text block, or what
/// went wrong, which the agent reads and can act on. (A failure here is
/// not a failure of the protocol.) (AGENT-016)
fn tool_result(outcome: Result<Json, String>) -> Json {
    let (text, failed) = match outcome {
        Ok(answer) => (answer.to_string(), false),
        Err(error) => (error, true),
    };
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": failed,
    })
}

fn success(id: Json, result: Json) -> Json {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn failure(id: Json, code: i64, message: &str) -> Json {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn failure_with(id: Json, code: i64, message: &str, data: Json) -> Json {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message, "data": data } })
}

/// The error for a tool there is none of, naming the new name of one that
/// was renamed. (Convention A7; CLI-013)
fn no_tool(name: &str) -> String {
    match tools::renamed(name) {
        Some(now) => format!("there is no tool `{name}`: it is now `{now}`"),
        None => format!("there is no tool `{name}`"),
    }
}

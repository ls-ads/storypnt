//! A stand-in for a model vendor: a small HTTP server on this machine that
//! answers each request with what a test scripts. The tests talk to this
//! and never to a vendor's own model (ENG-012).

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;

/// One request as the stand-in received it.
#[derive(Clone, Debug)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).expect("the request's body is JSON")
    }
}

/// What the stand-in sends back to one request.
#[derive(Clone, Debug)]
pub enum Reply {
    /// A stream of server-sent events, sent piece by piece.
    Stream(Vec<Piece>),
    /// A whole reply with this status and body.
    Whole(u16, String),
}

/// A piece of a streamed reply.
#[derive(Clone, Debug)]
pub enum Piece {
    /// Bytes sent at once, as one chunk.
    Send(String),
    /// A pause before the next piece.
    Pause(Duration),
    /// Send nothing more and keep the connection open, as a model still
    /// thinking does, until the client lets go.
    Silent,
}

pub struct Standin {
    pub url: String,
    seen: Arc<Mutex<Vec<Seen>>>,
    /// When the stand-in saw the client close a connection it was holding
    /// open in silence.
    let_go: Arc<Mutex<Vec<Instant>>>,
}

impl Standin {
    /// Start serving: the replies in turn, one to each request, the last
    /// one again for any request after.
    pub fn start(replies: Vec<Reply>) -> Standin {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port on this machine");
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let let_go = Arc::new(Mutex::new(Vec::new()));
        let (seen_by_server, let_go_by_server) = (seen.clone(), let_go.clone());
        thread::spawn(move || {
            for (n, connection) in listener.incoming().enumerate() {
                let Ok(connection) = connection else { continue };
                let reply = replies.get(n).or(replies.last()).cloned();
                let (seen, let_go) = (seen_by_server.clone(), let_go_by_server.clone());
                thread::spawn(move || serve(connection, reply, &seen, &let_go));
            }
        });
        Standin { url, seen, let_go }
    }

    /// Start serving by path, as a vendor's service of several endpoints
    /// does, such as a batch service: each request gets the reply of the
    /// first route its method and path begin with, and 404 if none does.
    /// The routes can be changed while it serves.
    pub fn routed(given: Vec<(&str, Reply)>) -> (Standin, Routes) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port on this machine");
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let let_go = Arc::new(Mutex::new(Vec::new()));
        let routes = Routes(Arc::new(Mutex::new(Vec::new())));
        routes.set(routes_of(url.clone(), given));
        let (seen_by_server, let_go_by_server, routes_by_server) = (seen.clone(), let_go.clone(), routes.clone());
        thread::spawn(move || {
            for connection in listener.incoming() {
                let Ok(connection) = connection else { continue };
                let (seen, let_go, routes) = (
                    seen_by_server.clone(),
                    let_go_by_server.clone(),
                    routes_by_server.clone(),
                );
                thread::spawn(move || {
                    let Some(request) = read_request(&connection) else {
                        return;
                    };
                    let asked = format!("{} {}", request.method, request.path);
                    let reply = routes
                        .0
                        .lock()
                        .unwrap()
                        .iter()
                        .find(|(route, _)| asked.starts_with(route.as_str()))
                        .map(|(_, reply)| reply.clone())
                        .unwrap_or_else(|| Reply::Whole(404, r#"{"error":{"message":"no such route"}}"#.to_string()));
                    answer_with(&connection, request, Some(reply), &seen, &let_go);
                });
            }
        });
        (Standin { url, seen, let_go }, routes)
    }

    pub fn requests(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    /// Wait up to `limit` for the client to let go of a silent connection,
    /// and say when it did.
    pub fn let_go_within(&self, limit: Duration) -> Option<Instant> {
        let started = Instant::now();
        while started.elapsed() < limit {
            if let Some(at) = self.let_go.lock().unwrap().first() {
                return Some(*at);
            }
            thread::sleep(Duration::from_millis(5));
        }
        None
    }
}

/// The routes of a stand-in that serves by path: `METHOD /path` and the
/// reply to it.
#[derive(Clone)]
pub struct Routes(Arc<Mutex<Vec<(String, Reply)>>>);

impl Routes {
    pub fn set(&self, routes: Vec<(String, Reply)>) {
        *self.0.lock().unwrap() = routes;
    }
}

/// Routes as given: `{url}` in a reply stands for the stand-in's address,
/// for a vendor that names where to read what it made.
fn routes_of(url: String, routes: Vec<(&str, Reply)>) -> Vec<(String, Reply)> {
    routes
        .into_iter()
        .map(|(route, reply)| {
            let reply = match reply {
                Reply::Whole(status, body) => Reply::Whole(status, body.replace("{url}", &url)),
                other => other,
            };
            (route.to_string(), reply)
        })
        .collect()
}

impl Standin {
    /// New routes for a stand-in that serves by path.
    pub fn reroute(&self, routes: &Routes, new: Vec<(&str, Reply)>) {
        routes.set(routes_of(self.url.clone(), new));
    }
}

fn serve(connection: TcpStream, reply: Option<Reply>, seen: &Mutex<Vec<Seen>>, let_go: &Mutex<Vec<Instant>>) {
    let Some(request) = read_request(&connection) else {
        return;
    };
    answer_with(&connection, request, reply, seen, let_go);
}

fn answer_with(
    connection: &TcpStream,
    mut request: Seen,
    reply: Option<Reply>,
    seen: &Mutex<Vec<Seen>>,
    let_go: &Mutex<Vec<Instant>>,
) {
    let connection = connection.try_clone().expect("the connection can be cloned");
    let mut out = connection.try_clone().expect("the connection can be written to");
    // Asked to be a proxy: open the tunnel, and answer the request that
    // comes through it as any other. Both are kept, the tunnel's first.
    if request.method == "CONNECT" {
        seen.lock().unwrap().push(request);
        if out.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").is_err() {
            return;
        }
        let Some(through) = read_request(&connection) else {
            return;
        };
        request = through;
    }
    seen.lock().unwrap().push(request);
    match reply {
        None => {}
        Some(Reply::Whole(status, body)) => {
            let head = format!(
                "HTTP/1.1 {status} Stand-in\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = out
                .write_all(head.as_bytes())
                .and_then(|()| out.write_all(body.as_bytes()));
        }
        Some(Reply::Stream(pieces)) => {
            let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n";
            if out.write_all(head.as_bytes()).is_err() {
                return;
            }
            for piece in pieces {
                match piece {
                    Piece::Send(text) => {
                        let chunk = format!("{:x}\r\n{text}\r\n", text.len());
                        if out.write_all(chunk.as_bytes()).and_then(|()| out.flush()).is_err() {
                            return;
                        }
                    }
                    Piece::Pause(pause) => thread::sleep(pause),
                    Piece::Silent => {
                        wait_for_close(&connection, let_go);
                        return;
                    }
                }
            }
            let _ = out.write_all(b"0\r\n\r\n");
        }
    }
}

/// Hold a connection open, sending nothing, until the client closes it.
fn wait_for_close(connection: &TcpStream, let_go: &Mutex<Vec<Instant>>) {
    let mut connection = connection;
    let _ = connection.set_read_timeout(Some(Duration::from_millis(10)));
    let started = Instant::now();
    let mut buffer = [0u8; 256];
    while started.elapsed() < Duration::from_secs(20) {
        match connection.read(&mut buffer) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => break,
        }
    }
    let_go.lock().unwrap().push(Instant::now());
}

fn read_request(connection: &TcpStream) -> Option<Seen> {
    let mut reader = BufReader::new(connection);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut words = line.split_whitespace();
    let method = words.next()?.to_string();
    let path = words.next()?.to_string();
    let mut headers = Vec::new();
    loop {
        line.clear();
        reader.read_line(&mut line).ok()?;
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_lowercase(), value.trim().to_string()));
        }
    }
    let length: usize = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).ok()?;
    Some(Seen {
        method,
        path,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

/// An event as a vendor sends it, with its name.
pub fn event(name: &str, data: &str) -> Piece {
    Piece::Send(format!("event: {name}\ndata: {data}\n\n"))
}

/// An event with data only, as Chat Completions and Gemini send them.
pub fn data(data: &str) -> Piece {
    Piece::Send(format!("data: {data}\n\n"))
}

/// An answer in the Chat Completions format: `pieces` of text, then how it
/// ended (`stop`, `length` or `content_filter`) and the tokens it used.
pub fn answer(pieces: &[&str], finish: &str) -> Reply {
    let mut events = Vec::new();
    for piece in pieces {
        let chunk = json!({"id": "c1", "choices": [{"index": 0, "delta": {"content": piece}, "finish_reason": null}]});
        events.push(data(&chunk.to_string()));
    }
    let chunk = json!({"id": "c1", "choices": [{"index": 0, "delta": {}, "finish_reason": finish}]});
    events.push(data(&chunk.to_string()));
    events.push(data(
        r#"{"id":"c1","choices":[],"usage":{"prompt_tokens":1200,"completion_tokens":300}}"#,
    ));
    events.push(data("[DONE]"));
    Reply::Stream(events)
}

/// An answer in the Chat Completions format that asks for `tool` with
/// `arguments`, as a model in a talk does.
pub fn asks_for(tool: &str, arguments: serde_json::Value) -> Reply {
    let chunk = |delta: serde_json::Value, finish: Option<&str>| {
        data(&json!({"id": "c1", "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]}).to_string())
    };
    let call = json!({"index": 0, "id": format!("call_{tool}"), "type": "function",
        "function": {"name": tool, "arguments": arguments.to_string()}});
    Reply::Stream(vec![
        chunk(json!({"role": "assistant", "content": ""}), None),
        chunk(json!({"tool_calls": [call]}), None),
        chunk(json!({}), Some("tool_calls")),
        data(r#"{"id":"c1","choices":[],"usage":{"prompt_tokens":1200,"completion_tokens":300}}"#),
        data("[DONE]"),
    ])
}

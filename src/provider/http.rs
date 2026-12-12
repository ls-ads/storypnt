//! The connection to a vendor: HTTPS, an answer read as server-sent events,
//! and the vendor's errors put plainly.
//!
//! Certificates are checked against the operating system's own trust store
//! on every platform (DIST-003), and the usual proxy variables are honoured
//! (DIST-005): ureq reads them itself, for every model but one on this
//! machine, which no proxy is asked to carry. It takes the first of
//! `ALL_PROXY`, `HTTPS_PROXY` and `HTTP_PROXY` that is set, in upper or
//! lower case, for every call, https or not, and `NO_PROXY` for the hosts
//! to reach directly.
//!
//! No redirect is followed. A vendor's address that sends the call on
//! elsewhere is reported, so neither the brief nor the key goes to a host
//! the author did not name. (SAFE-006, SAFE-007)

use std::io::Read;
use std::sync::Once;
use std::time::Duration;

use serde_json::Value as Json;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{Agent, BodyReader};

use super::{Model, Request, Sse, address};

/// How long finding the vendor and connecting to it may take.
const CONNECT: Duration = Duration::from_secs(30);

/// The most of an error reply kept for its message.
const ERROR_TEXT: usize = 300;

/// An agent for one call: its own, so that shutting it down stops that
/// call and no other (D-026). `local` is a model on this machine, whose
/// calls go straight to it: a proxy would carry text the plan said stays
/// here. (SAFE-003)
pub(super) fn agent(wait: Duration, local: bool) -> Agent {
    agent_trusting(wait, local, RootCerts::PlatformVerifier)
}

/// The agent, trusting `roots`: the system's own store, always, but for a
/// test, which passes a root of its own to show that a certificate it
/// signed is taken through the same set-up. (DIST-003)
fn agent_trusting(wait: Duration, local: bool, roots: RootCerts) -> Agent {
    use_ring();
    let tls = TlsConfig::builder().root_certs(roots).build();
    let builder = Agent::config_builder();
    let builder = if local { builder.proxy(None) } else { builder };
    builder
        .tls_config(tls)
        // A vendor's error is a reply to read, not a failure to connect.
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_connect(Some(CONNECT))
        .timeout_per_read(Some(wait))
        .user_agent(concat!("storypnt/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// rustls needs to be told which cryptography to use before its first
/// connection, since ureq is built without its own choice (its features in
/// Cargo.toml). Done once, for the whole program.
///
/// rustls 0.23.48 deprecates `ring`, its other backend being the one with
/// post-quantum key exchange. `ring` stays, as in gridpnt: it builds with
/// no C toolchain beyond the usual and makes a smaller program. The move
/// comes when rustls drops it.
#[allow(deprecated)]
fn use_ring() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // Err only if a provider is in place already, which is as good.
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// A call that could not begin.
pub(super) struct Unopened {
    pub message: String,
    /// Whether the request may have reached the vendor (D-026).
    pub before_answer: bool,
}

/// Send `request` and, if the vendor accepts it, give back its answer as a
/// stream of events.
pub(super) fn open(agent: &Agent, request: &Request, model: &Model) -> Result<Stream, Unopened> {
    let body = request.body.as_ref().map(Json::to_string).unwrap_or_default();
    let mut builder = agent.post(&request.url).content_type("application/json");
    for (name, value) in &request.headers {
        builder = builder.header(*name, value);
    }
    let response = builder.send(body.as_str()).map_err(|error| Unopened {
        message: unreachable(&error, model),
        before_answer: may_have_arrived(&error),
    })?;
    let status = response.status().as_u16();
    if (300..400).contains(&status) {
        return Err(Unopened {
            message: moved(&response, model),
            before_answer: false,
        });
    }
    if status >= 400 {
        let text = response.into_body().read_to_string().unwrap_or_default();
        return Err(Unopened {
            message: refused(status, &text, model),
            before_answer: false,
        });
    }
    Ok(Stream {
        body: response.into_body().into_reader(),
        pending: Vec::new(),
    })
}

/// Ask the vendor something that needs no stream, and read the JSON reply.
pub(super) fn fetch(agent: &Agent, request: &Request, model: &Model) -> Result<Json, String> {
    let mut builder = agent.get(&request.url);
    for (name, value) in &request.headers {
        builder = builder.header(*name, value);
    }
    let response = builder.call().map_err(|error| unreachable(&error, model))?;
    let status = response.status().as_u16();
    if (300..400).contains(&status) {
        return Err(moved(&response, model));
    }
    let text = response
        .into_body()
        .read_to_string()
        .map_err(|error| format!("cannot read what {} sent: {error}", model.vendor))?;
    if status >= 400 {
        return Err(refused(status, &text, model));
    }
    serde_json::from_str(&text).map_err(|_| format!("{} sent something that is not JSON", model.vendor))
}

/// The most a whole reply may hold: a batch's results, every scene of it.
const MOST_REPLY: u64 = 256 * 1024 * 1024;

/// Send one request that is not a stream (a batch's, MODEL-011) and give
/// back the reply's text: a GET when `body` is `None`, else a POST of the
/// bytes as the content type given.
pub(super) fn send(
    agent: &Agent,
    url: &str,
    headers: &[(&'static str, String)],
    body: Option<(&str, Vec<u8>)>,
    model: &Model,
) -> Result<String, String> {
    let response = match body {
        None => {
            let mut builder = agent.get(url);
            for (name, value) in headers {
                builder = builder.header(*name, value);
            }
            builder.call()
        }
        Some((content_type, bytes)) => {
            let mut builder = agent.post(url).content_type(content_type);
            for (name, value) in headers {
                builder = builder.header(*name, value);
            }
            builder.send(&bytes[..])
        }
    }
    .map_err(|error| unreachable(&error, model))?;
    let status = response.status().as_u16();
    if (300..400).contains(&status) {
        return Err(moved(&response, model));
    }
    let text = response
        .into_body()
        .with_config()
        .limit(MOST_REPLY)
        .read_to_string()
        .map_err(|error| format!("cannot read what {} sent: {error}", model.vendor))?;
    if status >= 400 {
        return Err(refused(status, &text, model));
    }
    Ok(text)
}

/// What one read of the stream brought.
pub(super) enum Next {
    /// A whole event.
    Event(Sse),
    /// Something arrived that is not an event: a comment sent to keep the
    /// connection open.
    Alive,
    /// The read waited its whole time and nothing came. Not an end: the
    /// next read carries on from where this one was (D-026).
    Waited,
    /// The answer is over and the vendor has closed it.
    End,
    /// The connection failed.
    Failed(String),
}

/// An answer, read event by event. Bytes of an event not yet whole are
/// kept across reads, so a read that runs out of time loses nothing.
pub(super) struct Stream {
    body: BodyReader<'static>,
    pending: Vec<u8>,
}

impl Stream {
    pub fn next(&mut self) -> Next {
        loop {
            if let Some(end) = self.pending.windows(2).position(|pair| pair == b"\n\n") {
                let block: Vec<u8> = self.pending.drain(..end + 2).collect();
                return match parse(&String::from_utf8_lossy(&block[..end])) {
                    Some(event) => Next::Event(event),
                    None => Next::Alive,
                };
            }
            let mut buffer = [0u8; 8192];
            match self.body.read(&mut buffer) {
                Ok(0) => {
                    // An event the vendor did not end with a blank line.
                    let rest: Vec<u8> = std::mem::take(&mut self.pending);
                    return match parse(&String::from_utf8_lossy(&rest)) {
                        Some(event) => Next::Event(event),
                        None => Next::End,
                    };
                }
                // Line ends may be CR LF; events are told apart by LF alone.
                Ok(n) => self.pending.extend(buffer[..n].iter().filter(|byte| **byte != b'\r')),
                Err(error) if ran_out_of_time(&error) => return Next::Waited,
                Err(error) => return Next::Failed(format!("the connection failed while the answer arrived: {error}")),
            }
        }
    }
}

/// One event's lines: `event:` names it, each `data:` adds a line, and a
/// line starting with a colon is a comment. `None` when it holds neither.
fn parse(block: &str) -> Option<Sse> {
    let mut event = None;
    let mut data: Vec<&str> = Vec::new();
    for line in block.lines() {
        if let Some(name) = line.strip_prefix("event:") {
            event = Some(name.trim().to_string());
        } else if let Some(text) = line.strip_prefix("data:") {
            data.push(text.strip_prefix(' ').unwrap_or(text));
        }
    }
    if event.is_none() && data.is_empty() {
        return None;
    }
    Some(Sse {
        event,
        data: data.join("\n"),
    })
}

/// Whether a failed read only ran out of time. The body is read through
/// `io::Read`, so ureq's own error comes wrapped in an `io::Error`.
fn ran_out_of_time(error: &std::io::Error) -> bool {
    let timed_out = |inner: &ureq::Error| matches!(inner, ureq::Error::Timeout(_));
    let wrapped = error
        .get_ref()
        .and_then(|wrapped| wrapped.downcast_ref::<ureq::Error>());
    wrapped.is_some_and(timed_out) || error.kind() == std::io::ErrorKind::TimedOut
}

/// Whether a request that failed may still have reached the vendor.
fn may_have_arrived(error: &ureq::Error) -> bool {
    !(matches!(error, ureq::Error::HostNotFound | ureq::Error::ConnectionFailed)
        || refused_connection(error)
        || secure_connection_failed(error))
}

/// Whether the secure connection could not be made, as when a certificate
/// is refused. ureq gives most such failures as an I/O error with rustls's
/// own error inside, not as its `Tls` error, so both are looked for.
fn secure_connection_failed(error: &ureq::Error) -> bool {
    match error {
        ureq::Error::Tls(_) => true,
        ureq::Error::Io(io) => io.get_ref().is_some_and(|inner| inner.is::<rustls::Error>()),
        _ => false,
    }
}

/// Whether nothing was listening where the vendor should be.
fn refused_connection(error: &ureq::Error) -> bool {
    matches!(error, ureq::Error::Io(io) if io.kind() == std::io::ErrorKind::ConnectionRefused)
}

/// A connection that failed, in plain words.
fn unreachable(error: &ureq::Error, model: &Model) -> String {
    match error {
        ureq::Error::HostNotFound => format!(
            "cannot find {}: check its address in providers.ini, and the network",
            host(&model.url)
        ),
        ureq::Error::ConnectionFailed => format!("cannot connect to {}: is it running?", host(&model.url)),
        _ if refused_connection(error) => format!("cannot connect to {}: is it running?", host(&model.url)),
        ureq::Error::Timeout(_) => format!("{} did not answer in time", model.vendor),
        _ if secure_connection_failed(error) => {
            format!("the secure connection to {} failed: {error}", host(&model.url))
        }
        _ => format!("cannot reach {}: {error}", host(&model.url)),
    }
}

/// A reply that sends the call on to another address, which storypnt does
/// not follow.
fn moved(response: &ureq::http::Response<ureq::Body>, model: &Model) -> String {
    let to = response
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .map(address::shown);
    match to {
        Some(to) => format!(
            "{} sends the call on to {to}; storypnt follows no redirect, so nothing went there: if that is where the model is, set its url to it",
            address::host(&model.url)
        ),
        None => format!(
            "{} sends the call on elsewhere; storypnt follows no redirect",
            address::host(&model.url)
        ),
    }
}

/// A vendor's refusal of the request itself, in plain words.
fn refused(status: u16, text: &str, model: &Model) -> String {
    let said = said(text);
    let vendor = &model.vendor;
    let what = match status {
        400 => format!("{vendor} turned the request down"),
        401 => format!("{vendor} did not accept the key{}", model.key.described()),
        402 => format!("{vendor} asks for payment before it will answer"),
        403 => format!("the key may not use {}", model.id),
        404 => format!(
            "{vendor} has no model \"{}\", or nothing answers at {}",
            model.id,
            address::shown(&model.url)
        ),
        408 | 504 => format!("{vendor} took too long"),
        413 => format!("the brief is too long for {vendor}"),
        429 => format!("{vendor}'s rate limit was reached; wait, then try again"),
        500..=599 => format!("{vendor} had a problem (status {status}); try again later"),
        _ => format!("{vendor} answered with status {status}"),
    };
    match said {
        Some(said) => format!("{what}: {said}"),
        None => what,
    }
}

/// The message in a vendor's error reply: `error.message` in the JSON of
/// all four, else the start of whatever it sent.
pub(super) fn said(text: &str) -> Option<String> {
    let message = match serde_json::from_str::<Json>(text) {
        Ok(json) => {
            let error = json.get("error").unwrap_or(&json);
            error
                .get("message")
                .and_then(Json::as_str)
                .or_else(|| error.as_str())
                .map(str::to_string)
        }
        Err(_) => Some(text.chars().take(ERROR_TEXT).collect()),
    };
    message
        .map(|message| message.trim().to_string())
        .filter(|message| !message.is_empty())
}

/// The host a URL names, to say where a connection failed.
fn host(url: &str) -> &str {
    address::host(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_is_its_name_and_its_data_lines() {
        assert_eq!(
            parse("event: message_start\ndata: {\"a\":1}"),
            Some(Sse {
                event: Some("message_start".to_string()),
                data: "{\"a\":1}".to_string()
            })
        );
        assert_eq!(
            parse("data: one\ndata: two"),
            Some(Sse {
                event: None,
                data: "one\ntwo".to_string()
            })
        );
        assert_eq!(parse(": keep the line open"), None);
    }

    #[test]
    fn a_vendors_error_message_is_found_in_any_of_their_shapes() {
        assert_eq!(
            said(r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#).as_deref(),
            Some("Overloaded")
        );
        assert_eq!(
            said(r#"{"error":{"code":429,"message":"Quota exceeded","status":"RESOURCE_EXHAUSTED"}}"#).as_deref(),
            Some("Quota exceeded")
        );
        assert_eq!(
            said(r#"{"error":"model not found"}"#).as_deref(),
            Some("model not found")
        );
        assert_eq!(said("Bad Gateway").as_deref(), Some("Bad Gateway"));
        assert_eq!(said("").as_deref(), None);
    }

    /// A server on this machine presenting the certificate `name`-cert.pem
    /// from tests/fixtures, for the first connection made to it. Each
    /// certificate names localhost and 127.0.0.1 and is valid for a hundred
    /// years, so what decides whether it is taken is who issued it.
    fn tls_server(name: &str) -> u16 {
        use rustls::pki_types::pem::PemObject;
        use rustls::pki_types::{CertificateDer, PrivateKeyDer};
        use_ring();
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let certs = CertificateDer::pem_file_iter(fixtures.join(format!("{name}-cert.pem")))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let key = PrivateKeyDer::from_pem_file(fixtures.join(format!("{name}-key.pem"))).unwrap();
        let config = std::sync::Arc::new(
            rustls::ServerConfig::builder()
                .with_no_client_auth()
                .with_single_cert(certs, key)
                .unwrap(),
        );
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                let mut tls = rustls::ServerConnection::new(config).unwrap();
                // Through the handshake, then a plain answer to the request,
                // unless the client gives up on the certificate first.
                while tls.complete_io(&mut socket).is_ok() && tls.is_handshaking() {}
                if !tls.is_handshaking() {
                    let mut stream = rustls::Stream::new(&mut tls, &mut socket);
                    let mut asked = [0u8; 4096];
                    let _ = std::io::Read::read(&mut stream, &mut asked);
                    let _ =
                        std::io::Write::write_all(&mut stream, b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
                    let _ = std::io::Write::flush(&mut stream);
                    tls.send_close_notify();
                    let _ = tls.complete_io(&mut socket);
                }
            }
        });
        port
    }

    /// The trust store is the system's, not "anything goes": a certificate
    /// that is well formed and names the right host is refused when nothing
    /// the system trusts issued it, and the call is known not to have
    /// reached the vendor. That the system's own store is the one consulted
    /// needs a real vendor, which no test calls. (DIST-003)
    #[test]
    fn a_certificate_nothing_trusted_issued_is_refused() {
        let port = tls_server("untrusted");
        let url = format!("https://localhost:{port}/v1/messages");
        let error = agent(Duration::from_secs(10), true)
            .get(&url)
            .call()
            .expect_err("an untrusted certificate was accepted");
        let said = error.to_string().to_lowercase();
        assert!(said.contains("certificate"), "not a certificate error: {said}");
        assert!(
            !may_have_arrived(&error),
            "a refused certificate counted as sent: {error:?}"
        );
        let model = Model {
            name: "impostor".to_string(),
            wire: super::super::Wire::Compatible,
            id: "any".to_string(),
            url,
            command: String::new(),
            vendor: "Someone".to_string(),
            key: super::super::KeySource::None,
            prices: None,
            context: None,
            max_output: None,
            tools: None,
            said: Default::default(),
        };
        let told = unreachable(&error, &model);
        assert!(
            told.starts_with("the secure connection to localhost:") && told.contains("certificate"),
            "the author is told: {told}"
        );
    }

    /// The other side of the test above: through the same set-up, a
    /// certificate is taken when the roots trusted include its issuer. So
    /// the refusal there is the issuer, not a server this test cannot
    /// reach. In the program the roots are always the system's. (DIST-003)
    #[test]
    fn a_certificate_a_trusted_root_issued_is_taken() {
        use rustls::pki_types::CertificateDer;
        use rustls::pki_types::pem::PemObject;
        let port = tls_server("signed");
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let root = CertificateDer::from_pem_file(fixtures.join("test-root.pem")).unwrap();
        let roots = RootCerts::new_with_certs(&[ureq::tls::Certificate::from_der(&root).to_owned()]);
        let answer = agent_trusting(Duration::from_secs(10), true, roots)
            .get(&format!("https://localhost:{port}/v1/models"))
            .call()
            .expect("a certificate from the trusted root was refused");
        assert_eq!(answer.status(), 204);
    }
}

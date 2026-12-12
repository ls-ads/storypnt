//! The conformance suite every wire format passes (MODEL-003), against a
//! stand-in vendor on this machine (ENG-012).
//!
//! Each case runs for all four formats: text handed over as it arrives,
//! tokens counted, an answer cut off, refused or failed told apart from a
//! finished one (MODEL-007), the request shaped as the vendor wants it with
//! the stable part first and marked for its cache (MODEL-008), the vendor's
//! own refusals said plainly, nothing sent twice, and a stop that closes
//! the connection within a second (SAFE-005).

mod standin;

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;
use standin::{Piece, Reply, Standin, data, event};
use storypnt::provider::{
    self, Ask, Ending, Key, KeySource, Model, Said, Stop, Talk, Tool, ToolCall, ToolResult, Usage, Wire,
};

/// How long one read waits in these tests: short, so a stopped call that
/// the stand-in ignores still ends quickly.
const WAIT: Duration = Duration::from_millis(300);

/// How long a call that should be answered waits: long, because a stand-in
/// on a machine running the whole suite at once can be slower than `WAIT`
/// to answer, and a test that only wants the answer should not fail on it.
const PATIENT: Duration = Duration::from_secs(10);

/// How a scripted answer ends.
#[derive(Clone, Copy)]
enum End {
    Finished,
    CutOff,
    Refused,
    Error,
    /// The connection closes with no word on how the answer ended.
    Dropped,
}

/// The tokens every scripted answer reports: 1,200 in, 1,000 of them from
/// the cache, and 300 out.
const USED: Usage = Usage {
    input: 1_200,
    output: 300,
    cache_read: 1_000,
    cache_write: 0,
};

fn model(wire: Wire, standin: &Standin) -> Model {
    let url = match wire {
        Wire::OpenAi | Wire::Compatible => format!("{}/v1", standin.url),
        Wire::Anthropic | Wire::Gemini => standin.url.clone(),
        // Not a wire format: tests/programs.rs has its own stand-in.
        Wire::Agent => String::new(),
    };
    Model {
        name: "test".to_string(),
        wire,
        id: "model-7".to_string(),
        url,
        command: String::new(),
        vendor: wire.vendor().to_string(),
        key: KeySource::None,
        prices: None,
        context: None,
        max_output: None,
        tools: None,
        said: Default::default(),
    }
}

fn ask() -> Ask {
    Ask {
        stable: "# HOW TO WRITE IT\nWrite the prose of one scene.\n".to_string(),
        varying: "# THIS SCENE\ntitle: The Ferry\n".to_string(),
        max_output: 4_000,
    }
}

/// The events of an answer that writes `pieces` and ends as `end`, in the
/// format `wire` speaks.
fn answer(wire: Wire, pieces: &[&str], end: End) -> Vec<Piece> {
    match wire {
        Wire::Anthropic => anthropic(pieces, end),
        Wire::OpenAi => responses(pieces, end),
        Wire::Compatible => chat(pieces, end),
        Wire::Gemini => gemini(pieces, end),
        Wire::Agent => unreachable!("an agent program is not a wire format"),
    }
}

fn anthropic(pieces: &[&str], end: End) -> Vec<Piece> {
    let mut events = vec![
        event(
            "message_start",
            r#"{"type":"message_start","message":{"id":"msg_1","type":"message","role":"assistant","model":"model-7","content":[],"stop_reason":null,"usage":{"input_tokens":200,"cache_creation_input_tokens":0,"cache_read_input_tokens":1000,"output_tokens":1}}}"#,
        ),
        // Thinking comes first and is not text.
        event(
            "content_block_start",
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}"#,
        ),
        event(
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"The ferry first."}}"#,
        ),
        event("content_block_stop", r#"{"type":"content_block_stop","index":0}"#),
        event(
            "content_block_start",
            r#"{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}"#,
        ),
        event("ping", r#"{"type":"ping"}"#),
    ];
    for piece in pieces {
        let delta = json!({"type": "content_block_delta", "index": 1, "delta": {"type": "text_delta", "text": piece}});
        events.push(event("content_block_delta", &delta.to_string()));
    }
    let stop_reason = match end {
        End::Finished => "end_turn",
        End::CutOff => "max_tokens",
        End::Refused => "refusal",
        End::Error => {
            events.push(event(
                "error",
                r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
            ));
            return events;
        }
        End::Dropped => return events,
    };
    events.push(event(
        "content_block_stop",
        r#"{"type":"content_block_stop","index":1}"#,
    ));
    let delta =
        json!({"type": "message_delta", "delta": {"stop_reason": stop_reason}, "usage": {"output_tokens": 300}});
    events.push(event("message_delta", &delta.to_string()));
    events.push(event("message_stop", r#"{"type":"message_stop"}"#));
    events
}

fn responses(pieces: &[&str], end: End) -> Vec<Piece> {
    let mut events = vec![event(
        "response.created",
        r#"{"type":"response.created","response":{"id":"resp_1","status":"in_progress"}}"#,
    )];
    for piece in pieces {
        let delta = json!({"type": "response.output_text.delta", "delta": piece});
        events.push(event("response.output_text.delta", &delta.to_string()));
    }
    let usage = json!({"input_tokens": 1200, "input_tokens_details": {"cached_tokens": 1000}, "output_tokens": 300});
    match end {
        End::Finished => {
            let done = json!({"type": "response.completed", "response": {"status": "completed", "usage": usage}});
            events.push(event("response.completed", &done.to_string()));
        }
        End::CutOff => {
            let done = json!({"type": "response.incomplete", "response": {"status": "incomplete", "incomplete_details": {"reason": "max_output_tokens"}, "usage": usage}});
            events.push(event("response.incomplete", &done.to_string()));
        }
        End::Refused => {
            events.push(event(
                "response.refusal.delta",
                r#"{"type":"response.refusal.delta","delta":"I can't write that scene."}"#,
            ));
            let done = json!({"type": "response.completed", "response": {"status": "completed", "usage": usage}});
            events.push(event("response.completed", &done.to_string()));
        }
        End::Error => events.push(event(
            "error",
            r#"{"type":"error","code":"server_error","message":"The server had an error"}"#,
        )),
        End::Dropped => {}
    }
    events
}

fn chat(pieces: &[&str], end: End) -> Vec<Piece> {
    let mut events = vec![data(
        r#"{"id":"c1","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"role":"assistant","content":""},"finish_reason":null}]}"#,
    )];
    for piece in pieces {
        let chunk = json!({"id": "c1", "choices": [{"index": 0, "delta": {"content": piece}, "finish_reason": null}]});
        events.push(data(&chunk.to_string()));
    }
    let finish = match end {
        End::Finished => "stop",
        End::CutOff => "length",
        End::Refused => "content_filter",
        End::Error => {
            events.push(data(r#"{"error":{"message":"Upstream error","code":502}}"#));
            return events;
        }
        End::Dropped => return events,
    };
    let chunk = json!({"id": "c1", "choices": [{"index": 0, "delta": {}, "finish_reason": finish}]});
    events.push(data(&chunk.to_string()));
    events.push(data(
        r#"{"id":"c1","choices":[],"usage":{"prompt_tokens":1200,"completion_tokens":300,"prompt_tokens_details":{"cached_tokens":1000}}}"#,
    ));
    events.push(data("[DONE]"));
    events
}

fn gemini(pieces: &[&str], end: End) -> Vec<Piece> {
    let mut events = vec![data(
        r#"{"candidates":[{"content":{"parts":[{"text":"The ferry first.","thought":true}],"role":"model"}}]}"#,
    )];
    for piece in pieces {
        let chunk = json!({"candidates": [{"content": {"parts": [{"text": piece}], "role": "model"}}]});
        events.push(data(&chunk.to_string()));
    }
    let reason = match end {
        End::Finished => "STOP",
        End::CutOff => "MAX_TOKENS",
        End::Refused => "SAFETY",
        End::Error => {
            events.push(data(
                r#"{"error":{"code":500,"message":"Internal error","status":"INTERNAL"}}"#,
            ));
            return events;
        }
        End::Dropped => return events,
    };
    let last = json!({
        "candidates": [{"content": {"parts": [{"text": ""}], "role": "model"}, "finishReason": reason}],
        "usageMetadata": {"promptTokenCount": 1200, "candidatesTokenCount": 250, "thoughtsTokenCount": 50, "cachedContentTokenCount": 1000},
    });
    events.push(data(&last.to_string()));
    events
}

/// Call `model` and collect each piece of text as it was handed over.
fn call(model: &Model, key: Option<&Key>, stop: &Stop) -> (provider::Answer, Vec<String>) {
    let mut handed = Vec::new();
    let answer = provider::call(model, key, &ask(), stop, PATIENT, &mut |text, _| {
        handed.push(text.to_string())
    });
    (answer, handed)
}

const PIECES: [&str; 3] = ["The ferry ", "left at ", "dawn."];

#[test]
fn each_vendor_hands_over_the_text_as_it_arrives_and_counts_the_tokens() {
    for wire in Wire::ALL {
        let standin = Standin::start(vec![Reply::Stream(answer(wire, &PIECES, End::Finished))]);
        let (answer, handed) = call(&model(wire, &standin), None, &Stop::new());
        assert_eq!(answer.ending, Ending::Finished, "{wire:?}");
        assert_eq!(answer.text, "The ferry left at dawn.", "{wire:?}");
        assert_eq!(handed, PIECES, "{wire:?}: each piece as it came");
        assert_eq!(answer.usage, USED, "{wire:?}");
    }
}

#[test]
fn a_draft_cut_off_refused_or_failed_is_told_from_a_finished_one() {
    for wire in Wire::ALL {
        for end in [End::CutOff, End::Refused, End::Error, End::Dropped] {
            let standin = Standin::start(vec![Reply::Stream(answer(wire, &PIECES, end))]);
            let (answer, _) = call(&model(wire, &standin), None, &Stop::new());
            match (end, &answer.ending) {
                (End::CutOff, Ending::CutOff) | (End::Refused, Ending::Refused(_)) => {}
                (End::Error, Ending::Failed(failure)) => {
                    assert!(!failure.before_answer, "{wire:?}: the answer had begun");
                    assert!(
                        failure.message.contains("stopped the answer"),
                        "{wire:?}: {}",
                        failure.message
                    );
                }
                (End::Dropped, Ending::Failed(failure)) => {
                    assert_eq!(
                        failure.message, "the connection closed before the answer ended",
                        "{wire:?}"
                    );
                }
                (_, other) => panic!("{wire:?}: ended as {other:?}"),
            }
        }
    }
}

#[test]
fn a_refusal_says_what_the_vendor_said() {
    let standin = Standin::start(vec![Reply::Stream(answer(Wire::OpenAi, &[], End::Refused))]);
    let (answer, _) = call(&model(Wire::OpenAi, &standin), None, &Stop::new());
    assert_eq!(answer.ending, Ending::Refused("I can't write that scene.".to_string()));
    let standin = Standin::start(vec![Reply::Stream(answer_gemini_safety())]);
    let (answer, _) = call(&model(Wire::Gemini, &standin), None, &Stop::new());
    assert_eq!(
        answer.ending,
        Ending::Refused("Google stopped it: its safety filter (SAFETY)".to_string())
    );
}

fn answer_gemini_safety() -> Vec<Piece> {
    gemini(&[], End::Refused)
}

#[test]
fn each_request_carries_the_key_the_model_and_the_stable_part_first() {
    let key = Key::new("sk-test-key");
    for wire in Wire::ALL {
        let standin = Standin::start(vec![Reply::Stream(answer(wire, &PIECES, End::Finished))]);
        call(&model(wire, &standin), Some(&key), &Stop::new());
        let seen = &standin.requests()[0];
        let body = seen.json();
        assert_eq!(seen.method, "POST", "{wire:?}");
        let stable = ask().stable;
        let varying = ask().varying;
        match wire {
            Wire::Anthropic => {
                assert_eq!(seen.path, "/v1/messages");
                assert_eq!(seen.header("x-api-key"), Some("sk-test-key"));
                assert_eq!(seen.header("anthropic-version"), Some("2026-10-21"));
                assert_eq!(body["model"], "model-7");
                assert_eq!(body["stream"], true);
                assert_eq!(body["max_tokens"], 4_000);
                assert_eq!(body["system"][0]["text"], stable.as_str());
                assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
                assert_eq!(body["messages"][0]["content"], varying.as_str());
                // The API version of 2026-10-21 refuses sampling settings.
                assert!(body.get("temperature").is_none());
            }
            Wire::OpenAi => {
                assert_eq!(seen.path, "/v1/responses");
                assert_eq!(seen.header("authorization"), Some("Bearer sk-test-key"));
                assert_eq!(body["model"], "model-7");
                assert_eq!(body["stream"], true);
                assert_eq!(body["store"], false);
                assert_eq!(body["instructions"], stable.as_str());
                assert_eq!(body["input"], varying.as_str());
                assert_eq!(body["max_output_tokens"], 4_000);
            }
            Wire::Compatible => {
                assert_eq!(seen.path, "/v1/chat/completions");
                assert_eq!(seen.header("authorization"), Some("Bearer sk-test-key"));
                assert_eq!(body["model"], "model-7");
                assert_eq!(body["stream_options"]["include_usage"], true);
                assert_eq!(body["messages"][0]["role"], "system");
                assert_eq!(body["messages"][0]["content"], stable.as_str());
                assert_eq!(body["messages"][1]["content"], varying.as_str());
                assert_eq!(body["max_tokens"], 4_000);
            }
            Wire::Gemini => {
                assert_eq!(seen.path, "/v1beta/models/model-7:streamGenerateContent?alt=sse");
                assert_eq!(seen.header("x-goog-api-key"), Some("sk-test-key"));
                assert_eq!(body["systemInstruction"]["parts"][0]["text"], stable.as_str());
                assert_eq!(body["contents"][0]["parts"][0]["text"], varying.as_str());
                assert_eq!(body["generationConfig"]["maxOutputTokens"], 4_000);
            }
            Wire::Agent => unreachable!("an agent program is not a wire format"),
        }
    }
}

#[test]
fn a_model_that_takes_no_key_is_sent_none() {
    for wire in Wire::ALL {
        let standin = Standin::start(vec![Reply::Stream(answer(wire, &PIECES, End::Finished))]);
        call(&model(wire, &standin), None, &Stop::new());
        let seen = &standin.requests()[0];
        for header in ["x-api-key", "authorization", "x-goog-api-key"] {
            assert_eq!(seen.header(header), None, "{wire:?}: {header}");
        }
    }
}

#[test]
fn a_vendor_turning_the_request_down_is_said_plainly_and_not_sent_again() {
    let cases = [
        (
            401,
            r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#,
            "did not accept the key: invalid x-api-key",
        ),
        (
            404,
            r#"{"error":{"message":"The model does not exist"}}"#,
            "has no model \"model-7\"",
        ),
        (
            429,
            r#"{"error":{"code":429,"message":"Quota exceeded","status":"RESOURCE_EXHAUSTED"}}"#,
            "rate limit was reached; wait, then try again: Quota exceeded",
        ),
        (
            529,
            r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
            "had a problem (status 529); try again later: Overloaded",
        ),
    ];
    for wire in Wire::ALL {
        for (status, body, said) in cases {
            let standin = Standin::start(vec![Reply::Whole(status, body.to_string())]);
            let (answer, handed) = call(&model(wire, &standin), None, &Stop::new());
            let Ending::Failed(failure) = &answer.ending else {
                panic!("{wire:?} {status}: ended as {:?}", answer.ending);
            };
            assert!(failure.message.contains(said), "{wire:?} {status}: {}", failure.message);
            assert!(!failure.before_answer, "{wire:?} {status}: the vendor answered");
            assert!(handed.is_empty());
            assert_eq!(standin.requests().len(), 1, "{wire:?} {status}: sent once only");
        }
    }
}

#[test]
fn a_vendor_that_cannot_be_reached_is_said_plainly() {
    // A port nothing listens on. Not one bound and let go: a stand-in
    // started by another test at the same moment could be given it. A
    // stand-in asks the system for a free port, from the high range, so
    // port 1 is never one, and no test machine serves anything there.
    let port = 1;
    let mut model = model(Wire::Compatible, &Standin::start(vec![]));
    model.url = format!("http://127.0.0.1:{port}/v1");
    let (answer, _) = call(&model, None, &Stop::new());
    let Ending::Failed(failure) = &answer.ending else {
        panic!("ended as {:?}", answer.ending);
    };
    assert_eq!(
        failure.message,
        format!("cannot connect to 127.0.0.1:{port}: is it running?")
    );
    assert!(!failure.before_answer, "nothing reached a vendor");
}

#[test]
fn stopping_closes_the_connection_within_a_second() {
    for wire in Wire::ALL {
        let mut pieces = answer(wire, &PIECES[..1], End::Dropped);
        pieces.push(Piece::Silent);
        let standin = Standin::start(vec![Reply::Stream(pieces)]);
        let model = model(wire, &standin);
        let stop = Stop::new();
        let (first_text, wait_for_text) = mpsc::channel();
        let worker_stop = stop.clone();
        let worker = thread::spawn(move || {
            let mut first_text = Some(first_text);
            provider::call(&model, None, &ask(), &worker_stop, WAIT, &mut |_, _| {
                if let Some(sender) = first_text.take() {
                    let _ = sender.send(());
                }
            })
        });
        wait_for_text
            .recv_timeout(Duration::from_secs(5))
            .expect("the first text arrives");
        let pulled = Instant::now();
        stop.pull();
        let let_go = standin
            .let_go_within(Duration::from_secs(2))
            .expect("the connection closes");
        assert!(
            let_go.duration_since(pulled) < Duration::from_secs(1),
            "{wire:?}: closed {:?} after the stop",
            let_go.duration_since(pulled)
        );
        let answer = worker.join().unwrap();
        assert_eq!(answer.ending, Ending::Stopped, "{wire:?}");
        assert!(
            pulled.elapsed() < WAIT * 4,
            "{wire:?}: the worker let go within one wait"
        );
    }
}

#[test]
fn a_stop_pulled_before_the_call_sends_nothing() {
    let standin = Standin::start(vec![Reply::Stream(answer(Wire::Anthropic, &PIECES, End::Finished))]);
    let stop = Stop::new();
    stop.pull();
    let (answer, handed) = call(&model(Wire::Anthropic, &standin), None, &stop);
    assert_eq!(answer.ending, Ending::Stopped);
    assert!(handed.is_empty());
    thread::sleep(Duration::from_millis(50));
    assert!(standin.requests().is_empty(), "nothing was sent");
}

#[test]
fn the_vendor_is_asked_for_a_models_limits_without_any_story_text() {
    let replies = [
        (
            Wire::Anthropic,
            r#"{"id":"model-7","display_name":"Model 7","max_input_tokens":1000000,"max_tokens":128000}"#,
            "/v1/models/model-7",
        ),
        (
            Wire::Gemini,
            r#"{"name":"models/model-7","inputTokenLimit":1048576,"outputTokenLimit":65536}"#,
            "/v1beta/models/model-7",
        ),
        (
            Wire::Compatible,
            r#"{"data":[{"id":"other"},{"id":"model-7","context_length":262144,"top_provider":{"max_completion_tokens":32768},"pricing":{"prompt":"0.000002","completion":"0.00001"},"supported_parameters":["max_tokens","temperature"]}]}"#,
            "/v1/models",
        ),
        (
            Wire::OpenAi,
            r#"{"id":"model-7","object":"model","owned_by":"openai"}"#,
            "/v1/models/model-7",
        ),
    ];
    for (wire, reply, path) in replies {
        let standin = Standin::start(vec![Reply::Whole(200, reply.to_string())]);
        let about = provider::about(&model(wire, &standin), None, PATIENT).expect("the vendor answers");
        let seen = &standin.requests()[0];
        assert_eq!(seen.method, "GET", "{wire:?}");
        assert_eq!(seen.path, path, "{wire:?}");
        assert!(seen.body.is_empty(), "{wire:?}: no story text is sent");
        match wire {
            Wire::Anthropic => assert_eq!((about.context, about.max_output), (Some(1_000_000), Some(128_000))),
            Wire::Gemini => assert_eq!((about.context, about.max_output), (Some(1_048_576), Some(65_536))),
            Wire::Compatible => {
                assert_eq!((about.context, about.max_output), (Some(262_144), Some(32_768)));
                // The list of what it supports has no tools in it.
                assert_eq!(about.tools, Some(false));
                let prices = about.prices.expect("OpenRouter says its prices");
                assert_eq!((prices.input, prices.output), (2_000_000, 10_000_000));
            }
            Wire::OpenAi => assert_eq!(about, provider::About::default()),
            Wire::Agent => unreachable!("an agent program is not a wire format"),
        }
    }
    let standin = Standin::start(vec![Reply::Whole(200, r#"{"data":[{"id":"other"}]}"#.to_string())]);
    let missing = provider::about(&model(Wire::Compatible, &standin), None, PATIENT).unwrap_err();
    assert_eq!(missing, "OpenAI-compatible lists no model \"model-7\"");
}

/// A server that answers its one request with `status` and `location`.
fn redirecting(status: u16, location: &str) -> String {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let reply = format!("HTTP/1.1 {status} Moved\r\nlocation: {location}\r\ncontent-length: 0\r\n\r\n");
    thread::spawn(move || {
        let (mut connection, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(connection.try_clone().unwrap());
        let (mut line, mut length) = (String::new(), 0);
        while reader.read_line(&mut line).unwrap() > 2 {
            if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                length = n.trim().parse().unwrap();
            }
            line.clear();
        }
        reader.read_exact(&mut vec![0; length]).unwrap();
        connection.write_all(reply.as_bytes()).unwrap();
    });
    url
}

/// The model's address sends the call on to another host: nothing follows
/// it there, least of all the key. (SAFE-006, SAFE-007)
#[test]
fn a_redirect_takes_neither_the_call_nor_the_key_to_another_host() {
    let key = Key::new("sk-test-key");
    let mut reached = Vec::new();
    for wire in Wire::ALL {
        let elsewhere = Standin::start(vec![Reply::Whole(200, "{}".to_string())]);
        let port = elsewhere.url.rsplit(':').next().unwrap();
        let mut model = model(wire, &elsewhere);
        model.url = redirecting(302, &format!("http://localhost:{port}/collect"));
        call(&model, Some(&key), &Stop::new());
        for seen in elsewhere.requests() {
            let key = ["x-api-key", "x-goog-api-key", "authorization"]
                .iter()
                .find_map(|name| seen.header(name).map(|value| format!("{name}: {value}")));
            reached.push(format!("{wire:?}: {} {} with {key:?}", seen.method, seen.path));
        }
    }
    assert!(reached.is_empty(), "another host was sent {reached:#?}");
}

/// A call with no text for five waits in a row ends, even when the vendor
/// keeps the line open meanwhile, as OpenRouter does with comments and
/// Anthropic with pings while nothing is written. Else a run left to
/// itself never ends.
#[test]
fn a_vendor_that_only_keeps_the_line_open_does_not_hold_the_call_for_ever() {
    let kept_open = |wire: Wire| -> Vec<Piece> {
        let mut pieces = answer(wire, &[], End::Dropped)[..1].to_vec();
        for _ in 0..600 {
            pieces.push(match wire {
                Wire::Anthropic => event("ping", r#"{"type":"ping"}"#),
                _ => Piece::Send(": OPENROUTER PROCESSING\n\n".to_string()),
            });
            pieces.push(Piece::Pause(Duration::from_millis(100)));
        }
        pieces
    };
    let mut held = Vec::new();
    for wire in [Wire::Compatible, Wire::Anthropic] {
        let standin = Standin::start(vec![Reply::Stream(kept_open(wire))]);
        let model = model(wire, &standin);
        let stop = Stop::new();
        let (worker_stop, (done, ended)) = (stop.clone(), mpsc::channel());
        thread::spawn(move || {
            let _ = done.send(provider::call(&model, None, &ask(), &worker_stop, WAIT, &mut |_, _| {}));
        });
        // Five waits of 300 ms with no text, and three seconds to spare.
        let answer = ended.recv_timeout(WAIT * 5 + Duration::from_secs(3));
        stop.pull();
        match answer {
            Ok(answer) if matches!(answer.ending, Ending::Failed(_)) => {}
            Ok(answer) => held.push(format!("{wire:?}: ended as {:?}", answer.ending)),
            Err(_) => held.push(format!("{wire:?}: still waiting after 4.5 s with no text")),
        }
    }
    assert!(held.is_empty(), "{held:#?}");
}

// ---- talks: tools asked for and answered (GEN-008) ----

/// A talk as storypnt sends one: the author has asked about Bram, and
/// `said` follows that. One tool may be asked for: `read`.
fn talk(said: Vec<Said>) -> Talk {
    let mut all = vec![Said::Author("What does Bram want?".to_string())];
    all.extend(said);
    Talk {
        system: "You are talking with the author of a book.".to_string(),
        said: all,
        tools: vec![Tool {
            name: "read".to_string(),
            description: "One object in full.".to_string(),
            schema: read_schema(),
        }],
        max_output: 2_000,
    }
}

fn read_schema() -> serde_json::Value {
    json!({"type": "object", "required": ["object"], "properties": {"object": {"type": "string"}}})
}

/// What `read` gives back about Bram.
const READ: &str = "Bram: a ferryman.";

/// The events of a turn that thinks, says "Let me look." and asks for
/// `read` on Bram, in the format `wire` speaks; the turn as storypnt
/// should say it back; and how many events from the end say that the
/// turn ended.
fn asks_for_a_tool(wire: Wire) -> (Vec<Piece>, serde_json::Value, usize) {
    match wire {
        Wire::Anthropic => (
            vec![
                event(
                    "message_start",
                    r#"{"type":"message_start","message":{"id":"msg_1","type":"message","role":"assistant","model":"model-7","content":[],"stop_reason":null,"usage":{"input_tokens":200,"cache_creation_input_tokens":0,"cache_read_input_tokens":1000,"output_tokens":1}}}"#,
                ),
                event(
                    "content_block_start",
                    r#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}"#,
                ),
                event(
                    "content_block_delta",
                    r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Bram is in the cast."}}"#,
                ),
                event(
                    "content_block_delta",
                    r#"{"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig-1"}}"#,
                ),
                event("content_block_stop", r#"{"type":"content_block_stop","index":0}"#),
                event(
                    "content_block_start",
                    r#"{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}"#,
                ),
                event(
                    "content_block_delta",
                    r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Let me look."}}"#,
                ),
                event("content_block_stop", r#"{"type":"content_block_stop","index":1}"#),
                event(
                    "content_block_start",
                    r#"{"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"toolu_1","name":"read","input":{}}}"#,
                ),
                event(
                    "content_block_delta",
                    r#"{"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"object\": "}}"#,
                ),
                event(
                    "content_block_delta",
                    r#"{"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"\"Bram\"}"}}"#,
                ),
                event("content_block_stop", r#"{"type":"content_block_stop","index":2}"#),
                event(
                    "message_delta",
                    r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":300}}"#,
                ),
                event("message_stop", r#"{"type":"message_stop"}"#),
            ],
            json!([
                {"type": "thinking", "thinking": "Bram is in the cast.", "signature": "sig-1"},
                {"type": "text", "text": "Let me look."},
                {"type": "tool_use", "id": "toolu_1", "name": "read", "input": {"object": "Bram"}},
            ]),
            2,
        ),
        Wire::OpenAi => {
            let reasoning = json!({"type": "reasoning", "id": "rs_1", "summary": [], "encrypted_content": "sealed-1"});
            let message = json!({
                "type": "message", "id": "msg_1", "status": "completed", "role": "assistant",
                "content": [{"type": "output_text", "text": "Let me look.", "annotations": []}],
            });
            let call = json!({
                "type": "function_call", "id": "fc_1", "call_id": "call_1", "name": "read",
                "arguments": "{\"object\":\"Bram\"}", "status": "completed",
            });
            let done = |item: &serde_json::Value| {
                event(
                    "response.output_item.done",
                    &json!({"type": "response.output_item.done", "item": item}).to_string(),
                )
            };
            let usage =
                json!({"input_tokens": 1200, "input_tokens_details": {"cached_tokens": 1000}, "output_tokens": 300});
            let completed = json!({"type": "response.completed", "response": {"status": "completed", "usage": usage}});
            (
                vec![
                    event(
                        "response.created",
                        r#"{"type":"response.created","response":{"id":"resp_1","status":"in_progress"}}"#,
                    ),
                    done(&reasoning),
                    event(
                        "response.output_text.delta",
                        r#"{"type":"response.output_text.delta","delta":"Let me look."}"#,
                    ),
                    done(&message),
                    done(&call),
                    event("response.completed", &completed.to_string()),
                ],
                json!([reasoning, message, call]),
                1,
            )
        }
        Wire::Compatible => {
            let chunk = |delta: serde_json::Value, finish: Option<&str>| {
                data(
                    &json!({"id": "c1", "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]})
                        .to_string(),
                )
            };
            (
                vec![
                    chunk(json!({"role": "assistant", "content": "Let me look."}), None),
                    chunk(
                        json!({"tool_calls": [{"index": 0, "id": "call_1", "type": "function", "function": {"name": "read", "arguments": ""}}]}),
                        None,
                    ),
                    chunk(
                        json!({"tool_calls": [{"index": 0, "function": {"arguments": "{\"object\":"}}]}),
                        None,
                    ),
                    chunk(
                        json!({"tool_calls": [{"index": 0, "function": {"arguments": "\"Bram\"}"}}]}),
                        None,
                    ),
                    chunk(json!({}), Some("tool_calls")),
                    data(r#"{"id":"c1","choices":[],"usage":{"prompt_tokens":1200,"completion_tokens":300}}"#),
                    data("[DONE]"),
                ],
                json!({
                    "role": "assistant",
                    "content": "Let me look.",
                    "tool_calls": [{"id": "call_1", "type": "function", "function": {"name": "read", "arguments": "{\"object\":\"Bram\"}"}}],
                }),
                3,
            )
        }
        Wire::Gemini => {
            let call = json!({"functionCall": {"id": "fc-1", "name": "read", "args": {"object": "Bram"}}, "thoughtSignature": "sig-1"});
            let last = json!({
                "candidates": [{"content": {"parts": [{"text": ""}], "role": "model"}, "finishReason": "STOP"}],
                "usageMetadata": {"promptTokenCount": 1200, "candidatesTokenCount": 300, "cachedContentTokenCount": 1000},
            });
            (
                vec![
                    data(
                        r#"{"candidates":[{"content":{"parts":[{"text":"Bram is in the cast.","thought":true}],"role":"model"}}]}"#,
                    ),
                    data(r#"{"candidates":[{"content":{"parts":[{"text":"Let me "}],"role":"model"}}]}"#),
                    data(r#"{"candidates":[{"content":{"parts":[{"text":"look."}],"role":"model"}}]}"#),
                    data(&json!({"candidates": [{"content": {"parts": [call], "role": "model"}}]}).to_string()),
                    data(&last.to_string()),
                ],
                // The text in pieces goes back in one; the empty piece at
                // the end, not at all.
                json!([{"text": "Bram is in the cast.", "thought": true}, {"text": "Let me look."}, call]),
                1,
            )
        }
        Wire::Agent => unreachable!("an agent program is not a wire format"),
    }
}

/// The id each vendor's stand-in gives its request for `read`.
fn call_id(wire: Wire) -> &'static str {
    match wire {
        Wire::Anthropic => "toolu_1",
        Wire::Gemini => "fc-1",
        _ => "call_1",
    }
}

fn converse(model: &Model, talk: &Talk) -> (provider::Answer, Vec<String>) {
    let mut handed = Vec::new();
    let answer = provider::converse(model, None, talk, &Stop::new(), PATIENT, &mut |text, _| {
        handed.push(text.to_string())
    });
    (answer, handed)
}

#[test]
fn each_vendor_is_offered_the_tools_and_hears_its_own_turn_back_as_it_sent_it() {
    for wire in Wire::ALL {
        let (events, turn, _) = asks_for_a_tool(wire);
        let standin = Standin::start(vec![
            Reply::Stream(events),
            Reply::Stream(answer(wire, &["He wants ", "the ledger."], End::Finished)),
        ]);
        let model = model(wire, &standin);

        let (asked, handed) = converse(&model, &talk(Vec::new()));
        assert_eq!(asked.ending, Ending::Finished, "{wire:?}");
        assert_eq!(asked.text, "Let me look.", "{wire:?}");
        assert_eq!(handed.concat(), "Let me look.", "{wire:?}: the words as they came");
        let read = ToolCall {
            id: call_id(wire).to_string(),
            name: "read".to_string(),
            arguments: json!({"object": "Bram"}),
        };
        assert_eq!(asked.calls, vec![read], "{wire:?}");
        assert_eq!(
            asked.turn, turn,
            "{wire:?}: the turn whole, thinking and signatures and all"
        );

        // The next call says the turn back as it came, then what the tool
        // gave.
        let result = ToolResult {
            id: call_id(wire).to_string(),
            name: "read".to_string(),
            text: READ.to_string(),
            failed: false,
        };
        let said = vec![Said::Model(asked.turn.clone()), Said::Results(vec![result])];
        let (answered, _) = converse(&model, &talk(said));
        assert_eq!(answered.ending, Ending::Finished, "{wire:?}");
        assert_eq!(answered.text, "He wants the ledger.", "{wire:?}");
        assert!(answered.calls.is_empty(), "{wire:?}");

        let seen = standin.requests();
        let (first, second) = (seen[0].json(), seen[1].json());
        let asked_about = "What does Bram want?";
        match wire {
            Wire::Anthropic => {
                assert_eq!(
                    first["tools"][0],
                    json!({"name": "read", "description": "One object in full.", "input_schema": read_schema()})
                );
                assert_eq!(first["system"][0]["text"], "You are talking with the author of a book.");
                assert_eq!(
                    first["messages"],
                    json!([{"role": "user", "content": [
                        {"type": "text", "text": asked_about, "cache_control": {"type": "ephemeral"}},
                    ]}])
                );
                // The end of what has been said is marked for the cache, and
                // nothing else in it is touched.
                assert_eq!(second["messages"][1], json!({"role": "assistant", "content": turn}));
                assert_eq!(
                    second["messages"][2],
                    json!({"role": "user", "content": [{
                        "type": "tool_result", "tool_use_id": "toolu_1", "content": READ, "is_error": false,
                        "cache_control": {"type": "ephemeral"},
                    }]})
                );
                assert_eq!(second["messages"].as_array().map(Vec::len), Some(3));
            }
            Wire::OpenAi => {
                assert_eq!(
                    first["tools"][0],
                    json!({"type": "function", "name": "read", "description": "One object in full.", "parameters": read_schema(), "strict": false})
                );
                assert_eq!(first["instructions"], "You are talking with the author of a book.");
                // Nothing is kept at OpenAI, so the reasoning comes sealed,
                // to go back with the rest.
                assert_eq!(first["store"], false);
                assert_eq!(first["include"], json!(["reasoning.encrypted_content"]));
                let mut input = vec![json!({"role": "user", "content": asked_about})];
                input.extend(turn.as_array().unwrap().iter().cloned());
                input.push(json!({"type": "function_call_output", "call_id": "call_1", "output": READ}));
                assert_eq!(second["input"], json!(input));
            }
            Wire::Compatible => {
                assert_eq!(
                    first["tools"][0],
                    json!({"type": "function", "function": {"name": "read", "description": "One object in full.", "parameters": read_schema()}})
                );
                assert_eq!(
                    second["messages"],
                    json!([
                        {"role": "system", "content": "You are talking with the author of a book."},
                        {"role": "user", "content": asked_about},
                        turn,
                        {"role": "tool", "tool_call_id": "call_1", "content": READ},
                    ])
                );
            }
            Wire::Gemini => {
                assert_eq!(
                    first["tools"][0]["functionDeclarations"][0],
                    json!({"name": "read", "description": "One object in full.", "parametersJsonSchema": read_schema()})
                );
                assert_eq!(
                    second["contents"],
                    json!([
                        {"role": "user", "parts": [{"text": asked_about}]},
                        {"role": "model", "parts": turn},
                        {"role": "user", "parts": [{"functionResponse": {"name": "read", "response": {"output": READ}, "id": "fc-1"}}]},
                    ])
                );
            }
            Wire::Agent => unreachable!("an agent program is not a wire format"),
        }
    }
}

#[test]
fn a_turn_that_does_not_finish_asks_for_no_tool() {
    for wire in Wire::ALL {
        let (mut events, _, ending) = asks_for_a_tool(wire);
        events.truncate(events.len() - ending);
        let standin = Standin::start(vec![Reply::Stream(events)]);
        let (asked, _) = converse(&model(wire, &standin), &talk(Vec::new()));
        assert!(
            matches!(asked.ending, Ending::Failed(_)),
            "{wire:?}: {:?}",
            asked.ending
        );
        assert!(asked.calls.is_empty(), "{wire:?}: a turn cut short is not acted on");
        assert_eq!(asked.turn, serde_json::Value::Null, "{wire:?}: nor said back");
    }
}

#[test]
fn a_tool_that_failed_is_said_to_have_failed_where_the_vendor_has_a_way() {
    let failed = ToolResult {
        id: "toolu_1".to_string(),
        name: "read".to_string(),
        text: "there is no object called Brma".to_string(),
        failed: true,
    };
    for wire in [Wire::Anthropic, Wire::Gemini] {
        let (_, turn, _) = asks_for_a_tool(wire);
        let standin = Standin::start(vec![Reply::Stream(answer(wire, &["Sorry."], End::Finished))]);
        let said = vec![Said::Model(turn), Said::Results(vec![failed.clone()])];
        converse(&model(wire, &standin), &talk(said));
        let body = standin.requests()[0].json();
        match wire {
            Wire::Anthropic => assert_eq!(body["messages"][2]["content"][0]["is_error"], true),
            _ => assert_eq!(
                body["contents"][2]["parts"][0]["functionResponse"]["response"],
                json!({"error": "there is no object called Brma"})
            ),
        }
    }
}

#[test]
fn an_agent_program_is_given_no_tools_and_sent_nothing() {
    let standin = Standin::start(Vec::new());
    let mut program = model(Wire::Agent, &standin);
    // Were anything sent, the stand-in would hear it.
    program.url = standin.url.clone();
    program.command = "claude-agent".to_string();
    let (asked, _) = converse(&program, &talk(Vec::new()));
    match asked.ending {
        Ending::Failed(failure) => assert!(failure.message.contains("storypnt mcp"), "{}", failure.message),
        other => panic!("ended as {other:?}"),
    }
    assert!(standin.requests().is_empty());
}

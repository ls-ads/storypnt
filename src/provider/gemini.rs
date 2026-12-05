//! Google's Gemini API.
//!
//! The stable part of the brief is the system instruction and the scene's
//! own part the one turn, so every call starts with the same text, which
//! Gemini's implicit cache keeps. Thoughts, where the model has them, are
//! passed over, and counted in the output as they are billed.

use serde_json::{Value as Json, json};

use super::{About, Ask, Ending, Format, Got, Key, Model, Reader, Request, Sse, in_path, number};

pub(super) struct Gemini;

fn headers(key: Option<&Key>) -> Vec<(&'static str, String)> {
    key.map(|key| vec![("x-goog-api-key", key.reveal().to_string())])
        .unwrap_or_default()
}

impl Format for Gemini {
    fn ask(&self, model: &Model, key: Option<&Key>, ask: &Ask) -> Request {
        let body = json!({
            "systemInstruction": {"parts": [{"text": ask.stable}]},
            "contents": [{"role": "user", "parts": [{"text": ask.varying}]}],
            "generationConfig": {"maxOutputTokens": ask.max_output},
        });
        Request {
            url: format!(
                "{}/v1beta/models/{}:streamGenerateContent?alt=sse",
                model.url,
                in_path(&model.id)
            ),
            headers: headers(key),
            body: Some(body),
        }
    }

    fn reader(&self) -> Box<dyn Reader> {
        Box::new(Answer)
    }

    fn about(&self, model: &Model, key: Option<&Key>) -> Option<Request> {
        Some(Request {
            url: format!("{}/v1beta/models/{}", model.url, in_path(&model.id)),
            headers: headers(key),
            body: None,
        })
    }

    fn read_about(&self, _model: &Model, reply: &Json) -> Result<About, String> {
        Ok(About {
            context: reply.get("inputTokenLimit").and_then(number),
            max_output: reply.get("outputTokenLimit").and_then(number),
            prices: None,
        })
    }
}

struct Answer;

impl Reader for Answer {
    fn event(&mut self, event: &Sse, got: &mut Got) -> Result<(), String> {
        let Ok(data) = serde_json::from_str::<Json>(&event.data) else {
            return Ok(());
        };
        if let Some(message) = data.pointer("/error/message").and_then(Json::as_str) {
            return Err(format!("Google stopped the answer: {message}"));
        }
        if let Some(usage) = data.get("usageMetadata") {
            let count = |name: &str| usage.get(name).and_then(number).unwrap_or(0);
            got.usage.input = count("promptTokenCount");
            got.usage.output = count("candidatesTokenCount") + count("thoughtsTokenCount");
            got.usage.cache_read = count("cachedContentTokenCount");
        }
        if let Some(reason) = data.pointer("/promptFeedback/blockReason").and_then(Json::as_str) {
            got.end = Some(Ending::Refused(refusal(reason)));
            return Ok(());
        }
        let Some(candidate) = data.pointer("/candidates/0") else {
            return Ok(());
        };
        for part in candidate
            .pointer("/content/parts")
            .and_then(Json::as_array)
            .into_iter()
            .flatten()
        {
            let thought = part.get("thought").and_then(Json::as_bool).unwrap_or(false);
            if let (false, Some(text)) = (thought, part.get("text").and_then(Json::as_str)) {
                got.text.push_str(text);
            }
        }
        match candidate.get("finishReason").and_then(Json::as_str) {
            None | Some("FINISH_REASON_UNSPECIFIED") => {}
            Some("STOP") => got.end = Some(Ending::Finished),
            Some("MAX_TOKENS") => got.end = Some(Ending::CutOff),
            Some(reason @ ("SAFETY" | "PROHIBITED_CONTENT" | "BLOCKLIST" | "SPII" | "RECITATION" | "IMAGE_SAFETY")) => {
                got.end = Some(Ending::Refused(refusal(reason)));
            }
            Some(other) => return Err(format!("Google stopped the answer: {other}")),
        }
        Ok(())
    }
}

/// Google's reason for refusing, in words.
fn refusal(reason: &str) -> String {
    let why = match reason {
        "SAFETY" => "its safety filter",
        "PROHIBITED_CONTENT" | "BLOCKLIST" => "its rules on what it will write",
        "SPII" => "its filter for personal information",
        "RECITATION" => "its filter for text it would be quoting",
        _ => "its filter",
    };
    format!("Google stopped it: {why} ({reason})")
}

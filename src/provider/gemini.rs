//! Google's Gemini API.
//!
//! The stable part of the brief is the system instruction and the scene's
//! own part the one turn, so every call starts with the same text, which
//! Gemini's implicit cache keeps. Thoughts, where the model has them, are
//! passed over, and counted in the output as they are billed.
//!
//! In a talk, the model's turn is said back as the parts it sent, with the
//! signatures of its thinking on them where it sent any, and the tools'
//! answers as `functionResponse` parts.

use serde_json::{Value as Json, json};

use super::{About, Ask, Ending, Format, Got, Key, Model, Reader, Request, Said, Sse, Talk, ToolCall, in_path, number};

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

    fn talk(&self, model: &Model, key: Option<&Key>, talk: &Talk) -> Request {
        let declarations: Vec<Json> = talk
            .tools
            .iter()
            .map(
                |tool| json!({"name": tool.name, "description": tool.description, "parametersJsonSchema": tool.schema}),
            )
            .collect();
        let mut contents: Vec<Json> = Vec::new();
        for said in &talk.said {
            match said {
                Said::Author(text) => from_author(&mut contents, json!({"text": text})),
                Said::Model(turn) if turn.as_array().is_some_and(|parts| !parts.is_empty()) => {
                    contents.push(json!({"role": "model", "parts": turn}));
                }
                Said::Model(_) => {}
                Said::Results(results) => {
                    for result in results {
                        let response = match result.failed {
                            true => json!({"error": result.text}),
                            false => json!({"output": result.text}),
                        };
                        let mut answered = json!({"name": result.name, "response": response});
                        if !result.id.is_empty() {
                            answered["id"] = Json::String(result.id.clone());
                        }
                        from_author(&mut contents, json!({"functionResponse": answered}));
                    }
                }
            }
        }
        let body = json!({
            "systemInstruction": {"parts": [{"text": talk.system}]},
            "contents": contents,
            "tools": [{"functionDeclarations": declarations}],
            "generationConfig": {"maxOutputTokens": talk.max_output},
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
        Box::new(Answer::default())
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
            tools: None,
        })
    }
}

/// Add `part` to the author's side of the talk: to the last turn, when it
/// is on that side already.
fn from_author(contents: &mut Vec<Json>, part: Json) {
    if let Some(last) = contents.last_mut().filter(|content| content["role"] == "user")
        && let Some(parts) = last["parts"].as_array_mut()
    {
        parts.push(part);
        return;
    }
    contents.push(json!({"role": "user", "parts": [part]}));
}

/// One answer as its events arrive.
#[derive(Default)]
struct Answer {
    /// The parts of the model's turn, as they are said back: its text run
    /// together, and every other part as it came.
    parts: Vec<Json>,
}

impl Answer {
    /// Keep one part as it arrived. Text with nothing on it joins the text
    /// before it, so a turn sent in a hundred pieces goes back in one; a
    /// part with a signature on it goes back as it came.
    fn keep(&mut self, part: &Json) {
        let plain = |part: &Json| {
            part.as_object()
                .is_some_and(|fields| fields.len() == 1 && fields.contains_key("text"))
        };
        // An empty piece of text, as a last chunk often carries, says
        // nothing, and is not said back.
        if plain(part) && part["text"].as_str().is_some_and(str::is_empty) {
            return;
        }
        if plain(part)
            && let Some(last) = self.parts.last_mut().filter(|last| plain(last))
        {
            let joined = format!(
                "{}{}",
                last["text"].as_str().unwrap_or_default(),
                part["text"].as_str().unwrap_or_default()
            );
            last["text"] = Json::String(joined);
            return;
        }
        self.parts.push(part.clone());
    }
}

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
            if let Some(call) = part.get("functionCall") {
                got.calls.push(ToolCall {
                    id: call["id"].as_str().unwrap_or_default().to_string(),
                    name: call["name"].as_str().unwrap_or_default().to_string(),
                    arguments: call.get("args").cloned().unwrap_or_else(|| json!({})),
                });
            }
            self.keep(part);
        }
        if candidate.get("finishReason").is_some() {
            got.turn = Json::Array(self.parts.clone());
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

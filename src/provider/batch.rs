//! A vendor's batch service: many asks sent at once and answered within a
//! day, at half the price. Anthropic's Message Batches and OpenAI's Batch
//! API, the two first. (MODEL-011)
//!
//! A batch is sent, asked after now and then until it has ended, and read
//! back as one answer to each ask, by the id it was sent with. Each answer
//! is an `Answer` as a call gives one, so a run keeps it as it keeps any
//! other. An ask the vendor could not do, or did not reach before the
//! batch expired, comes back failed, by itself.

use std::time::Duration;

use serde_json::{Value as Json, json};

use super::anthropic::Anthropic;
use super::{Answer, Ask, Ending, Failure, Format, Got, Key, Model, Usage, Wire, http, number};

/// What a batch costs against the same asks made one by one: half, at
/// both vendors.
pub const RATE: (u64, u64) = (1, 2);

/// `cost` at the batch rate.
pub fn at_rate(cost: u64) -> u64 {
    cost * RATE.0 / RATE.1
}

/// Whether `model`'s vendor has a batch service storypnt speaks.
pub fn has_batch(model: &Model) -> bool {
    matches!(model.wire, Wire::Anthropic | Wire::OpenAi)
}

/// One ask in a batch, with the id its answer comes back by.
pub struct Item {
    pub id: String,
    pub ask: Ask,
}

/// How a batch stands.
#[derive(Debug)]
pub enum Polled {
    /// Still at work: how many asks are done, of how many.
    Working { done: u64, of: u64 },
    /// Ended: each ask's answer, by its id. Asks missing from what the
    /// vendor sent back are not here.
    Ended(Vec<(String, Answer)>),
}

/// Send `items` to `model`'s vendor as one batch, and give back the
/// batch's id.
pub fn submit(model: &Model, key: Option<&Key>, items: &[Item], wait: Duration) -> Result<String, String> {
    let agent = http::agent(wait, model.is_local());
    match model.wire {
        Wire::Anthropic => {
            let requests: Vec<Json> = items
                .iter()
                .map(|item| json!({ "custom_id": item.id, "params": unstreamed(Anthropic.ask(model, key, &item.ask).body) }))
                .collect();
            let body = json!({ "requests": requests }).to_string().into_bytes();
            let reply = http::send(
                &agent,
                &format!("{}/v1/messages/batches", model.url),
                &Anthropic::headers(key),
                Some(("application/json", body)),
                model,
            )?;
            id_of(&reply, model)
        }
        Wire::OpenAi => {
            let format = &super::responses::Responses;
            let mut lines = String::new();
            for item in items {
                let line = json!({
                    "custom_id": item.id,
                    "method": "POST",
                    "url": "/v1/responses",
                    "body": unstreamed(format.ask(model, key, &item.ask).body),
                });
                lines.push_str(&line.to_string());
                lines.push('\n');
            }
            let (content_type, form) = form_with_file("purpose", "batch", "batch.jsonl", lines.as_bytes());
            let file = http::send(
                &agent,
                &format!("{}/files", model.url),
                &bearer(key),
                Some((&content_type, form)),
                model,
            )?;
            let file = id_of(&file, model)?;
            let body = json!({ "input_file_id": file, "endpoint": "/v1/responses", "completion_window": "24h" });
            let reply = http::send(
                &agent,
                &format!("{}/batches", model.url),
                &bearer(key),
                Some(("application/json", body.to_string().into_bytes())),
                model,
            )?;
            id_of(&reply, model)
        }
        _ => Err(format!("{} has no batch service storypnt can use", model.vendor)),
    }
}

/// Ask how batch `id` stands, and once it has ended, read its answers.
pub fn poll(model: &Model, key: Option<&Key>, id: &str, wait: Duration) -> Result<Polled, String> {
    let agent = http::agent(wait, model.is_local());
    match model.wire {
        Wire::Anthropic => {
            let headers = Anthropic::headers(key);
            let reply = http::send(
                &agent,
                &format!("{}/v1/messages/batches/{}", model.url, super::in_path(id)),
                &headers,
                None,
                model,
            )?;
            let batch = json_of(&reply, model)?;
            let counts = &batch["request_counts"];
            let count = |name: &str| counts.get(name).and_then(number).unwrap_or(0);
            if batch["processing_status"] != "ended" {
                let done = count("succeeded") + count("errored") + count("canceled") + count("expired");
                return Ok(Polled::Working {
                    done,
                    of: done + count("processing"),
                });
            }
            let url = batch["results_url"]
                .as_str()
                .ok_or_else(|| format!("{} said the batch ended but gave nowhere to read it", model.vendor))?;
            let lines = http::send(&agent, url, &headers, None, model)?;
            Ok(Polled::Ended(each_line(&lines).map(anthropic_result).collect()))
        }
        Wire::OpenAi => {
            let reply = http::send(
                &agent,
                &format!("{}/batches/{}", model.url, super::in_path(id)),
                &bearer(key),
                None,
                model,
            )?;
            let batch = json_of(&reply, model)?;
            let status = batch["status"].as_str().unwrap_or_default();
            if !matches!(status, "completed" | "failed" | "expired" | "cancelled") {
                let counts = &batch["request_counts"];
                let count = |name: &str| counts.get(name).and_then(number).unwrap_or(0);
                return Ok(Polled::Working {
                    done: count("completed") + count("failed"),
                    of: count("total"),
                });
            }
            if status == "failed" {
                let why = batch
                    .pointer("/errors/data/0/message")
                    .and_then(Json::as_str)
                    .unwrap_or("it gave no reason");
                return Err(format!("{} refused the whole batch: {why}", model.vendor));
            }
            let mut answers = Vec::new();
            for file in ["output_file_id", "error_file_id"] {
                if let Some(file) = batch[file].as_str() {
                    let lines = http::send(
                        &agent,
                        &format!("{}/files/{}/content", model.url, super::in_path(file)),
                        &bearer(key),
                        None,
                        model,
                    )?;
                    answers.extend(each_line(&lines).map(openai_result));
                }
            }
            Ok(Polled::Ended(answers))
        }
        _ => Err(format!("{} has no batch service storypnt can use", model.vendor)),
    }
}

/// Ask the vendor to stop batch `id`: what it has done already is still
/// charged for.
pub fn cancel(model: &Model, key: Option<&Key>, id: &str, wait: Duration) -> Result<(), String> {
    let agent = http::agent(wait, model.is_local());
    let (url, headers) = match model.wire {
        Wire::Anthropic => (
            format!("{}/v1/messages/batches/{}/cancel", model.url, super::in_path(id)),
            Anthropic::headers(key),
        ),
        Wire::OpenAi => (
            format!("{}/batches/{}/cancel", model.url, super::in_path(id)),
            bearer(key),
        ),
        _ => return Err(format!("{} has no batch service storypnt can use", model.vendor)),
    };
    http::send(
        &agent,
        &url,
        &headers,
        Some(("application/json", b"{}".to_vec())),
        model,
    )
    .map(|_| ())
}

/// The failed answer an ask gets that its batch did not do.
pub fn not_done(why: &str) -> Answer {
    failed(why.to_string())
}

/// A request's body as one call sends it, less the stream: a batch's
/// answers come back whole.
fn unstreamed(body: Option<Json>) -> Json {
    let mut body = body.unwrap_or_else(|| json!({}));
    if let Some(object) = body.as_object_mut() {
        object.remove("stream");
        object.remove("stream_options");
    }
    body
}

fn bearer(key: Option<&Key>) -> Vec<(&'static str, String)> {
    key.map(|key| vec![("authorization", format!("Bearer {}", key.reveal()))])
        .unwrap_or_default()
}

fn json_of(text: &str, model: &Model) -> Result<Json, String> {
    serde_json::from_str(text).map_err(|_| format!("{} sent something that is not JSON", model.vendor))
}

fn id_of(text: &str, model: &Model) -> Result<String, String> {
    json_of(text, model)?["id"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("{} gave the batch no id", model.vendor))
}

/// The JSON lines of a batch's results, each with the id it was sent with.
fn each_line(text: &str) -> impl Iterator<Item = Json> + '_ {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str(line).ok())
}

fn failed(message: String) -> Answer {
    Answer::empty(
        Ending::Failed(Failure {
            message,
            before_answer: false,
        }),
        true,
    )
}

/// One line of Anthropic's results.
fn anthropic_result(line: Json) -> (String, Answer) {
    let id = line["custom_id"].as_str().unwrap_or_default().to_string();
    let result = &line["result"];
    let answer = match result["type"].as_str() {
        Some("succeeded") => {
            let message = &result["message"];
            let text: String = message["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|block| block["type"] == "text")
                .filter_map(|block| block["text"].as_str())
                .collect();
            let mut got = Got::default();
            super::anthropic::read_usage(&message["usage"], &mut got);
            let ending = match message["stop_reason"].as_str() {
                Some("max_tokens" | "model_context_window_exceeded") => Ending::CutOff,
                Some("refusal") => Ending::Refused("the model declined to write it".to_string()),
                _ => Ending::Finished,
            };
            whole(text, got.usage, ending)
        }
        Some("errored") => failed(format!(
            "the vendor could not do it: {}",
            result
                .pointer("/error/error/message")
                .and_then(Json::as_str)
                .unwrap_or("it gave no reason")
        )),
        Some("expired") => failed("the batch expired before this was done".to_string()),
        Some("canceled") => Answer::empty(Ending::Stopped, true),
        _ => failed("the vendor sent back something storypnt cannot read".to_string()),
    };
    (id, answer)
}

/// One line of OpenAI's results, or of its errors.
fn openai_result(line: Json) -> (String, Answer) {
    let id = line["custom_id"].as_str().unwrap_or_default().to_string();
    let status = line
        .pointer("/response/status_code")
        .and_then(Json::as_u64)
        .unwrap_or(0);
    let body = &line["response"]["body"];
    if status != 200 {
        let why = body
            .pointer("/error/message")
            .or_else(|| line.pointer("/error/message"))
            .and_then(Json::as_str)
            .unwrap_or("it gave no reason");
        let answer = match line.pointer("/error/code").and_then(Json::as_str) {
            Some("batch_expired") => failed("the batch expired before this was done".to_string()),
            Some("batch_cancelled") => Answer::empty(Ending::Stopped, true),
            _ => failed(format!("the vendor could not do it: {why}")),
        };
        return (id, answer);
    }
    let mut text = String::new();
    let mut refusal = String::new();
    for item in body["output"].as_array().into_iter().flatten() {
        for part in item["content"].as_array().into_iter().flatten() {
            match part["type"].as_str() {
                Some("output_text") => text.push_str(part["text"].as_str().unwrap_or_default()),
                Some("refusal") => refusal.push_str(part["refusal"].as_str().unwrap_or_default()),
                _ => {}
            }
        }
    }
    let mut got = Got::default();
    super::responses::read_usage(&json!({ "response": body }), &mut got);
    let ending = match (body["status"].as_str(), refusal.trim()) {
        (_, refused) if !refused.is_empty() => Ending::Refused(refused.to_string()),
        (Some("incomplete"), _) => match body.pointer("/incomplete_details/reason").and_then(Json::as_str) {
            Some("content_filter") => Ending::Refused("OpenAI's content filter stopped it".to_string()),
            _ => Ending::CutOff,
        },
        _ => Ending::Finished,
    };
    (id, whole(text, got.usage, ending))
}

fn whole(text: String, usage: Usage, ending: Ending) -> Answer {
    Answer {
        text,
        usage,
        ending,
        sent: true,
        tools: Vec::new(),
        calls: Vec::new(),
        turn: Json::Null,
    }
}

/// A form of one field and one file, as an upload is sent: its content
/// type, with the boundary, and its bytes.
fn form_with_file(field: &str, value: &str, name: &str, file: &[u8]) -> (String, Vec<u8>) {
    // A boundary the file does not hold, which a form needs.
    let mut boundary = "storypnt-batch".to_string();
    while file.windows(boundary.len()).any(|window| window == boundary.as_bytes()) {
        boundary.push('x');
    }
    let mut body = Vec::new();
    body.extend(
        format!("--{boundary}\r\ncontent-disposition: form-data; name=\"{field}\"\r\n\r\n{value}\r\n").as_bytes(),
    );
    body.extend(
        format!(
            "--{boundary}\r\ncontent-disposition: form-data; name=\"file\"; filename=\"{name}\"\r\ncontent-type: application/jsonl\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend(file);
    body.extend(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anthropic_results_are_read_one_by_one_by_their_ids() {
        let lines = [
            json!({ "custom_id": "s1", "result": { "type": "succeeded", "message": {
                "content": [{ "type": "text", "text": "The stair held." }], "stop_reason": "end_turn",
                "usage": { "input_tokens": 100, "output_tokens": 20 } } } }),
            json!({ "custom_id": "s2", "result": { "type": "expired" } }),
            json!({ "custom_id": "s3", "result": { "type": "errored", "error": { "type": "error",
                "error": { "type": "invalid_request_error", "message": "too long" } } } }),
        ];
        let read: Vec<(String, Answer)> = lines.into_iter().map(anthropic_result).collect();
        assert_eq!(read[0].0, "s1");
        assert_eq!(read[0].1.text, "The stair held.");
        assert_eq!(read[0].1.ending, Ending::Finished);
        assert_eq!(read[0].1.usage.output, 20);
        assert!(matches!(&read[1].1.ending, Ending::Failed(failure) if failure.message.contains("expired")));
        assert!(matches!(&read[2].1.ending, Ending::Failed(failure) if failure.message.contains("too long")));
    }

    #[test]
    fn openai_results_and_errors_are_read_by_their_ids() {
        let done = json!({ "custom_id": "s1", "response": { "status_code": 200, "body": {
            "status": "completed", "output": [{ "type": "message", "content": [{ "type": "output_text", "text": "Held." }] }],
            "usage": { "input_tokens": 50, "output_tokens": 5 } } } });
        let cut = json!({ "custom_id": "s2", "response": { "status_code": 200, "body": {
            "status": "incomplete", "incomplete_details": { "reason": "max_output_tokens" }, "output": [] } } });
        let expired = json!({ "custom_id": "s3", "response": null,
            "error": { "code": "batch_expired", "message": "This request could not be executed before the completion window expired." } });
        let read: Vec<(String, Answer)> = [done, cut, expired].into_iter().map(openai_result).collect();
        assert_eq!(read[0].1.text, "Held.");
        assert_eq!(read[0].1.usage.input, 50);
        assert_eq!(read[1].1.ending, Ending::CutOff);
        assert!(matches!(&read[2].1.ending, Ending::Failed(failure) if failure.message.contains("expired")));
    }

    #[test]
    fn a_batch_costs_half() {
        assert_eq!(at_rate(1_000_000), 500_000);
    }
}

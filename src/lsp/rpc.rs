//! The language server protocol's framing: each message is JSON after a
//! `Content-Length` header and a blank line.

use std::io::{BufRead, Write};

use serde_json::Value as Json;

/// The most one message may be: far more than any manuscript file.
const LONGEST: usize = 64 * 1024 * 1024;

/// The next message, or `None` once the editor has closed its end.
pub fn read(input: &mut impl BufRead) -> Result<Option<Json>, String> {
    let mut length = None;
    loop {
        let mut line = String::new();
        let read = input
            .read_line(&mut line)
            .map_err(|error| format!("cannot read from the editor: {error}"))?;
        if read == 0 {
            return Ok(None);
        }
        let line = line.trim_end();
        if line.is_empty() {
            if length.is_some() {
                break;
            }
            continue;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let length = length
        .filter(|length| *length <= LONGEST)
        .ok_or("the editor sent a message of no length storypnt can take")?;
    let mut body = vec![0; length];
    input
        .read_exact(&mut body)
        .map_err(|error| format!("cannot read from the editor: {error}"))?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|error| format!("the editor sent what is not JSON: {error}"))
}

/// Send one message.
pub fn write(output: &mut impl Write, message: &Json) -> Result<(), String> {
    let body = message.to_string();
    write!(output, "Content-Length: {}\r\n\r\n{body}", body.len())
        .and_then(|()| output.flush())
        .map_err(|error| format!("cannot write to the editor: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_message_written_is_read_back() {
        let mut sent = Vec::new();
        write(&mut sent, &json!({ "id": 1, "method": "shutdown" })).unwrap();
        write(&mut sent, &json!({ "method": "exit" })).unwrap();
        let mut input = sent.as_slice();
        assert_eq!(
            read(&mut input).unwrap(),
            Some(json!({ "id": 1, "method": "shutdown" }))
        );
        assert_eq!(read(&mut input).unwrap(), Some(json!({ "method": "exit" })));
        assert_eq!(read(&mut input).unwrap(), None);
    }
}

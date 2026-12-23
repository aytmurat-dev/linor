//! Passes messages between the framing of the browser (little-endian) and that of the agent
//! (big-endian). Both have a length of four bytes and JSON in UTF-8.

use serde_json::Value;
use std::io::{self, ErrorKind, Read, Write};

/// Limit of the agent (E.3). A browser accepts messages of the same size.
const MAX_MESSAGE: usize = 1_048_576;

type Length = fn([u8; 4]) -> u32;
type Bytes = fn(u32) -> [u8; 4];

/// `None` when the stream ended between two messages.
fn read_message(r: &mut impl Read, length: Length) -> io::Result<Option<Vec<u8>>> {
    let mut head = [0; 4];
    match r.read(&mut head)? {
        0 => return Ok(None),
        n => r.read_exact(&mut head[n..])?,
    }
    let len = length(head) as usize;
    if len > MAX_MESSAGE {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "message is too long",
        ));
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body)?;
    Ok(Some(body))
}

fn write_message(w: &mut impl Write, body: &[u8], bytes: Bytes) -> io::Result<()> {
    let len = u32::try_from(body.len()).map_err(io::Error::other)?;
    let mut message = bytes(len).to_vec();
    message.extend_from_slice(body);
    // One write: another message must never come between the parts.
    w.write_all(&message)?;
    w.flush()
}

/// Adds the name of the browser to `hello`; every other message stays as it is.
fn with_browser(body: Vec<u8>, browser: &str) -> Vec<u8> {
    match serde_json::from_slice::<Value>(&body) {
        Ok(Value::Object(mut map)) if map.get("t").is_some_and(|t| t == "hello") => {
            map.insert("browser".into(), browser.into());
            Value::Object(map).to_string().into_bytes()
        }
        _ => body,
    }
}

/// Runs until the browser closes its side.
pub fn to_agent(mut browser: impl Read, mut agent: impl Write, name: &str) -> io::Result<()> {
    while let Some(body) = read_message(&mut browser, u32::from_le_bytes)? {
        write_message(&mut agent, &with_browser(body, name), u32::to_be_bytes)?;
    }
    Ok(())
}

/// Runs until the agent closes its side.
pub fn to_browser(mut agent: impl Read, mut browser: impl Write) -> io::Result<()> {
    while let Some(body) = read_message(&mut agent, u32::from_be_bytes)? {
        write_message(&mut browser, &body, u32::to_le_bytes)?;
    }
    Ok(())
}

pub fn agent_down(mut browser: impl Write) -> io::Result<()> {
    let body = br#"{"t":"error","code":"agent_down"}"#;
    write_message(&mut browser, body, u32::to_le_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(messages: &[&str], bytes: Bytes) -> Vec<u8> {
        let mut out = Vec::new();
        for message in messages {
            write_message(&mut out, message.as_bytes(), bytes).unwrap();
        }
        out
    }

    #[test]
    fn framing_is_changed_and_messages_are_not() {
        let messages = [r#"{"t":"check", "x":"ўй"}"#, "", "not json", "[1]"];
        let mut out = Vec::new();
        to_agent(&stream(&messages, u32::to_le_bytes)[..], &mut out, "chrome").unwrap();
        assert_eq!(out, stream(&messages, u32::to_be_bytes));
        let mut back = Vec::new();
        to_browser(&out[..], &mut back).unwrap();
        assert_eq!(back, stream(&messages, u32::to_le_bytes));
        let mut down = Vec::new();
        agent_down(&mut down).unwrap();
        assert_eq!(&down[..5], b"\x21\0\0\0{");
    }

    #[test]
    fn hello_names_the_browser() {
        // The page of an extension cannot choose the name itself.
        let hello = r#"{"t":"hello","ext_ver":"1","browser":"x"}"#;
        let mut out = Vec::new();
        to_agent(&stream(&[hello], u32::to_le_bytes)[..], &mut out, "edge").unwrap();
        let value: Value = serde_json::from_slice(&out[4..]).unwrap();
        assert_eq!(value["browser"], "edge");
        assert_eq!(value["ext_ver"], "1");
    }

    #[test]
    fn damaged_streams() {
        let run = |bytes: &[u8]| to_agent(bytes, Vec::new(), "chrome");
        assert!(run(b"").is_ok());
        assert!(run(b"\x05\0").is_err());
        assert!(run(b"\x05\0\0\0{}").is_err());
        assert!(run(b"\x01\0\x10\0").is_err());
    }
}

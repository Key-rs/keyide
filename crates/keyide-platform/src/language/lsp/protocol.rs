//! LSP JSON-RPC 2.0 基帧：`Content-Length: N\r\n\r\n` 头 + UTF-8 JSON 体。
//!
//! 只做 framing，不认识具体 LSP 方法；读取对端任意附加头（如 Content-Type）宽容忽略。

use std::fmt;
use std::io::{self, BufRead, Write};

use serde_json::Value;

#[derive(Debug)]
pub enum ProtocolError {
    Io(io::Error),
    MissingContentLength,
    InvalidContentLength(String),
    InvalidJson(serde_json::Error),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "LSP 传输 IO 失败: {err}"),
            Self::MissingContentLength => f.write_str("LSP 消息缺少 Content-Length 头"),
            Self::InvalidContentLength(value) => {
                write!(f, "LSP Content-Length 无效: {value:?}")
            }
            Self::InvalidJson(err) => write!(f, "LSP 消息不是合法 JSON: {err}"),
        }
    }
}

impl std::error::Error for ProtocolError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::InvalidJson(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for ProtocolError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for ProtocolError {
    fn from(err: serde_json::Error) -> Self {
        Self::InvalidJson(err)
    }
}

/// 编码一条 JSON-RPC 消息（UTF-8 字节长度作为 Content-Length）。
pub fn encode_message(message: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(message).expect("serde_json::Value 序列化不会失败");
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    let mut out = Vec::with_capacity(header.len() + body.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(&body);
    out
}

/// 写出并 flush 一条消息。
pub fn write_message(writer: &mut impl Write, message: &Value) -> io::Result<()> {
    writer.write_all(&encode_message(message))?;
    writer.flush()
}

/// 读取下一条消息；头边界遇到干净 EOF 返回 `Ok(None)`。
pub fn read_message(reader: &mut impl BufRead) -> Result<Option<Value>, ProtocolError> {
    let mut content_length: Option<usize> = None;
    let mut line = String::new();
    loop {
        line.clear();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            return Ok(None);
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if let Some((name, value)) = trimmed.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            let parsed = value
                .trim()
                .parse::<usize>()
                .map_err(|_| ProtocolError::InvalidContentLength(value.trim().to_string()))?;
            content_length = Some(parsed);
        }
    }
    let length = content_length.ok_or(ProtocolError::MissingContentLength)?;
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    let value = serde_json::from_slice(&body)?;
    Ok(Some(value))
}

#[cfg(test)]
mod tests {
    use std::io::BufReader;
    use std::io::Cursor;

    use serde_json::json;

    use super::*;

    #[test]
    fn encode_then_read_round_trips_utf8_messages() {
        let messages = [
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"rootUri":null}}),
            json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"text":"中文🙂"}}),
            json!({"jsonrpc":"2.0","id":2,"result":[1, 2, 3]}),
        ];
        let mut wire = Vec::new();
        for message in &messages {
            wire.extend_from_slice(&encode_message(message));
        }
        // Content-Length 是字节数而不是字符数。
        let text = String::from_utf8_lossy(&wire);
        assert!(text.contains("Content-Length: "));
        let mut reader = BufReader::new(Cursor::new(wire));
        for expected in &messages {
            assert_eq!(
                read_message(&mut reader).expect("读消息"),
                Some(expected.clone())
            );
        }
        assert_eq!(read_message(&mut reader).expect("EOF"), None);
    }

    #[test]
    fn reader_ignores_extra_headers_and_accepts_lf_only_boundaries() {
        let body = r#"{"jsonrpc":"2.0","id":7,"result":null}"#;
        let wire = format!(
            "Content-Type: application/vscode-jsonrpc; charset=utf-8\r\ncontent-length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let mut reader = BufReader::new(Cursor::new(wire.into_bytes()));
        let value = read_message(&mut reader).expect("读消息").expect("有消息");
        assert_eq!(value["id"], 7);
    }

    #[test]
    fn missing_or_invalid_content_length_is_reported() {
        let mut missing = BufReader::new(Cursor::new(b"X-Test: 1\r\n\r\n{}".to_vec()));
        assert!(matches!(
            read_message(&mut missing),
            Err(ProtocolError::MissingContentLength)
        ));

        let mut invalid = BufReader::new(Cursor::new(b"Content-Length: nope\r\n\r\n{}".to_vec()));
        assert!(matches!(
            read_message(&mut invalid),
            Err(ProtocolError::InvalidContentLength(_))
        ));
    }

    #[test]
    fn invalid_json_and_truncated_body_are_reported() {
        let mut bad_json = BufReader::new(Cursor::new(b"Content-Length: 3\r\n\r\n{{{".to_vec()));
        assert!(matches!(
            read_message(&mut bad_json),
            Err(ProtocolError::InvalidJson(_))
        ));

        let mut truncated = BufReader::new(Cursor::new(b"Content-Length: 10\r\n\r\n{}".to_vec()));
        assert!(matches!(
            read_message(&mut truncated),
            Err(ProtocolError::Io(_))
        ));
    }

    #[test]
    fn write_message_emits_a_single_framed_document() {
        let message = json!({"jsonrpc":"2.0","id":9,"result":42});
        let mut out = Vec::new();
        write_message(&mut out, &message).expect("写出");
        let text = String::from_utf8(out.clone()).expect("UTF-8");
        let (header, body) = text.split_once("\r\n\r\n").expect("头体分隔");
        assert_eq!(header, format!("Content-Length: {}", body.len()));
        assert_eq!(serde_json::from_str::<Value>(body).unwrap(), message);
    }
}

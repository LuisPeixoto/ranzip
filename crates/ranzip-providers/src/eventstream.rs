//! The framing of `application/vnd.amazon.eventstream`, which Bedrock streams its answers in (ADR-0077).
//!
//! Each message is: total length, headers length, a CRC32 of those eight bytes, the headers, the payload, and a CRC32 of
//! everything before it. The parser reads hostile bytes: every length is checked against the data and a limit before it is
//! used, a checksum that does not match stops the stream, and it never allocates more than the frame limit.

use std::collections::VecDeque;
use std::time::Duration;

use futures_util::StreamExt;
use ranzip_core::{ModelError, ModelErrorKind};
use tokio_util::sync::CancellationToken;

/// The largest frame accepted, in bytes.
pub const MAX_FRAME: usize = 4 * 1024 * 1024;
/// The largest block of headers, in bytes.
pub const MAX_HEADERS: usize = 128 * 1024;
const PRELUDE: usize = 12;
const TRAILER: usize = 4;

/// One message of the stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// The string headers (`:message-type`, `:event-type`, `:exception-type`...). Headers of other types are read and left out.
    pub headers: Vec<(String, String)>,
    /// The payload, JSON for Bedrock.
    pub payload: Vec<u8>,
}

impl Frame {
    /// A header's value.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

/// Why the bytes are not a valid stream.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FrameError {
    /// A length does not fit what a frame can be.
    #[error("a frame of the stream has a length that is not valid")]
    Length,
    /// A checksum does not match.
    #[error("a frame of the stream failed its checksum")]
    Checksum,
    /// The headers are cut short or hold a type that is not known.
    #[error("the headers of a frame are not valid")]
    Headers,
}

fn be32(bytes: &[u8]) -> u32 {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// Reads frames out of bytes that arrive in any pieces.
#[derive(Default)]
pub struct Parser {
    buffer: Vec<u8>,
}

impl Parser {
    /// A new parser.
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed bytes, and take every frame they complete.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<Frame>, FrameError> {
        self.buffer.extend_from_slice(bytes);
        let mut frames = Vec::new();
        loop {
            if self.buffer.len() < PRELUDE {
                break;
            }
            let total = be32(&self.buffer[0..4]) as usize;
            let headers_len = be32(&self.buffer[4..8]) as usize;
            // Checked before anything is waited for, so a hostile length cannot make the buffer grow.
            if !(PRELUDE + TRAILER..=MAX_FRAME).contains(&total)
                || headers_len > MAX_HEADERS
                || headers_len > total - PRELUDE - TRAILER
            {
                return Err(FrameError::Length);
            }
            if crc32fast::hash(&self.buffer[0..8]) != be32(&self.buffer[8..12]) {
                return Err(FrameError::Checksum);
            }
            if self.buffer.len() < total {
                break;
            }
            if crc32fast::hash(&self.buffer[..total - TRAILER]) != be32(&self.buffer[total - TRAILER..total]) {
                return Err(FrameError::Checksum);
            }
            let headers = parse_headers(&self.buffer[PRELUDE..PRELUDE + headers_len])?;
            let payload = self.buffer[PRELUDE + headers_len..total - TRAILER].to_vec();
            frames.push(Frame { headers, payload });
            self.buffer.drain(..total);
        }
        Ok(frames)
    }

    /// True when bytes of an unfinished frame are waiting.
    pub fn has_partial(&self) -> bool {
        !self.buffer.is_empty()
    }
}

fn parse_headers(mut bytes: &[u8]) -> Result<Vec<(String, String)>, FrameError> {
    let mut out = Vec::new();
    while !bytes.is_empty() {
        let name_len = *bytes.first().ok_or(FrameError::Headers)? as usize;
        let name = bytes.get(1..1 + name_len).ok_or(FrameError::Headers)?;
        let name = std::str::from_utf8(name).map_err(|_| FrameError::Headers)?.to_string();
        let kind = *bytes.get(1 + name_len).ok_or(FrameError::Headers)?;
        let rest = &bytes[2 + name_len..];
        // The value types of the format: 0/1 booleans, 2 byte, 3 short, 4 int, 5 long, 6 bytes, 7 string, 8 timestamp, 9 uuid.
        let (value, used): (Option<String>, usize) = match kind {
            0 | 1 => (None, 0),
            2 => (None, 1),
            3 => (None, 2),
            4 => (None, 4),
            5 | 8 => (None, 8),
            9 => (None, 16),
            6 | 7 => {
                let len = u16::from_be_bytes([
                    *rest.first().ok_or(FrameError::Headers)?,
                    *rest.get(1).ok_or(FrameError::Headers)?,
                ]) as usize;
                let value = rest.get(2..2 + len).ok_or(FrameError::Headers)?;
                let text = (kind == 7)
                    .then(|| String::from_utf8(value.to_vec()))
                    .transpose()
                    .map_err(|_| FrameError::Headers)?;
                (text, 2 + len)
            }
            _ => return Err(FrameError::Headers),
        };
        if rest.len() < used {
            return Err(FrameError::Headers);
        }
        if let Some(value) = value {
            out.push((name, value));
        }
        bytes = &rest[used..];
    }
    Ok(out)
}

type ByteStream = std::pin::Pin<Box<dyn futures_util::Stream<Item = reqwest::Result<bytes::Bytes>> + Send>>;

/// Reads the frames of a response, with the idle and size limits of the other streams.
pub struct Reader {
    stream: ByteStream,
    parser: Parser,
    ready: VecDeque<Frame>,
    idle: Duration,
    received: usize,
    max_bytes: usize,
    provider: String,
}

impl Reader {
    /// Read the body of a response as an event stream.
    pub fn new(response: reqwest::Response, provider: &str, idle: Duration, max_bytes: usize) -> Self {
        Self {
            stream: Box::pin(response.bytes_stream()),
            parser: Parser::new(),
            ready: VecDeque::new(),
            idle,
            received: 0,
            max_bytes,
            provider: provider.to_string(),
        }
    }

    /// The next frame, or `None` when the server ended the stream.
    pub async fn next(&mut self, cancel: &CancellationToken) -> Result<Option<Frame>, ModelError> {
        loop {
            if let Some(frame) = self.ready.pop_front() {
                return Ok(Some(frame));
            }
            let chunk = tokio::select! {
                _ = cancel.cancelled() => return Err(ModelError::Cancelled),
                chunk = tokio::time::timeout(self.idle, self.stream.next()) => chunk,
            };
            let unavailable =
                |why: &str| ModelError::provider(ModelErrorKind::Unavailable, format!("{}: {why}", self.provider));
            match chunk {
                Err(_) => return Err(unavailable("the answer stopped coming.")),
                Ok(None) => {
                    return if self.parser.has_partial() {
                        Err(unavailable("the answer broke off in the middle of a message."))
                    } else {
                        Ok(None)
                    };
                }
                Ok(Some(Err(error))) => {
                    let detail = ranzip_core::redact_text(&error.without_url().to_string());
                    return Err(unavailable(&format!("the answer broke off ({detail}).")));
                }
                Ok(Some(Ok(bytes))) => {
                    self.received += bytes.len();
                    if self.received > self.max_bytes {
                        return Err(unavailable("the answer is larger than the limit."));
                    }
                    let frames = self.parser.push(&bytes).map_err(|e| unavailable(&format!("{e}.")))?;
                    self.ready.extend(frames);
                }
            }
        }
    }
}

/// Build a frame. For tests and fixtures.
pub fn encode(headers: &[(&str, &str)], payload: &[u8]) -> Vec<u8> {
    let mut header_bytes = Vec::new();
    for (name, value) in headers {
        header_bytes.push(name.len() as u8);
        header_bytes.extend_from_slice(name.as_bytes());
        header_bytes.push(7);
        header_bytes.extend_from_slice(&(value.len() as u16).to_be_bytes());
        header_bytes.extend_from_slice(value.as_bytes());
    }
    let total = (PRELUDE + header_bytes.len() + payload.len() + TRAILER) as u32;
    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(&(header_bytes.len() as u32).to_be_bytes());
    let prelude_crc = crc32fast::hash(&out);
    out.extend_from_slice(&prelude_crc.to_be_bytes());
    out.extend_from_slice(&header_bytes);
    out.extend_from_slice(payload);
    let crc = crc32fast::hash(&out);
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFERENCE: &str = "0000009700000057f30be03e0d3a6d6573736167652d747970650700056576656e740b3a6576656e742d74797065070011636f6e74656e74426c6f636b44656c74610d3a636f6e74656e742d747970650700106170706c69636174696f6e2f6a736f6e7b22636f6e74656e74426c6f636b496e646578223a302c2264656c7461223a7b2274657874223a2248656c6c6f227d7dd3df8db4";

    fn from_hex(text: &str) -> Vec<u8> {
        (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
    }

    fn sample(text: &str) -> Vec<u8> {
        encode(
            &[(":message-type", "event"), (":event-type", "contentBlockDelta")],
            format!("{{\"delta\":{{\"text\":\"{text}\"}}}}").as_bytes(),
        )
    }

    #[test]
    fn a_frame_made_by_an_independent_encoder_is_read_and_ours_is_byte_for_byte_the_same() {
        let bytes = from_hex(REFERENCE);
        let frames = Parser::new().push(&bytes).unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].header(":event-type"), Some("contentBlockDelta"));
        assert_eq!(frames[0].header(":message-type"), Some("event"));
        assert_eq!(frames[0].payload, br#"{"contentBlockIndex":0,"delta":{"text":"Hello"}}"#);
        let ours = encode(
            &[(":message-type", "event"), (":event-type", "contentBlockDelta"), (":content-type", "application/json")],
            br#"{"contentBlockIndex":0,"delta":{"text":"Hello"}}"#,
        );
        assert_eq!(ours, bytes);
    }

    #[test]
    fn frames_are_found_however_the_bytes_are_cut() {
        let bytes: Vec<u8> = [sample("a"), sample("b"), sample("c")].concat();
        for size in 1..=bytes.len() {
            let mut parser = Parser::new();
            let mut got = Vec::new();
            for piece in bytes.chunks(size) {
                got.extend(parser.push(piece).unwrap());
            }
            assert_eq!(got.len(), 3, "pieces of {size}");
            assert!(!parser.has_partial());
        }
    }

    #[test]
    fn hostile_bytes_are_refused_before_they_cost_anything() {
        // A length bigger than the limit is refused at once, without waiting for the rest.
        let mut huge = Vec::new();
        huge.extend_from_slice(&(MAX_FRAME as u32 + 1).to_be_bytes());
        huge.extend_from_slice(&0u32.to_be_bytes());
        huge.extend_from_slice(&crc32fast::hash(&huge).to_be_bytes());
        assert_eq!(Parser::new().push(&huge), Err(FrameError::Length));
        // Total smaller than the fixed parts, and headers longer than the frame.
        let small = encode(&[], b"");
        let mut broken = small.clone();
        broken[3] = 5;
        assert!(Parser::new().push(&broken).is_err());
        let mut longer = small.clone();
        longer[4..8].copy_from_slice(&100u32.to_be_bytes());
        assert!(Parser::new().push(&longer).is_err());
        // A flipped bit in the prelude, in the payload and in the trailer.
        for at in [9, 20, sample("x").len() - 1] {
            let mut bytes = sample("x");
            bytes[at] ^= 1;
            assert_eq!(Parser::new().push(&bytes), Err(FrameError::Checksum), "byte {at}");
        }
        // Headers that are cut short or of a type that does not exist (the checksums are made to match).
        for headers in [vec![5u8, b'a'], vec![1, b'a', 200], vec![1, b'a', 7, 0, 9, b'x']] {
            let mut frame = Vec::new();
            let total = (PRELUDE + headers.len() + TRAILER) as u32;
            frame.extend_from_slice(&total.to_be_bytes());
            frame.extend_from_slice(&(headers.len() as u32).to_be_bytes());
            frame.extend_from_slice(&crc32fast::hash(&frame).to_be_bytes());
            frame.extend_from_slice(&headers);
            frame.extend_from_slice(&crc32fast::hash(&frame).to_be_bytes());
            assert_eq!(Parser::new().push(&frame), Err(FrameError::Headers), "{headers:?}");
        }
        // Noise of any shape must never panic.
        for seed in 0..200u32 {
            let noise: Vec<u8> = (0..64).map(|i| (seed.wrapping_mul(31).wrapping_add(i * 7) % 251) as u8).collect();
            let _ = Parser::new().push(&noise);
        }
    }

    #[test]
    fn headers_of_other_types_are_read_and_left_out() {
        let mut headers = vec![4u8, b't', b'i', b'm', b'e', 8];
        headers.extend_from_slice(&[0; 8]);
        headers.extend_from_slice(&[1, b'b', 0, 1, b'n', 4, 0, 0, 0, 7, 1, b's', 7, 0, 2, b'o', b'k']);
        let total = (PRELUDE + headers.len() + TRAILER) as u32;
        let mut frame = Vec::new();
        frame.extend_from_slice(&total.to_be_bytes());
        frame.extend_from_slice(&(headers.len() as u32).to_be_bytes());
        frame.extend_from_slice(&crc32fast::hash(&frame).to_be_bytes());
        frame.extend_from_slice(&headers);
        frame.extend_from_slice(&crc32fast::hash(&frame).to_be_bytes());
        let frames = Parser::new().push(&frame).unwrap();
        assert_eq!(frames[0].headers, vec![("s".to_string(), "ok".to_string())]);
    }
}

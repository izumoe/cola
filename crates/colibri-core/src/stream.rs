//! Incremental streaming parser supporting NDJSON and SSE `data: ...` frames.

use crate::models::Message;
use serde::{Deserialize, Serialize};

/// Events emitted by Colibri's real-time channel stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum StreamEvent {
    MessageCreated {
        message: Message,
    },
    MessageUpdated {
        message_id: String,
        text: String,
        updated_at_iso: String,
    },
    ReactionToggled {
        message_id: String,
        emoji: String,
        actor_did: String,
    },
    ChannelSynced {
        channel_id: String,
        cursor: String,
    },
}

/// Non-fatal parse error recorded when a single malformed frame is skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamParseError {
    pub raw_line: String,
    pub message: String,
}

/// Output returned from feeding a byte chunk into [`StreamEventParser`].
#[derive(Debug, Default)]
pub struct ParseOutput {
    pub events: Vec<StreamEvent>,
    pub skipped_errors: Vec<StreamParseError>,
}

/// Stateful line-oriented parser handling arbitrary UTF-8 and frame chunk boundaries.
#[derive(Debug, Default)]
pub struct StreamEventParser {
    pending_bytes: Vec<u8>,
    sse_data_lines: Vec<String>,
}

impl StreamEventParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Push raw bytes from a socket/HTTP chunk and emit all completed events.
    pub fn push_chunk(&mut self, chunk: &[u8]) -> ParseOutput {
        self.pending_bytes.extend_from_slice(chunk);
        let mut output = ParseOutput::default();

        while let Some(newline_idx) = self.pending_bytes.iter().position(|&b| b == b'\n') {
            let mut line_bytes: Vec<u8> = self.pending_bytes.drain(..=newline_idx).collect();
            if line_bytes.last() == Some(&b'\n') {
                line_bytes.pop();
            }
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }

            let line = match String::from_utf8(line_bytes) {
                Ok(s) => s,
                Err(err) => {
                    let lossy = String::from_utf8_lossy(err.as_bytes()).into_owned();
                    output.skipped_errors.push(StreamParseError {
                        raw_line: lossy,
                        message: format!("invalid utf-8 frame: {err}"),
                    });
                    continue;
                }
            };

            self.process_line(line, &mut output);
        }

        output
    }

    /// Flush any remaining buffered SSE event or unterminated NDJSON line at EOF.
    pub fn flush(&mut self) -> ParseOutput {
        let mut output = ParseOutput::default();
        if !self.pending_bytes.is_empty() {
            let mut remaining = std::mem::take(&mut self.pending_bytes);
            if remaining.last() == Some(&b'\r') {
                remaining.pop();
            }
            match String::from_utf8(remaining) {
                Ok(line) => self.process_line(line, &mut output),
                Err(err) => output.skipped_errors.push(StreamParseError {
                    raw_line: String::from_utf8_lossy(err.as_bytes()).into_owned(),
                    message: format!("invalid utf-8 trailing frame: {err}"),
                }),
            }
        }
        self.flush_sse_buffer(&mut output);
        output
    }

    fn process_line(&mut self, line: String, output: &mut ParseOutput) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            self.flush_sse_buffer(output);
            return;
        }
        if trimmed.starts_with(':') || trimmed.starts_with("id:") || trimmed.starts_with("retry:") {
            return;
        }
        if let Some(event_name) = trimmed.strip_prefix("event:") {
            let _ = event_name;
            return;
        }
        if let Some(rest) = trimmed.strip_prefix("data:") {
            self.sse_data_lines.push(rest.trim_start().to_string());
            return;
        }

        // Plain NDJSON line (flush any preceding SSE data first to keep ordering).
        self.flush_sse_buffer(output);
        Self::decode_json(trimmed, output);
    }

    fn flush_sse_buffer(&mut self, output: &mut ParseOutput) {
        if self.sse_data_lines.is_empty() {
            return;
        }
        let payload = self.sse_data_lines.join("\n");
        self.sse_data_lines.clear();
        if !payload.trim().is_empty() {
            Self::decode_json(&payload, output);
        }
    }

    fn decode_json(raw: &str, output: &mut ParseOutput) {
        match serde_json::from_str::<StreamEvent>(raw) {
            Ok(event) => output.events.push(event),
            Err(err) => output.skipped_errors.push(StreamParseError {
                raw_line: raw.to_string(),
                message: err.to_string(),
            }),
        }
    }
}

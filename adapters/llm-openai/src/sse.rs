//! Bounded, line-oriented server-sent events.
//!
//! Only `data:` payloads are surfaced: comments, event names, ids and blank
//! separators are framing this transport does not need. A line that never
//! terminates is a protocol fault, not an invitation to buffer without bound.

use nai_contracts::workbench::WorkbenchError as Error;

/// Longest accepted unterminated line. The absolute audio cap is 1 MiB, which
/// a single base64 `data:` line encodes in under 1.4 MiB.
pub const MAX_LINE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Default)]
pub struct Decoder {
    pending: Vec<u8>,
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends one transport chunk. The unterminated tail stays buffered.
    pub fn push(&mut self, chunk: &[u8]) {
        self.pending.extend_from_slice(chunk);
    }

    /// Next complete `data:` payload, or `Ok(None)` when the buffer holds no
    /// complete line yet.
    pub fn next_data(&mut self) -> Result<Option<String>, Error> {
        loop {
            let Some(end) = self.pending.iter().position(|byte| *byte == b'\n') else {
                if self.pending.len() > MAX_LINE_BYTES {
                    return Err(Error::ProtocolError);
                }
                return Ok(None);
            };
            let mut line: Vec<u8> = self.pending.drain(..=end).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            if line.is_empty() || line[0] == b':' {
                continue;
            }
            let Some(payload) = line.strip_prefix(b"data:") else {
                continue;
            };
            let payload = payload.strip_prefix(b" ").unwrap_or(payload);
            if payload.is_empty() {
                continue;
            }
            return std::str::from_utf8(payload)
                .map(|text| Some(text.to_owned()))
                .map_err(|_| Error::ProtocolError);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payloads(chunks: &[&[u8]]) -> Result<Vec<String>, Error> {
        let mut decoder = Decoder::new();
        let mut out = Vec::new();
        for chunk in chunks {
            decoder.push(chunk);
            while let Some(payload) = decoder.next_data()? {
                out.push(payload);
            }
        }
        Ok(out)
    }

    #[test]
    fn splits_lines_across_chunks_and_keeps_only_data_payloads() {
        let events = payloads(&[
            b"event: speech.audio.delta\r\n",
            b"id: 1\n",
            b": keep-alive\n",
            b"\n",
            b"data: {\"type\":\"speech.audio.delta\"}\n\n",
            b"data:{\"type\":\"speech.audio.done\"}\n",
            b"data: [DONE]\n",
        ])
        .unwrap();
        assert_eq!(
            events,
            [
                "{\"type\":\"speech.audio.delta\"}",
                "{\"type\":\"speech.audio.done\"}",
                "[DONE]"
            ]
        );
    }

    #[test]
    fn a_line_split_mid_payload_stays_buffered_until_it_completes() {
        let mut decoder = Decoder::new();
        decoder.push(b"data: {\"type\":");
        assert_eq!(decoder.next_data().unwrap(), None);
        decoder.push(b"\"x\"}\n");
        assert_eq!(
            decoder.next_data().unwrap().as_deref(),
            Some("{\"type\":\"x\"}")
        );
        assert_eq!(decoder.next_data().unwrap(), None);
    }

    #[test]
    fn malformed_framing_is_rejected_without_growing_past_the_bound() {
        assert_eq!(
            payloads(&[b"data: \xff\xfe\n"]).err(),
            Some(Error::ProtocolError)
        );
        let mut decoder = Decoder::new();
        decoder.push(&vec![b'a'; MAX_LINE_BYTES + 1]);
        assert_eq!(decoder.next_data().err(), Some(Error::ProtocolError));
    }
}

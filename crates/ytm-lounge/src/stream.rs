//! Incremental decoder for the Lounge bind long-poll stream.
//!
//! The bind endpoint streams length-prefixed chunks:
//!
//! ```text
//! 270
//! [[0,["c","sid",...]]
//! ,[1,["S","gsessionid"]]
//! ,[2,["loungeStatus",{}]]
//! ]
//! ```
//!
//! Each chunk is `<byte-length>\n<that many bytes of a JSON array>`. The JSON is
//! an array of `[aid, [eventName, ...args]]` tuples. Chunks arrive over time and
//! may be split across TCP reads, so [`ChunkDecoder`] buffers bytes and yields
//! complete chunks as they become available.

use serde_json::Value;

use crate::error::LoungeError;

/// One decoded event: its array id (`aid`), name, and remaining arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct RawEvent {
    /// Monotonic array id assigned by the server; used to resume after reconnect.
    pub aid: i64,
    /// Event name, e.g. `"nowPlaying"`, `"onStateChange"`.
    pub name: String,
    /// Arguments following the name (usually a single JSON object).
    pub args: Vec<Value>,
}

/// Buffers raw bytes from the bind stream and extracts complete chunks.
#[derive(Debug, Default)]
pub struct ChunkDecoder {
    buf: Vec<u8>,
}

impl ChunkDecoder {
    /// Creates an empty decoder.
    pub fn new() -> Self {
        ChunkDecoder { buf: Vec::new() }
    }

    /// Feeds newly received bytes into the decoder.
    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    /// Extracts the next complete chunk's JSON payload, or `None` if the buffer
    /// does not yet hold a full chunk.
    pub fn next_chunk(&mut self) -> Result<Option<String>, LoungeError> {
        loop {
            // Locate the newline that terminates the length prefix.
            let Some(nl) = self.buf.iter().position(|&b| b == b'\n') else {
                return Ok(None);
            };

            let prefix = std::str::from_utf8(&self.buf[..nl])
                .map_err(|e| LoungeError::Parse(format!("invalid length prefix: {e}")))?
                .trim();

            // Skip blank lines (streams can start with or interleave newlines).
            if prefix.is_empty() {
                self.buf.drain(..=nl);
                continue;
            }

            let len: usize = prefix
                .parse()
                .map_err(|_| LoungeError::Parse(format!("bad chunk length {prefix:?}")))?;

            let body_start = nl + 1;
            if self.buf.len() < body_start + len {
                return Ok(None); // wait for more bytes
            }

            let body = self.buf[body_start..body_start + len].to_vec();
            self.buf.drain(..body_start + len);

            let json = String::from_utf8(body)
                .map_err(|e| LoungeError::Parse(format!("invalid chunk body: {e}")))?;
            return Ok(Some(json));
        }
    }
}

/// Parses a chunk's JSON array into [`RawEvent`]s.
pub fn parse_chunk(json: &str) -> Result<Vec<RawEvent>, LoungeError> {
    let arrays: Vec<Value> =
        serde_json::from_str(json).map_err(|e| LoungeError::Parse(e.to_string()))?;

    let mut events = Vec::with_capacity(arrays.len());
    for entry in arrays {
        let Some(pair) = entry.as_array() else {
            continue;
        };
        if pair.len() < 2 {
            continue;
        }
        let aid = pair[0].as_i64().unwrap_or(-1);
        let Some(inner) = pair[1].as_array() else {
            continue;
        };
        if inner.is_empty() {
            continue;
        }
        let Some(name) = inner[0].as_str() else {
            continue;
        };
        events.push(RawEvent {
            aid,
            name: name.to_string(),
            args: inner[1..].to_vec(),
        });
    }
    Ok(events)
}

/// Returns the highest `aid` among `events`, or `current` if none is greater.
pub fn max_aid(events: &[RawEvent], current: i64) -> i64 {
    events.iter().map(|e| e.aid).fold(current, i64::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The JSON body of the initial bind response (mirrors ytcast's
    /// `TestExtractSessionIds` shape).
    fn bind_body() -> String {
        "[[0,[\"c\",\"sid-foo-bar-baz\",\"\",8]]\n\
,[1,[\"S\",\"gsessionid-foo-bar-baz\"]]\n\
,[2,[\"loungeStatus\",{}]]\n\
,[3,[\"playlistModified\",{}]]\n\
,[4,[\"onAutoplayModeChanged\",{\"autoplayMode\":\"UNSUPPORTED\"}]]\n\
,[5,[\"onPlaylistModeChanged\",{\"shuffleEnabled\":\"false\",\"loopEnabled\":\"false\"}]]\n]"
            .to_string()
    }

    /// The full length-prefixed chunk as it appears on the wire.
    fn bind_fixture() -> Vec<u8> {
        let body = bind_body();
        format!("{}\n{}", body.len(), body).into_bytes()
    }

    #[test]
    fn decodes_single_chunk() {
        let full = bind_fixture();
        let mut dec = ChunkDecoder::new();
        dec.push(&full);
        let chunk = dec.next_chunk().unwrap().expect("one chunk");
        let events = parse_chunk(&chunk).unwrap();

        assert_eq!(events[0].name, "c");
        assert_eq!(events[0].aid, 0);
        assert_eq!(events[0].args[0], Value::from("sid-foo-bar-baz"));
        assert_eq!(events[1].name, "S");
        assert_eq!(events[1].args[0], Value::from("gsessionid-foo-bar-baz"));
        assert_eq!(events[2].name, "loungeStatus");
        assert_eq!(max_aid(&events, -1), 5);

        // No trailing chunk.
        assert_eq!(dec.next_chunk().unwrap(), None);
    }

    #[test]
    fn decodes_across_split_reads() {
        let full = bind_fixture();
        let mut dec = ChunkDecoder::new();

        // Feed the stream a few bytes at a time; a chunk only appears once
        // complete.
        let mut produced = None;
        for byte in full.chunks(7) {
            dec.push(byte);
            if let Some(chunk) = dec.next_chunk().unwrap() {
                produced = Some(chunk);
            }
        }
        let chunk = produced.expect("chunk assembled from split reads");
        let events = parse_chunk(&chunk).unwrap();
        assert_eq!(events.len(), 6);
        assert_eq!(events[0].name, "c");
    }

    #[test]
    fn decodes_multiple_chunks_in_sequence() {
        // Two small chunks back to back, like later long-poll pushes.
        let c1 = "[[6,[\"onStateChange\",{\"state\":\"1\"}]]\n]";
        let c2 = "[[7,[\"nowPlaying\",{\"videoId\":\"abc\"}]]\n]";
        let stream = format!("{}\n{}\n{}\n{}", c1.len(), c1, c2.len(), c2);

        let mut dec = ChunkDecoder::new();
        dec.push(stream.as_bytes());

        let e1 = parse_chunk(&dec.next_chunk().unwrap().unwrap()).unwrap();
        assert_eq!(e1[0].aid, 6);
        assert_eq!(e1[0].name, "onStateChange");

        let e2 = parse_chunk(&dec.next_chunk().unwrap().unwrap()).unwrap();
        assert_eq!(e2[0].aid, 7);
        assert_eq!(e2[0].name, "nowPlaying");

        assert_eq!(dec.next_chunk().unwrap(), None);
    }

    #[test]
    fn skips_blank_leading_lines() {
        let body = "[[0,[\"noop\",{}]]\n]";
        let stream = format!("\n\n{}\n{}", body.len(), body);
        let mut dec = ChunkDecoder::new();
        dec.push(stream.as_bytes());
        let events = parse_chunk(&dec.next_chunk().unwrap().unwrap()).unwrap();
        assert_eq!(events[0].name, "noop");
    }

    #[test]
    fn bad_length_prefix_errors() {
        let mut dec = ChunkDecoder::new();
        dec.push(b"notanumber\n[]");
        assert!(dec.next_chunk().is_err());
    }

    #[test]
    fn new_decoder_discards_partial_previous_response() {
        let first = "[[1,[\"partial\",{}]]\n]";
        let second = "[[2,[\"fresh\",{}]]\n]";

        let mut dropped = ChunkDecoder::new();
        let partial = format!("{}\n", first.len());
        dropped.push(partial.as_bytes());
        assert_eq!(dropped.next_chunk().unwrap(), None);

        let mut fresh = ChunkDecoder::new();
        fresh.push(format!("{}\n{}", second.len(), second).as_bytes());
        let events = parse_chunk(&fresh.next_chunk().unwrap().unwrap()).unwrap();
        assert_eq!(events[0].aid, 2);
        assert_eq!(events[0].name, "fresh");
    }
}

//! Parsing support for the InnerTube `player` endpoint.

use serde::Serialize;
use serde_json::Value;

use crate::error::{Error, Result};

/// A resolved audio stream candidate from the `player` endpoint.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerStream {
    /// Direct media URL when InnerTube exposed one.
    pub url: Option<String>,
    /// MIME type and codecs reported for the selected audio format.
    pub mime_type: String,
    /// YouTube format id for the selected audio stream.
    pub itag: u32,
    /// Audio bitrate in bits per second.
    pub bitrate: u32,
    /// Approximate media duration in milliseconds, when reported.
    pub approx_duration_ms: Option<u64>,
    /// Audio sample rate in hertz, when reported.
    pub audio_sample_rate: Option<u32>,
    /// `true` when the response exposed only SABR/ranged stream metadata.
    pub sabr_only: bool,
    /// Best-effort heuristic: SABR-only player responses often mean a PO Token
    /// was expected for direct GVS URLs, but this is not a protocol guarantee.
    pub requires_po_token: bool,
    /// `true` when the format used `signatureCipher`; the URL is only the
    /// undeciphered base URL and will not play until the signature is applied.
    pub signature_cipher: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct PlayerFailure {
    pub(crate) status: String,
    pub(crate) reason: String,
}

#[derive(Debug, Clone)]
pub(crate) enum PlayerParseOutcome {
    Stream(PlayerStream),
    DeadEnd(PlayerFailure),
}

pub(crate) fn parse_player_response(
    root: &Value,
    allow_sabr_stream: bool,
) -> Result<PlayerParseOutcome> {
    let status = root
        .pointer("/playabilityStatus/status")
        .and_then(Value::as_str)
        .unwrap_or("UNKNOWN");
    if status != "OK" {
        return Err(Error::PlayabilityError {
            status: status.to_owned(),
            reason: playability_reason(root, status),
        });
    }

    let Some(formats) = root
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)
    else {
        return Ok(PlayerParseOutcome::DeadEnd(PlayerFailure {
            status: "NO_STREAMING_DATA".to_owned(),
            reason: "player response did not include adaptive audio formats".to_owned(),
        }));
    };

    let mut audio = formats
        .iter()
        .filter(|format| {
            format
                .get("mimeType")
                .and_then(Value::as_str)
                .is_some_and(|mime| mime.starts_with("audio/"))
        })
        .collect::<Vec<_>>();
    if audio.is_empty() {
        return Ok(PlayerParseOutcome::DeadEnd(PlayerFailure {
            status: "NO_AUDIO_FORMATS".to_owned(),
            reason: "player response did not include audio-only formats".to_owned(),
        }));
    }

    audio.sort_by_key(|format| std::cmp::Reverse(number_u64(format.get("bitrate")).unwrap_or(0)));
    // Prefer AAC (141=256k, 140=128k) over Opus/WebM (251): the app plays
    // resolved streams in an HTMLAudioElement, and WKWebView (macOS Safari
    // engine) can't decode Opus-in-WebM. Opus stays as a last-resort fallback.
    let chosen = [141, 140, 251]
        .iter()
        .find_map(|itag| {
            audio
                .iter()
                .copied()
                .find(|format| number_u64(format.get("itag")) == Some(*itag))
        })
        .unwrap_or(audio[0]);

    if let Some(url) = chosen.get("url").and_then(Value::as_str) {
        return Ok(PlayerParseOutcome::Stream(stream_from_format(
            chosen,
            Some(url.to_owned()),
            false,
            false,
            false,
        )));
    }

    if let Some(cipher) = chosen.get("signatureCipher").and_then(Value::as_str) {
        let url = signature_cipher_url(cipher);
        return Ok(PlayerParseOutcome::Stream(stream_from_format(
            chosen, url, true, false, false,
        )));
    }

    if allow_sabr_stream {
        // In 2026, structurally SABR-only responses with no per-format direct
        // or cipher URL are YouTube's observable signal that a PO Token may be
        // required. Treat this as a heuristic so callers can explain the mode.
        return Ok(PlayerParseOutcome::Stream(stream_from_format(
            chosen, None, false, true, true,
        )));
    }

    let reason = if root
        .pointer("/streamingData/serverAbrStreamingUrl")
        .and_then(Value::as_str)
        .is_some()
    {
        "player response exposed SABR streaming only".to_owned()
    } else {
        "selected audio format did not include a direct or cipher URL".to_owned()
    };
    Ok(PlayerParseOutcome::DeadEnd(PlayerFailure {
        status: "SABR_ONLY".to_owned(),
        reason,
    }))
}

fn stream_from_format(
    format: &Value,
    url: Option<String>,
    signature_cipher: bool,
    sabr_only: bool,
    requires_po_token: bool,
) -> PlayerStream {
    PlayerStream {
        url,
        mime_type: format
            .get("mimeType")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        itag: number_u64(format.get("itag")).unwrap_or(0) as u32,
        bitrate: number_u64(format.get("bitrate")).unwrap_or(0) as u32,
        approx_duration_ms: number_u64(format.get("approxDurationMs")),
        audio_sample_rate: number_u64(format.get("audioSampleRate")).map(|n| n as u32),
        sabr_only,
        requires_po_token,
        signature_cipher,
    }
}

fn number_u64(value: Option<&Value>) -> Option<u64> {
    match value? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn signature_cipher_url(cipher: &str) -> Option<String> {
    let mut url = None;
    let mut _signature = None;
    let mut _signature_param = None;
    for pair in cipher.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        match key {
            "url" => url = percent_decode(value),
            "s" => _signature = percent_decode(value),
            "sp" => _signature_param = percent_decode(value),
            _ => {}
        }
    }
    url
}

fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        match bytes[idx] {
            b'+' => {
                out.push(b' ');
                idx += 1;
            }
            b'%' if idx + 2 < bytes.len() => {
                let high = hex_value(bytes[idx + 1])?;
                let low = hex_value(bytes[idx + 2])?;
                out.push((high << 4) | low);
                idx += 3;
            }
            b => {
                out.push(b);
                idx += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn playability_reason(root: &Value, status: &str) -> String {
    root.pointer("/playabilityStatus/reason")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| {
            root.pointer("/playabilityStatus/errorScreen")
                .and_then(text_from_value)
        })
        .unwrap_or_else(|| status.to_owned())
}

fn text_from_value(value: &Value) -> Option<String> {
    if let Some(text) = value.get("simpleText").and_then(Value::as_str) {
        return Some(text.to_owned());
    }
    if let Some(runs) = value.get("runs").and_then(Value::as_array) {
        let text = runs
            .iter()
            .filter_map(|run| run.get("text").and_then(Value::as_str))
            .collect::<String>();
        if !text.is_empty() {
            return Some(text);
        }
    }
    match value {
        Value::Array(items) => items.iter().find_map(text_from_value),
        Value::Object(map) => map.values().find_map(text_from_value),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn load(name: &str) -> Value {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("reading fixture {path}: {e}"));
        serde_json::from_str(&text).expect("valid json fixture")
    }

    #[test]
    fn parses_direct_url_audio_format() {
        let root = load("player_direct_url.json");
        let PlayerParseOutcome::Stream(stream) =
            parse_player_response(&root, false).expect("player parses")
        else {
            panic!("expected stream");
        };
        assert_eq!(stream.itag, 140); // AAC preferred over the 251 opus in the fixture
        assert!(stream.url.as_deref().unwrap_or("").starts_with("https://"));
        assert!(!stream.signature_cipher);
        assert!(!stream.sabr_only);
    }

    #[test]
    fn parses_signature_cipher_base_url() {
        let root = load("player_signature_cipher.json");
        let PlayerParseOutcome::Stream(stream) =
            parse_player_response(&root, false).expect("player parses")
        else {
            panic!("expected stream");
        };
        assert_eq!(stream.itag, 141);
        assert!(stream.signature_cipher);
        let url = stream.url.expect("base url");
        assert!(url.starts_with("https://rr1---sn.example/videoplayback"));
        assert!(!url.contains("signatureCipher"));
        assert!(!url.contains("s=encrypted"));
    }

    #[test]
    fn parses_sabr_only_audio_format() {
        let root = load("player_sabr_only.json");
        let PlayerParseOutcome::Stream(stream) =
            parse_player_response(&root, true).expect("player parses")
        else {
            panic!("expected stream");
        };
        assert!(stream.sabr_only);
        assert!(stream.requires_po_token);
        assert_eq!(stream.url, None);
    }

    #[test]
    fn surfaces_playability_error() {
        let root = load("player_login_required.json");
        let err = parse_player_response(&root, false).expect_err("playability should fail");
        match err {
            Error::PlayabilityError { status, reason } => {
                assert_eq!(status, "LOGIN_REQUIRED");
                assert!(reason.contains("Sign in"));
            }
            other => panic!("unexpected error: {other}"),
        }
    }
}

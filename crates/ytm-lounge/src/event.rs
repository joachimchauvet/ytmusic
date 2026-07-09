//! Typed Lounge events parsed from the bind stream.

use serde_json::Value;

use crate::stream::RawEvent;

/// Player state as reported by the Lounge API (YouTube IFrame player states).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    /// `-1`: not started.
    Unstarted,
    /// `0`: ended.
    Ended,
    /// `1`: playing.
    Playing,
    /// `2`: paused.
    Paused,
    /// `3`: buffering.
    Buffering,
    /// `5`: video cued.
    Cued,
    /// Any other/unrecognized numeric state.
    Unknown(i32),
}

impl PlaybackState {
    /// Maps a numeric player-state code to a [`PlaybackState`].
    pub fn from_code(code: i32) -> PlaybackState {
        match code {
            -1 => PlaybackState::Unstarted,
            0 => PlaybackState::Ended,
            1 => PlaybackState::Playing,
            2 => PlaybackState::Paused,
            3 => PlaybackState::Buffering,
            5 => PlaybackState::Cued,
            other => PlaybackState::Unknown(other),
        }
    }
}

/// A typed event emitted on the Lounge session's broadcast channel.
///
/// Unknown events map to [`LoungeEvent::Raw`] rather than being dropped or
/// causing an error, so the protocol can evolve without breaking the client.
#[derive(Debug, Clone, PartialEq)]
pub enum LoungeEvent {
    /// The currently playing (or about-to-play) video changed.
    NowPlaying {
        /// Video id, if present.
        video_id: Option<String>,
        /// Current playback position in seconds.
        current_time: f64,
        /// Total duration in seconds.
        duration: f64,
        /// Player state.
        state: PlaybackState,
        /// Queue/playlist id, if present.
        list_id: Option<String>,
    },
    /// Playback position/state changed for the current video.
    StateChange {
        /// Current playback position in seconds.
        current_time: f64,
        /// Total duration in seconds.
        duration: f64,
        /// Player state.
        state: PlaybackState,
    },
    /// The volume or mute state changed.
    VolumeChanged {
        /// Volume, `0..=100`.
        volume: u8,
        /// Mute state.
        muted: bool,
    },
    /// The queue was modified.
    PlaylistModified {
        /// Video ids currently in the queue.
        video_ids: Vec<String>,
        /// Index of the current video, if reported.
        current_index: Option<i32>,
        /// Playlist id, if reported.
        list_id: Option<String>,
    },
    /// Lounge status update (connected devices, etc.). Carries the raw payload.
    LoungeStatus(Value),
    /// The screen/session disconnected.
    Disconnected,
    /// Any event not otherwise modeled.
    Raw {
        /// Event name.
        name: String,
        /// Event arguments.
        args: Vec<Value>,
    },
}

impl LoungeEvent {
    /// Converts a decoded [`RawEvent`] into a typed [`LoungeEvent`]. Never fails:
    /// unrecognized events become [`LoungeEvent::Raw`].
    pub fn from_raw(raw: &RawEvent) -> Option<LoungeEvent> {
        let obj = raw.args.first();
        match raw.name.as_str() {
            // Session-id bootstrap events are handled by the session layer, not
            // surfaced to consumers.
            "c" | "S" => None,
            "nowPlaying" => {
                let o = obj;
                Some(LoungeEvent::NowPlaying {
                    video_id: get_str(o, "videoId"),
                    current_time: get_num(o, "currentTime"),
                    duration: get_num(o, "duration"),
                    state: PlaybackState::from_code(get_num(o, "state") as i32),
                    list_id: get_str(o, "listId"),
                })
            }
            "onStateChange" => Some(LoungeEvent::StateChange {
                current_time: get_num(obj, "currentTime"),
                duration: get_num(obj, "duration"),
                state: PlaybackState::from_code(get_num(obj, "state") as i32),
            }),
            "onVolumeChanged" => Some(LoungeEvent::VolumeChanged {
                volume: get_num(obj, "volume") as u8,
                muted: get_bool(obj, "muted"),
            }),
            "playlistModified" => Some(LoungeEvent::PlaylistModified {
                video_ids: get_csv(obj, "videoIds"),
                current_index: obj
                    .and_then(|o| o.get("currentIndex"))
                    .and_then(as_i32),
                list_id: get_str(obj, "listId"),
            }),
            "loungeStatus" => Some(LoungeEvent::LoungeStatus(
                obj.cloned().unwrap_or(Value::Null),
            )),
            "loungeScreenDisconnected" | "onScreenDisconnected" => Some(LoungeEvent::Disconnected),
            _ => Some(LoungeEvent::Raw {
                name: raw.name.clone(),
                args: raw.args.clone(),
            }),
        }
    }
}

/// Reads a string field, tolerating that Lounge encodes most values as strings.
fn get_str(obj: Option<&Value>, key: &str) -> Option<String> {
    let v = obj?.get(key)?;
    match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::String(_) | Value::Null => None,
        other => Some(other.to_string()),
    }
}

/// Reads a numeric field that may be encoded as a JSON number or a string.
fn get_num(obj: Option<&Value>, key: &str) -> f64 {
    let Some(v) = obj.and_then(|o| o.get(key)) else {
        return 0.0;
    };
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(s) => s.parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn as_i32(v: &Value) -> Option<i32> {
    match v {
        Value::Number(n) => n.as_i64().map(|n| n as i32),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

/// Reads a boolean field that may be a real bool or a `"true"`/`"false"` string.
fn get_bool(obj: Option<&Value>, key: &str) -> bool {
    match obj.and_then(|o| o.get(key)) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s == "true",
        _ => false,
    }
}

/// Reads a comma-separated id list field into a vector.
fn get_csv(obj: Option<&Value>, key: &str) -> Vec<String> {
    match obj.and_then(|o| o.get(key)) {
        Some(Value::String(s)) if !s.is_empty() => {
            s.split(',').map(|p| p.to_string()).collect()
        }
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn raw(name: &str, arg: Value) -> RawEvent {
        RawEvent {
            aid: 0,
            name: name.to_string(),
            args: vec![arg],
        }
    }

    #[test]
    fn parses_now_playing_with_string_fields() {
        let ev = LoungeEvent::from_raw(&raw(
            "nowPlaying",
            json!({"videoId":"abc123","currentTime":"12.5","duration":"200","state":"1","listId":"PL1"}),
        ))
        .unwrap();
        assert_eq!(
            ev,
            LoungeEvent::NowPlaying {
                video_id: Some("abc123".into()),
                current_time: 12.5,
                duration: 200.0,
                state: PlaybackState::Playing,
                list_id: Some("PL1".into()),
            }
        );
    }

    #[test]
    fn parses_state_change() {
        let ev = LoungeEvent::from_raw(&raw(
            "onStateChange",
            json!({"currentTime":"3","duration":"180","state":"2"}),
        ))
        .unwrap();
        assert_eq!(
            ev,
            LoungeEvent::StateChange {
                current_time: 3.0,
                duration: 180.0,
                state: PlaybackState::Paused,
            }
        );
    }

    #[test]
    fn parses_volume_changed() {
        let ev = LoungeEvent::from_raw(&raw("onVolumeChanged", json!({"volume":"55","muted":"false"})))
            .unwrap();
        assert_eq!(
            ev,
            LoungeEvent::VolumeChanged {
                volume: 55,
                muted: false
            }
        );
    }

    #[test]
    fn parses_playlist_modified_csv() {
        let ev = LoungeEvent::from_raw(&raw(
            "playlistModified",
            json!({"videoIds":"a,b,c","currentIndex":"1","listId":"PLx"}),
        ))
        .unwrap();
        assert_eq!(
            ev,
            LoungeEvent::PlaylistModified {
                video_ids: vec!["a".into(), "b".into(), "c".into()],
                current_index: Some(1),
                list_id: Some("PLx".into()),
            }
        );
    }

    #[test]
    fn session_id_events_are_filtered() {
        assert_eq!(LoungeEvent::from_raw(&raw("c", json!("sid"))), None);
        assert_eq!(LoungeEvent::from_raw(&raw("S", json!("gsession"))), None);
    }

    #[test]
    fn unknown_event_becomes_raw() {
        let ev = LoungeEvent::from_raw(&raw("someNewEvent", json!({"x":1}))).unwrap();
        match ev {
            LoungeEvent::Raw { name, .. } => assert_eq!(name, "someNewEvent"),
            other => panic!("expected Raw, got {other:?}"),
        }
    }

    #[test]
    fn disconnect_event() {
        assert_eq!(
            LoungeEvent::from_raw(&raw("loungeScreenDisconnected", json!({}))),
            Some(LoungeEvent::Disconnected)
        );
    }
}

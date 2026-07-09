//! Parsing for the `next` endpoint (watch / radio queue).

use serde_json::Value;

use super::{parse_artist_album_runs, parse_duration, thumbnail_url};
use crate::model::QueueTrack;

/// Find the `playlistPanelRenderer.contents` list anywhere in a `next`
/// response (its position varies with the two-column vs single-column layout).
fn panel_contents(root: &Value) -> Option<&Vec<Value>> {
    fn walk(v: &Value) -> Option<&Vec<Value>> {
        match v {
            Value::Object(map) => {
                if let Some(panel) = map.get("playlistPanelRenderer") {
                    if let Some(c) = panel.get("contents").and_then(Value::as_array) {
                        return Some(c);
                    }
                }
                map.values().find_map(walk)
            }
            Value::Array(arr) => arr.iter().find_map(walk),
            _ => None,
        }
    }
    walk(root)
}

fn parse_queue_item(v: &Value) -> Option<QueueTrack> {
    let r = v.get("playlistPanelVideoRenderer")?;
    let video_id = r.get("videoId").and_then(Value::as_str)?.to_owned();
    let title = r
        .get("title")
        .and_then(super::run_text)
        .unwrap_or_default()
        .to_owned();
    let byline = r
        .get("longBylineText")
        .or_else(|| r.get("shortBylineText"));
    let artists = byline
        .and_then(|b| b.get("runs"))
        .and_then(Value::as_array)
        .map(|runs| parse_artist_album_runs(runs).0)
        .unwrap_or_default();
    let duration_secs = r
        .get("lengthText")
        .and_then(super::run_text)
        .and_then(parse_duration);
    Some(QueueTrack {
        video_id,
        title,
        artists,
        duration_secs,
        thumbnail_url: thumbnail_url(r),
    })
}

/// Parse a `next` response into the up-next/radio queue.
pub(crate) fn parse_watch_queue(root: &Value) -> Vec<QueueTrack> {
    panel_contents(root)
        .map(|items| items.iter().filter_map(parse_queue_item).collect())
        .unwrap_or_default()
}

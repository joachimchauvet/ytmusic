//! Parsers that turn InnerTube's deeply nested renderer JSON into the clean
//! [`crate::model`] types.
//!
//! InnerTube responses are large trees of `*Renderer` objects. Rather than
//! model every renderer with serde, we navigate the [`serde_json::Value`] tree
//! with a handful of small helpers kept here, and keep the endpoint-specific
//! logic in the submodules.

pub(crate) mod browse;
pub(crate) mod search;
pub(crate) mod watch;

use serde_json::Value;

use crate::model::{AlbumRef, ArtistRef};

/// Get the text of the first run: `<v>.runs[0].text`.
pub(crate) fn run_text(v: &Value) -> Option<&str> {
    v.pointer("/runs/0/text").and_then(Value::as_str)
}

/// Concatenate the text of every run in `<v>.runs`.
pub(crate) fn runs_text(v: &Value) -> Option<String> {
    let runs = v.get("runs")?.as_array()?;
    let mut s = String::new();
    for r in runs {
        if let Some(t) = r.get("text").and_then(Value::as_str) {
            s.push_str(t);
        }
    }
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Highest-resolution thumbnail URL from a `thumbnail` object. Accepts either a
/// bare `{ "thumbnails": [...] }` or the `musicThumbnailRenderer` wrapper.
pub(crate) fn thumbnail_url(v: &Value) -> Option<String> {
    let list = v
        .pointer("/thumbnails")
        .or_else(|| v.pointer("/thumbnail/thumbnails"))
        .or_else(|| v.pointer("/musicThumbnailRenderer/thumbnail/thumbnails"))
        .or_else(|| v.pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails"))
        .and_then(Value::as_array)?;
    // Thumbnails are ordered smallest-first; take the last (largest).
    list.last()
        .or_else(|| list.first())
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// Parse a `M:SS` / `H:MM:SS` duration string into seconds.
pub(crate) fn parse_duration(s: &str) -> Option<u32> {
    let mut secs: u32 = 0;
    let mut any = false;
    for part in s.trim().split(':') {
        let n: u32 = part.trim().parse().ok()?;
        secs = secs.checked_mul(60)?.checked_add(n)?;
        any = true;
    }
    if any {
        Some(secs)
    } else {
        None
    }
}

/// `true` if a string looks like a `M:SS` duration.
pub(crate) fn looks_like_duration(s: &str) -> bool {
    let s = s.trim();
    !s.is_empty()
        && s.contains(':')
        && s.chars().all(|c| c.is_ascii_digit() || c == ':')
}

/// The `browseId` reachable from a run/item's `navigationEndpoint`.
pub(crate) fn nav_browse_id(v: &Value) -> Option<&str> {
    v.pointer("/navigationEndpoint/browseEndpoint/browseId")
        .and_then(Value::as_str)
}

/// The `videoId` reachable from a run/item's `navigationEndpoint` watch
/// endpoint.
pub(crate) fn nav_video_id(v: &Value) -> Option<&str> {
    v.pointer("/navigationEndpoint/watchEndpoint/videoId")
        .and_then(Value::as_str)
}

/// Given a list of text `runs` from a subtitle/byline, split them into credited
/// artists and (optionally) an album. Artists are runs whose navigation target
/// is a channel (`UC`/`MPLA`); the album is a run targeting `MPRE`. Plain-text
/// runs with a navigation endpoint but no recognisable id are still treated as
/// artists (covers layouts where artist runs are unlinked).
pub(crate) fn parse_artist_album_runs(runs: &[Value]) -> (Vec<ArtistRef>, Option<AlbumRef>) {
    let mut artists = Vec::new();
    let mut album = None;
    for run in runs {
        let text = match run.get("text").and_then(Value::as_str) {
            Some(t) => t,
            None => continue,
        };
        // Skip separator runs like " • ", " & ", ", ".
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.chars().all(|c| !c.is_alphanumeric()) {
            continue;
        }
        if looks_like_duration(trimmed) {
            continue;
        }
        match nav_browse_id(run) {
            Some(id) if id.starts_with("MPRE") => {
                album = Some(AlbumRef {
                    name: text.to_owned(),
                    id: Some(id.to_owned()),
                });
            }
            Some(id) if id.starts_with("UC") || id.starts_with("MPLA") => {
                artists.push(ArtistRef {
                    name: text.to_owned(),
                    id: Some(id.to_owned()),
                });
            }
            _ => {
                // Unlinked run: treat as an artist name unless it is obviously
                // metadata (a year, a view/like count, "Song", "Album", ...).
                if is_probably_artist(trimmed) {
                    artists.push(ArtistRef {
                        name: text.to_owned(),
                        id: None,
                    });
                }
            }
        }
    }
    (artists, album)
}

fn is_probably_artist(s: &str) -> bool {
    // Pure numbers / years / counts are not artists.
    if s.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    const METADATA: &[&str] = &[
        "song", "songs", "album", "single", "ep", "video", "views", "view", "likes",
        "plays", "subscribers", "playlist", "profile",
    ];
    // e.g. "1.2M views", "1,234 plays"
    if METADATA.iter().any(|m| lower.split_whitespace().any(|w| w == *m)) {
        return false;
    }
    true
}

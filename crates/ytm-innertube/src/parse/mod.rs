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
    !s.is_empty() && s.contains(':') && s.chars().all(|c| c.is_ascii_digit() || c == ':')
}

/// The `browseId` reachable from a run/item's `navigationEndpoint`.
pub(crate) fn nav_browse_id(v: &Value) -> Option<&str> {
    v.pointer("/navigationEndpoint/browseEndpoint/browseId")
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
        "song",
        "songs",
        "album",
        "single",
        "ep",
        "video",
        "views",
        "view",
        "likes",
        "plays",
        "subscribers",
        "playlist",
        "profile",
    ];
    // e.g. "1.2M views", "1,234 plays"
    if METADATA
        .iter()
        .any(|m| lower.split_whitespace().any(|w| w == *m))
    {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SearchFilter;
    use serde_json::Value;

    fn load(name: &str) -> Value {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("reading fixture {path}: {e}"));
        serde_json::from_str(&text).expect("valid json fixture")
    }

    #[test]
    fn duration_parsing() {
        assert_eq!(parse_duration("3:44"), Some(224));
        assert_eq!(parse_duration("4:19"), Some(259));
        assert_eq!(parse_duration("1:02:03"), Some(3723));
        assert_eq!(parse_duration("0:07"), Some(7));
        assert_eq!(parse_duration("abc"), None);
        assert!(looks_like_duration("4:38"));
        assert!(!looks_like_duration("Daft Punk"));
    }

    #[test]
    fn parses_artist_search_fixture() {
        let root = load("search_artists.json");
        let results = super::search::parse_search(&root, Some(SearchFilter::Artists));
        assert!(
            !results.artists.is_empty(),
            "expected at least one artist result"
        );
        let first = &results.artists[0];
        assert!(!first.browse_id.is_empty());
        assert!(!first.name.is_empty());
        assert!(first
            .thumbnail_url
            .as_deref()
            .unwrap_or("")
            .starts_with("http"));
    }

    #[test]
    fn parses_playlist_search_fixture() {
        let root = load("search_playlists.json");
        let results = super::search::parse_search(&root, Some(SearchFilter::Playlists));
        assert!(!results.playlists.is_empty());
        let first = &results.playlists[0];
        assert!(first.browse_id.starts_with("VL"));
        assert!(!first.title.is_empty());
    }

    #[test]
    fn parses_watch_queue_fixture() {
        let root = load("watch_queue.json");
        let queue = super::watch::parse_watch_queue(&root);
        assert!(!queue.is_empty(), "expected a non-empty queue");
        let track = &queue[0];
        assert!(!track.video_id.is_empty());
        assert!(!track.title.is_empty());
        assert!(track.duration_secs.unwrap_or(0) > 0);
    }

    #[test]
    fn parses_playlist_browse_fixture() {
        let root = load("playlist.json");
        let playlist =
            super::browse::parse_playlist(&root, "VLtest").expect("playlist should parse");
        assert!(!playlist.title.is_empty());
        assert!(!playlist.tracks.is_empty(), "expected playlist tracks");
        let track = &playlist.tracks[0];
        assert!(!track.video_id.is_empty());
        assert!(!track.title.is_empty());
        assert!(track.duration_secs.is_some());
    }

    #[test]
    fn parses_album_result_from_synthetic_mrlir() {
        // Mirrors the real album search MRLIR layout: flexColumns for
        // title/type/artist/year plus a top-level navigation to an MPRE id.
        let mrlir: Value = serde_json::json!({
            "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": {
                    "text": { "runs": [ { "text": "Random Access Memories" } ] } } },
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [
                    { "text": "Album" },
                    { "text": " \u{2022} " },
                    { "text": "Daft Punk",
                      "navigationEndpoint": { "browseEndpoint": { "browseId": "UCabc" } } },
                    { "text": " \u{2022} " },
                    { "text": "2013" }
                ] } } }
            ],
            "navigationEndpoint": { "browseEndpoint": { "browseId": "MPREb_test123" } },
            "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
                { "url": "https://example/img.jpg", "width": 226, "height": 226 }
            ] } } }
        });
        let album = super::search::parse_album_result(&mrlir).expect("album parses");
        assert_eq!(album.browse_id, "MPREb_test123");
        assert_eq!(album.title, "Random Access Memories");
        assert_eq!(album.year.as_deref(), Some("2013"));
        assert_eq!(album.artists.len(), 1);
        assert_eq!(album.artists[0].name, "Daft Punk");
        assert_eq!(album.artists[0].id.as_deref(), Some("UCabc"));
    }

    #[test]
    fn parses_song_from_synthetic_mrlir() {
        let mrlir: Value = serde_json::json!({
            "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": {
                    "text": { "runs": [ { "text": "Get Lucky" } ] } } },
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [
                    { "text": "Daft Punk",
                      "navigationEndpoint": { "browseEndpoint": { "browseId": "UCartist" } } },
                    { "text": " \u{2022} " },
                    { "text": "Random Access Memories",
                      "navigationEndpoint": { "browseEndpoint": { "browseId": "MPREalbum" } } }
                ] } } }
            ],
            "fixedColumns": [
                { "musicResponsiveListItemFixedColumnRenderer": {
                    "text": { "runs": [ { "text": "6:07" } ] } } }
            ],
            "playlistItemData": { "videoId": "vidGetLucky" },
            "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
                { "url": "https://example/song.jpg", "width": 60, "height": 60 }
            ] } } }
        });
        let song = super::search::parse_song(&mrlir).expect("song parses");
        assert_eq!(song.video_id, "vidGetLucky");
        assert_eq!(song.title, "Get Lucky");
        assert_eq!(song.duration_secs, Some(367));
        assert_eq!(song.artists.len(), 1);
        assert_eq!(song.artists[0].name, "Daft Punk");
        assert_eq!(song.album.as_ref().unwrap().name, "Random Access Memories");
    }
}

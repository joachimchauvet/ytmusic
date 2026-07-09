//! Parsing for the `search` endpoint.

use serde_json::Value;

use super::{
    looks_like_duration, nav_browse_id, parse_artist_album_runs, parse_duration, thumbnail_url,
};
use crate::model::{
    AlbumResult, ArtistResult, PlaylistResult, SearchFilter, SearchResults, SongResult,
};

const MRLIR: &str = "musicResponsiveListItemRenderer";

/// Navigate to the flat list of result shelves for a search response, handling
/// the tabbed and non-tabbed variants.
fn section_list(root: &Value) -> Option<&Vec<Value>> {
    let contents = root.get("contents")?;
    let results = if let Some(tabbed) = contents.get("tabbedSearchResultsRenderer") {
        tabbed.pointer("/tabs/0/tabRenderer/content")?
    } else {
        contents
    };
    results
        .pointer("/sectionListRenderer/contents")
        .and_then(Value::as_array)
}

/// Yield every `musicResponsiveListItemRenderer` payload across all shelves.
fn iter_items(root: &Value) -> Vec<&Value> {
    let mut out = Vec::new();
    let Some(sections) = section_list(root) else {
        return out;
    };
    for sec in sections {
        let contents = sec
            .pointer("/musicShelfRenderer/contents")
            .or_else(|| sec.pointer("/itemSectionRenderer/contents"))
            .and_then(Value::as_array);
        if let Some(contents) = contents {
            for item in contents {
                if let Some(mrlir) = item.get(MRLIR) {
                    out.push(mrlir);
                }
            }
        }
    }
    out
}

/// `flexColumns[i].musicResponsiveListItemFlexColumnRenderer.text.runs`
fn flex_runs(mrlir: &Value, i: usize) -> Option<&Vec<Value>> {
    mrlir
        .pointer(&format!(
            "/flexColumns/{i}/musicResponsiveListItemFlexColumnRenderer/text/runs"
        ))
        .and_then(Value::as_array)
}

fn flex_text(mrlir: &Value, i: usize) -> Option<&str> {
    flex_runs(mrlir, i)?
        .first()
        .and_then(|r| r.get("text"))
        .and_then(Value::as_str)
}

/// The play/watch `videoId` for a list item, wherever the layout hides it.
fn item_video_id(mrlir: &Value) -> Option<String> {
    mrlir
        .pointer("/playlistItemData/videoId")
        .or_else(|| {
            mrlir.pointer(
                "/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId",
            )
        })
        .or_else(|| mrlir.pointer("/navigationEndpoint/watchEndpoint/videoId"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// Duration seconds from either `fixedColumns` or a duration-looking flex run.
fn item_duration(mrlir: &Value) -> Option<u32> {
    if let Some(t) = mrlir
        .pointer("/fixedColumns/0/musicResponsiveListItemFixedColumnRenderer/text/runs/0/text")
        .and_then(Value::as_str)
    {
        if let Some(d) = parse_duration(t) {
            return Some(d);
        }
    }
    // Fall back to a duration-shaped run anywhere in the metadata columns.
    for i in 1..=2 {
        if let Some(runs) = flex_runs(mrlir, i) {
            for r in runs {
                if let Some(t) = r.get("text").and_then(Value::as_str) {
                    if looks_like_duration(t) {
                        if let Some(d) = parse_duration(t) {
                            return Some(d);
                        }
                    }
                }
            }
        }
    }
    None
}

/// Collect metadata runs from flex columns 1 and 2 (some layouts split artist
/// and album across two columns).
fn metadata_runs(mrlir: &Value) -> Vec<Value> {
    let mut runs = Vec::new();
    if let Some(r) = flex_runs(mrlir, 1) {
        runs.extend(r.iter().cloned());
    }
    if let Some(r) = flex_runs(mrlir, 2) {
        runs.extend(r.iter().cloned());
    }
    runs
}

pub(crate) fn parse_song(mrlir: &Value) -> Option<SongResult> {
    let title = flex_text(mrlir, 0)?.to_owned();
    let video_id = item_video_id(mrlir)?;
    let runs = metadata_runs(mrlir);
    let (artists, album) = parse_artist_album_runs(&runs);
    Some(SongResult {
        video_id,
        title,
        artists,
        album,
        duration_secs: item_duration(mrlir),
        thumbnail_url: thumbnail_url(mrlir),
    })
}

pub(crate) fn parse_album_result(mrlir: &Value) -> Option<AlbumResult> {
    let browse_id = nav_browse_id(mrlir)?.to_owned();
    let title = flex_text(mrlir, 0)?.to_owned();
    let runs = metadata_runs(mrlir);
    let (artists, _) = parse_artist_album_runs(&runs);
    // Year: a bare four-digit run.
    let year = runs.iter().find_map(|r| {
        let t = r.get("text").and_then(Value::as_str)?;
        let t = t.trim();
        if t.len() == 4 && t.chars().all(|c| c.is_ascii_digit()) {
            Some(t.to_owned())
        } else {
            None
        }
    });
    Some(AlbumResult {
        browse_id,
        title,
        artists,
        year,
        thumbnail_url: thumbnail_url(mrlir),
    })
}

pub(crate) fn parse_artist_result(mrlir: &Value) -> Option<ArtistResult> {
    let browse_id = nav_browse_id(mrlir)?.to_owned();
    let name = flex_text(mrlir, 0)?.to_owned();
    // Subscribers: a run that mentions "subscribers".
    let subscribers = flex_runs(mrlir, 1).and_then(|runs| {
        runs.iter().find_map(|r| {
            let t = r.get("text").and_then(Value::as_str)?;
            if t.to_ascii_lowercase().contains("subscriber") {
                Some(t.split_whitespace().next().unwrap_or(t).to_owned())
            } else {
                None
            }
        })
    });
    Some(ArtistResult {
        browse_id,
        name,
        subscribers,
        thumbnail_url: thumbnail_url(mrlir),
    })
}

pub(crate) fn parse_playlist_result(mrlir: &Value) -> Option<PlaylistResult> {
    let browse_id = nav_browse_id(mrlir)?.to_owned();
    let title = flex_text(mrlir, 0)?.to_owned();
    // Author is the first meaningful run of column 1 (skip a leading type label
    // like "Playlist" when a separator follows).
    let author = flex_runs(mrlir, 1).and_then(|runs| {
        let texts: Vec<&str> = runs
            .iter()
            .filter_map(|r| r.get("text").and_then(Value::as_str))
            .map(str::trim)
            .filter(|t| !t.is_empty() && t.chars().any(|c| c.is_alphanumeric()))
            .collect();
        // Layout is usually ["Playlist", "•", "<author>", "•", "<count> views"]
        // or just ["<author>", "•", "<count>"]. Prefer the first non-type run.
        texts
            .iter()
            .find(|t| !matches!(t.to_ascii_lowercase().as_str(), "playlist"))
            .map(|t| t.to_string())
    });
    Some(PlaylistResult {
        browse_id,
        title,
        author,
        thumbnail_url: thumbnail_url(mrlir),
    })
}

/// Classify an unfiltered result by its browse/video id and route it into the
/// matching bucket.
fn classify_into(mrlir: &Value, out: &mut SearchResults) {
    if let Some(bid) = nav_browse_id(mrlir) {
        if bid.starts_with("MPRE") {
            if let Some(a) = parse_album_result(mrlir) {
                out.albums.push(a);
            }
            return;
        }
        if bid.starts_with("VL") || bid.starts_with("PL") {
            if let Some(p) = parse_playlist_result(mrlir) {
                out.playlists.push(p);
            }
            return;
        }
        if bid.starts_with("UC") || bid.starts_with("MPLA") {
            if let Some(a) = parse_artist_result(mrlir) {
                out.artists.push(a);
            }
            return;
        }
    }
    if let Some(s) = parse_song(mrlir) {
        out.songs.push(s);
    }
}

/// Parse a full search response into [`SearchResults`], using `filter` as a
/// hint for how to interpret the (single-type) shelves it produces.
pub(crate) fn parse_search(root: &Value, filter: Option<SearchFilter>) -> SearchResults {
    let mut out = SearchResults::default();
    let items = iter_items(root);
    match filter {
        Some(SearchFilter::Songs) => {
            out.songs = items.iter().filter_map(|m| parse_song(m)).collect();
        }
        Some(SearchFilter::Albums) => {
            out.albums = items.iter().filter_map(|m| parse_album_result(m)).collect();
        }
        Some(SearchFilter::Artists) => {
            out.artists = items
                .iter()
                .filter_map(|m| parse_artist_result(m))
                .collect();
        }
        Some(SearchFilter::Playlists) => {
            out.playlists = items
                .iter()
                .filter_map(|m| parse_playlist_result(m))
                .collect();
        }
        None => {
            for m in items {
                classify_into(m, &mut out);
            }
        }
    }
    out
}

// Re-export for the browse parser (album/playlist tracks share the song
// list-item layout).
pub(crate) use parse_song as parse_track;

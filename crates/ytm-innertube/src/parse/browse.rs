//! Parsing for the `browse` endpoint (album, artist, playlist, home).

use serde_json::Value;

use super::search::parse_track;
use super::{nav_browse_id, parse_artist_album_runs, run_text, runs_text, thumbnail_url};
use crate::model::{
    Album, AlbumResult, Artist, ArtistResult, HomeFeed, HomeItem, HomeSection, Playlist,
    PlaylistResult, SongResult,
};

const MRLIR: &str = "musicResponsiveListItemRenderer";
const MTRIR: &str = "musicTwoRowItemRenderer";

/// Recursively find the first object that contains `key` and return its value.
fn find_first<'a>(root: &'a Value, key: &str) -> Option<&'a Value> {
    match root {
        Value::Object(map) => {
            if let Some(v) = map.get(key) {
                return Some(v);
            }
            map.values().find_map(|v| find_first(v, key))
        }
        Value::Array(arr) => arr.iter().find_map(|v| find_first(v, key)),
        _ => None,
    }
}

/// Recursively collect every value stored under `key`.
fn find_all<'a>(root: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match root {
        Value::Object(map) => {
            for (k, v) in map {
                if k == key {
                    out.push(v);
                }
                find_all(v, key, out);
            }
        }
        Value::Array(arr) => arr.iter().for_each(|v| find_all(v, key, out)),
        _ => {}
    }
}

/// Collect all list-item track renderers (album/playlist track rows).
fn tracks(root: &Value) -> Vec<SongResult> {
    let mut items = Vec::new();
    find_all(root, MRLIR, &mut items);
    items.iter().filter_map(|m| parse_track(m)).collect()
}

/// Header title from either the responsive or immersive/visual header.
fn header_title(header: &Value) -> Option<String> {
    header
        .get("title")
        .and_then(run_text)
        .map(str::to_owned)
}

// ---------------------------------------------------------------------------
// Playlist
// ---------------------------------------------------------------------------

pub(crate) fn parse_playlist(root: &Value, browse_id: &str) -> Option<Playlist> {
    let header = find_first(root, "musicResponsiveHeaderRenderer")
        .or_else(|| find_first(root, "musicDetailHeaderRenderer"))
        .or_else(|| find_first(root, "musicEditablePlaylistDetailHeaderRenderer"))?;
    let title = header_title(header).unwrap_or_default();
    // Author: a subtitle/strapline run linking to a channel.
    let author = header
        .get("straplineTextOne")
        .and_then(run_text)
        .map(str::to_owned)
        .or_else(|| author_from_runs(header.pointer("/subtitle/runs")));
    // Track count from the "N tracks" / "N songs" run of secondSubtitle.
    let track_count = header
        .pointer("/secondSubtitle/runs")
        .and_then(Value::as_array)
        .and_then(|runs| {
            runs.iter().find_map(|r| {
                let t = r.get("text").and_then(Value::as_str)?;
                let lower = t.to_ascii_lowercase();
                if lower.contains("track") || lower.contains("song") {
                    t.split_whitespace()
                        .next()
                        .and_then(|n| n.replace(',', "").parse::<u32>().ok())
                } else {
                    None
                }
            })
        });
    Some(Playlist {
        browse_id: browse_id.to_owned(),
        title,
        author,
        thumbnail_url: thumbnail_url(header),
        track_count,
        tracks: tracks(root),
    })
}

fn author_from_runs(runs: Option<&Value>) -> Option<String> {
    let runs = runs?.as_array()?;
    runs.iter().find_map(|r| {
        nav_browse_id(r)?;
        r.get("text").and_then(Value::as_str).map(str::to_owned)
    })
}

// ---------------------------------------------------------------------------
// Album
// ---------------------------------------------------------------------------

pub(crate) fn parse_album(root: &Value, browse_id: &str) -> Option<Album> {
    let header = find_first(root, "musicResponsiveHeaderRenderer")
        .or_else(|| find_first(root, "musicDetailHeaderRenderer"))?;
    let title = header_title(header).unwrap_or_default();
    let (artists, _) = header
        .pointer("/subtitle/runs")
        .and_then(Value::as_array)
        .map(|runs| parse_artist_album_runs(runs))
        .unwrap_or_default();
    // Year: a bare four-digit run in the subtitle.
    let year = header
        .pointer("/subtitle/runs")
        .and_then(Value::as_array)
        .and_then(|runs| {
            runs.iter().find_map(|r| {
                let t = r.get("text").and_then(Value::as_str)?.trim();
                if t.len() == 4 && t.chars().all(|c| c.is_ascii_digit()) {
                    Some(t.to_owned())
                } else {
                    None
                }
            })
        });
    Some(Album {
        browse_id: browse_id.to_owned(),
        title,
        artists,
        year,
        thumbnail_url: thumbnail_url(header),
        tracks: tracks(root),
    })
}

// ---------------------------------------------------------------------------
// Two-row carousel items (used on artist pages and home)
// ---------------------------------------------------------------------------

fn mtrir_thumb(item: &Value) -> Option<String> {
    item.pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(Value::as_array)
        .and_then(|l| l.last())
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn mtrir_title(item: &Value) -> Option<String> {
    item.pointer("/title/runs/0/text")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn parse_mtrir(item: &Value) -> Option<HomeItem> {
    let title = mtrir_title(item)?;
    let thumb = mtrir_thumb(item);
    let subtitle_runs = item.pointer("/subtitle/runs").and_then(Value::as_array);
    let (artists, _) = subtitle_runs
        .map(|r| parse_artist_album_runs(r))
        .unwrap_or_default();

    if let Some(bid) = nav_browse_id(item) {
        if bid.starts_with("MPRE") {
            let year = subtitle_runs.and_then(|runs| {
                runs.iter().find_map(|r| {
                    let t = r.get("text").and_then(Value::as_str)?.trim();
                    if t.len() == 4 && t.chars().all(|c| c.is_ascii_digit()) {
                        Some(t.to_owned())
                    } else {
                        None
                    }
                })
            });
            return Some(HomeItem::Album(AlbumResult {
                browse_id: bid.to_owned(),
                title,
                artists,
                year,
                thumbnail_url: thumb,
            }));
        }
        if bid.starts_with("VL") || bid.starts_with("PL") {
            return Some(HomeItem::Playlist(PlaylistResult {
                browse_id: bid.to_owned(),
                title,
                author: artists.first().map(|a| a.name.clone()),
                thumbnail_url: thumb,
            }));
        }
        if bid.starts_with("UC") || bid.starts_with("MPLA") {
            return Some(HomeItem::Artist(ArtistResult {
                browse_id: bid.to_owned(),
                name: title,
                subscribers: None,
                thumbnail_url: thumb,
            }));
        }
    }
    // Otherwise a song/video.
    let video_id = item
        .pointer("/navigationEndpoint/watchEndpoint/videoId")
        .or_else(|| item.pointer("/thumbnailOverlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))
        .and_then(Value::as_str)?;
    Some(HomeItem::Song(SongResult {
        video_id: video_id.to_owned(),
        title,
        artists,
        album: None,
        duration_secs: None,
        thumbnail_url: thumb,
    }))
}

// ---------------------------------------------------------------------------
// Artist
// ---------------------------------------------------------------------------

pub(crate) fn parse_artist(root: &Value, browse_id: &str) -> Option<Artist> {
    let header = find_first(root, "musicImmersiveHeaderRenderer")
        .or_else(|| find_first(root, "musicVisualHeaderRenderer"))
        .or_else(|| find_first(root, "musicResponsiveHeaderRenderer"));
    let name = header
        .and_then(header_title)
        .or_else(|| {
            root.pointer("/header/musicImmersiveHeaderRenderer/title/runs/0/text")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_default();
    let description = header
        .and_then(|h| h.get("description"))
        .and_then(runs_text);
    let thumbnail_url = header.and_then(thumbnail_url);

    let mut songs = Vec::new();
    let mut albums = Vec::new();
    // Songs shelves are MRLIR rows; album shelves are MTRIR cards.
    let mut mtrir = Vec::new();
    find_all(root, MTRIR, &mut mtrir);
    for item in mtrir {
        match parse_mtrir(item) {
            Some(HomeItem::Album(a)) => albums.push(a),
            Some(HomeItem::Song(s)) => songs.push(s),
            _ => {}
        }
    }
    songs.extend(tracks(root));

    Some(Artist {
        browse_id: browse_id.to_owned(),
        name,
        description,
        thumbnail_url,
        songs,
        albums,
    })
}

// ---------------------------------------------------------------------------
// Home
// ---------------------------------------------------------------------------

pub(crate) fn parse_home(root: &Value) -> HomeFeed {
    let mut sections = Vec::new();
    let mut carousels = Vec::new();
    find_all(root, "musicCarouselShelfRenderer", &mut carousels);
    for carousel in carousels {
        let title = carousel
            .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title/runs/0/text")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let items = carousel
            .get("contents")
            .and_then(Value::as_array)
            .map(|contents| {
                contents
                    .iter()
                    .filter_map(|c| c.get(MTRIR).and_then(parse_mtrir))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if !items.is_empty() {
            sections.push(HomeSection { title, items });
        }
    }
    HomeFeed { sections }
}

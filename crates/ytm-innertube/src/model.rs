//! Clean, app-facing model types parsed out of InnerTube's deeply nested
//! renderer JSON.
//!
//! All types derive `serde::Serialize` with `camelCase` fields so the Tauri
//! shell can forward them to the SvelteKit UI without an extra mapping layer.

use serde::Serialize;

/// A reference to an artist (name + optional channel/browse id).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistRef {
    /// Display name.
    pub name: String,
    /// Channel / browse id (`UC...` or `MPLA...`), if the run linked to one.
    pub id: Option<String>,
}

/// A reference to an album (name + optional browse id).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumRef {
    /// Display name.
    pub name: String,
    /// Album browse id (`MPRE...`), if the run linked to one.
    pub id: Option<String>,
}

/// A song search result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SongResult {
    /// The `videoId` used for playback / casting.
    pub video_id: String,
    /// Track title.
    pub title: String,
    /// Credited artists.
    pub artists: Vec<ArtistRef>,
    /// Album the track belongs to, when present.
    pub album: Option<AlbumRef>,
    /// Duration in seconds, when the layout exposed it.
    pub duration_secs: Option<u32>,
    /// Highest-resolution thumbnail URL available.
    pub thumbnail_url: Option<String>,
}

/// An album search result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumResult {
    /// Album browse id (`MPRE...`) — pass to [`crate::Client::get_album`].
    pub browse_id: String,
    /// Album title.
    pub title: String,
    /// Credited artists.
    pub artists: Vec<ArtistRef>,
    /// Release year, when present.
    pub year: Option<String>,
    /// Highest-resolution thumbnail URL available.
    pub thumbnail_url: Option<String>,
}

/// An artist (or profile) search result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistResult {
    /// Artist channel / browse id (`UC...`) — pass to
    /// [`crate::Client::get_artist`].
    pub browse_id: String,
    /// Artist name.
    pub name: String,
    /// Subscriber count string (e.g. `"1.2M"`), when present.
    pub subscribers: Option<String>,
    /// Highest-resolution thumbnail URL available.
    pub thumbnail_url: Option<String>,
}

/// A playlist search result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistResult {
    /// Playlist browse id (`VL...`) — pass to [`crate::Client::get_playlist`].
    pub browse_id: String,
    /// Playlist title.
    pub title: String,
    /// Playlist author / owner, when present.
    pub author: Option<String>,
    /// Highest-resolution thumbnail URL available.
    pub thumbnail_url: Option<String>,
}

/// Aggregated search results. A filtered search populates only the matching
/// vector; an unfiltered search may populate several.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    /// Matched songs.
    pub songs: Vec<SongResult>,
    /// Matched albums.
    pub albums: Vec<AlbumResult>,
    /// Matched artists / profiles.
    pub artists: Vec<ArtistResult>,
    /// Matched playlists.
    pub playlists: Vec<PlaylistResult>,
}

impl SearchResults {
    /// `true` if no result of any type was parsed.
    pub fn is_empty(&self) -> bool {
        self.songs.is_empty()
            && self.albums.is_empty()
            && self.artists.is_empty()
            && self.playlists.is_empty()
    }
}

/// A single track in a watch/radio queue returned by the `next` endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueTrack {
    /// The `videoId` used for playback / casting.
    pub video_id: String,
    /// Track title.
    pub title: String,
    /// Credited artists (best-effort from the byline).
    pub artists: Vec<ArtistRef>,
    /// Duration in seconds, when present.
    pub duration_secs: Option<u32>,
    /// Highest-resolution thumbnail URL available.
    pub thumbnail_url: Option<String>,
}

/// A full album page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    /// Album browse id.
    pub browse_id: String,
    /// Album title.
    pub title: String,
    /// Credited artists.
    pub artists: Vec<ArtistRef>,
    /// Release year, when present.
    pub year: Option<String>,
    /// Highest-resolution thumbnail URL available.
    pub thumbnail_url: Option<String>,
    /// The album's tracks.
    pub tracks: Vec<SongResult>,
}

/// A full artist page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    /// Artist channel / browse id.
    pub browse_id: String,
    /// Artist name.
    pub name: String,
    /// Free-text description / bio, when present.
    pub description: Option<String>,
    /// Highest-resolution thumbnail URL available.
    pub thumbnail_url: Option<String>,
    /// A sample of the artist's top songs.
    pub songs: Vec<SongResult>,
    /// A sample of the artist's albums.
    pub albums: Vec<AlbumResult>,
}

/// A full playlist page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    /// Playlist browse id.
    pub browse_id: String,
    /// Playlist title.
    pub title: String,
    /// Playlist author / owner, when present.
    pub author: Option<String>,
    /// Highest-resolution thumbnail URL available.
    pub thumbnail_url: Option<String>,
    /// Track count as reported by the header, when present.
    pub track_count: Option<u32>,
    /// The playlist's tracks.
    pub tracks: Vec<SongResult>,
}

/// A single shelf/carousel on the home feed.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeSection {
    /// Section title (e.g. "Listen again"), when present.
    pub title: Option<String>,
    /// Items in the section.
    pub items: Vec<HomeItem>,
}

/// An item on the home feed. Home carousels mix content types, so this is a
/// loosely-typed union of what we could identify.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum HomeItem {
    /// A playable song/video.
    Song(SongResult),
    /// An album.
    Album(AlbumResult),
    /// A playlist.
    Playlist(PlaylistResult),
    /// An artist.
    Artist(ArtistResult),
}

/// The home feed: an ordered list of shelves.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeFeed {
    /// The feed's sections, top to bottom.
    pub sections: Vec<HomeSection>,
}

/// Filter applied to a [`crate::Client::search`] call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchFilter {
    /// Songs only.
    Songs,
    /// Albums only.
    Albums,
    /// Artists (and profiles) only.
    Artists,
    /// Playlists only.
    Playlists,
}

impl SearchFilter {
    /// The `params` protobuf string sent in the search request body for this
    /// filter. Values verified against the live `WEB_REMIX` endpoint
    /// (2026-07); the trailing options segment matches the current
    /// server-issued filter chips.
    pub(crate) fn params(self) -> &'static str {
        match self {
            SearchFilter::Songs => "EgWKAQIIAWoIEAUQFRAKEBE%3D",
            SearchFilter::Albums => "EgWKAQIYAWoIEAUQFRAKEBE%3D",
            SearchFilter::Artists => "EgWKAQIgAWoIEAUQFRAKEBE%3D",
            SearchFilter::Playlists => "Eg-KAQwIABAAGAAgACgBMABqChAEEAMQCRAFEAo%3D",
        }
    }
}

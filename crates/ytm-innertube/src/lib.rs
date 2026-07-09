//! # ytm-innertube
//!
//! An async client for YouTube Music's internal **InnerTube** API
//! (`https://music.youtube.com/youtubei/v1/*`), using the `WEB_REMIX` client
//! context. Parsing patterns are ported from the Python
//! [`ytmusicapi`](https://github.com/sigma67/ytmusicapi) project.
//!
//! The client is deliberately small and focused on what the desktop app needs:
//! unauthenticated **search**, **browse** (home / album / artist / playlist),
//! and the **watch queue** (`next`) used to build Chromecast queues; plus
//! optional **OAuth TV device-flow** and **cookie** authentication.
//!
//! ## Quick start
//!
//! ```no_run
//! use ytm_innertube::{Client, SearchFilter};
//!
//! # async fn run() -> ytm_innertube::Result<()> {
//! let client = Client::new()?;
//! let results = client.search("daft punk", Some(SearchFilter::Artists)).await?;
//! for artist in &results.artists {
//!     println!("{} ({})", artist.name, artist.browse_id);
//! }
//!
//! let queue = client.get_watch_queue("kJQP7kiw5Fk").await?;
//! println!("{} tracks up next", queue.len());
//! # Ok(())
//! # }
//! ```
//!
//! ## InnerTube quirks
//!
//! * **No API key required.** Recent InnerTube accepts requests to
//!   `youtubei/v1/*` without the legacy `?key=...` parameter; this client sends
//!   none.
//! * **Client version** is generated as `1.<YYYYMMDD>.01.00` at runtime, matching
//!   the scheme `ytmusicapi` uses.
//! * Responses are large trees of `*Renderer` objects; all navigation lives in
//!   the [`parse`] module and is exercised by fixture-based unit tests.

#![warn(missing_docs)]

pub mod auth;
mod client;
mod error;
mod model;
mod parse;
mod player;

pub use auth::{CookieAuth, DeviceCode, OAuthCredentials, PollOutcome, Token, TokenStore};
pub use client::Client;
pub use error::{Error, Result};
pub use model::{
    Album, AlbumRef, AlbumResult, Artist, ArtistRef, ArtistResult, HomeFeed, HomeItem,
    HomeSection, Playlist, PlaylistResult, QueueTrack, SearchFilter, SearchResults, SongResult,
};
pub use player::PlayerStream;

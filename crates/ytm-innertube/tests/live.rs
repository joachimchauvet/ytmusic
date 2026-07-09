//! Live smoke tests that hit the real InnerTube API.
//!
//! These require network access. They are written against the *unauthenticated*
//! endpoints. Note: some data-center IPs are geo-restricted by YouTube Music
//! ("not available in your area"), in which case the catalog is degraded and
//! the songs/albums *filters* may return no results even though artists /
//! playlists / browse / next keep working. Tests that depend on the full
//! catalog are marked `#[ignore]` so CI stays green from restricted IPs; run
//! them explicitly with `cargo test -- --ignored`.

use ytm_innertube::{Client, SearchFilter};

#[tokio::test]
async fn live_search_artists() {
    let client = Client::new().expect("client");
    let results = client
        .search("daft punk", Some(SearchFilter::Artists))
        .await
        .expect("search request");
    assert!(
        !results.artists.is_empty(),
        "expected artist results for 'daft punk'"
    );
    let a = &results.artists[0];
    assert!(!a.browse_id.is_empty());
    assert!(!a.name.is_empty());
}

#[tokio::test]
async fn live_search_playlists() {
    let client = Client::new().expect("client");
    let results = client
        .search("daft punk", Some(SearchFilter::Playlists))
        .await
        .expect("search request");
    assert!(
        !results.playlists.is_empty(),
        "expected playlist results for 'daft punk'"
    );
    assert!(results.playlists[0].browse_id.starts_with("VL"));
}

#[tokio::test]
async fn live_search_unfiltered() {
    let client = Client::new().expect("client");
    let results = client
        .search("daft punk", None)
        .await
        .expect("search request");
    assert!(
        !results.is_empty(),
        "expected some results for an unfiltered search"
    );
}

#[tokio::test]
async fn live_watch_queue() {
    let client = Client::new().expect("client");
    // "Despacito" — a stable, globally available video id.
    let queue = client
        .get_watch_queue("kJQP7kiw5Fk")
        .await
        .expect("next request");
    assert!(!queue.is_empty(), "expected a non-empty watch queue");
    let t = &queue[0];
    assert!(!t.video_id.is_empty());
    assert!(!t.title.is_empty());
}

#[tokio::test]
async fn live_get_playlist() {
    let client = Client::new().expect("client");
    // Find a playlist via search, then browse it.
    let results = client
        .search("daft punk", Some(SearchFilter::Playlists))
        .await
        .expect("search request");
    let Some(p) = results.playlists.first() else {
        panic!("no playlist to browse");
    };
    let playlist = client.get_playlist(&p.browse_id).await.expect("browse");
    assert!(!playlist.title.is_empty());
    assert!(
        !playlist.tracks.is_empty(),
        "expected tracks in playlist {}",
        p.browse_id
    );
}

/// Songs filter — geo-restricted on some IPs; run with `--ignored`.
#[tokio::test]
#[ignore = "songs filter is geo-restricted on some data-center IPs"]
async fn live_search_songs() {
    let client = Client::new().expect("client");
    let results = client
        .search("daft punk", Some(SearchFilter::Songs))
        .await
        .expect("search request");
    assert!(!results.songs.is_empty(), "expected song results");
    let s = &results.songs[0];
    assert!(!s.video_id.is_empty());
    assert!(!s.title.is_empty());
}

/// Album browse — needs a globally available `MPRE` id; run with `--ignored`.
#[tokio::test]
#[ignore = "album browse is geo-restricted on some data-center IPs"]
async fn live_get_album() {
    let client = Client::new().expect("client");
    let results = client
        .search("random access memories", Some(SearchFilter::Albums))
        .await
        .expect("search request");
    let Some(album) = results.albums.first() else {
        panic!("no album result to browse");
    };
    let full = client.get_album(&album.browse_id).await.expect("browse");
    assert!(!full.title.is_empty());
    assert!(!full.tracks.is_empty());
}

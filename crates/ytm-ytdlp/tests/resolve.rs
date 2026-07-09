use ytm_ytdlp::parse_ytdlp_json;

#[test]
fn parses_fixture_dqw4w9wgxcq() {
    let fixture = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/ytdlp_dqw4w9wgxcq.json"
    ))
    .expect("fixture should be readable");

    let stream = parse_ytdlp_json(&fixture).expect("fixture should parse");

    assert!(stream.url.starts_with("https://"));
    assert_eq!(stream.ext, "m4a");
    assert_eq!(stream.itag, 140);
    assert_eq!(stream.mime_type, "audio/mp4");
    assert_eq!(stream.bitrate_bps, 129500);
    assert_eq!(stream.duration_ms, Some(213000));
}

#[tokio::test]
async fn resolves_live_dqw4w9wgxcq() {
    let dir = tempfile::tempdir().expect("temp dir should be created");

    ytm_ytdlp::ensure(dir.path())
        .await
        .expect("yt-dlp should install");
    let stream = ytm_ytdlp::resolve(&ytm_ytdlp::program(dir.path()), "dQw4w9WgXcQ")
        .await
        .expect("stream should resolve");

    println!("resolved ext={} itag={}", stream.ext, stream.itag);
    assert!(stream.url.starts_with("https://"));
    assert!(!stream.url.is_empty());
    assert_eq!(stream.ext, "m4a");
    assert_eq!(stream.mime_type, "audio/mp4");
}

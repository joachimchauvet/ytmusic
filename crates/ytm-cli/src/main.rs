use std::io::{self, Write};
use std::process::Command as ProcessCommand;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use ytm_cast::{CastDevice, CastSession, DeviceEvent, Discovery};
use ytm_innertube::{
    AlbumResult, ArtistRef, ArtistResult, Client, PlaylistResult, SearchFilter, SearchResults,
    SongResult,
};
use ytm_lounge::{LoungeEvent, LoungeSession, PlaybackState};

#[derive(Debug, Parser)]
#[command(name = "ytm-cli", about = "Manual test harness for YT Music desktop backend crates")]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Search YouTube Music through InnerTube.
    Search {
        query: String,
        #[arg(long, value_enum)]
        filter: Option<FilterArg>,
    },
    /// Discover Cast devices on the local network.
    Discover {
        #[arg(long, default_value_t = 10)]
        seconds: u64,
    },
    /// Connect to a Cast device, play a video, and accept interactive controls.
    Cast {
        #[arg(long)]
        device: String,
        #[arg(required = true)]
        video_ids: Vec<String>,
    },
    /// Resolve an audio stream URL for a YouTube video id.
    Resolve {
        video_id: String,
        #[arg(long)]
        cookie: Option<String>,
        #[arg(long)]
        play: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum FilterArg {
    Songs,
    Albums,
    Artists,
    Playlists,
}

impl From<FilterArg> for SearchFilter {
    fn from(value: FilterArg) -> Self {
        match value {
            FilterArg::Songs => SearchFilter::Songs,
            FilterArg::Albums => SearchFilter::Albums,
            FilterArg::Artists => SearchFilter::Artists,
            FilterArg::Playlists => SearchFilter::Playlists,
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();
    let args = Args::parse();

    match args.command {
        Command::Search { query, filter } => search(&query, filter).await,
        Command::Discover { seconds } => discover(seconds).await,
        Command::Cast { device, video_ids } => cast(&device, video_ids).await,
        Command::Resolve {
            video_id,
            cookie,
            play,
        } => resolve(&video_id, cookie, play).await,
    }
}

async fn search(query: &str, filter: Option<FilterArg>) -> Result<()> {
    let client = Client::new().context("failed to create InnerTube client")?;
    let results = client
        .search(query, filter.map(SearchFilter::from))
        .await
        .with_context(|| format!("search failed for {query:?}"))?;
    print_search_results(&results);
    Ok(())
}

fn print_search_results(results: &SearchResults) {
    if results.is_empty() {
        println!("No results.");
        return;
    }
    if !results.songs.is_empty() {
        println!("SONGS");
        print_songs(&results.songs);
        println!();
    }
    if !results.albums.is_empty() {
        println!("ALBUMS");
        print_albums(&results.albums);
        println!();
    }
    if !results.artists.is_empty() {
        println!("ARTISTS");
        print_artists(&results.artists);
        println!();
    }
    if !results.playlists.is_empty() {
        println!("PLAYLISTS");
        print_playlists(&results.playlists);
    }
}

fn print_songs(songs: &[SongResult]) {
    let rows = songs
        .iter()
        .map(|song| {
            vec![
                song.title.clone(),
                artist_names(&song.artists),
                song.album
                    .as_ref()
                    .map(|album| album.name.clone())
                    .unwrap_or_default(),
                song.duration_secs
                    .map(format_duration_u32)
                    .unwrap_or_default(),
                song.video_id.clone(),
            ]
        })
        .collect::<Vec<_>>();
    print_table(&["Title", "Artists", "Album", "Duration", "Video ID"], &rows);
}

fn print_albums(albums: &[AlbumResult]) {
    let rows = albums
        .iter()
        .map(|album| {
            vec![
                album.title.clone(),
                artist_names(&album.artists),
                album.year.clone().unwrap_or_default(),
                album.browse_id.clone(),
            ]
        })
        .collect::<Vec<_>>();
    print_table(&["Title", "Artists", "Year", "Browse ID"], &rows);
}

fn print_artists(artists: &[ArtistResult]) {
    let rows = artists
        .iter()
        .map(|artist| {
            vec![
                artist.name.clone(),
                artist.subscribers.clone().unwrap_or_default(),
                artist.browse_id.clone(),
            ]
        })
        .collect::<Vec<_>>();
    print_table(&["Name", "Subscribers", "Browse ID"], &rows);
}

fn print_playlists(playlists: &[PlaylistResult]) {
    let rows = playlists
        .iter()
        .map(|playlist| {
            vec![
                playlist.title.clone(),
                playlist.author.clone().unwrap_or_default(),
                playlist.browse_id.clone(),
            ]
        })
        .collect::<Vec<_>>();
    print_table(&["Title", "Author", "Browse ID"], &rows);
}

fn print_table(headers: &[&str], rows: &[Vec<String>]) {
    let mut widths = headers.iter().map(|h| h.len()).collect::<Vec<_>>();
    for row in rows {
        for (idx, cell) in row.iter().enumerate() {
            widths[idx] = widths[idx].max(cell.len());
        }
    }
    for (idx, header) in headers.iter().enumerate() {
        print!("{header:<width$}", width = widths[idx]);
        if idx + 1 < headers.len() {
            print!("  ");
        }
    }
    println!();
    for (idx, width) in widths.iter().enumerate() {
        print!("{:-<width$}", "", width = width);
        if idx + 1 < widths.len() {
            print!("  ");
        }
    }
    println!();
    for row in rows {
        for (idx, cell) in row.iter().enumerate() {
            print!("{cell:<width$}", width = widths[idx]);
            if idx + 1 < row.len() {
                print!("  ");
            }
        }
        println!();
    }
}

fn artist_names(artists: &[ArtistRef]) -> String {
    artists
        .iter()
        .map(|artist| artist.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_duration_u32(seconds: u32) -> String {
    format_duration(seconds as f64)
}

fn format_duration(seconds: f64) -> String {
    let seconds = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

async fn resolve(video_id: &str, cookie: Option<String>, play: bool) -> Result<()> {
    let cookie = cookie.or_else(|| std::env::var("YTM_COOKIE").ok());
    let client = match cookie {
        Some(cookie) => Client::with_cookie(cookie).context("failed to create cookie client")?,
        None => Client::new().context("failed to create InnerTube client")?,
    };

    let stream = match client.get_player(video_id).await {
        Ok(stream) => stream,
        Err(ytm_innertube::Error::PlayabilityError { status, reason }) => {
            println!("Video is not playable (status {status}): {reason}");
            return Ok(());
        }
        Err(err) => return Err(err).with_context(|| format!("resolve failed for {video_id:?}")),
    };

    print_resolved_stream(&stream);
    if stream.signature_cipher {
        println!(
            "URL requires signature deciphering (not implemented yet) -- printing the undeciphered base URL for inspection."
        );
    }
    match stream.url.as_deref() {
        Some(url) => {
            println!("{url}");
            if play {
                play_url(url).context("failed to launch player")?;
            }
        }
        None if stream.sabr_only => println!(
            "YouTube returned SABR-only streaming for every client we tried; direct playback isn't supported yet (would need a PO Token provider)."
        ),
        None if stream.requires_po_token => println!(
            "YouTube appears to require a PO Token before exposing a direct playback URL."
        ),
        None => println!("No direct playback URL was returned."),
    }

    Ok(())
}

fn print_resolved_stream(stream: &ytm_innertube::PlayerStream) {
    let mut flags = Vec::new();
    if stream.sabr_only {
        flags.push("sabr");
    }
    if stream.requires_po_token {
        flags.push("po-token");
    }
    if stream.signature_cipher {
        flags.push("sig-cipher");
    }
    let flags = if flags.is_empty() {
        "-".to_string()
    } else {
        flags.join(",")
    };
    let duration = stream
        .approx_duration_ms
        .map(|ms| format_duration(ms as f64 / 1000.0))
        .unwrap_or_default();
    let rows = vec![vec![
        stream.itag.to_string(),
        stream.mime_type.clone(),
        stream.bitrate.to_string(),
        duration,
        flags,
    ]];
    print_table(&["itag", "mime type", "bitrate", "duration", "flags"], &rows);
}

fn play_url(url: &str) -> Result<()> {
    match ProcessCommand::new("mpv").arg(url).spawn() {
        Ok(mut child) => {
            child.wait().context("mpv failed")?;
            return Ok(());
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(err).context("failed to start mpv"),
    }

    match ProcessCommand::new("ffplay")
        .arg("-nodisp")
        .arg("-autoexit")
        .arg(url)
        .spawn()
    {
        Ok(mut child) => {
            child.wait().context("ffplay failed")?;
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            println!("Neither mpv nor ffplay was found on PATH; resolved URL was printed above.");
        }
        Err(err) => return Err(err).context("failed to start ffplay"),
    }
    Ok(())
}

async fn discover(seconds: u64) -> Result<()> {
    let (discovery, mut events) = Discovery::start().context("failed to start Cast discovery")?;
    let deadline = tokio::time::sleep(Duration::from_secs(seconds));
    tokio::pin!(deadline);

    loop {
        tokio::select! {
            _ = &mut deadline => break,
            event = events.recv() => {
                match event {
                    Some(DeviceEvent::Added(device)) => {
                        println!("+ {} ({}) {}", device.name, device.model, device.addr);
                    }
                    Some(DeviceEvent::Removed(id)) => {
                        println!("- {id}");
                    }
                    None => break,
                }
            }
        }
    }

    discovery.shutdown();
    Ok(())
}

async fn cast(device_query: &str, video_ids: Vec<String>) -> Result<()> {
    let first = video_ids
        .first()
        .cloned()
        .ok_or_else(|| anyhow!("at least one video id is required"))?;
    let rest = video_ids.iter().skip(1).cloned().collect::<Vec<_>>();

    let (discovery, device) = find_device(device_query, Duration::from_secs(10)).await?;
    println!("Connecting to {} ({}) {}", device.name, device.model, device.addr);

    let cast_session = CastSession::connect(device.addr)
        .await
        .with_context(|| format!("failed to connect to {}", device.name))?;
    let screen_id = cast_session
        .launch_youtube()
        .await
        .context("failed to launch YouTube receiver")?;
    let lounge_token = ytm_lounge::get_lounge_token(&screen_id)
        .await
        .context("failed to get Lounge token")?;
    let lounge_session = LoungeSession::connect(screen_id, lounge_token.token)
        .await
        .context("failed to connect Lounge session")?;
    let mut events = lounge_session.subscribe();

    lounge_session
        .set_playlist(&first, &rest, 0, 0.0)
        .await
        .context("failed to set Cast playlist")?;

    let event_task = tokio::spawn(async move {
        while let Ok(event) = events.recv().await {
            print_lounge_event(&event);
        }
    });

    println!("Controls: p=pause, r=resume, n=next, b=previous, s <secs>=seek, v <0-100>=volume, q=quit");
    run_control_loop(&lounge_session).await?;

    lounge_session.disconnect();
    cast_session.disconnect();
    discovery.shutdown();
    event_task.abort();
    Ok(())
}

async fn find_device(query: &str, timeout: Duration) -> Result<(Discovery, CastDevice)> {
    let (discovery, mut events) = Discovery::start().context("failed to start Cast discovery")?;
    let deadline = tokio::time::sleep(timeout);
    tokio::pin!(deadline);

    loop {
        tokio::select! {
            _ = &mut deadline => {
                discovery.shutdown();
                return Err(anyhow!("no Cast device matching {query:?} found within {}s", timeout.as_secs()));
            }
            event = events.recv() => {
                match event {
                    Some(DeviceEvent::Added(device)) if device_matches(&device, query) => {
                        return Ok((discovery, device));
                    }
                    Some(_) => {}
                    None => {
                        discovery.shutdown();
                        return Err(anyhow!("Cast discovery stopped before a matching device was found"));
                    }
                }
            }
        }
    }
}

fn device_matches(device: &CastDevice, query: &str) -> bool {
    let query = query.to_lowercase();
    device.id.to_lowercase().contains(&query) || device.name.to_lowercase().contains(&query)
}

async fn run_control_loop(session: &LoungeSession) -> Result<()> {
    let stdin = io::stdin();
    loop {
        print!("ytm-cast> ");
        io::stdout().flush().context("failed to flush stdout")?;

        let mut line = String::new();
        let read = stdin
            .read_line(&mut line)
            .context("failed to read command from stdin")?;
        if read == 0 {
            break;
        }
        let mut parts = line.split_whitespace();
        let Some(cmd) = parts.next() else {
            continue;
        };

        match cmd {
            "p" => session.pause().await.context("pause failed")?,
            "r" => session.play().await.context("resume failed")?,
            "n" => session.next().await.context("next failed")?,
            "b" => session.previous().await.context("previous failed")?,
            "s" => {
                let seconds = parse_f64_arg(parts.next(), "seconds")?;
                session.seek_to(seconds).await.context("seek failed")?;
            }
            "v" => {
                let volume = parse_u8_arg(parts.next(), "volume")?;
                session.set_volume(volume).await.context("volume failed")?;
            }
            "q" => break,
            _ => print_help(),
        }
    }
    Ok(())
}

fn parse_f64_arg(value: Option<&str>, name: &str) -> Result<f64> {
    value
        .ok_or_else(|| anyhow!("missing {name}"))?
        .parse()
        .with_context(|| format!("invalid {name}"))
}

fn parse_u8_arg(value: Option<&str>, name: &str) -> Result<u8> {
    let parsed: u8 = value
        .ok_or_else(|| anyhow!("missing {name}"))?
        .parse()
        .with_context(|| format!("invalid {name}"))?;
    if parsed > 100 {
        return Err(anyhow!("{name} must be between 0 and 100"));
    }
    Ok(parsed)
}

fn print_help() {
    println!("Commands: p, r, n, b, s <secs>, v <0-100>, q");
}

fn print_lounge_event(event: &LoungeEvent) {
    match event {
        LoungeEvent::NowPlaying {
            video_id,
            current_time,
            duration,
            state,
            ..
        } => println!(
            "[status] {} {} {}/{}",
            state_label(*state),
            video_id.as_deref().unwrap_or("(unknown)"),
            format_duration(*current_time),
            format_duration(*duration)
        ),
        LoungeEvent::StateChange {
            current_time,
            duration,
            state,
        } => println!(
            "[status] {} {}/{}",
            state_label(*state),
            format_duration(*current_time),
            format_duration(*duration)
        ),
        LoungeEvent::VolumeChanged { volume, muted } => {
            println!("[volume] {volume}{}", if *muted { " muted" } else { "" });
        }
        LoungeEvent::PlaylistModified {
            video_ids,
            current_index,
            ..
        } => {
            let index = current_index
                .map(|idx| idx.to_string())
                .unwrap_or_else(|| "?".to_string());
            println!("[queue] {} videos, current index {index}", video_ids.len());
        }
        LoungeEvent::Disconnected => println!("[status] disconnected"),
        LoungeEvent::LoungeStatus(_) | LoungeEvent::Raw { .. } => {}
    }
}

fn state_label(state: PlaybackState) -> &'static str {
    match state {
        PlaybackState::Unstarted => "unstarted",
        PlaybackState::Ended => "ended",
        PlaybackState::Playing => "playing",
        PlaybackState::Paused => "paused",
        PlaybackState::Buffering => "buffering",
        PlaybackState::Cued => "cued",
        PlaybackState::Unknown(_) => "unknown",
    }
}

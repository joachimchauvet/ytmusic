use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

const UPDATE_STAMP: &str = ".yt-dlp-update-stamp";
const UPDATE_INTERVAL: Duration = Duration::from_secs(72 * 60 * 60);

/// A direct audio stream resolved by yt-dlp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedStream {
    /// Direct HTTPS media URL.
    pub url: String,
    /// Container extension reported by yt-dlp.
    pub ext: String,
    /// Browser media MIME type for the resolved audio stream.
    pub mime_type: String,
    /// YouTube format identifier.
    pub itag: u32,
    /// Approximate audio bitrate in bits per second.
    pub bitrate_bps: u32,
    /// Approximate media duration in milliseconds.
    pub duration_ms: Option<u64>,
}

/// Errors returned by yt-dlp management and resolution.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Failed to spawn the yt-dlp process.
    #[error("failed to spawn yt-dlp: {0}")]
    Spawn(#[from] std::io::Error),
    /// yt-dlp exited unsuccessfully.
    #[error("yt-dlp exited with status {code:?}: {stderr}")]
    ExitStatus {
        /// Process exit code, when available.
        code: Option<i32>,
        /// Trimmed stderr text.
        stderr: String,
    },
    /// yt-dlp output could not be parsed.
    #[error("failed to parse yt-dlp output: {0}")]
    Parse(String),
    /// The requested media is unavailable.
    #[error("video unavailable: {0}")]
    Unavailable(String),
    /// Failed to download or install the managed yt-dlp binary.
    #[error("failed to download yt-dlp: {0}")]
    Download(String),
}

/// Result alias for yt-dlp operations.
pub type Result<T> = std::result::Result<T, Error>;

/// Returns the managed yt-dlp binary path inside `bin_dir`.
pub fn managed_path(bin_dir: &Path) -> PathBuf {
    let file_name = if cfg!(target_os = "windows") {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    };
    bin_dir.join(file_name)
}

/// Returns the managed binary when installed, or a bare `yt-dlp` PATH fallback.
pub fn program(bin_dir: &Path) -> PathBuf {
    let managed = managed_path(bin_dir);
    if managed.exists() {
        managed
    } else {
        PathBuf::from("yt-dlp")
    }
}

/// Ensures a managed yt-dlp binary exists in `bin_dir`.
pub async fn ensure(bin_dir: &Path) -> Result<()> {
    let path = managed_path(bin_dir);
    if path.exists() {
        return Ok(());
    }

    tokio::fs::create_dir_all(bin_dir)
        .await
        .map_err(|err| Error::Download(err.to_string()))?;

    let url = download_url();
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|err| Error::Download(err.to_string()))?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|err| Error::Download(err.to_string()))?;
    if !response.status().is_success() {
        return Err(Error::Download(format!(
            "download returned HTTP status {}",
            response.status()
        )));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|err| Error::Download(err.to_string()))?;

    let mut file = tokio::fs::File::create(&path)
        .await
        .map_err(|err| Error::Download(err.to_string()))?;
    file.write_all(&bytes)
        .await
        .map_err(|err| Error::Download(err.to_string()))?;
    file.flush()
        .await
        .map_err(|err| Error::Download(err.to_string()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let permissions = std::fs::Permissions::from_mode(0o755);
        tokio::fs::set_permissions(&path, permissions)
            .await
            .map_err(|err| Error::Download(err.to_string()))?;
    }

    Ok(())
}

/// Best-effort self-update for the managed yt-dlp binary.
pub async fn maybe_self_update(bin_dir: &Path) -> Result<()> {
    let stamp = bin_dir.join(UPDATE_STAMP);
    if !stamp_is_stale(&stamp).await {
        return Ok(());
    }

    let update_result = Command::new(program(bin_dir)).arg("-U").output().await;
    match update_result {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            tracing::warn!(
                "yt-dlp self-update exited with status {:?}: {}",
                output.status.code(),
                stderr
            );
        }
        Err(err) => tracing::warn!("failed to run yt-dlp self-update: {err}"),
    }

    if let Err(err) = touch_stamp(bin_dir, &stamp).await {
        tracing::warn!("failed to write yt-dlp update stamp: {err}");
    }

    Ok(())
}

/// Resolves a YouTube video id to a direct audio stream by invoking yt-dlp.
pub async fn resolve(program: &Path, video_id: &str) -> Result<ResolvedStream> {
    if !valid_video_id(video_id) {
        return Err(Error::Parse("invalid video id".to_string()));
    }

    let url = format!("https://www.youtube.com/watch?v={video_id}");
    let output = Command::new(program)
        .args([
            // YouTube may bind direct stream URLs to the resolver's public IP.
            // A Cast receiver has its own IPv6 address, while devices on this
            // LAN share the IPv4 NAT address, so IPv4 keeps the URL usable by
            // the receiver as well as the desktop sender.
            "--force-ipv4",
            "-j",
            "-f",
            "bestaudio[ext=m4a]/bestaudio",
            "--no-playlist",
            "--no-warnings",
            "--extractor-args",
            "youtube:player_client=tv,android_vr",
            &url,
        ])
        .output()
        .await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let lower = stderr.to_ascii_lowercase();
        if lower.contains("video unavailable") || lower.contains("not available") {
            return Err(Error::Unavailable(stderr));
        }
        return Err(Error::ExitStatus {
            code: output.status.code(),
            stderr,
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_ytdlp_json(&stdout)
}

/// Downloads the selected audio stream to a local M4A file.
///
/// yt-dlp handles the challenge and request context associated with YouTube's
/// signed stream URLs, which a Cast receiver cannot reproduce.
pub async fn download_audio(program: &Path, video_id: &str, destination: &Path) -> Result<()> {
    if !valid_video_id(video_id) {
        return Err(Error::Parse("invalid video id".to_string()));
    }
    let url = format!("https://www.youtube.com/watch?v={video_id}");
    let output = Command::new(program)
        .args([
            "--force-ipv4",
            "-f",
            "bestaudio[ext=m4a]/bestaudio",
            "--no-playlist",
            "--no-warnings",
            "--no-part",
            "--force-overwrites",
            "--extractor-args",
            "youtube:player_client=tv,android_vr",
            "-o",
            &destination.to_string_lossy(),
            &url,
        ])
        .output()
        .await?;
    if !output.status.success() {
        return Err(Error::ExitStatus {
            code: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }
    if !destination.is_file() {
        return Err(Error::Parse(
            "yt-dlp did not create the audio file".to_string(),
        ));
    }
    Ok(())
}

/// Parses a single yt-dlp `-j` JSON object into a resolved stream.
pub fn parse_ytdlp_json(stdout: &str) -> Result<ResolvedStream> {
    let value: Value = serde_json::from_str(stdout).map_err(|err| Error::Parse(err.to_string()))?;
    let url = value
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Parse("missing url".to_string()))?
        .to_string();
    let ext = value
        .get("ext")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let acodec = value
        .get("acodec")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let itag = value.get("format_id").and_then(value_as_u32).unwrap_or(0);
    let bitrate_bps = value
        .get("abr")
        .and_then(value_as_f64)
        .map(|abr| ((abr * 10.0).round() * 100.0) as u32)
        .unwrap_or(0);
    let duration_ms = value
        .get("duration")
        .and_then(value_as_f64)
        .map(|secs| (secs * 1000.0).round() as u64);
    let mime_type = mime_type(&ext, acodec).to_string();

    Ok(ResolvedStream {
        url,
        ext,
        mime_type,
        itag,
        bitrate_bps,
        duration_ms,
    })
}

fn download_url() -> &'static str {
    if cfg!(target_os = "linux") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp"
    } else if cfg!(target_os = "macos") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos"
    } else if cfg!(target_os = "windows") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
    } else {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp"
    }
}

async fn stamp_is_stale(stamp: &Path) -> bool {
    let Ok(metadata) = tokio::fs::metadata(stamp).await else {
        return true;
    };
    let Ok(modified) = metadata.modified() else {
        return true;
    };
    let Ok(age) = SystemTime::now().duration_since(modified) else {
        return true;
    };
    age >= UPDATE_INTERVAL
}

async fn touch_stamp(bin_dir: &Path, stamp: &Path) -> std::io::Result<()> {
    tokio::fs::create_dir_all(bin_dir).await?;
    tokio::fs::write(stamp, b"").await
}

fn valid_video_id(video_id: &str) -> bool {
    video_id.len() == 11
        && video_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn value_as_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(string) => string.parse().ok(),
        _ => None,
    }
}

fn value_as_u32(value: &Value) -> Option<u32> {
    match value {
        Value::Number(number) => number.as_u64().and_then(|value| u32::try_from(value).ok()),
        Value::String(string) => string.parse().ok(),
        _ => None,
    }
}

fn mime_type(ext: &str, acodec: &str) -> &'static str {
    if ext == "m4a" || acodec.starts_with("mp4a") {
        "audio/mp4"
    } else if ext == "webm" || acodec.starts_with("opus") {
        "audio/webm; codecs=\"opus\""
    } else {
        "audio/mp4"
    }
}

//! Lounge playback commands and `x-www-form-urlencoded` body construction.
//!
//! Every command is a single request `req0` posted to the bind endpoint. The
//! command selector goes in `req0__sc` and its arguments in `req0_<name>`; the
//! request set is prefixed by `count=1`; command POSTs add the session command
//! offset as `ofs=<n>`.
//!
//! The builders here are pure and produce an ordered `Vec<(String, String)>` so
//! the exact serialized body can be asserted in unit tests via [`encode`].

/// A Lounge command reduced to its ordered form parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// The command selector value (e.g. `"setPlaylist"`), for logging/tests.
    pub sc: &'static str,
    /// Ordered form parameters, including `count` and `req0__sc`.
    pub params: Vec<(String, String)>,
}

impl Command {
    fn new(sc: &'static str) -> Command {
        Command {
            sc,
            params: vec![
                ("count".to_string(), "1".to_string()),
                ("req0__sc".to_string(), sc.to_string()),
            ],
        }
    }

    fn arg(mut self, key: &str, value: impl Into<String>) -> Command {
        self.params.push((format!("req0_{key}"), value.into()));
        self
    }

    /// Serializes this command to an `x-www-form-urlencoded` body string.
    pub fn body(&self) -> String {
        encode(&self.params)
    }

    /// Serializes this command for a live session with the Lounge command offset.
    pub(crate) fn body_with_offset(&self, ofs: u64) -> String {
        let mut params = Vec::with_capacity(self.params.len() + 1);
        params.push(("count".to_string(), "1".to_string()));
        params.push(("ofs".to_string(), ofs.to_string()));
        params.extend(self.params.iter().skip(1).cloned());
        encode(&params)
    }
}

/// Starts a fresh queue: play `video_id` now and enqueue `video_ids`.
///
/// `index` is the index within `video_ids` to start at (`0` for the first).
/// `current_time` is the start offset in seconds.
pub fn set_playlist(
    video_id: &str,
    video_ids: &[String],
    index: i32,
    current_time: f64,
    list_id: Option<&str>,
) -> Command {
    let ids_csv = if video_ids.is_empty() {
        video_id.to_string()
    } else {
        video_ids.join(",")
    };
    Command::new("setPlaylist")
        .arg("videoId", video_id)
        .arg("currentTime", format_num(current_time))
        .arg("currentIndex", index.to_string())
        .arg("audioOnly", "false")
        .arg("videoIds", ids_csv)
        .arg("listId", list_id.unwrap_or(""))
}

/// Appends a video to the end of the queue.
pub fn add_video(video_id: &str) -> Command {
    Command::new("addVideo").arg("videoId", video_id)
}

/// Inserts a video to play right after the current one.
pub fn insert_video(video_id: &str) -> Command {
    Command::new("insertVideo").arg("videoId", video_id)
}

/// Removes a video from the queue.
pub fn remove_video(video_id: &str) -> Command {
    Command::new("removeVideo").arg("videoId", video_id)
}

/// Resumes playback.
pub fn play() -> Command {
    Command::new("play")
}

/// Pauses playback.
pub fn pause() -> Command {
    Command::new("pause")
}

/// Skips to the next video in the queue.
pub fn next() -> Command {
    Command::new("next")
}

/// Returns to the previous video in the queue.
pub fn previous() -> Command {
    Command::new("previous")
}

/// Seeks to `seconds` within the current video.
pub fn seek_to(seconds: f64) -> Command {
    Command::new("seekTo").arg("newTime", format_num(seconds))
}

/// Sets the player volume, `0..=100`.
pub fn set_volume(volume: u8) -> Command {
    Command::new("setVolume").arg("volume", volume.min(100).to_string())
}

/// Formats a float without a trailing `.0` for whole numbers (the Lounge API and
/// the reference clients send integer-looking times).
fn format_num(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        // Trim to a reasonable precision, dropping trailing zeros.
        let mut s = format!("{v:.3}");
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        s
    }
}

/// Encodes ordered key/value pairs as an `x-www-form-urlencoded` string.
pub fn encode<K: AsRef<str>, V: AsRef<str>>(pairs: &[(K, V)]) -> String {
    let mut ser = form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        ser.append_pair(k.as_ref(), v.as_ref());
    }
    ser.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_playlist_body_is_exact() {
        let cmd = set_playlist("dQw4w9WgXcQ", &[], 0, 0.0, None);
        assert_eq!(
            cmd.body(),
            "count=1&req0__sc=setPlaylist&req0_videoId=dQw4w9WgXcQ\
             &req0_currentTime=0&req0_currentIndex=0&req0_audioOnly=false\
             &req0_videoIds=dQw4w9WgXcQ&req0_listId="
        );
        // Live command POSTs must carry the Channel API command offset (`ofs`) in
        // the body; missing it is accepted HTTP-wise but ignored by receivers.
        assert_eq!(
            cmd.body_with_offset(0),
            "count=1&ofs=0&req0__sc=setPlaylist&req0_videoId=dQw4w9WgXcQ\
             &req0_currentTime=0&req0_currentIndex=0&req0_audioOnly=false\
             &req0_videoIds=dQw4w9WgXcQ&req0_listId="
        );
    }

    #[test]
    fn set_playlist_with_list_and_time() {
        let ids = vec![
            "aaaaaaaaaaa".to_string(),
            "bbbbbbbbbbb".to_string(),
            "ccccccccccc".to_string(),
        ];
        let cmd = set_playlist("bbbbbbbbbbb", &ids, 1, 12.0, None);
        assert_eq!(
            cmd.body(),
            "count=1&req0__sc=setPlaylist&req0_videoId=bbbbbbbbbbb\
             &req0_currentTime=12&req0_currentIndex=1&req0_audioOnly=false\
             &req0_videoIds=aaaaaaaaaaa%2Cbbbbbbbbbbb%2Cccccccccccc&req0_listId="
        );
    }

    #[test]
    fn set_playlist_with_list_id_is_exact() {
        let cmd = set_playlist("dQw4w9WgXcQ", &[], 0, 0.0, Some("PLabc"));
        assert_eq!(
            cmd.body_with_offset(3),
            "count=1&ofs=3&req0__sc=setPlaylist&req0_videoId=dQw4w9WgXcQ\
             &req0_currentTime=0&req0_currentIndex=0&req0_audioOnly=false\
             &req0_videoIds=dQw4w9WgXcQ&req0_listId=PLabc"
        );
    }

    #[test]
    fn add_video_body_is_exact() {
        assert_eq!(
            add_video("dQw4w9WgXcQ").body(),
            "count=1&req0__sc=addVideo&req0_videoId=dQw4w9WgXcQ"
        );
    }

    #[test]
    fn transport_commands_have_no_args() {
        assert_eq!(play().body(), "count=1&req0__sc=play");
        assert_eq!(pause().body(), "count=1&req0__sc=pause");
        assert_eq!(next().body(), "count=1&req0__sc=next");
        assert_eq!(previous().body(), "count=1&req0__sc=previous");
    }

    #[test]
    fn seek_to_formats_time() {
        assert_eq!(
            seek_to(90.0).body(),
            "count=1&req0__sc=seekTo&req0_newTime=90"
        );
        assert_eq!(
            seek_to(90.5).body(),
            "count=1&req0__sc=seekTo&req0_newTime=90.5"
        );
    }

    #[test]
    fn set_volume_clamps_and_serializes() {
        assert_eq!(
            set_volume(50).body(),
            "count=1&req0__sc=setVolume&req0_volume=50"
        );
        assert_eq!(
            set_volume(200).body(),
            "count=1&req0__sc=setVolume&req0_volume=100"
        );
    }

    #[test]
    fn format_num_drops_trailing_zeros() {
        assert_eq!(format_num(0.0), "0");
        assert_eq!(format_num(5.0), "5");
        assert_eq!(format_num(5.25), "5.25");
        assert_eq!(format_num(5.500), "5.5");
    }
}

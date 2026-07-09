//! The reqwest-based InnerTube client.

use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{json, Value};
use tokio::sync::Mutex as AsyncMutex;

use crate::auth::{CookieAuth, OAuthCredentials, Token, TokenStore};
use crate::error::{Error, Result};
use crate::model::{Album, Artist, HomeFeed, Playlist, QueueTrack, SearchFilter, SearchResults};
use crate::parse;
use crate::player::{parse_player_response, PlayerFailure, PlayerParseOutcome, PlayerStream};

const ORIGIN: &str = "https://music.youtube.com";
const API_BASE: &str = "https://music.youtube.com/youtubei/v1/";
const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:88.0) Gecko/20100101 Firefox/88.0";

struct PlayerClientSpec {
    label: &'static str,
    host: &'static str,
    client_name: &'static str,
    client_version: &'static str,
    client_name_header: &'static str,
    user_agent: &'static str,
    kind: PlayerClientKind,
}

enum PlayerClientKind {
    AndroidMusic,
    IosMusic,
    AndroidVr,
    TvHtml5,
    WebRemix,
}

const ANDROID_MUSIC_USER_AGENT: &str =
    "com.google.android.apps.youtube.music/7.27.52 (Linux; U; Android 11) gzip";
const IOS_MUSIC_USER_AGENT: &str =
    "com.google.ios.youtubemusic/7.27.0 (iPhone16,2; U; CPU iOS 18_1_0 like Mac OS X;)";
const ANDROID_VR_USER_AGENT: &str = "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip";
const TVHTML5_USER_AGENT: &str = "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/25.lts.30.1034943-gold (unlike Gecko), Unknown_TV_Unknown_0/Unknown (Unknown, Unknown)";

const PLAYER_CLIENTS: &[PlayerClientSpec] = &[
    // ANDROID_MUSIC: YouTube Music Android app client, needed for licensed Art Tracks.
    // source: yt-dlp INNERTUBE_CLIENTS, observed 2026-07.
    PlayerClientSpec {
        label: "ANDROID_MUSIC",
        host: "music.youtube.com",
        client_name: "ANDROID_MUSIC",
        client_version: "7.27.52",
        client_name_header: "21",
        user_agent: ANDROID_MUSIC_USER_AGENT,
        kind: PlayerClientKind::AndroidMusic,
    },
    // IOS_MUSIC: YouTube Music iOS app client, needed for licensed Art Tracks.
    // source: yt-dlp INNERTUBE_CLIENTS, observed 2026-07.
    PlayerClientSpec {
        label: "IOS_MUSIC",
        host: "music.youtube.com",
        client_name: "IOS_MUSIC",
        client_version: "7.27.0",
        client_name_header: "26",
        user_agent: IOS_MUSIC_USER_AGENT,
        kind: PlayerClientKind::IosMusic,
    },
    // ANDROID_VR: yt-dlp's default unauthenticated client; pinned before SABR-only regression.
    // source: yt-dlp INNERTUBE_CLIENTS, observed 2026-07.
    PlayerClientSpec {
        label: "ANDROID_VR",
        host: "www.youtube.com",
        client_name: "ANDROID_VR",
        client_version: "1.65.10",
        client_name_header: "28",
        user_agent: ANDROID_VR_USER_AGENT,
        kind: PlayerClientKind::AndroidVr,
    },
    // TVHTML5: cookie-capable TV client and natural fallback for this app's TV OAuth flow.
    // source: yt-dlp INNERTUBE_CLIENTS, observed 2026-07.
    PlayerClientSpec {
        label: "TVHTML5",
        host: "www.youtube.com",
        client_name: "TVHTML5",
        client_version: "7.20260114.12.00",
        client_name_header: "7",
        user_agent: TVHTML5_USER_AGENT,
        kind: PlayerClientKind::TvHtml5,
    },
    // WEB_REMIX: existing YouTube Music client, kept as a final compatibility fallback.
    // source: yt-dlp INNERTUBE_CLIENTS, observed 2026-07.
    PlayerClientSpec {
        label: "WEB_REMIX",
        host: "music.youtube.com",
        client_name: "WEB_REMIX",
        client_version: "",
        client_name_header: "67",
        user_agent: USER_AGENT,
        kind: PlayerClientKind::WebRemix,
    },
];

/// Selected authentication mode for a [`Client`].
enum Auth {
    Cookie(CookieAuth),
    OAuth {
        creds: OAuthCredentials,
        token: AsyncMutex<Token>,
        store: Option<Arc<dyn TokenStore>>,
    },
}

/// Async client for the YouTube Music InnerTube API.
///
/// Construct one of:
/// * [`Client::new`] — unauthenticated (search / browse / next all work).
/// * [`Client::with_cookie`] — raw-cookie auth.
/// * [`Client::with_oauth`] — OAuth device-flow token with auto-refresh.
pub struct Client {
    http: reqwest::Client,
    client_version: String,
    /// Cached `visitorData` echoed back by the API; improves catalog coverage.
    visitor_data: Mutex<Option<String>>,
    auth: Option<Auth>,
}

impl Client {
    /// Create an unauthenticated client.
    pub fn new() -> Result<Self> {
        Self::with_auth(None)
    }

    /// Create a client authenticated with a raw `Cookie` header.
    pub fn with_cookie(cookie: impl Into<String>) -> Result<Self> {
        let auth = CookieAuth::new(cookie)?;
        Self::with_auth(Some(Auth::Cookie(auth)))
    }

    /// Create a client authenticated with an OAuth [`Token`]. The token is
    /// refreshed automatically using `creds` when it is about to expire; if a
    /// [`TokenStore`] is provided, refreshed tokens are persisted through it.
    pub fn with_oauth(
        creds: OAuthCredentials,
        token: Token,
        store: Option<Arc<dyn TokenStore>>,
    ) -> Result<Self> {
        Self::with_auth(Some(Auth::OAuth {
            creds,
            token: AsyncMutex::new(token),
            store,
        }))
    }

    fn with_auth(auth: Option<Auth>) -> Result<Self> {
        let http = reqwest::Client::builder().user_agent(USER_AGENT).build()?;
        Ok(Client {
            http,
            client_version: current_client_version(),
            visitor_data: Mutex::new(None),
            auth,
        })
    }

    fn visitor_data(&self) -> MutexGuard<'_, Option<String>> {
        self.visitor_data
            .lock()
            .unwrap_or_else(|err| err.into_inner())
    }

    /// Access the underlying HTTP client (used by the auth flows).
    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    /// The `WEB_REMIX` client version string this client sends.
    pub fn client_version(&self) -> &str {
        &self.client_version
    }

    // -- request plumbing ---------------------------------------------------

    fn context(&self) -> Value {
        let visitor = self.visitor_data().clone();
        let mut client = json!({
            "clientName": "WEB_REMIX",
            "clientVersion": self.client_version,
            "hl": "en",
            "gl": "US",
        });
        if let Some(v) = visitor {
            client["visitorData"] = json!(v);
        }
        json!({ "context": { "client": client, "user": {} } })
    }

    fn player_context(&self, spec: &PlayerClientSpec) -> Value {
        match spec.kind {
            PlayerClientKind::AndroidMusic => json!({
                "client": {
                    "clientName": spec.client_name,
                    "clientVersion": spec.client_version,
                    "androidSdkVersion": 30,
                    "userAgent": spec.user_agent,
                    "osName": "Android",
                    "osVersion": "11",
                    "hl": "en",
                    "gl": "US",
                },
                "user": {},
            }),
            PlayerClientKind::IosMusic => json!({
                "client": {
                    "clientName": spec.client_name,
                    "clientVersion": spec.client_version,
                    "deviceMake": "Apple",
                    "deviceModel": "iPhone16,2",
                    "userAgent": spec.user_agent,
                    "osName": "iPhone",
                    "osVersion": "18.1.0.22B83",
                    "hl": "en",
                    "gl": "US",
                },
                "user": {},
            }),
            PlayerClientKind::AndroidVr => json!({
                "client": {
                    "clientName": spec.client_name,
                    "clientVersion": spec.client_version,
                    "deviceMake": "Oculus",
                    "deviceModel": "Quest 3",
                    "androidSdkVersion": 32,
                    "osName": "Android",
                    "osVersion": "12L",
                    "userAgent": spec.user_agent,
                    "hl": "en",
                    "gl": "US",
                },
                "user": {},
            }),
            PlayerClientKind::TvHtml5 => json!({
                "client": {
                    "clientName": spec.client_name,
                    "clientVersion": spec.client_version,
                    "userAgent": spec.user_agent,
                    "hl": "en",
                    "gl": "US",
                },
                "user": {},
            }),
            PlayerClientKind::WebRemix => {
                let mut client = json!({
                    "clientName": spec.client_name,
                    "clientVersion": self.client_version,
                    "hl": "en",
                    "gl": "US",
                });
                if let Some(v) = self.visitor_data().clone() {
                    client["visitorData"] = json!(v);
                }
                json!({ "client": client, "user": {} })
            }
        }
    }

    /// POST `body` to `endpoint` and return the parsed JSON response.
    async fn request(&self, endpoint: &str, body: Value) -> Result<Value> {
        // Merge the context into the request body.
        let mut full = self.context();
        if let (Some(obj), Value::Object(extra)) = (full.as_object_mut(), body) {
            for (k, v) in extra {
                obj.insert(k, v);
            }
        }

        let url = format!("{API_BASE}{endpoint}?prettyPrint=false");
        let mut req = self
            .http
            .post(&url)
            .header("origin", ORIGIN)
            .header("referer", format!("{ORIGIN}/"))
            .header("content-type", "application/json")
            .header("x-goog-authuser", "0");

        if let Some(v) = self.visitor_data().clone() {
            req = req.header("x-goog-visitor-id", v);
        }
        req = self.apply_auth(req).await?;

        let resp = req.json(&full).send().await?;
        let status = resp.status();
        let value: Value = resp.json().await?;

        if !status.is_success() {
            let message = value
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("request failed")
                .to_owned();
            return Err(Error::Api {
                status: status.as_u16(),
                message,
            });
        }

        // Cache visitorData for subsequent requests.
        if let Some(v) = value
            .pointer("/responseContext/visitorData")
            .and_then(Value::as_str)
        {
            *self.visitor_data() = Some(v.to_owned());
        }

        Ok(value)
    }

    async fn request_player_at(
        &self,
        spec: &PlayerClientSpec,
        context: Value,
        body: Value,
    ) -> Result<Value> {
        let mut full = json!({ "context": context });
        if let (Some(obj), Value::Object(extra)) = (full.as_object_mut(), body) {
            for (k, v) in extra {
                obj.insert(k, v);
            }
        }

        let origin = format!("https://{}", spec.host);
        let url = format!("{origin}/youtubei/v1/player?prettyPrint=false");
        let version_header = match spec.kind {
            PlayerClientKind::WebRemix => self.client_version.as_str(),
            PlayerClientKind::AndroidMusic
            | PlayerClientKind::IosMusic
            | PlayerClientKind::AndroidVr
            | PlayerClientKind::TvHtml5 => spec.client_version,
        };
        let mut req = self
            .http
            .post(&url)
            .header("origin", &origin)
            .header("referer", format!("{origin}/"))
            .header("content-type", "application/json")
            .header("x-goog-authuser", "0")
            .header("x-youtube-client-name", spec.client_name_header)
            .header("x-youtube-client-version", version_header)
            .header(reqwest::header::USER_AGENT, spec.user_agent);

        if matches!(spec.kind, PlayerClientKind::WebRemix) {
            if let Some(v) = self.visitor_data().clone() {
                req = req.header("x-goog-visitor-id", v);
            }
        }
        req = self.apply_auth(req).await?;

        let resp = req.json(&full).send().await?;
        let status = resp.status();
        let value: Value = resp.json().await?;

        if !status.is_success() {
            let message = value
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("request failed")
                .to_owned();
            return Err(Error::Api {
                status: status.as_u16(),
                message,
            });
        }

        Ok(value)
    }

    async fn apply_auth(&self, req: reqwest::RequestBuilder) -> Result<reqwest::RequestBuilder> {
        match &self.auth {
            None => Ok(req),
            Some(Auth::Cookie(cookie)) => Ok(req
                .header("authorization", cookie.authorization(ORIGIN))
                .header("cookie", cookie.cookie.clone())),
            Some(Auth::OAuth {
                creds,
                token,
                store,
            }) => {
                let mut guard = token.lock().await;
                if guard.is_expiring() && !guard.refresh_token.is_empty() {
                    let fresh = creds.refresh(&self.http, &guard.refresh_token).await?;
                    *guard = fresh;
                    if let Some(store) = store {
                        store.store(&guard.to_json());
                    }
                }
                Ok(req.header("authorization", guard.authorization()))
            }
        }
    }

    // -- public API ---------------------------------------------------------

    /// Search the catalog. With no filter this returns a mix of result types;
    /// with a [`SearchFilter`] only the matching bucket is populated.
    pub async fn search(&self, query: &str, filter: Option<SearchFilter>) -> Result<SearchResults> {
        let mut body = json!({ "query": query });
        if let Some(f) = filter {
            body["params"] = json!(f.params());
        }
        let resp = self.request("search", body).await?;
        Ok(parse::search::parse_search(&resp, filter))
    }

    /// Fetch the personalized (or generic, when unauthenticated) home feed.
    pub async fn get_home(&self) -> Result<HomeFeed> {
        let body = json!({ "browseId": "FEmusic_home" });
        let resp = self.request("browse", body).await?;
        Ok(parse::browse::parse_home(&resp))
    }

    /// Fetch an album page by its `MPRE...` browse id.
    pub async fn get_album(&self, browse_id: &str) -> Result<Album> {
        let body = json!({ "browseId": browse_id });
        let resp = self.request("browse", body).await?;
        parse::browse::parse_album(&resp, browse_id)
            .ok_or_else(|| Error::parse(format!("album {browse_id}")))
    }

    /// Fetch an artist page by its `UC...` browse id.
    pub async fn get_artist(&self, browse_id: &str) -> Result<Artist> {
        let body = json!({ "browseId": browse_id });
        let resp = self.request("browse", body).await?;
        parse::browse::parse_artist(&resp, browse_id)
            .ok_or_else(|| Error::parse(format!("artist {browse_id}")))
    }

    /// Fetch a playlist page by its `VL...` browse id. A bare `PL...` id is
    /// accepted and prefixed with `VL` automatically.
    pub async fn get_playlist(&self, browse_id: &str) -> Result<Playlist> {
        let normalized = if browse_id.starts_with("VL") {
            browse_id.to_owned()
        } else {
            format!("VL{browse_id}")
        };
        let body = json!({ "browseId": normalized });
        let resp = self.request("browse", body).await?;
        parse::browse::parse_playlist(&resp, &normalized)
            .ok_or_else(|| Error::parse(format!("playlist {normalized}")))
    }

    /// Fetch the watch/radio queue (up-next) for a video id via the `next`
    /// endpoint — used to build cast queues.
    pub async fn get_watch_queue(&self, video_id: &str) -> Result<Vec<QueueTrack>> {
        let body = json!({
            "videoId": video_id,
            "playlistId": format!("RDAMVM{video_id}"),
            "params": "wAEB",
            "isAudioOnly": true,
        });
        let resp = self.request("next", body).await?;
        Ok(parse::watch::parse_watch_queue(&resp))
    }

    /// Resolve an audio stream for `video_id` via the InnerTube `player`
    /// endpoint, trying the current ordered client-context fallback list.
    pub async fn get_player(&self, video_id: &str) -> Result<PlayerStream> {
        let mut failures = Vec::new();
        let total = PLAYER_CLIENTS.len();

        for (idx, spec) in PLAYER_CLIENTS.iter().enumerate() {
            let is_last = idx + 1 == total;
            let body = json!({
                "videoId": video_id,
                "contentCheckOk": true,
                "racyCheckOk": true,
            });
            let resp = self
                .request_player_at(spec, self.player_context(spec), body)
                .await?;

            match parse_player_response(&resp, is_last) {
                Ok(PlayerParseOutcome::Stream(stream)) => return Ok(stream),
                Ok(PlayerParseOutcome::DeadEnd(failure)) => {
                    failures.push((spec.label, failure));
                }
                Err(Error::PlayabilityError { status, reason }) => {
                    failures.push((spec.label, PlayerFailure { status, reason }));
                }
                Err(err) => return Err(err),
            }
        }

        let failure = format_multi_client_failure(&failures);
        Err(Error::PlayabilityError {
            status: failure.status,
            reason: format!("{} (tried {total} player client contexts)", failure.reason),
        })
    }
}

fn format_multi_client_failure(failures: &[(&str, PlayerFailure)]) -> PlayerFailure {
    let details = if failures.is_empty() {
        "no player client returned a usable response".to_owned()
    } else {
        failures
            .iter()
            .map(|(label, failure)| format!("{label}: {} ({})", failure.status, failure.reason))
            .collect::<Vec<_>>()
            .join("; ")
    };

    let has_login_required = failures
        .iter()
        .any(|(_, failure)| failure.status == "LOGIN_REQUIRED");
    let all_unplayable = !failures.is_empty()
        && failures
            .iter()
            .all(|(_, failure)| matches!(failure.status.as_str(), "UNPLAYABLE" | "ERROR"));

    let (status, prefix) = if has_login_required {
        (
            "LOGIN_REQUIRED",
            "sign-in may help; player client failures were",
        )
    } else if all_unplayable {
        (
            "UNPLAYABLE",
            "all player client contexts reported unavailable/unplayable",
        )
    } else {
        ("NO_PLAYABLE_STREAM", "player client failures were")
    };

    PlayerFailure {
        status: status.to_owned(),
        reason: format!("{prefix}: {details}"),
    }
}

/// Compute the current `WEB_REMIX` client version: `1.<YYYYMMDD>.01.00`.
fn current_client_version() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    format!("1.{y:04}{m:02}{d:02}.01.00")
}

/// Convert a count of days since the Unix epoch to a `(year, month, day)`
/// Gregorian date. Howard Hinnant's `civil_from_days` algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_version_shape() {
        let v = current_client_version();
        // 1.YYYYMMDD.01.00
        let parts: Vec<&str> = v.split('.').collect();
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0], "1");
        assert_eq!(parts[1].len(), 8);
        assert!(parts[1].chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn civil_from_days_known_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(18_993), (2022, 1, 1));
    }

    #[test]
    fn visitor_data_lock_recovers_after_poison() {
        let client = Arc::new(Client::new().unwrap());
        let poisoned = Arc::clone(&client);

        let _ = std::thread::spawn(move || {
            let mut visitor = poisoned.visitor_data.lock().unwrap();
            *visitor = Some("visitor-before-panic".to_string());
            panic!("poison visitor_data");
        })
        .join();

        let context = client.context();
        assert_eq!(
            context.pointer("/context/client/visitorData"),
            Some(&Value::String("visitor-before-panic".to_string()))
        );

        *client.visitor_data() = Some("visitor-after-poison".to_string());
        assert_eq!(
            client.context().pointer("/context/client/visitorData"),
            Some(&Value::String("visitor-after-poison".to_string()))
        );
    }

    #[test]
    fn multi_client_failure_mentions_each_client_and_sign_in() {
        let failure = format_multi_client_failure(&[
            (
                "ANDROID_MUSIC",
                PlayerFailure {
                    status: "LOGIN_REQUIRED".to_owned(),
                    reason: "Sign in to confirm your age".to_owned(),
                },
            ),
            (
                "IOS_MUSIC",
                PlayerFailure {
                    status: "UNPLAYABLE".to_owned(),
                    reason: "Video unavailable".to_owned(),
                },
            ),
            (
                "ANDROID_VR",
                PlayerFailure {
                    status: "SABR_ONLY".to_owned(),
                    reason: "player response exposed SABR streaming only".to_owned(),
                },
            ),
        ]);

        assert_eq!(failure.status, "LOGIN_REQUIRED");
        assert!(failure.reason.contains("sign-in may help"));
        assert!(failure
            .reason
            .contains("ANDROID_MUSIC: LOGIN_REQUIRED (Sign in to confirm your age)"));
        assert!(failure
            .reason
            .contains("IOS_MUSIC: UNPLAYABLE (Video unavailable)"));
        assert!(failure
            .reason
            .contains("ANDROID_VR: SABR_ONLY (player response exposed SABR streaming only)"));
    }

    #[test]
    fn multi_client_failure_all_unplayable_does_not_suggest_sign_in() {
        let failure = format_multi_client_failure(&[
            (
                "ANDROID_MUSIC",
                PlayerFailure {
                    status: "UNPLAYABLE".to_owned(),
                    reason: "Video unavailable".to_owned(),
                },
            ),
            (
                "IOS_MUSIC",
                PlayerFailure {
                    status: "UNPLAYABLE".to_owned(),
                    reason: "This video is not available".to_owned(),
                },
            ),
        ]);

        assert_eq!(failure.status, "UNPLAYABLE");
        assert!(failure
            .reason
            .contains("all player client contexts reported unavailable/unplayable"));
        assert!(!failure.reason.contains("sign-in may help"));
        assert!(failure
            .reason
            .contains("ANDROID_MUSIC: UNPLAYABLE (Video unavailable)"));
        assert!(failure
            .reason
            .contains("IOS_MUSIC: UNPLAYABLE (This video is not available)"));
    }
}

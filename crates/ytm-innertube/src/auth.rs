//! Authentication for the InnerTube client.
//!
//! Two mechanisms are supported:
//!
//! * **OAuth TV device flow** ([`OAuthCredentials`]) — the user supplies a
//!   Google Cloud OAuth client of type *"TVs and Limited Input devices"*. We
//!   request a device code, show the user a `verification_url` + `user_code`,
//!   poll until they finish, and then refresh the access token automatically.
//! * **Cookie header auth** ([`CookieAuth`]) — the user pastes the raw `Cookie`
//!   header from a signed-in `music.youtube.com` session; requests are signed
//!   with a `SAPISIDHASH` Authorization header.
//!
//! Tokens are persisted by the embedding shell via the [`TokenStore`] trait
//! (e.g. the macOS Keychain).

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::error::{Error, Result};

/// OAuth scope requested for YouTube (Music) access.
pub const OAUTH_SCOPE: &str = "https://www.googleapis.com/auth/youtube";

const DEVICE_CODE_URL: &str = "https://oauth2.googleapis.com/device/code";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GRANT_DEVICE_CODE: &str = "urn:ietf:params:oauth:grant-type:device_code";
// TV device-flow tokens must be requested with a TV/limited-input user agent,
// otherwise Google rejects the client. `ytmusicapi` appends "Cobalt/Version".
const OAUTH_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:88.0) Gecko/20100101 Firefox/88.0 Cobalt/Version";

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Persistence hook for the serialized OAuth [`Token`]. The shell implements
/// this to store the token securely (Keychain on macOS) and reload it on
/// startup. All methods are synchronous and must not block for long.
pub trait TokenStore: Send + Sync {
    /// Load the previously stored serialized token, if any.
    fn load(&self) -> Option<String>;
    /// Persist the serialized token.
    fn store(&self, serialized: &str);
}

/// An OAuth token with enough information to refresh itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Token {
    /// Bearer access token sent in the `Authorization` header.
    pub access_token: String,
    /// Long-lived refresh token used to mint new access tokens.
    #[serde(default)]
    pub refresh_token: String,
    /// Token type, normally `"Bearer"`.
    #[serde(default = "default_bearer")]
    pub token_type: String,
    /// Granted scope.
    #[serde(default)]
    pub scope: String,
    /// UNIX epoch (seconds) at which `access_token` expires.
    #[serde(default)]
    pub expires_at: u64,
}

fn default_bearer() -> String {
    "Bearer".to_owned()
}

impl Token {
    fn from_raw(raw: &RawToken, previous_refresh: Option<&str>) -> Token {
        let refresh_token = raw
            .refresh_token
            .clone()
            .or_else(|| previous_refresh.map(str::to_owned))
            .unwrap_or_default();
        Token {
            access_token: raw.access_token.clone(),
            refresh_token,
            token_type: raw
                .token_type
                .clone()
                .unwrap_or_else(default_bearer),
            scope: raw.scope.clone().unwrap_or_default(),
            expires_at: now_secs() + raw.expires_in.unwrap_or(0),
        }
    }

    /// `true` if the access token has expired or will within 60 seconds.
    pub fn is_expiring(&self) -> bool {
        self.expires_at.saturating_sub(now_secs()) < 60
    }

    /// The value for the `Authorization` header (`"Bearer <access_token>"`).
    pub fn authorization(&self) -> String {
        let ty = if self.token_type.is_empty() {
            "Bearer"
        } else {
            &self.token_type
        };
        format!("{ty} {}", self.access_token)
    }

    /// Serialize the token to JSON for persistence via a [`TokenStore`].
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Deserialize a token previously produced by [`Token::to_json`].
    pub fn from_json(s: &str) -> Result<Token> {
        serde_json::from_str(s).map_err(|e| Error::Auth(format!("invalid stored token: {e}")))
    }
}

#[derive(Debug, Deserialize)]
struct RawToken {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    token_type: Option<String>,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
}

/// The device-code payload shown to the user during the TV device flow.
#[derive(Debug, Clone, Deserialize)]
pub struct DeviceCode {
    /// Opaque device code polled against the token endpoint.
    pub device_code: String,
    /// Short code the user types into the verification page.
    pub user_code: String,
    /// URL the user visits to enter the `user_code`.
    #[serde(alias = "verification_uri")]
    pub verification_url: String,
    /// Suggested polling interval in seconds.
    #[serde(default = "default_interval")]
    pub interval: u64,
    /// Seconds until the device code expires.
    #[serde(default)]
    pub expires_in: u64,
}

fn default_interval() -> u64 {
    5
}

/// Outcome of a single poll against the token endpoint.
#[derive(Debug)]
pub enum PollOutcome {
    /// The user has not finished authorizing yet; keep polling.
    Pending,
    /// The server asked us to slow down; increase the interval and keep polling.
    SlowDown,
    /// Authorization completed; here is the token.
    Ready(Token),
    /// The user denied the request or the code expired.
    Denied(String),
}

/// A Google OAuth client (id + secret) used to run the TV device flow.
#[derive(Debug, Clone)]
pub struct OAuthCredentials {
    /// OAuth client id.
    pub client_id: String,
    /// OAuth client secret.
    pub client_secret: String,
}

impl OAuthCredentials {
    /// Create credentials from a client id and secret.
    pub fn new(client_id: impl Into<String>, client_secret: impl Into<String>) -> Self {
        OAuthCredentials {
            client_id: client_id.into(),
            client_secret: client_secret.into(),
        }
    }

    /// Step 1: request a device/user code to display to the user.
    pub async fn request_device_code(&self, http: &reqwest::Client) -> Result<DeviceCode> {
        let resp = http
            .post(DEVICE_CODE_URL)
            .header(reqwest::header::USER_AGENT, OAUTH_USER_AGENT)
            .form(&[("client_id", self.client_id.as_str()), ("scope", OAUTH_SCOPE)])
            .send()
            .await?;
        let status = resp.status();
        let body: serde_json::Value = resp.json().await?;
        if !status.is_success() {
            return Err(oauth_error(status.as_u16(), &body));
        }
        serde_json::from_value(body)
            .map_err(|e| Error::Auth(format!("bad device code response: {e}")))
    }

    /// Step 2 (single attempt): exchange the device code for a token, reporting
    /// pending/slow-down states so callers can drive their own poll loop.
    pub async fn poll_once(
        &self,
        http: &reqwest::Client,
        device_code: &str,
    ) -> Result<PollOutcome> {
        let resp = http
            .post(TOKEN_URL)
            .header(reqwest::header::USER_AGENT, OAUTH_USER_AGENT)
            .form(&[
                ("client_id", self.client_id.as_str()),
                ("client_secret", self.client_secret.as_str()),
                ("code", device_code),
                ("grant_type", GRANT_DEVICE_CODE),
            ])
            .send()
            .await?;
        let body: serde_json::Value = resp.json().await?;
        if let Some(err) = body.get("error").and_then(|v| v.as_str()) {
            return Ok(match err {
                "authorization_pending" => PollOutcome::Pending,
                "slow_down" => PollOutcome::SlowDown,
                other => PollOutcome::Denied(other.to_owned()),
            });
        }
        let raw: RawToken = serde_json::from_value(body)
            .map_err(|e| Error::Auth(format!("bad token response: {e}")))?;
        Ok(PollOutcome::Ready(Token::from_raw(&raw, None)))
    }

    /// Step 2 (blocking loop): poll until the user finishes authorizing,
    /// respecting the server-provided interval and `slow_down` responses.
    pub async fn poll_for_token(
        &self,
        http: &reqwest::Client,
        device: &DeviceCode,
    ) -> Result<Token> {
        let mut interval = device.interval.max(1);
        loop {
            match self.poll_once(http, &device.device_code).await? {
                PollOutcome::Ready(token) => return Ok(token),
                PollOutcome::Pending => {}
                PollOutcome::SlowDown => interval += 5,
                PollOutcome::Denied(reason) => {
                    return Err(Error::Auth(format!("device flow denied: {reason}")))
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
        }
    }

    /// Refresh an access token using its refresh token. The returned token
    /// carries the same `refresh_token` forward.
    pub async fn refresh(&self, http: &reqwest::Client, refresh_token: &str) -> Result<Token> {
        let resp = http
            .post(TOKEN_URL)
            .header(reqwest::header::USER_AGENT, OAUTH_USER_AGENT)
            .form(&[
                ("client_id", self.client_id.as_str()),
                ("client_secret", self.client_secret.as_str()),
                ("refresh_token", refresh_token),
                ("grant_type", "refresh_token"),
            ])
            .send()
            .await?;
        let status = resp.status();
        let body: serde_json::Value = resp.json().await?;
        if !status.is_success() {
            return Err(oauth_error(status.as_u16(), &body));
        }
        let raw: RawToken = serde_json::from_value(body)
            .map_err(|e| Error::Auth(format!("bad refresh response: {e}")))?;
        Ok(Token::from_raw(&raw, Some(refresh_token)))
    }
}

fn oauth_error(status: u16, body: &serde_json::Value) -> Error {
    let msg = body
        .get("error_description")
        .or_else(|| body.get("error"))
        .and_then(|v| v.as_str())
        .unwrap_or("unknown oauth error")
        .to_owned();
    Error::Auth(format!("oauth request failed (status {status}): {msg}"))
}

/// Raw-cookie authentication: signs requests with a `SAPISIDHASH` derived from
/// the `__Secure-3PAPISID` (or `SAPISID`) cookie.
#[derive(Debug, Clone)]
pub struct CookieAuth {
    pub(crate) cookie: String,
    sapisid: String,
}

impl CookieAuth {
    /// Build from a raw `Cookie` header string copied from a signed-in
    /// `music.youtube.com` session.
    pub fn new(cookie: impl Into<String>) -> Result<Self> {
        let cookie = cookie.into();
        let sapisid = extract_cookie(&cookie, "__Secure-3PAPISID")
            .or_else(|| extract_cookie(&cookie, "SAPISID"))
            .ok_or_else(|| {
                Error::Auth("cookie is missing __Secure-3PAPISID / SAPISID".to_owned())
            })?;
        Ok(CookieAuth { cookie, sapisid })
    }

    /// The `Authorization` header value for a request to `origin`.
    pub fn authorization(&self, origin: &str) -> String {
        sapisid_hash(&self.sapisid, origin)
    }
}

fn extract_cookie(cookie: &str, name: &str) -> Option<String> {
    for part in cookie.split(';') {
        let part = part.trim();
        if let Some(rest) = part.strip_prefix(name) {
            if let Some(val) = rest.strip_prefix('=') {
                return Some(val.trim_matches('"').to_owned());
            }
        }
    }
    None
}

/// Compute the `SAPISIDHASH` Authorization value.
///
/// `SAPISIDHASH <ts>_<sha1(ts + " " + sapisid + " " + origin)>`
fn sapisid_hash(sapisid: &str, origin: &str) -> String {
    let ts = now_secs();
    let mut hasher = Sha1::new();
    hasher.update(format!("{ts} {sapisid} {origin}").as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("SAPISIDHASH {ts}_{hex}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_sapisid_from_cookie() {
        let c = "VISITOR_INFO=abc; __Secure-3PAPISID=my_secret_value; SID=xyz";
        let auth = CookieAuth::new(c).unwrap();
        assert_eq!(auth.sapisid, "my_secret_value");
        let header = auth.authorization("https://music.youtube.com");
        assert!(header.starts_with("SAPISIDHASH "));
        // format: SAPISIDHASH <ts>_<40 hex chars>
        let rest = header.trim_start_matches("SAPISIDHASH ");
        let (_ts, hash) = rest.split_once('_').unwrap();
        assert_eq!(hash.len(), 40);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn token_roundtrip_and_expiry() {
        let t = Token {
            access_token: "at".into(),
            refresh_token: "rt".into(),
            token_type: "Bearer".into(),
            scope: OAUTH_SCOPE.into(),
            expires_at: now_secs() + 3600,
        };
        assert!(!t.is_expiring());
        assert_eq!(t.authorization(), "Bearer at");
        let json = t.to_json();
        let back = Token::from_json(&json).unwrap();
        assert_eq!(back.access_token, "at");
        assert_eq!(back.refresh_token, "rt");

        let expired = Token {
            expires_at: now_secs(),
            ..t
        };
        assert!(expired.is_expiring());
    }
}

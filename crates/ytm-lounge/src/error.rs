//! Error types for the `ytm-lounge` crate.

use thiserror::Error;

/// Errors produced by the Lounge client.
#[derive(Debug, Error)]
pub enum LoungeError {
    /// Transport-level HTTP error (connection, TLS, timeout, ...).
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),

    /// The server returned a non-success status code.
    #[error("unexpected HTTP status {0}")]
    Status(u16),

    /// The Lounge session (SID/gsessionid) expired and could not be re-bound.
    #[error("lounge session expired")]
    Expired,

    /// The bind response did not contain the SID / gsessionid we need.
    #[error("no session ids in bind response")]
    NoSessionIds,

    /// The pairing endpoint did not return a lounge token for the screen.
    #[error("no lounge token returned for screen")]
    NoToken,

    /// A response body could not be parsed.
    #[error("parse error: {0}")]
    Parse(String),
}

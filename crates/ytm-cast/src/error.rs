//! Error types for the `ytm-cast` crate.

use thiserror::Error;

/// Errors produced by discovery and cast sessions.
#[derive(Debug, Error)]
pub enum CastError {
    /// mDNS daemon / browse error.
    #[error("mDNS error: {0}")]
    Mdns(String),

    /// Failure inside the CASTv2 protocol layer (wraps `rust_cast::errors::Error`).
    ///
    /// The underlying error is stringified because it is produced on a dedicated
    /// connection thread and does not need to cross the async boundary as a typed
    /// value.
    #[error("cast protocol error: {0}")]
    Protocol(String),

    /// The connection could not be established (TLS/TCP) to the device.
    #[error("failed to connect to cast device: {0}")]
    Connect(String),

    /// The background connection thread has terminated, so the session is dead.
    #[error("cast connection closed")]
    Disconnected,

    /// Timed out waiting for a response from the device.
    #[error("timed out waiting for {0}")]
    Timeout(String),

    /// The receiver launched but never reported a `screenId` on the mdx namespace.
    #[error("no screenId returned by the YouTube receiver")]
    NoScreenId,

    /// A response payload could not be parsed.
    #[error("parse error: {0}")]
    Parse(String),
}

impl From<mdns_sd::Error> for CastError {
    fn from(err: mdns_sd::Error) -> Self {
        CastError::Mdns(err.to_string())
    }
}

impl From<rust_cast::errors::Error> for CastError {
    fn from(err: rust_cast::errors::Error) -> Self {
        CastError::Protocol(err.to_string())
    }
}

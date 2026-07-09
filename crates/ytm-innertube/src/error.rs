//! Error type for the InnerTube client.

/// Errors returned by the InnerTube client.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A transport-level or HTTP error from `reqwest` (DNS, TLS, timeouts,
    /// connection resets, non-JSON bodies, ...).
    #[error("http transport error: {0}")]
    Http(#[from] reqwest::Error),

    /// The API responded with a non-success status and/or an error payload.
    #[error("api error (status {status}): {message}")]
    Api {
        /// HTTP status code returned by the endpoint.
        status: u16,
        /// Human-readable message extracted from the response, if any.
        message: String,
    },

    /// The response was received but could not be parsed into the expected
    /// shape (missing renderer, unexpected layout, ...). InnerTube is
    /// reverse-engineered, so this is expected to happen when Google changes
    /// their JSON.
    #[error("failed to parse response: {context}")]
    Parse {
        /// What we were trying to parse when it failed.
        context: String,
    },

    /// An authentication/authorization failure (bad OAuth client, expired or
    /// pending device flow, malformed cookie, ...).
    #[error("authentication error: {0}")]
    Auth(String),
}

impl Error {
    pub(crate) fn parse(context: impl Into<String>) -> Self {
        Error::Parse {
            context: context.into(),
        }
    }
}

/// Convenience alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;

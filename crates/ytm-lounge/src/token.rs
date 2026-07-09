//! Lounge pairing-token exchange.

use serde::Deserialize;

use crate::error::LoungeError;

/// The pairing endpoint that exchanges a Cast `screenId` for a Lounge token.
pub const LOUNGE_TOKEN_URL: &str =
    "https://www.youtube.com/api/lounge/pairing/get_lounge_token_batch";

/// Origin header value expected by the Lounge endpoints.
pub const ORIGIN: &str = "https://www.youtube.com";

/// A Lounge token plus its expiration (epoch milliseconds).
#[derive(Debug, Clone)]
pub struct LoungeToken {
    /// The token used in the `X-YouTube-LoungeId-Token` header / `loungeIdToken`
    /// query parameter for all subsequent bind requests.
    pub token: String,
    /// Expiration timestamp in epoch milliseconds (0 if not provided).
    pub expiration: i64,
}

#[derive(Deserialize)]
struct TokenBatch {
    screens: Vec<ScreenToken>,
}

#[derive(Deserialize)]
struct ScreenToken {
    #[serde(rename = "loungeToken")]
    lounge_token: Option<String>,
    #[serde(default)]
    expiration: i64,
}

/// Exchanges a Cast `screen_id` for a Lounge token via the pairing endpoint.
pub async fn get_lounge_token(screen_id: &str) -> Result<LoungeToken, LoungeError> {
    let client = reqwest::Client::new();
    get_lounge_token_with(&client, screen_id).await
}

/// Like [`get_lounge_token`] but using a caller-provided client (so the session
/// can reuse its cookie store).
pub async fn get_lounge_token_with(
    client: &reqwest::Client,
    screen_id: &str,
) -> Result<LoungeToken, LoungeError> {
    let resp = client
        .post(LOUNGE_TOKEN_URL)
        .header("Origin", ORIGIN)
        .form(&[("screen_ids", screen_id)])
        .send()
        .await?;

    let status = resp.status();
    let body = resp.text().await?;
    if !status.is_success() {
        return Err(LoungeError::Status(status.as_u16()));
    }
    parse_lounge_token(&body)
}

/// Parses the pairing response body. Split out for offline unit testing.
pub fn parse_lounge_token(body: &str) -> Result<LoungeToken, LoungeError> {
    let batch: TokenBatch =
        serde_json::from_str(body).map_err(|e| LoungeError::Parse(e.to_string()))?;
    let screen = batch.screens.into_iter().next().ok_or(LoungeError::NoToken)?;
    let token = screen.lounge_token.ok_or(LoungeError::NoToken)?;
    Ok(LoungeToken {
        token,
        expiration: screen.expiration,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_token_batch() {
        let body = r#"{"screens":[{"screenId":"s","loungeToken":"tok-123","expiration":1645614559007}]}"#;
        let token = parse_lounge_token(body).unwrap();
        assert_eq!(token.token, "tok-123");
        assert_eq!(token.expiration, 1645614559007);
    }

    #[test]
    fn missing_screens_errors() {
        assert!(matches!(
            parse_lounge_token(r#"{"screens":[]}"#),
            Err(LoungeError::NoToken)
        ));
    }

    #[test]
    fn missing_token_errors() {
        assert!(matches!(
            parse_lounge_token(r#"{"screens":[{"screenId":"s"}]}"#),
            Err(LoungeError::NoToken)
        ));
    }
}

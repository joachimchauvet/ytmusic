//! `ytm-lounge` — YouTube Lounge API client for driving a paired screen.
//!
//! After `ytm-cast` launches the YouTube receiver and yields a `screenId`, this
//! crate:
//! 1. exchanges the `screenId` for a lounge token ([`get_lounge_token`]),
//! 2. establishes a bind session and long-polls the event stream
//!    ([`LoungeSession::connect`]),
//! 3. drives playback via form-encoded commands
//!    (`set_playlist`, `add_video`, `play`, `pause`, `next`, `previous`,
//!    `seek_to`, `set_volume`),
//! 4. surfaces incoming state as typed [`LoungeEvent`]s on a broadcast channel.
//!
//! ```no_run
//! # async fn demo(screen_id: &str) -> Result<(), ytm_lounge::LoungeError> {
//! use ytm_lounge::{get_lounge_token, LoungeSession, LoungeEvent};
//!
//! let token = get_lounge_token(screen_id).await?;
//! let session = LoungeSession::connect(screen_id, token.token).await?;
//! let mut events = session.subscribe();
//!
//! session.set_playlist("dQw4w9WgXcQ", &[], 0, 0.0).await?;
//! while let Ok(event) = events.recv().await {
//!     if let LoungeEvent::NowPlaying { video_id, .. } = event {
//!         println!("now playing {video_id:?}");
//!     }
//! }
//! # Ok(())
//! # }
//! ```

mod command;
mod error;
mod event;
mod session;
mod stream;
mod token;

pub use error::LoungeError;
pub use event::{LoungeEvent, PlaybackState};
pub use session::{BIND_URL, LoungeSession, PollAction};
pub use stream::RawEvent;
pub use token::{LOUNGE_TOKEN_URL, LoungeToken, get_lounge_token, get_lounge_token_with};

/// Pure builders for Lounge command form bodies (exposed for tests/tooling).
pub mod commands {
    pub use crate::command::{
        Command, add_video, encode, insert_video, next, pause, play, previous, remove_video,
        seek_to, set_playlist, set_volume,
    };
}

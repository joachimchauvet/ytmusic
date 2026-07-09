//! `ytm-cast` — Chromecast discovery + CASTv2 session for YouTube Music.
//!
//! Two pieces:
//! - [`Discovery`]: browse `_googlecast._tcp.local.` via mDNS, emitting
//!   [`DeviceEvent`]s.
//! - [`CastSession`]: a CASTv2 TLS session (via `rust_cast`) that can launch the
//!   YouTube receiver app, obtain its `screenId` (the handoff to the Lounge API),
//!   control receiver volume and stop the app.
//!
//! Typical flow:
//! ```no_run
//! # async fn demo() -> Result<(), ytm_cast::CastError> {
//! use ytm_cast::{Discovery, DeviceEvent, CastSession};
//!
//! let (discovery, mut events) = Discovery::start()?;
//! while let Some(event) = events.recv().await {
//!     if let DeviceEvent::Added(device) = event {
//!         let session = CastSession::connect(device.addr).await?;
//!         let screen_id = session.launch_youtube().await?;
//!         // hand `screen_id` to ytm-lounge to drive playback...
//!         let _ = screen_id;
//!         break;
//!     }
//! }
//! discovery.shutdown();
//! # Ok(())
//! # }
//! ```

mod discovery;
mod error;
mod session;

pub use discovery::{CAST_SERVICE_TYPE, CastDevice, DEFAULT_CAST_PORT, DeviceEvent, Discovery};
pub use error::CastError;
pub use session::{CastSession, MDX_NAMESPACE, YOUTUBE_APP_ID};

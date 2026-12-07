//! `ytm-cast` — Chromecast discovery + CASTv2 session.
//!
//! Two pieces:
//! - [`Discovery`]: browse `_googlecast._tcp.local.` via mDNS, emitting
//!   [`DeviceEvent`]s.
//! - [`CastSession`]: a CASTv2 TLS session (via `rust_cast`) that plays an HTTP
//!   audio stream through the Default Media Receiver and controls playback,
//!   seeking and device volume.

mod discovery;
mod error;
mod session;

pub use discovery::{CAST_SERVICE_TYPE, CastDevice, DEFAULT_CAST_PORT, DeviceEvent, Discovery};
pub use error::CastError;
pub use session::CastSession;

//! CASTv2 session management.
//!
//! [`rust_cast`] is a synchronous, single-threaded (`Rc`-based) client. We give
//! it a dedicated OS thread that exclusively owns the [`CastDevice`] connection
//! and pump it from an async front-end via a command channel.
//!
//! The thread loop:
//!   1. drains all pending commands (each executed synchronously against the
//!      connection, which reads its own responses),
//!   2. then blocks on a single `receive()` to answer the device's `PING` with a
//!      `PONG` — this keeps the virtual connection alive.
//!
//! Because the device sends `PING` roughly every 5s, a queued command is
//! serviced within ~5s in the worst case (a `PING` unblocks the loop). This is
//! fine in practice: after launch, playback control flows over the Lounge API,
//! not the cast channel — the cast channel only does launch / screenId / volume
//! / stop / keep-alive.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use rust_cast::channels::heartbeat::HeartbeatResponse;
use rust_cast::channels::receiver::{Application, CastDeviceApp};
use rust_cast::message_manager::CastMessagePayload;
use rust_cast::{CastDevice, ChannelMessage};
use tokio::sync::{mpsc, oneshot};

use crate::error::CastError;

/// The YouTube receiver ("YouTube on TV") Cast application id.
pub const YOUTUBE_APP_ID: &str = "233637DE";

/// Namespace the YouTube receiver uses to expose its mdx (multi-device
/// experience) session, including the `screenId` needed for the Lounge API.
pub const MDX_NAMESPACE: &str = "urn:x-cast:com.google.youtube.mdx";

/// Default platform receiver destination id used by `rust_cast`.
const PLATFORM_RECEIVER_ID: &str = "receiver-0";

/// How long to wait for the mdx `screenId` after launching the receiver.
const SCREEN_ID_TIMEOUT: Duration = Duration::from_secs(10);

/// Commands sent from [`CastSession`] to the connection thread.
enum Command {
    LaunchYoutube(oneshot::Sender<Result<String, CastError>>),
    LaunchApp(String, oneshot::Sender<Result<(), CastError>>),
    StopApp(oneshot::Sender<Result<(), CastError>>),
    SetVolume(f32, oneshot::Sender<Result<(), CastError>>),
    GetVolume(oneshot::Sender<Result<f32, CastError>>),
    Shutdown,
}

/// A live CASTv2 session with a single device.
///
/// All methods are async wrappers that dispatch to the dedicated connection
/// thread and await its reply. Dropping the session tears the connection down.
pub struct CastSession {
    cmd_tx: mpsc::UnboundedSender<Command>,
}

impl CastSession {
    /// Connects to the device at `addr` (typically the `addr` of a discovered
    /// [`crate::CastDevice`], port 8009) and opens the platform virtual
    /// connection.
    ///
    /// Uses `connect_without_host_verification` because Cast devices present
    /// self-signed certificates that don't chain to public roots.
    pub async fn connect(addr: SocketAddr) -> Result<CastSession, CastError> {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (ready_tx, ready_rx) = oneshot::channel();

        std::thread::Builder::new()
            .name("ytm-cast-session".into())
            .spawn(move || run(addr, cmd_rx, ready_tx))
            .map_err(|e| CastError::Connect(format!("failed to spawn session thread: {e}")))?;

        match ready_rx.await {
            Ok(result) => result.map(|()| CastSession { cmd_tx }),
            Err(_) => Err(CastError::Disconnected),
        }
    }

    async fn dispatch<T>(
        &self,
        make: impl FnOnce(oneshot::Sender<Result<T, CastError>>) -> Command,
    ) -> Result<T, CastError> {
        let (tx, rx) = oneshot::channel();
        self.cmd_tx
            .send(make(tx))
            .map_err(|_| CastError::Disconnected)?;
        rx.await.map_err(|_| CastError::Disconnected)?
    }

    /// Launches the YouTube receiver app and returns its `screenId`, which is the
    /// input to the Lounge pairing token exchange.
    pub async fn launch_youtube(&self) -> Result<String, CastError> {
        self.dispatch(Command::LaunchYoutube).await
    }

    /// Launches an arbitrary Cast receiver app by id.
    pub async fn launch_app(&self, app_id: impl Into<String>) -> Result<(), CastError> {
        let app_id = app_id.into();
        self.dispatch(move |tx| Command::LaunchApp(app_id, tx)).await
    }

    /// Stops the currently running app (if any) on the device.
    pub async fn stop_app(&self) -> Result<(), CastError> {
        self.dispatch(Command::StopApp).await
    }

    /// Sets the device (receiver) volume level, `0.0..=1.0`.
    pub async fn set_volume(&self, level: f32) -> Result<(), CastError> {
        let level = level.clamp(0.0, 1.0);
        self.dispatch(move |tx| Command::SetVolume(level, tx)).await
    }

    /// Reads the current device (receiver) volume level, `0.0..=1.0`.
    pub async fn get_volume(&self) -> Result<f32, CastError> {
        self.dispatch(Command::GetVolume).await
    }

    /// Tears the connection down. Equivalent to dropping the session.
    pub fn disconnect(self) {
        let _ = self.cmd_tx.send(Command::Shutdown);
    }
}

impl Drop for CastSession {
    fn drop(&mut self) {
        // Nudge the thread to exit promptly; it also exits when the channel
        // closes. The thread is detached (not joined) to avoid blocking the
        // async executor for up to a heartbeat interval.
        let _ = self.cmd_tx.send(Command::Shutdown);
    }
}

/// Entry point for the dedicated connection thread.
fn run(
    addr: SocketAddr,
    mut cmd_rx: mpsc::UnboundedReceiver<Command>,
    ready_tx: oneshot::Sender<Result<(), CastError>>,
) {
    let host = addr.ip().to_string();
    let device = match CastDevice::connect_without_host_verification(host, addr.port()) {
        Ok(device) => device,
        Err(e) => {
            let _ = ready_tx.send(Err(CastError::Connect(e.to_string())));
            return;
        }
    };

    // Open the virtual connection to the platform receiver and say hello.
    if let Err(e) = device.connection.connect(PLATFORM_RECEIVER_ID.to_string()) {
        let _ = ready_tx.send(Err(CastError::Connect(e.to_string())));
        return;
    }
    let _ = device.heartbeat.ping();
    let _ = ready_tx.send(Ok(()));

    let mut current_app: Option<Application> = None;

    loop {
        // 1. Execute everything queued so far.
        loop {
            match cmd_rx.try_recv() {
                Ok(Command::Shutdown) => {
                    let _ = device.connection.disconnect(PLATFORM_RECEIVER_ID.to_string());
                    return;
                }
                Ok(cmd) => handle_command(&device, &mut current_app, cmd),
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => return,
            }
        }

        // 2. Block for one inbound frame to keep the connection alive.
        match device.receive() {
            Ok(ChannelMessage::Heartbeat(HeartbeatResponse::Ping)) => {
                let _ = device.heartbeat.pong();
            }
            Ok(_) => {}
            Err(_) => return, // connection lost
        }
    }
}

fn handle_command(device: &CastDevice, current_app: &mut Option<Application>, cmd: Command) {
    match cmd {
        Command::LaunchYoutube(reply) => {
            let _ = reply.send(launch_youtube_inner(device, current_app));
        }
        Command::LaunchApp(app_id, reply) => {
            let result = device
                .receiver
                .launch_app(&CastDeviceApp::Custom(app_id))
                .map_err(CastError::from)
                .map(|app| {
                    *current_app = Some(app);
                });
            let _ = reply.send(result);
        }
        Command::StopApp(reply) => {
            let result = match current_app.take() {
                Some(app) => device
                    .receiver
                    .stop_app(app.session_id)
                    .map_err(CastError::from),
                None => Ok(()),
            };
            let _ = reply.send(result);
        }
        Command::SetVolume(level, reply) => {
            let result = device
                .receiver
                .set_volume(level)
                .map(|_| ())
                .map_err(CastError::from);
            let _ = reply.send(result);
        }
        Command::GetVolume(reply) => {
            let result = device
                .receiver
                .get_status()
                .map_err(CastError::from)
                .map(|status| status.volume.level.unwrap_or(0.0));
            let _ = reply.send(result);
        }
        Command::Shutdown => {}
    }
}

/// Launches the YouTube receiver, connects to its transport, requests the mdx
/// session status and returns the `screenId`.
fn launch_youtube_inner(
    device: &CastDevice,
    current_app: &mut Option<Application>,
) -> Result<String, CastError> {
    let app = device.receiver.launch_app(&CastDeviceApp::YouTube)?;
    let transport_id = app.transport_id.clone();

    // A virtual connection to the app's transport is required before it will
    // talk to us on its private namespaces.
    device.connection.connect(transport_id.clone())?;
    *current_app = Some(app);

    // Ask the receiver for its mdx session status (contains the screenId).
    device
        .receiver
        .broadcast_message(MDX_NAMESPACE, &GetMdxSessionStatus::default())?;

    let deadline = Instant::now() + SCREEN_ID_TIMEOUT;
    loop {
        if Instant::now() >= deadline {
            return Err(CastError::Timeout("mdxSessionStatus".into()));
        }
        match device.receive()? {
            ChannelMessage::Heartbeat(HeartbeatResponse::Ping) => {
                device.heartbeat.pong()?;
            }
            ChannelMessage::Raw(msg) if msg.namespace == MDX_NAMESPACE => {
                if let Some(screen_id) = parse_screen_id(&msg.payload)? {
                    return Ok(screen_id);
                }
            }
            _ => {}
        }
    }
}

/// `{"type":"getMdxSessionStatus"}` request payload.
#[derive(serde::Serialize)]
struct GetMdxSessionStatus {
    #[serde(rename = "type")]
    typ: &'static str,
}

impl Default for GetMdxSessionStatus {
    fn default() -> Self {
        Self {
            typ: "getMdxSessionStatus",
        }
    }
}

/// Parses a `screenId` out of an mdx-namespace payload, if this is an
/// `mdxSessionStatus` message. Returns `Ok(None)` for other mdx messages so the
/// caller keeps waiting.
fn parse_screen_id(payload: &CastMessagePayload) -> Result<Option<String>, CastError> {
    let text = match payload {
        CastMessagePayload::String(s) => s,
        CastMessagePayload::Binary(_) => return Ok(None),
    };
    parse_screen_id_str(text)
}

/// Pure parser split out for unit testing.
fn parse_screen_id_str(text: &str) -> Result<Option<String>, CastError> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| CastError::Parse(e.to_string()))?;
    if value.get("type").and_then(|t| t.as_str()) != Some("mdxSessionStatus") {
        return Ok(None);
    }
    let screen_id = value
        .get("data")
        .and_then(|d| d.get("screenId"))
        .and_then(|s| s.as_str())
        .map(str::to_string);
    Ok(screen_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_screen_id_from_mdx_status() {
        let payload = r#"{"type":"mdxSessionStatus","data":{"screenId":"abc-123","statusCode":1}}"#;
        assert_eq!(
            parse_screen_id_str(payload).unwrap(),
            Some("abc-123".to_string())
        );
    }

    #[test]
    fn ignores_other_mdx_messages() {
        let payload = r#"{"type":"mdxSessionSomethingElse","data":{}}"#;
        assert_eq!(parse_screen_id_str(payload).unwrap(), None);
    }

    #[test]
    fn missing_screen_id_is_none() {
        let payload = r#"{"type":"mdxSessionStatus","data":{"statusCode":1}}"#;
        assert_eq!(parse_screen_id_str(payload).unwrap(), None);
    }

    #[test]
    fn invalid_json_errors() {
        assert!(parse_screen_id_str("not json").is_err());
    }

    #[test]
    fn get_mdx_request_serializes_correctly() {
        let json = serde_json::to_string(&GetMdxSessionStatus::default()).unwrap();
        assert_eq!(json, r#"{"type":"getMdxSessionStatus"}"#);
    }
}

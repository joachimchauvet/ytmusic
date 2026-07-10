//! CASTv2 session management.
//!
//! [`rust_cast`] is a synchronous client. We give the CAST device to one
//! dedicated OS thread, but construct the TLS stream ourselves so the underlying
//! TCP socket has a real `SO_RCVTIMEO` read deadline.
//!
//! The session thread loop:
//!   1. drains all pending commands (each executed synchronously against the
//!      connection, with a temporarily longer read deadline for rust_cast RPC
//!      helpers that wait for a response),
//!   2. calls `receive()` once with a short read deadline and answers device
//!      `PING`s with `PONG`s.
//!
//! The tick is what keeps async callers from depending on inbound CAST traffic
//! before the command queue is serviced. One residual limitation remains:
//! if the read deadline fires after a CAST length prefix but before the full
//! frame arrives, the length-prefixed framing is desynchronized and the next
//! read will surface as a fatal parse/connection error. That only happens when
//! the device stalls mid-message.

use std::io;
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rust_cast::channels::connection::ConnectionChannel;
use rust_cast::channels::heartbeat::HeartbeatChannel;
use rust_cast::channels::heartbeat::HeartbeatResponse;
use rust_cast::channels::media::{
    LoadOptions, Media, MediaChannel, Metadata, MusicTrackMediaMetadata, StreamType,
};
use rust_cast::channels::receiver::{Application, CastDeviceApp, ReceiverChannel};
use rust_cast::message_manager::{CastMessagePayload, MessageManager};
use rust_cast::{ChannelMessage, NoCertificateVerification};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, StreamOwned};
use tokio::sync::{mpsc, oneshot};

use crate::error::CastError;

/// The YouTube receiver ("YouTube on TV") Cast application id.
pub const YOUTUBE_APP_ID: &str = "233637DE";

/// Namespace the YouTube receiver uses to expose its mdx (multi-device
/// experience) session, including the `screenId` needed for the Lounge API.
pub const MDX_NAMESPACE: &str = "urn:x-cast:com.google.youtube.mdx";

/// Default platform receiver destination id used by `rust_cast`.
const PLATFORM_RECEIVER_ID: &str = "receiver-0";
const DEFAULT_SENDER_ID: &str = "sender-0";

/// How long to wait for the mdx `screenId` after launching the receiver.
const SCREEN_ID_TIMEOUT: Duration = Duration::from_secs(10);
const RECEIVE_TICK: Duration = Duration::from_secs(1);
const RPC_READ_TIMEOUT: Duration = Duration::from_secs(10);

type CastStream = StreamOwned<ClientConnection, TcpStream>;

/// Commands sent from [`CastSession`] to the connection thread.
enum Command {
    LaunchYoutube(oneshot::Sender<Result<String, CastError>>),
    LaunchApp(String, oneshot::Sender<Result<(), CastError>>),
    LoadMedia {
        url: String,
        content_type: String,
        title: Option<String>,
        artist: Option<String>,
        position_secs: f64,
        reply: oneshot::Sender<Result<(), CastError>>,
    },
    PauseMedia(oneshot::Sender<Result<(), CastError>>),
    ResumeMedia(oneshot::Sender<Result<(), CastError>>),
    SeekMedia {
        position_secs: f64,
        reply: oneshot::Sender<Result<(), CastError>>,
    },
    StopApp(oneshot::Sender<Result<(), CastError>>),
    SetVolume(f32, oneshot::Sender<Result<(), CastError>>),
    GetVolume(oneshot::Sender<Result<f32, CastError>>),
    Shutdown,
}

struct Device {
    msg: Arc<MessageManager<CastStream>>,
    connection: ConnectionChannel<'static, CastStream>,
    heartbeat: HeartbeatChannel<'static, CastStream>,
    media: MediaChannel<'static, CastStream>,
    receiver: ReceiverChannel<'static, CastStream>,
    socket: TcpStream,
}

impl Device {
    fn connect(addr: SocketAddr) -> Result<Self, CastError> {
        let host = addr.ip().to_string();
        let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
            .map_err(|e| CastError::Connect(e.to_string()))?;
        tcp.set_read_timeout(Some(RECEIVE_TICK))
            .map_err(|e| CastError::Connect(e.to_string()))?;
        tcp.set_write_timeout(Some(RPC_READ_TIMEOUT))
            .map_err(|e| CastError::Connect(e.to_string()))?;
        let socket = tcp
            .try_clone()
            .map_err(|e| CastError::Connect(e.to_string()))?;

        // Build with an explicit ring provider rather than the process default:
        // rust_cast pulls in both aws-lc-rs and ring, so the auto-default lookup
        // in `ClientConfig::builder()` panics ("exactly one of ..."). ring matches
        // what rust_cast's NoCertificateVerification verifier is built against.
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| CastError::Connect(e.to_string()))?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(NoCertificateVerification))
            .with_no_client_auth();
        let server_name =
            ServerName::try_from(host).map_err(|e| CastError::Connect(e.to_string()))?;
        let conn = ClientConnection::new(Arc::new(config), server_name)
            .map_err(|e| CastError::Connect(e.to_string()))?;
        let stream = StreamOwned::new(conn, tcp);
        let msg = Arc::new(MessageManager::new(stream));

        Ok(Self {
            msg: Arc::clone(&msg),
            connection: ConnectionChannel::new(DEFAULT_SENDER_ID, Arc::clone(&msg)),
            heartbeat: HeartbeatChannel::new(
                DEFAULT_SENDER_ID,
                PLATFORM_RECEIVER_ID,
                Arc::clone(&msg),
            ),
            media: MediaChannel::new(DEFAULT_SENDER_ID, Arc::clone(&msg)),
            receiver: ReceiverChannel::new(
                DEFAULT_SENDER_ID,
                PLATFORM_RECEIVER_ID,
                Arc::clone(&msg),
            ),
            socket,
        })
    }

    fn receive(&self) -> Result<ChannelMessage, rust_cast::errors::Error> {
        let cast_message = self.msg.receive()?;

        if self.connection.can_handle(&cast_message) {
            return Ok(ChannelMessage::Connection(
                self.connection.parse(&cast_message)?,
            ));
        }

        if self.heartbeat.can_handle(&cast_message) {
            return Ok(ChannelMessage::Heartbeat(
                self.heartbeat.parse(&cast_message)?,
            ));
        }

        if self.receiver.can_handle(&cast_message) {
            return Ok(ChannelMessage::Receiver(
                self.receiver.parse(&cast_message)?,
            ));
        }

        Ok(ChannelMessage::Raw(cast_message))
    }

    fn set_read_timeout(&self, timeout: Duration) -> Result<(), CastError> {
        self.socket
            .set_read_timeout(Some(timeout))
            .map_err(|e| CastError::Protocol(e.to_string()))
    }

    fn with_rpc_read_timeout<T>(
        &self,
        f: impl FnOnce() -> Result<T, rust_cast::errors::Error>,
    ) -> Result<T, CastError> {
        self.set_read_timeout(RPC_READ_TIMEOUT)?;
        let result = f().map_err(CastError::from);
        let restore = self.set_read_timeout(RECEIVE_TICK);
        match (result, restore) {
            (Ok(value), Ok(())) => Ok(value),
            (Err(err), _) => Err(err),
            (Ok(_), Err(err)) => Err(err),
        }
    }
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
    /// Skips TLS host verification because Cast devices present self-signed
    /// certificates that don't chain to public roots.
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
        self.dispatch(move |tx| Command::LaunchApp(app_id, tx))
            .await
    }

    /// Plays a resolved HTTP media stream through Cast's default receiver.
    pub async fn load_media(
        &self,
        url: impl Into<String>,
        content_type: impl Into<String>,
        title: Option<String>,
        artist: Option<String>,
        position_secs: f64,
    ) -> Result<(), CastError> {
        let url = url.into();
        let content_type = content_type.into();
        self.dispatch(move |reply| Command::LoadMedia {
            url,
            content_type,
            title,
            artist,
            position_secs,
            reply,
        })
        .await
    }

    /// Pauses media loaded through [`CastSession::load_media`].
    pub async fn pause_media(&self) -> Result<(), CastError> {
        self.dispatch(Command::PauseMedia).await
    }

    /// Resumes media loaded through [`CastSession::load_media`].
    pub async fn resume_media(&self) -> Result<(), CastError> {
        self.dispatch(Command::ResumeMedia).await
    }

    /// Seeks the media loaded through [`CastSession::load_media`].
    pub async fn seek_media(&self, position_secs: f64) -> Result<(), CastError> {
        self.dispatch(move |reply| Command::SeekMedia {
            position_secs,
            reply,
        })
        .await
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
    let device = match Device::connect(addr) {
        Ok(device) => device,
        Err(e) => {
            let _ = ready_tx.send(Err(e));
            return;
        }
    };

    // Open the virtual connection to the platform receiver and say hello.
    if let Err(e) = device.connection.connect(PLATFORM_RECEIVER_ID) {
        let _ = ready_tx.send(Err(CastError::Connect(e.to_string())));
        return;
    }
    let _ = device.heartbeat.ping();
    let _ = ready_tx.send(Ok(()));

    let mut current_app: Option<Application> = None;
    let mut current_media_session: Option<i32> = None;

    loop {
        // 1. Execute everything queued so far.
        loop {
            match cmd_rx.try_recv() {
                Ok(Command::Shutdown) => {
                    let _ = device.connection.disconnect(PLATFORM_RECEIVER_ID);
                    return;
                }
                Ok(cmd) => {
                    handle_command(&device, &mut current_app, &mut current_media_session, cmd)
                }
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => return,
            }
        }

        // 2. Read at most one inbound frame. Socket read timeout is the tick.
        match device.receive() {
            Ok(message) => {
                if handle_inbound(&device, message).is_err() {
                    return;
                }
            }
            Err(err) if is_read_timeout(&err) => {}
            Err(_) => return,
        }
    }
}

fn is_read_timeout(err: &rust_cast::errors::Error) -> bool {
    matches!(
        err,
        rust_cast::errors::Error::Io(e)
            if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
    )
}

fn handle_inbound(device: &Device, message: ChannelMessage) -> Result<(), CastError> {
    if matches!(message, ChannelMessage::Heartbeat(HeartbeatResponse::Ping)) {
        device.heartbeat.pong()?;
    }
    Ok(())
}

fn handle_command(
    device: &Device,
    current_app: &mut Option<Application>,
    current_media_session: &mut Option<i32>,
    cmd: Command,
) {
    match cmd {
        Command::LaunchYoutube(reply) => {
            let _ = reply.send(launch_youtube_inner(device, current_app));
        }
        Command::LaunchApp(app_id, reply) => {
            let result = device
                .with_rpc_read_timeout(|| {
                    device.receiver.launch_app(&CastDeviceApp::Custom(app_id))
                })
                .map(|app| {
                    *current_app = Some(app);
                });
            let _ = reply.send(result);
        }
        Command::LoadMedia {
            url,
            content_type,
            title,
            artist,
            position_secs,
            reply,
        } => {
            let result = load_media_inner(
                device,
                current_app,
                current_media_session,
                url,
                content_type,
                title,
                artist,
                position_secs,
            );
            let _ = reply.send(result);
        }
        Command::PauseMedia(reply) => {
            let result =
                control_media_inner(device, current_app.as_ref(), *current_media_session, false);
            let _ = reply.send(result);
        }
        Command::ResumeMedia(reply) => {
            let result =
                control_media_inner(device, current_app.as_ref(), *current_media_session, true);
            let _ = reply.send(result);
        }
        Command::SeekMedia {
            position_secs,
            reply,
        } => {
            let result = seek_media_inner(
                device,
                current_app.as_ref(),
                *current_media_session,
                position_secs,
            );
            let _ = reply.send(result);
        }
        Command::StopApp(reply) => {
            *current_media_session = None;
            let result = match current_app.take() {
                Some(app) => {
                    device.with_rpc_read_timeout(|| device.receiver.stop_app(app.session_id))
                }
                None => Ok(()),
            };
            let _ = reply.send(result);
        }
        Command::SetVolume(level, reply) => {
            let result = device
                .with_rpc_read_timeout(|| device.receiver.set_volume(level))
                .map(|_| ());
            let _ = reply.send(result);
        }
        Command::GetVolume(reply) => {
            let result = device
                .with_rpc_read_timeout(|| device.receiver.get_status())
                .map(|status| status.volume.level.unwrap_or(0.0));
            let _ = reply.send(result);
        }
        Command::Shutdown => {}
    }
}

fn load_media_inner(
    device: &Device,
    current_app: &mut Option<Application>,
    current_media_session: &mut Option<i32>,
    url: String,
    content_type: String,
    title: Option<String>,
    artist: Option<String>,
    position_secs: f64,
) -> Result<(), CastError> {
    let app = device.with_rpc_read_timeout(|| {
        device
            .receiver
            .launch_app(&CastDeviceApp::DefaultMediaReceiver)
    })?;
    device.connection.connect(app.transport_id.clone())?;

    let media = Media {
        content_id: url,
        stream_type: StreamType::Buffered,
        content_type,
        metadata: Some(Metadata::MusicTrack(MusicTrackMediaMetadata {
            title,
            artist,
            ..MusicTrackMediaMetadata::default()
        })),
        duration: None,
    };
    let options = LoadOptions {
        current_time: position_secs.max(0.0),
        autoplay: true,
    };
    let status = device.with_rpc_read_timeout(|| {
        device.media.load_with_opts(
            app.transport_id.clone(),
            app.session_id.clone(),
            &media,
            options,
        )
    })?;
    let initial = status
        .entries
        .first()
        .ok_or_else(|| CastError::Protocol("media receiver returned no session".into()))?;
    let media_session_id = initial.media_session_id;

    *current_app = Some(app);
    *current_media_session = Some(media_session_id);
    Ok(())
}

fn control_media_inner(
    device: &Device,
    app: Option<&Application>,
    media_session_id: Option<i32>,
    play: bool,
) -> Result<(), CastError> {
    let app = app.ok_or_else(|| CastError::Protocol("no active media receiver".into()))?;
    let media_session_id =
        media_session_id.ok_or_else(|| CastError::Protocol("no active media session".into()))?;
    device
        .with_rpc_read_timeout(|| {
            if play {
                device
                    .media
                    .play(app.transport_id.clone(), media_session_id)
            } else {
                device
                    .media
                    .pause(app.transport_id.clone(), media_session_id)
            }
        })
        .map(|_| ())
}

fn seek_media_inner(
    device: &Device,
    app: Option<&Application>,
    media_session_id: Option<i32>,
    position_secs: f64,
) -> Result<(), CastError> {
    let app = app.ok_or_else(|| CastError::Protocol("no active media receiver".into()))?;
    let media_session_id =
        media_session_id.ok_or_else(|| CastError::Protocol("no active media session".into()))?;
    device
        .with_rpc_read_timeout(|| {
            device.media.seek(
                app.transport_id.clone(),
                media_session_id,
                Some(position_secs.max(0.0) as f32),
                None,
            )
        })
        .map(|_| ())
}

/// Launches the YouTube receiver, connects to its transport, requests the mdx
/// session status and returns the `screenId`.
fn launch_youtube_inner(
    device: &Device,
    current_app: &mut Option<Application>,
) -> Result<String, CastError> {
    let app =
        device.with_rpc_read_timeout(|| device.receiver.launch_app(&CastDeviceApp::YouTube))?;
    let transport_id = app.transport_id.clone();

    // A virtual connection to the app's transport is required before it will
    // talk to us on its private namespaces.
    device.connection.connect(transport_id.clone())?;
    *current_app = Some(app);

    // Ask the receiver for its mdx session status (contains the screenId).
    device
        .receiver
        .broadcast_message(MDX_NAMESPACE, &GetMdxSessionStatus::default())?;

    wait_for_screen_id(
        SCREEN_ID_TIMEOUT,
        |_| match device.receive() {
            Ok(message) => Ok(Some(message)),
            Err(err) if is_read_timeout(&err) => Ok(None),
            Err(err) => Err(CastError::from(err)),
        },
        || {
            device.heartbeat.pong()?;
            Ok(())
        },
    )
    .and_then(|screen_id| screen_id.ok_or(CastError::NoScreenId))
    .inspect_err(|_| {
        let _ = device.connection.disconnect(transport_id);
    })
}

fn wait_for_screen_id(
    timeout: Duration,
    mut recv: impl FnMut(Duration) -> Result<Option<ChannelMessage>, CastError>,
    mut on_heartbeat_ping: impl FnMut() -> Result<(), CastError>,
) -> Result<Option<String>, CastError> {
    let deadline = Instant::now() + timeout;
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        let tick = remaining.min(RECEIVE_TICK);
        match recv(tick)? {
            None => {}
            Some(message) => match message {
                ChannelMessage::Heartbeat(HeartbeatResponse::Ping) => {
                    on_heartbeat_ping()?;
                }
                ChannelMessage::Raw(msg) if msg.namespace == MDX_NAMESPACE => {
                    if let Some(screen_id) = parse_screen_id(&msg.payload)? {
                        return Ok(Some(screen_id));
                    }
                }
                _ => {}
            },
        }
    }
    Err(CastError::Timeout("mdxSessionStatus".into()))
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
    use rust_cast::message_manager::CastMessage;
    use std::net::TcpListener;
    use std::sync::mpsc as std_mpsc;

    fn mdx_message(payload: &str) -> ChannelMessage {
        ChannelMessage::Raw(CastMessage {
            namespace: MDX_NAMESPACE.to_string(),
            source: "receiver-0".to_string(),
            destination: "sender-0".to_string(),
            payload: CastMessagePayload::String(payload.to_string()),
        })
    }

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
    fn classifies_read_timeouts() {
        let would_block = rust_cast::errors::Error::Io(io::Error::from(io::ErrorKind::WouldBlock));
        let timed_out = rust_cast::errors::Error::Io(io::Error::from(io::ErrorKind::TimedOut));
        let eof = rust_cast::errors::Error::Io(io::Error::from(io::ErrorKind::UnexpectedEof));

        assert!(is_read_timeout(&would_block));
        assert!(is_read_timeout(&timed_out));
        assert!(!is_read_timeout(&eof));
    }

    #[test]
    fn get_mdx_request_serializes_correctly() {
        let json = serde_json::to_string(&GetMdxSessionStatus::default()).unwrap();
        assert_eq!(json, r#"{"type":"getMdxSessionStatus"}"#);
    }

    #[test]
    fn screen_id_wait_returns_timeout_without_inbound_messages() {
        let result = wait_for_screen_id(Duration::from_millis(1), |_| Ok(None), || Ok(()));

        assert!(matches!(result, Err(CastError::Timeout(_))));
    }

    #[test]
    fn screen_id_wait_uses_forwarded_mdx_message() {
        let mut messages = vec![mdx_message(
            r#"{"type":"mdxSessionStatus","data":{"screenId":"screen-1"}}"#,
        )]
        .into_iter();

        let result = wait_for_screen_id(Duration::from_secs(1), |_| Ok(messages.next()), || Ok(()));

        assert_eq!(result.unwrap(), Some("screen-1".to_string()));
    }

    #[test]
    fn screen_id_wait_answers_heartbeat_ping() {
        let mut messages = vec![
            ChannelMessage::Heartbeat(HeartbeatResponse::Ping),
            mdx_message(r#"{"type":"mdxSessionStatus","data":{"screenId":"screen-2"}}"#),
        ]
        .into_iter();
        let mut pongs = 0;

        let result = wait_for_screen_id(
            Duration::from_secs(1),
            |_| Ok(messages.next()),
            || {
                pongs += 1;
                Ok(())
            },
        );

        assert_eq!(result.unwrap(), Some("screen-2".to_string()));
        assert_eq!(pongs, 1);
    }

    #[tokio::test]
    async fn connect_to_silent_socket_fails_within_deadline() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (accepted_tx, accepted_rx) = std_mpsc::channel();
        let (release_tx, release_rx) = std_mpsc::channel();

        let server = std::thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            accepted_tx.send(()).unwrap();
            let _socket = socket;
            let _ = release_rx.recv_timeout(Duration::from_secs(20));
        });

        let result =
            tokio::time::timeout(Duration::from_secs(15), CastSession::connect(addr)).await;

        let _ = release_tx.send(());
        let _ = server.join();
        accepted_rx.try_recv().unwrap();

        match result {
            Ok(inner) => assert!(inner.is_err()),
            Err(_) => panic!("connect hung against a silent open socket"),
        }
    }
}

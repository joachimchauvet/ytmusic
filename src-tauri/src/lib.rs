use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::RwLock as StdRwLock;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{Mutex, RwLock};
use ytm_cast::{CastDevice as YtmCastDevice, CastSession, DeviceEvent, Discovery};
use ytm_innertube::{
    Album, Artist, Client, DeviceCode, HomeFeed, OAuthCredentials, Playlist, PollOutcome,
    PlayerStream, QueueTrack, SearchFilter, SearchResults, Token, TokenStore,
};
use ytm_lounge::{LoungeEvent, LoungeSession, PlaybackState};

const TOKEN_FILE: &str = "token.json";
const COOKIE_FILE: &str = "cookie.json";

struct FileTokenStore {
    path: PathBuf,
    cookie_path: PathBuf,
    credentials: StdRwLock<Option<StoredCredentials>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredCredentials {
    client_id: String,
    client_secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredAuth {
    client_id: String,
    client_secret: String,
    token: Token,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredCookie {
    cookie: String,
}

impl FileTokenStore {
    fn new(path: PathBuf, cookie_path: PathBuf) -> Self {
        Self {
            path,
            cookie_path,
            credentials: StdRwLock::new(None),
        }
    }

    fn load_auth(&self) -> Option<StoredAuth> {
        let serialized = fs::read_to_string(&self.path).ok()?;
        serde_json::from_str(&serialized)
            .map_err(|err| tracing::warn!("failed to parse stored oauth token: {err}"))
            .ok()
    }

    fn set_credentials(&self, creds: &OAuthCredentials) {
        match self.credentials.write() {
            Ok(mut credentials) => {
                *credentials = Some(StoredCredentials {
                    client_id: creds.client_id.clone(),
                    client_secret: creds.client_secret.clone(),
                });
            }
            Err(err) => tracing::warn!("failed to update token credentials: {err}"),
        }
    }

    fn clear(&self) {
        self.clear_oauth();
        self.clear_cookie();
    }

    fn clear_oauth(&self) {
        if let Err(err) = fs::remove_file(&self.path) {
            if err.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!("failed to remove token file: {err}");
            }
        }
    }

    fn load_cookie(&self) -> Option<StoredCookie> {
        let serialized = fs::read_to_string(&self.cookie_path).ok()?;
        serde_json::from_str(&serialized)
            .map_err(|err| tracing::warn!("failed to parse stored cookie auth: {err}"))
            .ok()
    }

    fn store_cookie(&self, cookie: String) {
        let serialized = match serde_json::to_string(&StoredCookie { cookie }) {
            Ok(serialized) => serialized,
            Err(err) => {
                tracing::warn!("failed to serialize cookie file: {err}");
                return;
            }
        };
        if let Some(parent) = self.cookie_path.parent() {
            if let Err(err) = fs::create_dir_all(parent) {
                tracing::warn!("failed to create cookie directory: {err}");
                return;
            }
        }
        if let Err(err) = fs::write(&self.cookie_path, serialized) {
            tracing::warn!("failed to write cookie file: {err}");
        }
    }

    fn clear_cookie(&self) {
        if let Err(err) = fs::remove_file(&self.cookie_path) {
            if err.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!("failed to remove cookie file: {err}");
            }
        }
    }
}

impl TokenStore for FileTokenStore {
    fn load(&self) -> Option<String> {
        self.load_auth()
            .and_then(|stored| serde_json::to_string(&stored.token).ok())
    }

    fn store(&self, serialized: &str) {
        let token = match Token::from_json(serialized) {
            Ok(token) => token,
            Err(err) => {
                tracing::warn!("failed to parse token for persistence: {err}");
                return;
            }
        };
        let credentials = match self.credentials.read() {
            Ok(credentials) => credentials.clone(),
            Err(err) => {
                tracing::warn!("failed to read token credentials: {err}");
                None
            }
        };
        let Some(credentials) = credentials else {
            tracing::warn!("cannot persist oauth token without credentials");
            return;
        };
        let stored = StoredAuth {
            client_id: credentials.client_id,
            client_secret: credentials.client_secret,
            token,
        };
        let serialized = match serde_json::to_string(&stored) {
            Ok(serialized) => serialized,
            Err(err) => {
                tracing::warn!("failed to serialize token file: {err}");
                return;
            }
        };
        if let Some(parent) = self.path.parent() {
            if let Err(err) = fs::create_dir_all(parent) {
                tracing::warn!("failed to create token directory: {err}");
                return;
            }
        }
        self.clear_cookie();
        if let Err(err) = fs::write(&self.path, serialized) {
            tracing::warn!("failed to write token file: {err}");
        }
    }
}

#[derive(Clone)]
struct InnerTubeState {
    client: Arc<RwLock<Client>>,
    auth: Arc<RwLock<AuthStatus>>,
    token_store: Arc<FileTokenStore>,
    pending_device_flow: Arc<Mutex<Option<(OAuthCredentials, DeviceCode)>>>,
}

struct DiscoveryState {
    discovery: Option<Discovery>,
    devices: HashMap<String, YtmCastDevice>,
}

impl DiscoveryState {
    fn new() -> Self {
        Self {
            discovery: None,
            devices: HashMap::new(),
        }
    }
}

#[derive(Clone)]
struct CastState {
    inner: Arc<Mutex<CastInner>>,
}

struct CastInner {
    cast_session: Option<CastSession>,
    lounge_session: Option<LoungeSession>,
    device_name: Option<String>,
    track_map: HashMap<String, QueueTrack>,
    current_video_id: Option<String>,
    position_secs: f64,
    duration_secs: f64,
    volume: f32,
}

impl CastInner {
    fn new() -> Self {
        Self {
            cast_session: None,
            lounge_session: None,
            device_name: None,
            track_map: HashMap::new(),
            current_video_id: None,
            position_secs: 0.0,
            duration_secs: 0.0,
            volume: 1.0,
        }
    }

    fn status(&self, state: CastPlaybackState) -> CastStatus {
        CastStatus {
            device_name: self.device_name.clone().unwrap_or_default(),
            state,
            track: self
                .current_video_id
                .as_ref()
                .map(|video_id| track_for_status(video_id, &self.track_map)),
            position_secs: self.position_secs,
            duration_secs: self.duration_secs,
            volume: self.volume,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AuthAccount {
    name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AuthStatus {
    state: AuthState,
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<AuthAccount>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
enum AuthState {
    SignedOut,
    Pending,
    SignedIn,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceFlowInfo {
    verification_url: String,
    user_code: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CastDevicePayload {
    id: String,
    name: String,
    model: String,
    address: String,
}

impl From<&YtmCastDevice> for CastDevicePayload {
    fn from(device: &YtmCastDevice) -> Self {
        Self {
            id: device.id.clone(),
            name: device.name.clone(),
            model: device.model.clone(),
            address: device.addr.ip().to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CastStatus {
    device_name: String,
    state: CastPlaybackState,
    #[serde(skip_serializing_if = "Option::is_none")]
    track: Option<QueueTrack>,
    position_secs: f64,
    duration_secs: f64,
    volume: f32,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum CastPlaybackState {
    Idle,
    Buffering,
    Playing,
    Paused,
    Stopped,
}

impl From<PlaybackState> for CastPlaybackState {
    fn from(state: PlaybackState) -> Self {
        match state {
            PlaybackState::Playing => CastPlaybackState::Playing,
            PlaybackState::Paused => CastPlaybackState::Paused,
            PlaybackState::Buffering => CastPlaybackState::Buffering,
            PlaybackState::Unstarted
            | PlaybackState::Ended
            | PlaybackState::Cued
            | PlaybackState::Unknown(_) => CastPlaybackState::Idle,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum SearchFilterArg {
    Songs,
    Albums,
    Artists,
    Playlists,
}

impl From<SearchFilterArg> for SearchFilter {
    fn from(filter: SearchFilterArg) -> Self {
        match filter {
            SearchFilterArg::Songs => SearchFilter::Songs,
            SearchFilterArg::Albums => SearchFilter::Albums,
            SearchFilterArg::Artists => SearchFilter::Artists,
            SearchFilterArg::Playlists => SearchFilter::Playlists,
        }
    }
}

fn signed_out_status() -> AuthStatus {
    AuthStatus {
        state: AuthState::SignedOut,
        account: None,
    }
}

fn signed_in_status() -> AuthStatus {
    AuthStatus {
        state: AuthState::SignedIn,
        // The current OAuth flow does not expose profile metadata; this keeps
        // the contract shape stable while avoiding another startup request.
        account: Some(AuthAccount {
            name: "YouTube Music".to_string(),
        }),
    }
}

fn emit_auth_changed(app: &AppHandle, status: &AuthStatus) {
    if let Err(err) = app.emit("auth://changed", status) {
        tracing::warn!("failed to emit auth status: {err}");
    }
}

fn emit_cast_status(app: &AppHandle, status: &CastStatus) {
    if let Err(err) = app.emit("cast://status", status) {
        tracing::warn!("failed to emit cast status: {err}");
    }
}

fn emit_devices(app: &AppHandle, devices: Vec<CastDevicePayload>) {
    if let Err(err) = app.emit("cast://devices", devices) {
        tracing::warn!("failed to emit cast devices: {err}");
    }
}

fn track_for_status(video_id: &str, track_map: &HashMap<String, QueueTrack>) -> QueueTrack {
    track_map.get(video_id).cloned().unwrap_or_else(|| QueueTrack {
        video_id: video_id.to_string(),
        title: video_id.to_string(),
        artists: Vec::new(),
        duration_secs: None,
        thumbnail_url: None,
    })
}

fn token_store_for(app: &tauri::App) -> Result<Arc<FileTokenStore>, Box<dyn std::error::Error>> {
    let dir = app.path().app_config_dir()?;
    fs::create_dir_all(&dir)?;
    // TODO: use macOS Keychain instead of a plain file.
    Ok(Arc::new(FileTokenStore::new(
        dir.join(TOKEN_FILE),
        dir.join(COOKIE_FILE),
    )))
}

fn restore_cookie_or_signed_out(
    stored_cookie: Option<StoredCookie>,
) -> Result<(Client, AuthStatus), Box<dyn std::error::Error>> {
    if let Some(stored_cookie) = stored_cookie {
        match Client::with_cookie(stored_cookie.cookie) {
            Ok(client) => return Ok((client, signed_in_status())),
            Err(err) => tracing::warn!("failed to restore cookie auth: {err}"),
        }
    }
    Ok((Client::new()?, signed_out_status()))
}

async fn client_state(state: &InnerTubeState) -> tokio::sync::RwLockReadGuard<'_, Client> {
    state.client.read().await
}

#[tauri::command]
async fn auth_status(state: State<'_, InnerTubeState>) -> Result<AuthStatus, String> {
    Ok(state.auth.read().await.clone())
}

#[tauri::command]
async fn auth_start_device_flow(
    app: AppHandle,
    state: State<'_, InnerTubeState>,
    client_id: String,
    client_secret: String,
) -> Result<DeviceFlowInfo, String> {
    let creds = OAuthCredentials::new(client_id, client_secret);
    let device = {
        let client = client_state(&state).await;
        creds
            .request_device_code(client.http())
            .await
            .map_err(|e| e.to_string())?
    };

    *state.pending_device_flow.lock().await = Some((creds, device.clone()));
    let status = AuthStatus {
        state: AuthState::Pending,
        account: None,
    };
    *state.auth.write().await = status.clone();
    emit_auth_changed(&app, &status);

    Ok(DeviceFlowInfo {
        verification_url: device.verification_url,
        user_code: device.user_code,
    })
}

#[tauri::command]
async fn auth_poll_device_flow(
    app: AppHandle,
    state: State<'_, InnerTubeState>,
) -> Result<AuthStatus, String> {
    // Keep the pending device code in managed state so separate UI invocations
    // can continue the same device flow without a background task.
    let (creds, device) = state
        .pending_device_flow
        .lock()
        .await
        .clone()
        .ok_or_else(|| "no device flow in progress".to_string())?;

    let http = reqwest::Client::new();
    let mut interval = device.interval.max(1);
    let token = loop {
        match creds
            .poll_once(&http, &device.device_code)
            .await
            .map_err(|e| e.to_string())?
        {
            PollOutcome::Ready(token) => break token,
            PollOutcome::Pending => {}
            PollOutcome::SlowDown => interval += 5,
            PollOutcome::Denied(reason) => {
                *state.pending_device_flow.lock().await = None;
                let status = signed_out_status();
                *state.auth.write().await = status.clone();
                emit_auth_changed(&app, &status);
                return Err(format!("device flow denied: {reason}"));
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
    };

    state.token_store.set_credentials(&creds);
    state.token_store.store(&token.to_json());
    let client = Client::with_oauth(creds, token, Some(state.token_store.clone()))
        .map_err(|e| e.to_string())?;
    *state.client.write().await = client;
    *state.pending_device_flow.lock().await = None;

    let status = signed_in_status();
    *state.auth.write().await = status.clone();
    emit_auth_changed(&app, &status);
    Ok(status)
}

#[tauri::command]
async fn auth_sign_in_cookie(
    app: AppHandle,
    state: State<'_, InnerTubeState>,
    cookie: String,
) -> Result<AuthStatus, String> {
    let client = Client::with_cookie(cookie.clone()).map_err(|e| e.to_string())?;
    state.token_store.clear_oauth();
    state.token_store.store_cookie(cookie);
    *state.client.write().await = client;
    *state.pending_device_flow.lock().await = None;

    let status = signed_in_status();
    *state.auth.write().await = status.clone();
    emit_auth_changed(&app, &status);
    Ok(status)
}

#[tauri::command]
async fn auth_sign_out(app: AppHandle, state: State<'_, InnerTubeState>) -> Result<(), String> {
    state.token_store.clear();
    *state.client.write().await = Client::new().map_err(|e| e.to_string())?;
    *state.pending_device_flow.lock().await = None;
    let status = signed_out_status();
    *state.auth.write().await = status.clone();
    emit_auth_changed(&app, &status);
    Ok(())
}

#[tauri::command]
async fn search(
    state: State<'_, InnerTubeState>,
    query: String,
    filter: Option<SearchFilterArg>,
) -> Result<SearchResults, String> {
    client_state(&state)
        .await
        .search(&query, filter.map(SearchFilter::from))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_home(state: State<'_, InnerTubeState>) -> Result<HomeFeed, String> {
    client_state(&state)
        .await
        .get_home()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_album(
    state: State<'_, InnerTubeState>,
    browse_id: String,
) -> Result<Album, String> {
    client_state(&state)
        .await
        .get_album(&browse_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_artist(
    state: State<'_, InnerTubeState>,
    browse_id: String,
) -> Result<Artist, String> {
    client_state(&state)
        .await
        .get_artist(&browse_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_playlist(
    state: State<'_, InnerTubeState>,
    browse_id: String,
) -> Result<Playlist, String> {
    client_state(&state)
        .await
        .get_playlist(&browse_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_watch_queue(
    state: State<'_, InnerTubeState>,
    video_id: String,
) -> Result<Vec<QueueTrack>, String> {
    client_state(&state)
        .await
        .get_watch_queue(&video_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn resolve_stream(
    app: AppHandle,
    video_id: String,
) -> Result<PlayerStream, String> {
    let bin_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("bin");
    ytm_ytdlp::ensure(&bin_dir)
        .await
        .map_err(|e| e.to_string())?;
    let program = ytm_ytdlp::program(&bin_dir);
    let resolved = ytm_ytdlp::resolve(&program, &video_id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(PlayerStream {
        url: Some(resolved.url),
        mime_type: resolved.mime_type,
        itag: resolved.itag,
        bitrate: resolved.bitrate_bps,
        approx_duration_ms: resolved.duration_ms,
        audio_sample_rate: None,
        sabr_only: false,
        requires_po_token: false,
        signature_cipher: false,
    })
}

#[tauri::command]
async fn cast_start_discovery(
    app: AppHandle,
    discovery_state: State<'_, Arc<Mutex<DiscoveryState>>>,
) -> Result<(), String> {
    let mut guard = discovery_state.lock().await;
    if guard.discovery.is_some() {
        let devices = guard
            .devices
            .values()
            .map(CastDevicePayload::from)
            .collect::<Vec<_>>();
        drop(guard);
        emit_devices(&app, devices);
        return Ok(());
    }

    let (discovery, mut rx) = Discovery::start().map_err(|e| e.to_string())?;
    guard.discovery = Some(discovery);
    let state = discovery_state.inner().clone();
    let app_handle = app.clone();
    tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            let devices = {
                let mut guard = state.lock().await;
                match event {
                    DeviceEvent::Added(device) => {
                        guard.devices.insert(device.id.clone(), device);
                    }
                    DeviceEvent::Removed(id) => {
                        guard.devices.remove(&id);
                    }
                }
                guard
                    .devices
                    .values()
                    .map(CastDevicePayload::from)
                    .collect::<Vec<_>>()
            };
            emit_devices(&app_handle, devices);
        }
    });

    let devices = guard
        .devices
        .values()
        .map(CastDevicePayload::from)
        .collect::<Vec<_>>();
    drop(guard);
    emit_devices(&app, devices);
    Ok(())
}

#[tauri::command]
async fn cast_connect(
    app: AppHandle,
    discovery_state: State<'_, Arc<Mutex<DiscoveryState>>>,
    cast_state: State<'_, CastState>,
    device_id: String,
) -> Result<(), String> {
    let device = discovery_state
        .lock()
        .await
        .devices
        .get(&device_id)
        .cloned()
        .ok_or_else(|| format!("cast device not found: {device_id}"))?;

    let cast_session = CastSession::connect(device.addr)
        .await
        .map_err(|e| e.to_string())?;
    let screen_id = cast_session.launch_youtube().await.map_err(|e| e.to_string())?;
    let lounge_token = ytm_lounge::get_lounge_token(&screen_id)
        .await
        .map_err(|e| e.to_string())?;
    let lounge_session = LoungeSession::connect(screen_id, lounge_token.token)
        .await
        .map_err(|e| e.to_string())?;
    let mut events = lounge_session.subscribe();

    {
        let mut guard = cast_state.inner.lock().await;
        guard.cast_session = Some(cast_session);
        guard.lounge_session = Some(lounge_session);
        guard.device_name = Some(device.name);
        guard.current_video_id = None;
        guard.position_secs = 0.0;
        guard.duration_secs = 0.0;
        emit_cast_status(&app, &guard.status(CastPlaybackState::Idle));
    }

    let app_handle = app.clone();
    let state = cast_state.inner.clone();
    tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => handle_lounge_event(&app_handle, &state, event).await,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    Ok(())
}

async fn handle_lounge_event(
    app: &AppHandle,
    state: &Arc<Mutex<CastInner>>,
    event: LoungeEvent,
) {
    let status = {
        let mut guard = state.lock().await;
        match event {
            LoungeEvent::NowPlaying {
                video_id,
                current_time,
                duration,
                state,
                ..
            } => {
                if let Some(video_id) = video_id {
                    guard.current_video_id = Some(video_id);
                }
                guard.position_secs = current_time;
                guard.duration_secs = duration;
                Some(guard.status(state.into()))
            }
            LoungeEvent::StateChange {
                current_time,
                duration,
                state,
            } => {
                guard.position_secs = current_time;
                guard.duration_secs = duration;
                Some(guard.status(state.into()))
            }
            LoungeEvent::VolumeChanged { volume, .. } => {
                guard.volume = f32::from(volume) / 100.0;
                Some(guard.status(CastPlaybackState::Idle))
            }
            LoungeEvent::Disconnected => Some(guard.status(CastPlaybackState::Stopped)),
            LoungeEvent::PlaylistModified { .. }
            | LoungeEvent::LoungeStatus(_)
            | LoungeEvent::Raw { .. } => None,
        }
    };
    if let Some(status) = status {
        emit_cast_status(app, &status);
    }
}

#[tauri::command]
async fn cast_disconnect(app: AppHandle, cast_state: State<'_, CastState>) -> Result<(), String> {
    let (lounge, cast, status) = {
        let mut guard = cast_state.inner.lock().await;
        let lounge = guard.lounge_session.take();
        let cast = guard.cast_session.take();
        let status = guard.status(CastPlaybackState::Stopped);
        guard.current_video_id = None;
        (lounge, cast, status)
    };
    if let Some(lounge) = lounge {
        lounge.disconnect();
    }
    if let Some(cast) = cast {
        cast.disconnect();
    }
    emit_cast_status(&app, &status);
    Ok(())
}

#[tauri::command]
async fn cast_play(
    cast_state: State<'_, CastState>,
    video_id: String,
    queue: Option<Vec<String>>,
) -> Result<(), String> {
    let queue = queue.unwrap_or_default();
    let mut guard = cast_state.inner.lock().await;
    if guard.lounge_session.is_none() {
        return Err("not connected to a cast device".to_string());
    }
    guard.current_video_id = Some(video_id.clone());
    guard.track_map.entry(video_id.clone()).or_insert_with(|| {
        track_for_status(&video_id, &HashMap::new())
    });
    for queued_id in &queue {
        guard
            .track_map
            .entry(queued_id.clone())
            .or_insert_with(|| track_for_status(queued_id, &HashMap::new()));
    }
    guard
        .lounge_session
        .as_ref()
        .expect("checked above")
        .set_playlist(&video_id, &queue, 0, 0.0)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cast_queue_add(cast_state: State<'_, CastState>, video_id: String) -> Result<(), String> {
    let mut guard = cast_state.inner.lock().await;
    if guard.lounge_session.is_none() {
        return Err("not connected to a cast device".to_string());
    }
    guard
        .track_map
        .entry(video_id.clone())
        .or_insert_with(|| track_for_status(&video_id, &HashMap::new()));
    guard
        .lounge_session
        .as_ref()
        .expect("checked above")
        .add_video(&video_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cast_pause(cast_state: State<'_, CastState>) -> Result<(), String> {
    let guard = cast_state.inner.lock().await;
    guard
        .lounge_session
        .as_ref()
        .ok_or_else(|| "not connected to a cast device".to_string())?
        .pause()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cast_resume(cast_state: State<'_, CastState>) -> Result<(), String> {
    let guard = cast_state.inner.lock().await;
    guard
        .lounge_session
        .as_ref()
        .ok_or_else(|| "not connected to a cast device".to_string())?
        .play()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cast_next(cast_state: State<'_, CastState>) -> Result<(), String> {
    let guard = cast_state.inner.lock().await;
    guard
        .lounge_session
        .as_ref()
        .ok_or_else(|| "not connected to a cast device".to_string())?
        .next()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cast_previous(cast_state: State<'_, CastState>) -> Result<(), String> {
    let guard = cast_state.inner.lock().await;
    guard
        .lounge_session
        .as_ref()
        .ok_or_else(|| "not connected to a cast device".to_string())?
        .previous()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cast_seek(cast_state: State<'_, CastState>, seconds: f64) -> Result<(), String> {
    let guard = cast_state.inner.lock().await;
    guard
        .lounge_session
        .as_ref()
        .ok_or_else(|| "not connected to a cast device".to_string())?
        .seek_to(seconds)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cast_set_volume(
    cast_state: State<'_, CastState>,
    level0to1: f32,
) -> Result<(), String> {
    let mut guard = cast_state.inner.lock().await;
    let volume = (level0to1.clamp(0.0, 1.0) * 100.0).round() as u8;
    guard.volume = f32::from(volume) / 100.0;
    guard
        .lounge_session
        .as_ref()
        .ok_or_else(|| "not connected to a cast device".to_string())?
        .set_volume(volume)
        .await
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt::init();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let token_store = token_store_for(app)?;
            let stored_auth = token_store.load_auth();
            let stored_cookie = token_store.load_cookie();
            let (client, auth_status) = if let Some(stored_auth) = stored_auth {
                let creds =
                    OAuthCredentials::new(stored_auth.client_id, stored_auth.client_secret);
                token_store.set_credentials(&creds);
                match Client::with_oauth(creds, stored_auth.token, Some(token_store.clone())) {
                    Ok(client) => (client, signed_in_status()),
                    Err(err) => {
                        tracing::warn!("failed to restore oauth token: {err}");
                        restore_cookie_or_signed_out(stored_cookie)?
                    }
                }
            } else if let Some(stored_cookie) = stored_cookie {
                match Client::with_cookie(stored_cookie.cookie) {
                    Ok(client) => (client, signed_in_status()),
                    Err(err) => {
                        tracing::warn!("failed to restore cookie auth: {err}");
                        (Client::new()?, signed_out_status())
                    }
                }
            } else {
                (Client::new()?, signed_out_status())
            };

            app.manage(InnerTubeState {
                client: Arc::new(RwLock::new(client)),
                auth: Arc::new(RwLock::new(auth_status)),
                token_store,
                pending_device_flow: Arc::new(Mutex::new(None)),
            });
            app.manage(Arc::new(Mutex::new(DiscoveryState::new())));
            app.manage(CastState {
                inner: Arc::new(Mutex::new(CastInner::new())),
            });
            let ytdlp_app = app.handle().clone();
            tokio::spawn(async move {
                let bin_dir = match ytdlp_app.path().app_data_dir() {
                    Ok(dir) => dir.join("bin"),
                    Err(err) => {
                        tracing::warn!("failed to resolve app data dir for yt-dlp: {err}");
                        return;
                    }
                };
                let _ = ytdlp_app.emit(
                    "ytdlp://state",
                    serde_json::json!({ "phase": "downloading" }),
                );
                match ytm_ytdlp::ensure(&bin_dir).await {
                    Ok(()) => {
                        let _ = ytm_ytdlp::maybe_self_update(&bin_dir).await;
                        let _ = ytdlp_app.emit(
                            "ytdlp://state",
                            serde_json::json!({ "phase": "ready" }),
                        );
                    }
                    Err(err) => {
                        let _ = ytdlp_app.emit(
                            "ytdlp://state",
                            serde_json::json!({ "phase": "error", "message": err.to_string() }),
                        );
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            auth_status,
            auth_start_device_flow,
            auth_poll_device_flow,
            auth_sign_in_cookie,
            auth_sign_out,
            search,
            get_home,
            get_album,
            get_artist,
            get_playlist,
            get_watch_queue,
            resolve_stream,
            cast_start_discovery,
            cast_connect,
            cast_disconnect,
            cast_play,
            cast_queue_add,
            cast_pause,
            cast_resume,
            cast_next,
            cast_previous,
            cast_seek,
            cast_set_volume
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicU16, AtomicUsize, Ordering},
    Arc,
};
use std::time::Duration;

use serde::Serialize;
use tauri::{
    webview::PageLoadEvent, Manager, PhysicalPosition, PhysicalSize, State, WebviewBuilder,
    WindowBuilder, WindowEvent,
};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{oneshot, Mutex};
use tokio::time::{timeout, Instant};
use ytm_cast::{CastDevice, CastSession, DeviceEvent, Discovery};

const SAFARI_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4.1 Safari/605.1.15";
const CAST_BAR_HEIGHT: u32 = 48;

const BRIDGE_JS: &str = r#"
(() => {
  if (location.origin !== 'https://music.youtube.com') return;
  if (window.__ytmCast?.button?.isConnected) return;
  window.__ytmCast = { starting: true };

  const ready = setInterval(() => {
    const invoke = window.__TAURI__?.core?.invoke;
    const player = document.querySelector('#movie_player');
    if (!invoke || !player || !document.body) return;
    clearInterval(ready);

    const api = window.__ytmCast = { player, invoke };
    const bar = document.createElement('div');
    bar.style.cssText = 'display:none';
    const button = document.createElement('button');
    api.button = button;
    button.textContent = '▰ Cast';
    button.setAttribute('aria-label', 'Cast current track');
    button.style.cssText = 'border:0;border-radius:14px;padding:7px 11px;background:transparent;color:#fff;font:600 13px system-ui;cursor:pointer;white-space:nowrap';
    const volume = document.createElement('input');
    volume.type = 'range';
    volume.min = '0';
    volume.max = '100';
    volume.value = '50';
    volume.setAttribute('aria-label', 'Cast device volume');
    volume.style.cssText = 'display:none;width:112px;accent-color:#fff;cursor:pointer';
    const stop = document.createElement('button');
    stop.textContent = 'Stop';
    stop.style.cssText = 'display:none;border:0;border-radius:12px;padding:6px 9px;background:#ffffff20;color:#fff;font:600 12px system-ui;cursor:pointer';
    bar.append(button, volume, stop);

    const panel = document.createElement('div');
    panel.style.cssText = 'display:none;position:fixed;right:20px;top:144px;z-index:2147483647;min-width:210px;max-width:300px;padding:7px;border-radius:10px;background:#242424;color:#fff;font:13px system-ui;box-shadow:0 5px 20px #0009';

    const toast = (message) => {
      const el = document.createElement('div');
      el.textContent = String(message);
      el.style.cssText = 'position:fixed;left:50%;bottom:24px;transform:translateX(-50%);z-index:2147483647;max-width:70vw;padding:10px 15px;border-radius:8px;background:#111;color:#fff;font:13px system-ui;box-shadow:0 3px 14px #0008';
      document.body.appendChild(el);
      setTimeout(() => el.remove(), 3500);
    };
    const errorText = (error) => error?.message || String(error);
    const hidePanel = () => { panel.style.display = 'none'; };
    const setCastState = (deviceName, streamRequests = 0, upstreamStatus = 0) => {
      api.deviceName = deviceName || null;
      button.textContent = deviceName ? `▰ ${deviceName}` : '▰ Cast';
      volume.style.display = 'none';
      stop.style.display = 'none';
      const detail = streamRequests
        ? `receiver requested media${upstreamStatus ? ` (HTTP ${upstreamStatus})` : ''}`
        : 'waiting for receiver to request media';
      button.title = deviceName ? `Casting to ${deviceName} — ${detail}` : 'Cast current track';
    };
    const nowPlaying = () => {
      try {
        const currentPlayer = document.querySelector('#movie_player');
        const data = currentPlayer?.getVideoData?.();
        return {
          videoId: data?.video_id,
          title: data?.title,
          author: data?.author,
          positionSecs: Number(currentPlayer?.getCurrentTime?.() || 0),
          playerState: currentPlayer?.getPlayerState?.()
        };
      } catch (error) {
        return null;
      }
    };
    api.nowPlaying = nowPlaying;
    api.pause = () => invoke('cast_pause');
    api.resume = () => invoke('cast_resume');
    const restoreLocalPlayer = () => {
      const savedVolume = sessionStorage.getItem('ytmCastVolume');
      const wasMuted = sessionStorage.getItem('ytmCastWasMuted') === 'true';
      const currentPlayer = document.querySelector('#movie_player');
      if (savedVolume !== null) currentPlayer?.setVolume?.(Number(savedVolume));
      if (wasMuted) currentPlayer?.mute?.(); else currentPlayer?.unMute?.();
      sessionStorage.removeItem('ytmCastVolume');
      sessionStorage.removeItem('ytmCastWasMuted');
    };
    api.disconnect = async () => {
      await invoke('cast_disconnect');
      restoreLocalPlayer();
      api.deviceId = null;
      setCastState(null);
    };
    volume.addEventListener('input', () => {
      if (!api.deviceId) return;
      invoke('cast_set_volume', { level: Number(volume.value) / 100 })
        .catch((error) => toast(errorText(error)));
    });
    stop.addEventListener('click', async () => {
      stop.disabled = true;
      try {
        await api.disconnect();
        toast('Casting stopped');
      } catch (error) {
        toast(errorText(error));
      } finally {
        stop.disabled = false;
      }
    });
    const muteLocalPlayer = () => {
      const currentPlayer = document.querySelector('#movie_player');
      if (!currentPlayer) return;
      if (sessionStorage.getItem('ytmCastVolume') === null) {
        sessionStorage.setItem('ytmCastVolume', String(currentPlayer.getVolume?.() ?? 100));
        sessionStorage.setItem('ytmCastWasMuted', String(currentPlayer.isMuted?.() ?? false));
      }
      currentPlayer.mute?.();
      currentPlayer.playVideo?.();
    };
    const refreshCastStatus = () => invoke('cast_status')
      .then((status) => {
        const wasConnected = Boolean(api.deviceId);
        api.deviceId = status?.deviceId || null;
        if (wasConnected && !api.deviceId) restoreLocalPlayer();
        setCastState(status?.deviceName, status?.streamRequests, status?.upstreamStatus);
      })
      .catch(() => {});
    refreshCastStatus();
    setInterval(refreshCastStatus, 1500);

    const castCurrent = async (current) => {
      if (!api.deviceId || !current?.videoId || api.casting) return;
      api.casting = true;
      try {
        await invoke('cast_current', {
          videoId: current.videoId,
          title: current.title || null,
          artist: current.author || null,
          positionSecs: current.positionSecs,
          deviceId: api.deviceId
        });
        api.videoId = current.videoId;
        api.lastPosition = current.positionSecs;
        api.remotePlaying = true;
        muteLocalPlayer();
      } catch (error) {
        toast(errorText(error));
      } finally {
        api.casting = false;
      }
    };
    const syncRemoteControls = async () => {
      if (!api.deviceId || api.casting) return;
      const current = nowPlaying();
      if (!current?.videoId) return;
      if (api.videoId && api.videoId !== current.videoId) {
        await castCurrent(current);
        return;
      }
      api.videoId ||= current.videoId;
      const playing = current.playerState === 1;
      if (api.remotePlaying !== undefined && api.remotePlaying !== playing) {
        api.remotePlaying = playing;
        invoke(playing ? 'cast_resume' : 'cast_pause').catch((error) => toast(errorText(error)));
      } else if (api.remotePlaying === undefined) {
        api.remotePlaying = playing;
      }
      if (api.lastPosition !== undefined && Math.abs(current.positionSecs - api.lastPosition) > 2.5) {
        invoke('cast_seek', { positionSecs: current.positionSecs }).catch((error) => toast(errorText(error)));
      }
      api.lastPosition = current.positionSecs;
    };
    setInterval(() => { void syncRemoteControls(); }, 1000);

    const startCasting = async (device) => {
      const current = nowPlaying();
      if (!current?.videoId) return toast('No current track found');
      api.casting = true;
      try {
        await invoke('cast_current', {
          videoId: current.videoId,
          title: current.title || null,
          artist: current.author || null,
          positionSecs: current.positionSecs,
          deviceId: device.id
        });
        api.deviceId = device.id;
        api.videoId = current.videoId;
        api.lastPosition = current.positionSecs;
        api.remotePlaying = true;
        muteLocalPlayer();
        setCastState(device.name);
        toast(`Casting to ${device.name}`);
      } catch (error) {
        toast(errorText(error));
      } finally {
        api.casting = false;
      }
    };
    window.__TAURI__?.event?.listen('ytm-cast-start', ({ payload }) => {
      if (payload?.id && payload?.name) void startCasting(payload);
    });

    button.addEventListener('click', async () => {
      if (panel.style.display !== 'none') return hidePanel();
      button.disabled = true;
      button.textContent = 'Searching…';
      panel.replaceChildren();
      try {
        if (api.deviceId) {
          const stop = document.createElement('button');
          stop.textContent = `Stop casting to ${api.deviceName || 'device'}`;
          stop.style.cssText = 'display:block;width:100%;border:0;border-radius:7px;padding:9px;text-align:left;background:#ffffff18;color:#fff;font:600 13px system-ui;cursor:pointer';
          stop.addEventListener('click', async () => {
            hidePanel();
            stop.disabled = true;
            try {
              await api.disconnect();
              toast('Casting stopped');
            } catch (error) {
              toast(errorText(error));
            }
          });
          panel.appendChild(stop);
          const separator = document.createElement('div');
          separator.style.cssText = 'height:1px;margin:6px 3px;background:#ffffff28';
          panel.appendChild(separator);
        }
        const devices = await invoke('cast_list_devices');
        if (!devices.length) {
          const empty = document.createElement('div');
          empty.textContent = 'No devices found';
          empty.style.cssText = 'padding:9px';
          panel.appendChild(empty);
        }
        for (const device of devices) {
          const item = document.createElement('button');
          item.textContent = device.name;
          item.style.cssText = 'display:block;width:100%;border:0;border-radius:7px;padding:9px;text-align:left;background:transparent;color:#fff;font:13px system-ui;cursor:pointer';
          item.addEventListener('mouseenter', () => item.style.background = '#ffffff18');
          item.addEventListener('mouseleave', () => item.style.background = 'transparent');
          item.addEventListener('click', async () => {
            hidePanel();
            button.disabled = true;
            button.textContent = 'Connecting…';
            try {
              await startCasting(device);
            } finally {
              button.disabled = false;
              setCastState(api.deviceName);
            }
          });
          panel.appendChild(item);
        }
        panel.style.display = 'block';
      } catch (error) {
        toast(errorText(error));
      } finally {
        button.disabled = false;
        setCastState(api.deviceName);
      }
    });
    document.addEventListener('click', (event) => {
      if (!panel.contains(event.target) && !bar.contains(event.target)) hidePanel();
    });
    const mount = () => {
      if (!document.body) return;
      if (!panel.isConnected) document.body.appendChild(panel);
      if (!bar.isConnected) document.body.appendChild(bar);
    };
    mount();
    new MutationObserver(mount).observe(document.documentElement, { childList: true, subtree: true });
    setInterval(mount, 500);
  }, 500);
})();
"#;

struct CastBridge {
    inner: Mutex<CastBridgeInner>,
}

#[derive(Default)]
struct CastBridgeInner {
    cast: Option<CastSession>,
    proxy: Option<StreamProxy>,
    active_device_name: Option<String>,
    active_device_id: Option<String>,
    devices: HashMap<String, CastDevice>,
}

struct StreamProxy {
    shutdown: oneshot::Sender<()>,
    task: tokio::task::JoinHandle<()>,
    activity: Arc<ProxyActivity>,
    file: PathBuf,
}

#[derive(Default)]
struct ProxyActivity {
    requests: AtomicUsize,
    upstream_status: AtomicU16,
}

impl StreamProxy {
    fn stop(self) {
        let _ = self.shutdown.send(());
        self.task.abort();
        let _ = std::fs::remove_file(self.file);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CastDevicePayload {
    id: String,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CastStatusPayload {
    device_name: Option<String>,
    device_id: Option<String>,
    stream_requests: usize,
    upstream_status: u16,
}

#[tauri::command]
async fn cast_list_devices(state: State<'_, CastBridge>) -> Result<Vec<CastDevicePayload>, String> {
    let (discovery, mut events) = Discovery::start().map_err(|error| error.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut devices = HashMap::new();

    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match timeout(remaining, events.recv()).await {
            Ok(Some(DeviceEvent::Added(device))) => {
                devices.insert(device.id.clone(), device);
            }
            Ok(Some(DeviceEvent::Removed(id))) => {
                devices.remove(&id);
            }
            Ok(None) | Err(_) => break,
        }
    }
    discovery.shutdown();

    let mut payload = devices
        .values()
        .map(|device| CastDevicePayload {
            id: device.id.clone(),
            name: device.name.clone(),
        })
        .collect::<Vec<_>>();
    payload.sort_by(|left, right| left.name.cmp(&right.name));
    state.inner.lock().await.devices = devices;
    Ok(payload)
}

#[tauri::command]
async fn cast_current(
    app: tauri::AppHandle,
    state: State<'_, CastBridge>,
    video_id: String,
    title: Option<String>,
    artist: Option<String>,
    position_secs: f64,
    device_id: String,
) -> Result<(), String> {
    let (addr, device_name, old_cast, old_proxy) = {
        let mut inner = state.inner.lock().await;
        let device = inner
            .devices
            .get(&device_id)
            .ok_or_else(|| format!("Cast device {device_id:?} was not found; search again"))?;
        (
            device.addr,
            device.name.clone(),
            inner.cast.take(),
            inner.proxy.take(),
        )
    };
    if let Some(session) = old_cast {
        let _ = session.stop_app().await;
        session.disconnect();
    }
    if let Some(proxy) = old_proxy {
        proxy.stop();
    }

    let cast = CastSession::connect(addr)
        .await
        .map_err(|error| error.to_string())?;
    let bin_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("could not locate app data directory: {error}"))?
        .join("bin");
    let mut program = ytm_ytdlp::program(&bin_dir);
    let stream = match ytm_ytdlp::resolve(&program, &video_id).await {
        Ok(stream) => stream,
        Err(ytm_ytdlp::Error::Spawn(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            ytm_ytdlp::ensure(&bin_dir)
                .await
                .map_err(|error| format!("could not install yt-dlp: {error}"))?;
            program = ytm_ytdlp::program(&bin_dir);
            ytm_ytdlp::resolve(&program, &video_id)
                .await
                .map_err(|error| format!("could not resolve track audio: {error}"))?
        }
        Err(error) => return Err(format!("could not resolve track audio: {error}")),
    };
    let cache_dir = app
        .path()
        .app_cache_dir()
        .map_err(|error| format!("could not locate Cast audio cache: {error}"))?
        .join("cast");
    tokio::fs::create_dir_all(&cache_dir)
        .await
        .map_err(|error| format!("could not prepare Cast audio cache: {error}"))?;
    let file = cache_dir.join(format!(
        "cast-{}-{}.{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
        stream.ext
    ));
    ytm_ytdlp::download_audio(&program, &video_id, &file)
        .await
        .map_err(|error| format!("could not download track audio: {error}"))?;
    let (proxy_url, proxy) = start_stream_proxy(addr, file, stream.mime_type.clone()).await?;
    if let Err(error) = cast
        .load_media(proxy_url, stream.mime_type, title, artist, position_secs)
        .await
    {
        proxy.stop();
        return Err(error.to_string());
    }

    {
        let mut inner = state.inner.lock().await;
        inner.cast = Some(cast);
        inner.proxy = Some(proxy);
        inner.active_device_name = Some(device_name);
        inner.active_device_id = Some(device_id);
    }
    Ok(())
}

#[tauri::command]
async fn cast_status(state: State<'_, CastBridge>) -> Result<CastStatusPayload, String> {
    let inner = state.inner.lock().await;
    let (stream_requests, upstream_status) = inner
        .proxy
        .as_ref()
        .map(|proxy| {
            (
                proxy.activity.requests.load(Ordering::Relaxed),
                proxy.activity.upstream_status.load(Ordering::Relaxed),
            )
        })
        .unwrap_or_default();
    Ok(CastStatusPayload {
        device_name: inner.active_device_name.clone(),
        device_id: inner.active_device_id.clone(),
        stream_requests,
        upstream_status,
    })
}

#[tauri::command]
async fn cast_pause(state: State<'_, CastBridge>) -> Result<(), String> {
    let inner = state.inner.lock().await;
    let cast = inner
        .cast
        .as_ref()
        .ok_or_else(|| "No active Cast session".to_string())?;
    cast.pause_media().await.map_err(|error| error.to_string())
}

#[tauri::command]
async fn cast_resume(state: State<'_, CastBridge>) -> Result<(), String> {
    let inner = state.inner.lock().await;
    let cast = inner
        .cast
        .as_ref()
        .ok_or_else(|| "No active Cast session".to_string())?;
    cast.resume_media().await.map_err(|error| error.to_string())
}

#[tauri::command]
async fn cast_seek(state: State<'_, CastBridge>, position_secs: f64) -> Result<(), String> {
    let inner = state.inner.lock().await;
    let cast = inner
        .cast
        .as_ref()
        .ok_or_else(|| "No active Cast session".to_string())?;
    cast.seek_media(position_secs)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn cast_set_volume(state: State<'_, CastBridge>, level: f32) -> Result<(), String> {
    let inner = state.inner.lock().await;
    let cast = inner
        .cast
        .as_ref()
        .ok_or_else(|| "No active Cast session".to_string())?;
    cast.set_volume(level)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn cast_get_volume(state: State<'_, CastBridge>) -> Result<f32, String> {
    let inner = state.inner.lock().await;
    let cast = inner
        .cast
        .as_ref()
        .ok_or_else(|| "No active Cast session".to_string())?;
    cast.get_volume().await.map_err(|error| error.to_string())
}

#[tauri::command]
async fn cast_disconnect(state: State<'_, CastBridge>) -> Result<(), String> {
    let (cast, proxy) = {
        let mut inner = state.inner.lock().await;
        inner.active_device_name = None;
        inner.active_device_id = None;
        (inner.cast.take(), inner.proxy.take())
    };
    if let Some(session) = cast {
        let _ = session.stop_app().await;
        session.disconnect();
    }
    if let Some(proxy) = proxy {
        proxy.stop();
    }
    Ok(())
}

async fn start_stream_proxy(
    device_addr: SocketAddr,
    file: PathBuf,
    content_type: String,
) -> Result<(String, StreamProxy), String> {
    let local_ip = local_ipv4_for(device_addr)?;
    let listener = TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0))
        .await
        .map_err(|error| format!("could not start Cast stream proxy: {error}"))?;
    let port = listener
        .local_addr()
        .map_err(|error| format!("could not inspect Cast stream proxy: {error}"))?
        .port();
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel();
    let allowed_ip = device_addr.ip();
    let activity = Arc::new(ProxyActivity::default());
    let task_activity = Arc::clone(&activity);
    let task_file = file.clone();
    let task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => break,
                accepted = listener.accept() => {
                    let Ok((socket, peer)) = accepted else { break };
                    let file = task_file.clone();
                    let content_type = content_type.clone();
                    let activity = Arc::clone(&task_activity);
                    tokio::spawn(async move {
                        let _ = proxy_request(socket, peer.ip(), allowed_ip, file, content_type, activity).await;
                    });
                }
            }
        }
    });
    Ok((
        format!("http://{local_ip}:{port}/stream"),
        StreamProxy {
            shutdown: shutdown_tx,
            task,
            activity,
            file,
        },
    ))
}

fn local_ipv4_for(device_addr: SocketAddr) -> Result<std::net::Ipv4Addr, String> {
    if !device_addr.ip().is_ipv4() {
        return Err("the selected Cast device does not have an IPv4 address".into());
    }
    let socket = UdpSocket::bind("0.0.0.0:0")
        .map_err(|error| format!("could not determine the local Cast address: {error}"))?;
    socket
        .connect(device_addr)
        .map_err(|error| format!("could not determine the local Cast route: {error}"))?;
    match socket
        .local_addr()
        .map_err(|error| format!("could not inspect the local Cast route: {error}"))?
        .ip()
    {
        IpAddr::V4(address) => Ok(address),
        IpAddr::V6(_) => Err("the local route to the Cast device is not IPv4".into()),
    }
}

async fn proxy_request(
    mut socket: TcpStream,
    peer_ip: IpAddr,
    allowed_ip: IpAddr,
    file: PathBuf,
    content_type: String,
    activity: Arc<ProxyActivity>,
) -> Result<(), ()> {
    if peer_ip != allowed_ip {
        let _ = socket
            .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
            .await;
        return Ok(());
    }
    let mut request = vec![0; 16 * 1024];
    let count = socket.read(&mut request).await.map_err(|_| ())?;
    let headers = std::str::from_utf8(&request[..count]).map_err(|_| ())?;
    let mut lines = headers.lines();
    let request_line = lines.next().ok_or(())?;
    if !(request_line.starts_with("GET /stream") || request_line.starts_with("HEAD /stream")) {
        let _ = socket
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
            .await;
        return Ok(());
    }
    activity.requests.fetch_add(1, Ordering::Relaxed);
    let is_head = request_line.starts_with("HEAD ");
    let range = lines.find_map(|line| {
        line.split_once(':').and_then(|(name, value)| {
            name.eq_ignore_ascii_case("range")
                .then(|| value.trim().to_string())
        })
    });
    let length = tokio::fs::metadata(&file).await.map_err(|_| ())?.len();
    let (start, end, status) = match range.as_deref().and_then(parse_range) {
        Some((start, end)) if start < length => (start, end.min(length - 1), 206),
        Some(_) => {
            socket
                .write_all(b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\n\r\n")
                .await
                .map_err(|_| ())?;
            return Ok(());
        }
        None => (0, length.saturating_sub(1), 200),
    };
    let body_length = end.saturating_sub(start).saturating_add(1);
    activity.upstream_status.store(status, Ordering::Relaxed);
    let mut reply = format!(
        "HTTP/1.1 {status}\r\ncontent-type: {content_type}\r\ncontent-length: {body_length}\r\naccept-ranges: bytes\r\nconnection: close\r\n"
    );
    if status == 206 {
        reply.push_str(&format!("content-range: bytes {start}-{end}/{length}\r\n"));
    }
    reply.push_str("\r\n");
    socket.write_all(reply.as_bytes()).await.map_err(|_| ())?;
    if !is_head {
        let mut audio = tokio::fs::File::open(file).await.map_err(|_| ())?;
        audio
            .seek(std::io::SeekFrom::Start(start))
            .await
            .map_err(|_| ())?;
        let mut remaining = body_length;
        let mut buffer = [0; 64 * 1024];
        while remaining > 0 {
            let chunk_len = remaining.min(buffer.len() as u64) as usize;
            let read = audio.read(&mut buffer[..chunk_len]).await.map_err(|_| ())?;
            if read == 0 {
                break;
            }
            socket.write_all(&buffer[..read]).await.map_err(|_| ())?;
            remaining -= read as u64;
        }
    }
    Ok(())
}

fn parse_range(value: &str) -> Option<(u64, u64)> {
    let value = value.strip_prefix("bytes=")?;
    let (start, end) = value.split_once('-')?;
    let start = start.parse().ok()?;
    let end = if end.is_empty() {
        u64::MAX
    } else {
        end.parse().ok()?
    };
    Some((start, end))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(CastBridge {
            inner: Mutex::new(CastBridgeInner::default()),
        })
        .setup(|app| {
            let window = WindowBuilder::new(app, "main")
                .title("YT Music")
                .inner_size(1280.0, 820.0)
                .build()?;
            let size = window.inner_size()?;
            let music = window.add_child(
                WebviewBuilder::new(
                    "music",
                    tauri::WebviewUrl::External("https://music.youtube.com".parse().unwrap()),
                )
                .user_agent(SAFARI_USER_AGENT)
                .on_page_load(|webview, payload| {
                    if payload.event() == PageLoadEvent::Finished {
                        let _ = webview.eval(BRIDGE_JS);
                    }
                }),
                PhysicalPosition::new(0, 0),
                PhysicalSize::new(size.width, size.height.saturating_sub(CAST_BAR_HEIGHT)),
            )?;
            let cast_controls = window.add_child(
                WebviewBuilder::new(
                    "cast-controls",
                    tauri::WebviewUrl::App("cast-controls.html".into()),
                ),
                PhysicalPosition::new(0, size.height.saturating_sub(CAST_BAR_HEIGHT) as i32),
                PhysicalSize::new(size.width, CAST_BAR_HEIGHT),
            )?;
            window.on_window_event(move |event| {
                if let WindowEvent::Resized(size) = event {
                    let music_height = size.height.saturating_sub(CAST_BAR_HEIGHT);
                    let _ = music.set_size(PhysicalSize::new(size.width, music_height));
                    let _ =
                        cast_controls.set_position(PhysicalPosition::new(0, music_height as i32));
                    let _ = cast_controls.set_size(PhysicalSize::new(size.width, CAST_BAR_HEIGHT));
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            cast_list_devices,
            cast_current,
            cast_status,
            cast_pause,
            cast_resume,
            cast_seek,
            cast_set_volume,
            cast_get_volume,
            cast_disconnect
        ])
        .run(tauri::generate_context!())
        .expect("error while running YT Music");
}

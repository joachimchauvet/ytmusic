use std::collections::HashMap;
use std::time::Duration;

use serde::Serialize;
use tauri::{Manager, State};
use tokio::sync::Mutex;
use tokio::time::{timeout, Instant};
use ytm_cast::{CastDevice, CastSession, DeviceEvent, Discovery};

const SAFARI_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4.1 Safari/605.1.15";

const BRIDGE_JS: &str = r#"
(() => {
  if (location.origin !== 'https://music.youtube.com' || window.__ytmCast) return;
  window.__ytmCast = { starting: true };

  const ready = setInterval(() => {
    const invoke = window.__TAURI__?.core?.invoke;
    const player = document.querySelector('#movie_player');
    if (!invoke || !player || !document.body) return;
    clearInterval(ready);

    const api = window.__ytmCast = { player, invoke };
    const button = document.createElement('button');
    button.textContent = '▰ Cast';
    button.setAttribute('aria-label', 'Cast current track');
    button.style.cssText = 'position:fixed;right:20px;bottom:20px;z-index:2147483647;border:0;border-radius:18px;padding:9px 14px;background:#242424;color:#fff;font:600 13px system-ui;box-shadow:0 3px 14px #0008;cursor:pointer';

    const panel = document.createElement('div');
    panel.style.cssText = 'display:none;position:fixed;right:20px;bottom:64px;z-index:2147483647;min-width:210px;max-width:300px;padding:7px;border-radius:10px;background:#242424;color:#fff;font:13px system-ui;box-shadow:0 5px 20px #0009';

    const toast = (message) => {
      const el = document.createElement('div');
      el.textContent = String(message);
      el.style.cssText = 'position:fixed;left:50%;bottom:24px;transform:translateX(-50%);z-index:2147483647;max-width:70vw;padding:10px 15px;border-radius:8px;background:#111;color:#fff;font:13px system-ui;box-shadow:0 3px 14px #0008';
      document.body.appendChild(el);
      setTimeout(() => el.remove(), 3500);
    };
    const errorText = (error) => error?.message || String(error);
    const hidePanel = () => { panel.style.display = 'none'; };
    const nowPlaying = () => {
      try {
        const data = player.getVideoData?.();
        return {
          videoId: data?.video_id,
          title: data?.title,
          author: data?.author,
          positionSecs: Number(player.getCurrentTime?.() || 0),
          playerState: player.getPlayerState?.()
        };
      } catch (error) {
        return null;
      }
    };
    api.nowPlaying = nowPlaying;
    api.pause = () => invoke('cast_pause');
    api.resume = () => invoke('cast_resume');
    api.disconnect = () => invoke('cast_disconnect');

    button.addEventListener('click', async () => {
      if (panel.style.display !== 'none') return hidePanel();
      button.disabled = true;
      button.textContent = 'Searching…';
      panel.replaceChildren();
      try {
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
            const current = nowPlaying();
            if (!current?.videoId) return toast('No current track found');
            button.disabled = true;
            button.textContent = 'Connecting…';
            try {
              await invoke('cast_current', {
                videoId: current.videoId,
                title: current.title || null,
                artist: current.author || null,
                positionSecs: current.positionSecs,
                deviceId: device.id
              });
              try { player.pauseVideo?.(); } catch (_) {}
              toast(`Casting to ${device.name}`);
            } catch (error) {
              toast(errorText(error));
            } finally {
              button.disabled = false;
              button.textContent = '▰ Cast';
            }
          });
          panel.appendChild(item);
        }
        panel.style.display = 'block';
      } catch (error) {
        toast(errorText(error));
      } finally {
        button.disabled = false;
        button.textContent = '▰ Cast';
      }
    });
    document.addEventListener('click', (event) => {
      if (!panel.contains(event.target) && event.target !== button) hidePanel();
    });
    document.body.append(panel, button);
  }, 500);
})();
"#;

struct CastBridge {
    inner: Mutex<CastBridgeInner>,
}

#[derive(Default)]
struct CastBridgeInner {
    cast: Option<CastSession>,
    devices: HashMap<String, CastDevice>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CastDevicePayload {
    id: String,
    name: String,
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
    let (addr, old_cast) = {
        let mut inner = state.inner.lock().await;
        let addr = inner
            .devices
            .get(&device_id)
            .map(|device| device.addr)
            .ok_or_else(|| format!("Cast device {device_id:?} was not found; search again"))?;
        (addr, inner.cast.take())
    };
    if let Some(session) = old_cast {
        session.disconnect();
    }

    let cast = CastSession::connect(addr)
        .await
        .map_err(|error| error.to_string())?;
    let bin_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("could not locate app data directory: {error}"))?
        .join("bin");
    let program = ytm_ytdlp::program(&bin_dir);
    let stream = match ytm_ytdlp::resolve(&program, &video_id).await {
        Ok(stream) => stream,
        Err(ytm_ytdlp::Error::Spawn(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            ytm_ytdlp::ensure(&bin_dir)
                .await
                .map_err(|error| format!("could not install yt-dlp: {error}"))?;
            ytm_ytdlp::resolve(&ytm_ytdlp::program(&bin_dir), &video_id)
                .await
                .map_err(|error| format!("could not resolve track audio: {error}"))?
        }
        Err(error) => return Err(format!("could not resolve track audio: {error}")),
    };
    cast.load_media(stream.url, stream.mime_type, title, artist, position_secs)
        .await
        .map_err(|error| error.to_string())?;

    {
        let mut inner = state.inner.lock().await;
        inner.cast = Some(cast);
    }
    Ok(())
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
async fn cast_disconnect(state: State<'_, CastBridge>) -> Result<(), String> {
    let cast = {
        let mut inner = state.inner.lock().await;
        inner.cast.take()
    };
    if let Some(session) = cast {
        session.disconnect();
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(CastBridge {
            inner: Mutex::new(CastBridgeInner::default()),
        })
        .setup(|app| {
            tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::External("https://music.youtube.com".parse().unwrap()),
            )
            .title("YT Music")
            .inner_size(1280.0, 820.0)
            .user_agent(SAFARI_USER_AGENT)
            .initialization_script(BRIDGE_JS)
            .build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            cast_list_devices,
            cast_current,
            cast_pause,
            cast_resume,
            cast_disconnect
        ])
        .run(tauri::generate_context!())
        .expect("error while running YT Music");
}

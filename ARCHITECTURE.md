# YT Music Desktop — Architecture

A YouTube Music desktop client built with Tauri 2 (Rust) + Svelte 5 (SvelteKit,
static adapter). Primary target: **macOS**. Headline feature: **native
Chromecast support** — the Chromecast streams directly from YouTube's servers;
this app only sends video IDs and control commands.

We deliberately do NOT wrap music.youtube.com in the webview. The UI is our
own; all communication with Google happens in Rust via reverse-engineered but
well-established APIs (InnerTube, CASTv2, YouTube Lounge).

## Workspace layout

```
src-tauri/            Tauri shell: window, commands, managed state (glue only)
src/                  SvelteKit UI (Svelte 5 runes, TypeScript)
crates/
  ytm-innertube/      InnerTube API client: auth, search, browse, library
  ytm-cast/           Chromecast: mDNS discovery + CASTv2 session (rust_cast)
  ytm-lounge/         YouTube Lounge API: remote queue + playback control
  ytm-cli/            CLI harness to exercise innertube/cast/lounge without the app
```

`cargo check`/`test` at the root builds only the core crates (see
`default-members`) so everything except the Tauri shell works on Linux without
GTK. The shell builds on macOS.

## Crate responsibilities

### ytm-innertube
Client for `https://music.youtube.com/youtubei/v1/*` using the `WEB_REMIX`
client context (port patterns from the Python `ytmusicapi` project).
- Unauthenticated: `search` (songs/albums/artists/playlists filters),
  `browse` (home, album, artist, playlist pages), `next` (watch
  playlist/radio for a video id — used to build cast queues).
- Auth: OAuth **TV device flow** (user supplies a Google Cloud OAuth client of
  type "TVs and Limited Input devices"; we show `verification_url` +
  `user_code`, poll for the token, refresh automatically). Cookie-header auth
  as a fallback. Tokens persisted via the shell (Keychain on macOS).
- Parsing: InnerTube responses are deeply nested renderer JSON; keep parsers
  in `parse/` modules with fixture-based unit tests (record real JSON
  responses as fixtures).

### ytm-cast
- Discovery: mDNS `_googlecast._tcp` via `mdns-sd`, emitting device
  added/removed events.
- Session: TLS CASTv2 (via `rust_cast`): connect, launch the YouTube receiver
  app (app id `233637DE`), read its `screenId` from the receiver status /
  app namespace, volume control, stop.

### ytm-lounge
YouTube Lounge API client (reference implementations: `casttube` (Python),
`plaincast`, `ytcast` (Go)):
- `get_lounge_token_batch(screen_id)` → lounge token.
- `bind` session (HTTP long-poll, chunked event stream; maintain SID/gsession
  + AID ordering), reconnect on expiry.
- Commands: `setPlaylist` (videoId + list), `addVideo`, `play`, `pause`,
  `next`, `previous`, `seekTo`, `setVolume`.
- Events parsed from the bind stream: `nowPlaying`, `onStateChange`,
  `playlistModified`, volume.

### src-tauri (shell)
Owns a tokio runtime and managed state (`InnerTubeClient`, `CastManager`).
Exposes the command contract below; forwards backend events to the UI via
Tauri events.

## UI ↔ shell contract (Tauri commands)

All commands return `Result<T, String>`; payloads are `camelCase` JSON.
TypeScript mirrors live in `src/lib/api.ts` + `src/lib/types.ts`.

```
// auth
auth_status() -> { state: "signedOut" | "pending" | "signedIn", account?: { name } }
auth_start_device_flow(clientId, clientSecret) -> { verificationUrl, userCode }
auth_poll_device_flow() -> AuthStatus            // resolves when user finishes
auth_sign_in_cookie(cookie) -> AuthStatus         // fallback raw Cookie header auth
auth_sign_out()

// catalog (shapes mirror ytm-innertube model types)
search(query, filter?) -> SearchResults          // filter: songs|albums|artists|playlists
get_home() -> HomeFeed
get_album(browseId) -> Album
get_artist(browseId) -> Artist
get_playlist(browseId) -> Playlist
get_watch_queue(videoId) -> Vec<QueueTrack>      // radio/up-next for a track

// playback
resolve_stream(videoId) -> PlayerStream
// PlayerStream { url?, mimeType, itag, bitrate, approxDurationMs?,
//                audioSampleRate?, sabrOnly, requiresPoToken,
//                signatureCipher }

// cast
cast_start_discovery()                            // then event: cast://devices
cast_connect(deviceId)                            // launches YouTube receiver + lounge bind
cast_disconnect()
cast_play(videoId, queue?: Vec<videoId>)
cast_queue_add(videoId)
cast_pause() / cast_resume() / cast_next() / cast_previous()
cast_seek(seconds) / cast_set_volume(level0to1)

// events (shell -> UI)
"cast://devices"    Vec<CastDevice { id, name, model, address }>
"cast://status"     { deviceName, state, track?, positionSecs, durationSecs, volume }
"auth://changed"    AuthStatus
```

## Milestones

1. ✅ Scaffold + workspace
2. Search & browse (unauthenticated) rendered in the UI
3. Cast MVP: discover → connect → play a video id → transport controls
   (testable on a Mac on the same LAN via `ytm-cli`)
4. Auth (device flow) + library
5. Local playback (InnerTube player endpoint; experimental/ToS-gray)
6. Polish: media keys, Now Playing, theming, notarized .app

## Caveats (accepted)

- InnerTube / Lounge / CASTv2-YouTube-app are unofficial, reverse-engineered
  APIs. Expect breakage; keep parsers fixture-tested and isolated.
- Local playback (milestone 5) is the same gray zone yt-dlp lives in; casting
  does not have this problem (Chromecast pulls from YouTube directly).
- Dev box is Linux; Chromecast + app-shell testing happens on the user's Mac.

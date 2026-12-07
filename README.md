# YT Music Desktop

A macOS desktop wrapper for [YouTube Music](https://music.youtube.com) (Tauri 2)
with **native Chromecast casting** — no Chrome, no Electron.

The app window shows the real music.youtube.com site, so browsing, library,
playlists and sign-in work exactly as on the web. Below it sits a native cast
bar that sends whatever is playing to a Chromecast or Google speaker on your
network.

## How casting works

1. A small script injected into the YouTube Music page reads the current track
   (video ID, title, artist, position) from the site's player.
2. Pick a device in the cast bar. The Rust shell resolves and downloads the
   track's audio with a self-managed, auto-updating
   [yt-dlp](https://github.com/yt-dlp/yt-dlp) binary (installed into the app's
   data folder on first use).
3. The shell serves that file over a local HTTP server on your LAN and tells
   the Chromecast's **Default Media Receiver** to play it, resuming at the
   current position.
4. The local player is muted while casting. Play/pause, seeking, track changes
   and volume in the YouTube Music UI are mirrored to the cast device; the
   cast bar also has its own volume slider and a stop button.

Because each track is downloaded before it starts on the speaker, there is a
short delay when casting begins and on every track change.

## Install

**From a release:** download the `.dmg` from the
[Releases](https://github.com/joachimchauvet/ytmusic/releases) page and drag
**YT Music** into Applications. The app is not signed or notarized, so macOS
blocks the first launch: open it once, then go to System Settings → Privacy &
Security and click **Open Anyway**. Alternatively, run:

```sh
xattr -cr "/Applications/YT Music.app"
```

**Build it yourself:** see below; a locally built app runs without the
warning.

Releases are built by GitHub Actions (`.github/workflows/release.yml`): bump
the version in `src-tauri/tauri.conf.json`, then push a matching tag
(`git tag v0.1.0 && git push origin v0.1.0`). The workflow builds a universal
(Apple Silicon + Intel) DMG and attaches it to a draft release to review and
publish.

## Run it

Prerequisites: Xcode command line tools, [rustup](https://rustup.rs),
Node 20+ with pnpm (`corepack enable`).

```sh
pnpm install
pnpm tauri dev                 # development build, opens the app
```

Release build:

```sh
pnpm tauri build
open "target/release/bundle/macos/YT Music.app"   # a .dmg is in bundle/dmg/
```

macOS will ask for local network access the first time you cast; allow it, or
device discovery and streaming to the speaker won't work.

## Project layout

```
src-tauri/        Tauri shell: window + two webviews, injected bridge script,
                  cast commands, local audio HTTP server
dist-shim/        Static pages bundled with the app (the native cast bar)
crates/
  ytm-cast/       Chromecast: mDNS discovery + CASTv2 session (rust_cast)
  ytm-ytdlp/      Installs/updates yt-dlp, resolves and downloads audio
  ytm-innertube/  InnerTube API client (used by ytm-cli; not by the app)
  ytm-lounge/     YouTube Lounge API client (used by ytm-cli; not by the app)
  ytm-cli/        CLI harness for the crates above
src/              Svelte UI from the earlier native-UI design; not used by
                  this build
```

[ARCHITECTURE.md](ARCHITECTURE.md) documents the earlier native-UI design
(own Svelte UI, InnerTube, Lounge-based casting) that lives on the `dev`
branch; it does not describe the wrapper approach.

## Tests and CLI

```sh
cargo test        # core crates; some tests hit YouTube live and need network
cargo run -p ytm-cli -- discover                 # list Chromecasts on the LAN
cargo run -p ytm-cli -- cast --device "Living Room" dQw4w9WgXcQ
```

## Caveats

- YouTube Music's page structure, the yt-dlp extractors and the Cast protocol
  details are all outside this project's control; expect occasional breakage
  after YouTube changes. yt-dlp updates itself, which fixes most stream issues.
- macOS only for now (the shell's webview setup is untested elsewhere).
- This is an unofficial client, not affiliated with Google or YouTube.

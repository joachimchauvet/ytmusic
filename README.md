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
   track's audio with [yt-dlp](https://github.com/yt-dlp/yt-dlp). A `yt-dlp`
   already on your `PATH` is used if present; otherwise the app downloads its
   own copy into its data folder on first use.
3. The shell serves that file over a local HTTP server on your LAN and tells
   the Chromecast's **Default Media Receiver** to play it, resuming at the
   current position.
4. The local player is muted while casting. Play/pause, seeking and track
   changes in the YouTube Music UI are mirrored to the cast device; use the
   cast bar's volume slider to set the speaker volume, and its stop button to
   end casting.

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
Node 22.13+ with pnpm (`corepack enable`).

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
  ytm-cast/       Chromecast: mDNS discovery + CASTv2 media session (rust_cast)
  ytm-ytdlp/      Installs yt-dlp, resolves and downloads track audio
```

An earlier design with its own Svelte UI, an InnerTube client and
Lounge-based casting lives on the `dev` branch.

## Tests

```sh
cargo test        # core crates; one test hits YouTube live and needs network
```

## Caveats

- YouTube Music's page structure, the yt-dlp extractors and the Cast protocol
  details are all outside this project's control; expect occasional breakage
  after YouTube changes. Most stream issues are fixed by updating yt-dlp.
- macOS only for now (the shell's webview setup is untested elsewhere).
- This is an unofficial client, not affiliated with Google or YouTube.

# YT Music Desktop

A YouTube Music desktop client (Tauri 2 + Svelte 5) with **native Chromecast
support** — no Chrome, no Electron. The UI is our own; Rust crates speak the
InnerTube, CASTv2, and YouTube Lounge protocols directly. When casting, the
Chromecast streams straight from YouTube's servers; this app only sends video
IDs and control commands.

See [ARCHITECTURE.md](ARCHITECTURE.md) for the full design.

## Status

Code-complete through milestone 4 (search/browse, cast, auth), but the Tauri
shell and real-device casting have **not yet been exercised on macOS** — the
dev box was a headless Linux VPS (no GTK, no Chromecast on the LAN, and a
Google-side geo-blocked IP). First Mac run checklist below.

## macOS setup

Prerequisites: Xcode command line tools, [rustup](https://rustup.rs),
Node 20+ with pnpm (`corepack enable`).

```sh
pnpm install
pnpm tauri dev        # builds src-tauri (first compile of the shell) + opens the app
```

Core crates only (no app window):

```sh
cargo test            # offline + live API tests (all should pass on a residential IP)
```

## Chromecast smoke test (CLI, no app needed)

```sh
cargo run -p ytm-cli -- discover                 # should list your Chromecasts
cargo run -p ytm-cli -- search "daft punk"       # InnerTube search
cargo run -p ytm-cli -- cast --device "Living Room" dQw4w9WgXcQ
#   p=pause r=resume n=next b=previous s <secs>=seek v <0-100>=volume q=quit
```

The highest-risk unknown on first device contact: whether the YouTube
receiver answers the broadcast `getMdxSessionStatus` with a `screenId`
(`ytm-cast/src/session.rs`). If `cast` times out right after launching the
receiver, that's the spot.

## Signing in (optional — search/cast work signed out)

Library access uses Google's TV device flow. Create an OAuth client of type
**"TVs and Limited Input devices"** in a Google Cloud project with the
YouTube Data API enabled, then enter its client id/secret in the app's
Library page (or keep using unauthenticated search).

## First-Mac-run checklist

1. `pnpm tauri dev` — does src-tauri compile and the window open?
2. Search in the UI — songs/albums filters (geo-blocked on the dev VPS).
3. `ytm-cli discover` — devices found?
4. `ytm-cli cast` — receiver launches, screenId obtained, playback starts?
5. Transport controls + `cast://status` events reflected in the UI player bar.

## Caveats

InnerTube, the Lounge API, and the YouTube receiver protocol are unofficial
and reverse-engineered; expect occasional breakage (parsers are
fixture-tested to make that cheap to fix). Local playback (milestone 5) is
not implemented yet.

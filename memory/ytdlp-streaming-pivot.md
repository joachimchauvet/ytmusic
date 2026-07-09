---
name: ytdlp-streaming-pivot
description: ytmusic resolves local playback streams via a self-managed yt-dlp binary, not hand-rolled InnerTube; key lessons from the YTubic reference
metadata:
  type: project
---

Local stream resolution for the ytmusic app pivoted (2026-07) from hand-rolled
InnerTube `get_player` extraction to a **self-managed, auto-updating yt-dlp
binary** — the approach github.com/NUber-dev/YTubic uses. Our extractor returned
UNPLAYABLE on licensed YouTube Music "Art Tracks" (e.g. BuYf0taXoNw); yt-dlp
handles signature/n-param/PoToken/SABR and ships fixes within days, so the
binary self-updates (~72h `yt-dlp -U`) independent of app releases. Logic lives
in crate `ytm-ytdlp`; `resolve_stream` maps its output to the existing
`PlayerStream` shape so the frontend is unchanged. Supersedes
[[android-vr-client-stream-resolution]].

Hard-won lessons (from YTubic's code comments, adopted):
- **Do NOT send cookies to yt-dlp for streaming.** Authenticated yt-dlp
  requests get bot-flagged and stripped of real audio formats; anonymous
  `tv,android_vr` resolution works better. (So the ANDROID_MUSIC/IOS_MUSIC
  authenticated clients we added to InnerTube are the wrong direction for
  playback.)
- **Mac/WKWebView needs AAC/m4a, not webm/opus.** WKWebView can't decode
  Opus-in-WebM in an `<audio>` element (YTubic gets away with webm only because
  it targets Windows/WebView2=Chromium). Resolve with
  `-f "bestaudio[ext=m4a]/bestaudio"`. See [[wkwebview-needs-aac]].
- yt-dlp works from the geo-blocked dev box for globally-available videos
  (dQw4w9WgXcQ) but not for geo-restricted licensed tracks — so Art Track
  resolution can only be verified on the user's Mac (residential IP).

Reference-repo takeaways: **casting is our differentiator** — neither YTubic
(no cast) nor carvalinh0/youtube-music (a thin music.youtube.com wrapper)
implements Chromecast. Our mDNS+CASTv2+Lounge stack is novel. YTubic also serves
audio to the webview via a local axum server (a proxy/cache) — an option if
direct googlevideo `<audio src>` proves unreliable. Related: [[ytmusic-project]].

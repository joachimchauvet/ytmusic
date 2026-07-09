# Memory index

- [On-device risks: fix proactively](ondevice-risks-fix-proactively.md) — flagged runtime/on-device risks that are cheap to harden should be fixed before handoff, not deferred to first run
- [ANDROID_VR client for stream resolution](android-vr-client-stream-resolution.md) — get_player uses ANDROID_VR to get direct un-ciphered audio URLs that dodge 2026 SABR/PoToken (SUPERSEDED by yt-dlp pivot)
- [yt-dlp streaming pivot](ytdlp-streaming-pivot.md) — local playback now resolves via a self-managed yt-dlp binary; don't send cookies to yt-dlp; Mac needs AAC; casting is our differentiator

---
name: android-vr-client-stream-resolution
description: ytmusic get_player uses the ANDROID_VR InnerTube client to get direct, un-ciphered audio URLs that dodge 2026 SABR/PoToken
metadata:
  type: project
---

In the ytmusic app, `ytm-innertube::get_player` resolves playable audio by
requesting the `player` endpoint with the **ANDROID_VR** InnerTube client
context. Confirmed working on the user's Mac (2026-07): returns itag 251
(opus) with a directly-playable, pre-signed `url` — `sabrOnly=false`,
`requiresPoToken=false`, `signatureCipher=false` — and works even signed-out.

This is the crux of local playback: the `web`/`WEB_REMIX` clients get
SABR-only formats and per-video PoToken binding in 2026; ANDROID_VR sidesteps
both and needs no signature deciphering.

**Caveats:** resolved URLs are IP-bound (the `ip=` param must match the
playing host) and expire in a few hours — fine for immediate desktop
playback. If YouTube kills ANDROID_VR, the client-context list in
`get_player` is the first place to update (it's a documented constant), then
fall back to signature deciphering or a PoToken provider. Cookies only matter
for library/age-restricted tracks, not basic playback. Related:
[[ondevice-risks-fix-proactively]].

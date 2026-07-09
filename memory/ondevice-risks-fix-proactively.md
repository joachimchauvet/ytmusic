---
name: ondevice-risks-fix-proactively
description: When a review flags an on-device/runtime risk that's cheap to harden, fix it proactively instead of deferring to first run
metadata:
  type: feedback
---

On the ytmusic project (Tauri + Rust Chromecast app), a GPT-5.5 review flagged
that rust_cast's rustls setup "may panic at connect time on-device" because no
process-level CryptoProvider was installed. I filed it as a can't-verify-here
caveat rather than fixing it. It then panicked on the user's Mac on the very
first cast attempt — both aws-lc-rs and ring were compiled in, so rustls
couldn't auto-pick a default. Fix was a one-line `builder_with_provider(ring)`.

**Why:** the dev box was a headless, geo-blocked Linux VPS, so anything
needing real hardware/residential-IP/GUI could only be tested on the user's
Mac. On-device-only risks are exactly the ones that bite first and are most
disruptive when they surface in front of the user.

**How to apply:** when a review or subagent flags a runtime/on-device risk
that is cheap to harden preemptively (crypto provider install, missing
default, platform-specific init), just fix it before handing off — don't defer
it to first run as a mere caveat. Reserve "test on your machine" for things
that genuinely can't be hardened blind. Related: [[ytmusic-project]].

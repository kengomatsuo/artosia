---
paths:
  - "crates/artosia-output/**"
  - "crates/artosia-slides/**"
  - "crates/artosia-video/**"
  - "crates/artosia/src/link.rs"
---

- The projector is its own process (port 47823) and keeps its last state when the operator dies; only a `Quit` message closes it.
- Every size on a screen is a fraction of its height, and previews are the 1920x1080 view scaled down, so a preview breaks lines where the projector does.
- Only the projector animates a live background (an effect slot painted on the GPU); previews and tiles draw a still pose (`artosia-slides/src/live.rs`).
- The output opens no projector window on one screen and goes full-screen on a second. A window opens only through `placer.rs`, which holds the video back first, because wgpu panics (`GpuWaitTimeout`) when a video frame completes while a window's surface is configured. GStreamer's device monitor (50 MB) starts only when a camera is used.
- Headless `--snap` cannot show video; `tools/grab-window.ps1` captures the real window and `tools/send-state.py` drives it.
- Windows opens the projector at the screen's zoom (2304x1296 on a 1920x1080 screen at 150%), which clipped the first slide until 2026-11-10 while every headless render looked right. The window now stays hidden until it is fitted (`placer.rs`), and only the background is drawn until the size is known.
- Under Wayland the projector and stage windows go through XWayland when it answers, and where no position is told a window is shown at once, never kept hidden waiting for one (`main.rs` `prefer_x11`, `placer.rs` `settle`); `tools/linux/wayland-rig.sh` is the test rig.

---
paths:
  - "crates/artosia-output/**"
  - "crates/artosia-slides/**"
  - "crates/artosia-video/**"
  - "crates/artosia/src/link.rs"
---

# The output process and what the screens draw

- **THE PROJECTOR PROGRAM SENDS A TROUBLE AS A KIND THAT THE OPERATOR WORDS (`video.rs` `words_for_start_failure`, `crates/artosia/src/why.rs` `media_problem`).** A sentence written in the projector program reaches an Indonesian status bar in English. Full account: [docs/output.md](../../docs/output.md)
- **A LIVE BACKGROUND IS AN EFFECT SLOT THAT THE COMPOSITOR PAINTS ON THE GRAPHICS CHIP, AND ONLY THE PROJECTOR MOVES IT (`artosia-slides/src/live.rs`, `artosia-warp/src/live.rs`, LIVEBG1).** Previews and tiles hold one still pose so the operator does not redraw every frame; it costs the projector about 10 MB where a video costs about 165. Full account: [docs/output.md](../../docs/output.md)
- **THE PROJECTOR IS ITS OWN PROCESS AND KEEPS ITS LAST STATE WHEN THE OPERATOR DIES (`artosia-output`, port 47823).** Only a `Quit` message closes it. Full account: [docs/output.md](../../docs/output.md)
- **A VIDEO BACKGROUND COSTS 0.25 TO 0.45 CORES AND 300 MB IN THE OUTPUT, MEASURED DRAWN, AND MISSES THE TARGET.** Decode and download are 0.07 cores; Rune redrawing the window 20 to 110 times a second while a surface is mounted is the rest; the d3d11 decoder saves 60 MB over d3d12. Re-measure with `tools/ram/measure-cpu.ps1` after any change to this path. Full account: [docs/output.md](../../docs/output.md)
- **EVERY SIZE ON A SCREEN IS A FRACTION OF ITS HEIGHT, AND PREVIEWS ARE THE 1920x1080 VIEW SCALED DOWN (`artosia-slides`).** A preview must break lines where the projector does. Full account: [docs/output.md](../../docs/output.md)
- **HEADLESS `--snap` CANNOT SHOW VIDEO; CAPTURE THE REAL WINDOW WITH `tools/grab-window.ps1`.** Full account: [docs/output.md](../../docs/output.md)
- **THE OUTPUT SHOWS NO PROJECTOR WINDOW ON ONE SCREEN, GOES FULL-SCREEN ON A SECOND, AND NEVER STARTS GSTREAMER'S DEVICE MONITOR UNTIL A CAMERA IS USED.** Opening a window while video plays holds the video back (wgpu `GpuWaitTimeout` panic otherwise); the camera list costs 50 MB if GStreamer makes it. Full account: [docs/output.md](../../docs/output.md)
- **A PROJECTOR CHANGE IS CHECKED ON A REAL WINDOW ON A ZOOMED SECOND SCREEN (`tools/send-state.py`, `tools/grab-window.ps1`).** Windows opens it at the screen's zoom (2304x1296 on a 1920x1080 screen at 150%), which clips the first slide while every headless render is right. Full account: [docs/output.md](../../docs/output.md)
- **ON A WAYLAND DESKTOP THE PROJECTOR AND STAGE WINDOWS GO THROUGH XWAYLAND WHEN IT ANSWERS, AND WHERE NO POSITION IS TOLD A WINDOW IS SHOWN AT ONCE, NEVER KEPT HIDDEN WAITING FOR ONE (`main.rs` `prefer_x11`, `placer.rs` `settle`, `displays.rs` `tells_positions`).** A window kept hidden waiting for a position never appears under Wayland; check a window change with `tools/linux/wayland-rig.sh`. Full account: [docs/linux.md](../../docs/linux.md)

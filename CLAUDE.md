# Artosia

A free worship presentation app (songs, Bible verses, video backgrounds) for Windows, macOS and Linux, built for an Indonesian-speaking church moving off EasiSlides. The target machine is an old budget Windows PC, so RAM with a looping video background is the first constraint, except that the video picture's quality comes before it (owner, 2026-12-29).

- Licence GPL-3.0-or-later, so GPL code from FreeShow and OpenLP can be used.
- UI is Rune, a pre-release git dependency pinned to a `dev` rev in the root `Cargo.toml`; its docs are `crates/rune/README.md` and `examples/` at that rev. Decisions: `docs/architecture.md`.
- A RAM figure (`tools/ram/measure.ps1`, `measure-cpu.ps1`) counts only after the logged playback position has wrapped twice, since a video can stop silently.
- Library crates report a problem as a kind, never a sentence; only `crates/artosia/src/why.rs` words it, from `strings.rs`.
- Red means live (what the room sees) and yellow means hidden or warning, in the operator and the phone remote.

## Commands

```bash
cargo build                                   # operator, projector, remote and their libraries, not video, stream or setup; needs no GStreamer
cargo run -p artosia -- --practice            # practice library in memory, projector off
cargo run -p artosia -- --snap out.png [--scene <name>] [--query "<text>"] [--light|--dark] [--indonesian]
tools/snap.sh <folder>                        # every operator scene to PNG
cargo run -p artosia-output -- --window audience --scene lyrics --snap out.png --size 1920x1080 --scale 1
tools/make-shaders.sh [--check]                # Windows: compiles every shader the programs draw with; run after a .wgsl, Rune or wgpu change
tools/make-fixture.sh                         # needs ffmpeg on PATH or FFMPEG=<path>
tools/publish.sh <version> "<notes>"          # release PC: builds and publishes a GitHub release (signs only if ARTOSIA_SIGN_SHA1 is set)
tools/publish.sh <version> --finish           # release PC: uploads what a stopped release lacks
tools/store-package.sh <version>              # Microsoft Store package
tools/package-macos.sh <version>              # on a Mac; publish.sh runs it over ssh
tools/package-linux.sh <version>              # on Linux; publish.sh runs it in the release PC's Debian
tools/site-shots.sh                           # the homepage's pictures, rendered from the real programs
tools/publish-site.sh                         # builds the homepage and deploys it with wrangler
```

The `.ps1` tools, `publish.sh`, `store-package.sh` and `site-shots.sh` need Windows: the release PC is reached from the Mac as `ssh win-pc` (PowerShell). `publish-site.sh` deploys with `CLOUDFLARE_API_TOKEN` when it is set, else with wrangler's own sign-in.

With GStreamer's development files (variables in `crates/artosia-video/README.md`):

```bash
cargo build --release -p artosia -p artosia-output -p artosia-stream --features artosia-output/video
cargo test -p artosia-video                   # needs GStreamer's bin folder on PATH
```

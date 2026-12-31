---
paths:
  - "Cargo.toml"
  - "crates/**"
  - "spikes/**"
---

Rune quirks at the pinned rev:

- Bumping Rune's `rev` also bumps `rust-toolchain.toml` to that rev's toolchain.
- `Player` plays video on macOS only; elsewhere a clip reports `Failed`. On every system `artosia-warp`'s own shader draws our video (`docs/output.md`).
- Return in a multi-line field submits and only Shift+Return breaks the line, and Return on a focused button goes to the default button: every `TextArea` calls `enter_breaks_line` and every focusable element hangs `enter_key`.
- A modal opens on its `autofocus` control, else on its first tab stop, which is the close button, so every dialog names its first control (a text field through its model's `focused`, a segment switch through `Tx::focus`).
- `App::on_modifiers` is never called in a single-window app (headless runs do call it); use `App::modifier_keys()` and `Key::Modifier`.
- Shaders ship compiled: after a change to a `.wgsl`, or a bump of Rune or wgpu, run `tools/make-shaders.sh` (Windows, long), and copy wgpu-hal again as `vendor/README.md` says. A test fails until then.

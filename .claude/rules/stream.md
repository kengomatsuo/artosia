---
paths:
  - "crates/artosia-stream/**"
  - "crates/artosia/src/stream.rs"
---

- Sound is tested on a PipeWire server with a default input of our own (`tools/linux/stream-mic-rig.sh`).
- On a Mac no test starts the screen capture: it records the owner's screen and asks macOS for a permission that is his; the parts around the capture run on a test picture.

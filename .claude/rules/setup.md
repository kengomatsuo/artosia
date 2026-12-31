---
paths:
  - "crates/artosia-setup/**"
  - "crates/artosia-update/**"
  - "tools/publish.sh"
---

- `Artosia-setup.exe` stays the same file across releases unless its own code changed, because Windows trusts an unsigned file by that exact file's download history; nothing of a release is baked into it, and while releases are unsigned `ARTOSIA_NEW_SETUP=1` is the only way a new one ships (with `ARTOSIA_SIGN_SHA1` set, every release ships a fresh signed one).
- Windows keeps `manifest.json` and plain file names, because every installed copy and the setup ask for them; each other system's signed list and files carry its name (`manifest.rs` `remote_manifest_name`).
- A Mac app is updated as its whole `Contents` folder and nothing is added inside it, since one extra file breaks the signature; downloads and the journal wait in `.Artosia-update` beside the app (`apply.rs` `mac_app`).
- The Mac edition is a Developer ID signed, notarized app in a disk image, built on the Mac over ssh from the release PC; signing over ssh goes through `tools/macos/in-login-session.sh`, so someone must be logged in at the Mac. Its update list is signed again on the release PC (`artosia-release sign`), and the update signing key never goes to the Mac.
- Uninstall never touches the church's library, and a test run never touches the real folders (`ARTOSIA_SETUP_ROOT`, `--no-start`). The program lives in `%LOCALAPPDATA%\Programs\Artosia`, the library in `%LOCALAPPDATA%\artosia`.

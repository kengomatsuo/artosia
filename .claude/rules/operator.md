---
paths:
  - "crates/artosia/**"
---

- No real song lyrics and none of a church's own files (bulletin, birthday list) enter the repository; the church's library stays in gitignored `fixtures/church/` (EasiSlides files in `fixtures/easislides/`).
- Nothing seeds or clears a church's library: the tour runs on the practice library and gives the church's own back unchanged (`ui/tour.rs`).
- A click in preview, on a plan row or on a search result never reaches the projector, and an offer or a dropped file only fills preview or the library (`state.rs` `select_at`, `suggest.rs`).
- Main-window buttons never take keyboard focus, because Rune presses the focused control on Space and Space means next slide; dialogs ask for focus with `.focusable()` (`ui/widgets.rs` `Btn`).
- Every menu action is also a command in search (`palette.rs`).
- A text field's `on_edit` accessor never creates state: a field hears its own blur after its screen closed, and a fresh editor there reopens an empty "New song" (`ui/announcements.rs` `edit_of`).
- Every screen reads `App::look()` and `App::song_languages()`, never the settings, because a plan can carry its own (`plans.rs`).
- A volunteer-facing string has its English in `strings.rs` and a brief in `docs/i18n/brief.json`; every other language (`docs/i18n/<lang>.json`) is written from the briefs, never translated from the English (`tools/check-brief.py`).
- Strings name keys as a Windows keyboard prints them; `ui/widgets.rs` `printed_key` turns them into Mac caps.
- Search learning is never recorded in practice, headless or with the switch off, and never holds text typed into a message, a countdown or a stream key (`artosia-core/src/learn.rs`, `learning.rs`).
- Recordings are off until a person switches them on, show a lit mark while kept, and are never sent anywhere (`recordings.rs`).
- Headless runs can pass key handling that a real window drops; `tools/drive-window.ps1` presses keys in a real window.
- Guide lessons point at buttons through `Btn::anchor`; `tools/check-lessons.py` walks every lesson and `tools/record-guide.py` re-records its clips.
- `tools/notice-matrix.sh id|en` renders every announcement sheet.

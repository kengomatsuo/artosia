# MOTION1: where the work stands (2026-12-30)

Written to continue in Claude Code. The branch is `motion1`, cut from `main` at 212fb8e. Merge it into `main` when "Left to do" is empty.

## What the owner asked

1. "The excessive fade animation, be it crossfade or appear/exit fade, either badly positioned, could be another animation that maybe has origin-aware behaviour, too slow, or anything. again peer compare, HIG, guides for all these kinds of apps or even apps in general."
2. "Also fully helpful tutorial and in languages blind translate no transliterating"
3. "/goal nothing "not done" or the similar meaning of anything."
4. "tutorials without animation playing in the card, only text, is just going to get skipped. It doesn't explain what it does, what happens, how it works it's bad. You didn't check peers again."
5. Continue in Claude Code, not in Cowork.

He reads the reply only: results go there as pictures and clips, before and after, beside the peers. No question reaches him; no pull request.

## Built

- Motion: `crates/artosia/src/ui/motion.rs`, the room in `crates/artosia-slides/src/audience.rs`, the phone in `page.html`, the setup's `send`. Measured by `tools/check-motion.py`. Table and sources in `docs/operator.md`, How things move.
- Tutorial: a lesson that runs a service once (`SERVICE`), new steps in seven other lessons, a list of every lesson with ticks (`lessons_view`), a clip at the top of every card, a card that never covers what it rings (`side_for`).
- Words: 126 tutorial texts written from briefs by nine writers who saw no other language, and every borrowed word in the nine tables judged and mostly replaced. Section names earlier versions wrote are still read (`built_in_kind`).
- Clips: `tools/record-guide.py`, one per card and language, with the internet shut.
- From the comparison with the peers, fixed: a dialog's way back to Settings (`page_behind`), Tab landing on the chosen lesson and colour, the first run's progress read aloud, the recorder's and checker's arguments.

## Left to do

1. Finish the clips. Build `artosia` and `artosia-stream`, then `python3 tools/record-guide.py --languages <code>` for each language whose folder in `assets/guide/` holds fewer than 59 files. Until then a missing clip falls back to English, and the test `every_card_plays_a_clip` fails on purpose. An optimised build records about ten times faster: `--config 'profile.dev.package."*".opt-level=2'`.
2. Look at the clips and at each lesson in two or three languages on the screen. Only English and a few others were looked at.
3. Run `cargo test`, `tools/check-lessons.py`, `tools/check-help.py`, `tools/check-motion.py`, `tools/check-brief.py`, all on the final build. All 16 lessons and all 15 help marks passed here, but before the last fixes.
4. The clip of before and after (`before_after.py` in this folder; its paths are this container's, and it needs a build of 212fb8e beside the new one).
5. Code rules: `peers2.json` still says REPLACE for the eight functions fixed since; update `ours`, `verdict` and `input` from the code. M6 accepts only a `/screen-rules` pass. B3 needs `kengomatsuo/house-kit`, which this session could not read and Claude Code on the owner's machine can.
6. A whole service by someone who sees only the screen, with the steps counted beside OpenLP and FreeShow (`tools/blind.py`).
7. Windows for real: `ssh win-pc`. Here the three programs compile for Windows, but the window was not seen running: Wine 9 lacks a time function and found no graphics driver.
8. Memory on the church's PC with a looping video (`tools/ram/measure.ps1`): not measured.
9. No release was made.

The phone page was opened in WebKit 2.52 (the engine of iPhone browsers) and worked: pairing, next slide, Black, the drawer, the plan.

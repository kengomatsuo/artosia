# MOTION1: where the work stands (2026-12-30)

Finished in Claude Code on the owner's Windows PC and merged into `main` with the video work.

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

## How it ended

- 590 clips, 59 in each of ten languages, every press inside the picture. A headless run lets no phone in and shows an example address, so no clip carries a computer's own.
- A newcomer who saw only the screen ran a service in 15 actions with none wasted. From that walk: on a song's last slide the key Next names the song it goes to, and with Live off the picture says that nothing is on the projector.
- An announcement clears off the next one as fast as a verse does (117 ms, 217 before).
- Tests: all pass on Windows but `the_gallery_and_the_styles_build_their_slides_well_inside_a_frame`, a debug-build time limit of 16 ms that this PC misses at 212fb8e too (about 20 ms, with other work running).
- `/code-rules` over the change holds only M6, which wants `/screen-rules`; that tool reads Expo apps and finds nothing in a Rust window. The film of `before_after.py` and `tools/check-motion.py` stand in for it.
- Memory and processor with a looping video: `docs/output.md`.
- No release was made.

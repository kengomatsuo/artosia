---
paths:
  - "crates/artosia-listen/**"
---

# Listening to the room

- **A PROBLEM LEAVES THIS CRATE AS A KIND (`Problem`, `ListenError`), NEVER A SENTENCE; THE OPERATOR WORDS IT IN `crates/artosia/src/why.rs`.** A sentence from this crate shows in English under an Indonesian heading. Full account: [crates/artosia-listen/README.md](../../crates/artosia-listen/README.md)
- **A CHANGE TO THE TEMPO TRACKER IS SCORED ON KEPT STEPS OF REAL MUSIC AS WELL AS ON THE MADE-UP TABLE (`tools/score-tempo.py` over `fixtures/tempo-steps`, written by `examples/sources.rs` `hear <seconds> keep <file>`).** The steps are rises per band, never sound, and stay out of the repository. Full account: [crates/artosia-listen/README.md](../../crates/artosia-listen/README.md)
- **A MODEL OR A READING SETTING IS CHOSEN BY SCORING IT ON KEPT REAL SONGS, NEVER FROM A PAPER: THE FIRST MODEL IS READ AS IT SHIPPED AND A LARGER ONE WITH A BEAM OF FIVE (`examples/tape.rs`, `examples/read.rs`, `recogniser.rs` `BEAM`).** Full account: [crates/artosia-listen/README.md](../../crates/artosia-listen/README.md)
- **THE TRACKER REPORTS NO TEMPO ABOVE 132 BPM (`tempo.rs` `MAX_BPM`, measured on 35 real tracks).** Above it a slow song's eighth notes read as its beat (68 as 136); the cost is that a faster song reads at half speed. Full account: [crates/artosia-listen/README.md](../../crates/artosia-listen/README.md)

---
paths:
  - "site/**"
  - "tools/build-site.py"
  - "tools/publish-site.sh"
  - "tools/site-shots.sh"
---

- The homepage (artosia.matsuokengo.com) takes matsuokengo.com's look from that site's files, and every picture of the program on it is a render of the real program (`tools/site-shots.sh`).
- Strings live in `site/strings/`, never in `page.html`; each other language is written from `brief.json`, never translated from the English.
- The language redirect repeats the rule of `crates/artosia-locale` in `REDIRECT` of `tools/build-site.py`; the two change together.

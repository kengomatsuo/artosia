# artosia-lyrics

Finds a Christian song's words on the web for "Songs from the internet" and for the title of a new song.

```rust
pub fn read_titles(dir: &Path, languages: &[String], tell: &mut dyn FnMut(Reading)); // weekly, on a worker
pub fn browse(query: &str, index: Option<&Index>, languages: &[String]) -> Vec<Found>; // asks nobody
pub fn words(dir: &Path, found: &Found) -> Result<Fetched, LyricsError>;             // one page, on a pick
```

`cargo run -p artosia-lyrics --example find -- <folder> id,en "<query>" --words 1` prints matches and, for a match, stanza and line counts only. `--example page -- <address>` does the same for a pasted page.

## Sources used

A general lyrics database filled the results with pop songs, so every source here holds Christian songs only (owner, 2026-12-30). Measured that day.

| Order | Source | Titles from | Words from | Songs | robots.txt and terms |
|---|---|---|---|---|---|
| 1 | LirikLaguKristen.ID | `/search-index.json` (`s` page name, `t` title; 876 KB with brotli, answers `If-None-Match` with 304) | the page, `div.lyrics` | 4,779, Indonesian and English | `Allow: /`; no reuse terms found; lives on adverts |
| 2 | Gema SABDA (`gema.sabda.org`) | `/daftar_lirik_kidung_jemaat` and `/daftar_lirik?page=`, about 40 pages at one a second | the page, first `div.field--name-body` | 2,394, with Kidung Jemaat | `/search/` disallowed and never asked; "All Rights Reserved" |
| 3 | Songbase (`songbase.life`) | `/api/v2/app_data?language=&updated_at=` | the same answer, kept as one file a language | 9,412 in 19 languages; English 1.25 MB with gzip | no rules; its README invites use of the API; no licence for the songs found |
| 4 | Thánh Ca Tin Lành (`thanhca.httlvn.org`) | `/thanh-ca?page=1` to `19` | the page, `#lyric-content` | 903, Vietnamese | only `/manage` disallowed; copyright of the church |

Titles tried by title alone, exact match, 10 Indonesian and 10 English worship songs: LirikLaguKristen.ID 8 and 9, Gema SABDA 6 and 3, Songbase 0 and 5. Not in any: "Kunyanyikan Kasih SetiaMu", "Way Maker". Twenty pop titles found no pop song in them, only Christian songs of the same name.

`assets/blocked.txt` names the few secular and holiday songs LirikLaguKristen.ID holds. Add a line when another turns up.

There is no Japanese source, and none for modern worship in Spanish, Portuguese, French, Korean or Chinese.

## Sources judged and left out

| Source | Why |
|---|---|
| LRCLIB | General: 20 pop titles gave 378 records. Matched against the Christian artists of Wikidata and MusicBrainz, it lost 6 of the 7 Indonesian worship titles it had and still let secular recordings through |
| KidungOnline | The only full NKB and PKJ found, but its menu carries gambling links |
| Hymnary.org | Shows a browser check; blocked an earlier study after 7 requests |
| hymnal.net, hopam.com | robots.txt refuses AI fetchers, so they were not read |
| hymnal.app | Its terms forbid scraping |
| jemaf.fr | Copies need the publisher's permission |
| Letras, Genius, Musixmatch, lyrics.ovh | General sites; closed, paid or scrapers of others |
| CCLI SongSelect | Partners only, and no sign-up for one was found on CCLI's pages |

## How a search orders results

The words match through `artosia-core`'s `SongIndex`, as the library's own search does. Then `index.rs` puts the closest title first, then the window's and the church's song languages, then the order of the table. A title two sources share is one result and the rest are its `others`; two songs whose languages are both known and differ stay apart.

## What copyright and licensing require

- Lyrics are copyrighted, and none of these sources clears them for a church: it projects them under a licence such as CCLI's, or because they are in the public domain. An open robots.txt is no permission to reuse.
- Artosia never bundles lyrics. Words come in on a person's pick and stay in the church's own library. Songbase's file is a cache of what its API sent.
- The window shows the source's name and link beside every result's words, keeps them with the imported song, and keeps the licence line.

## Pace

`http.rs` spaces the calls to each site (a second between list pages), and a `Retry-After` holds back that site alone. A page may take 5 seconds, a list 90. The User-Agent names the program and its version, nothing else.

## Reading a page

`page.rs` reads one lyrics page a person picked or pasted and returns its sung lines with stanza breaks, on the method in `~/Shared/research/artosia-lyric-extraction/README.md`.

1. The page is parsed by `scraper` (html5ever underneath); `<br>` and block ends become newlines before anything is measured, and ad and header nodes are removed by node.
2. A table of sites first, each with its lyric selector, the nodes to drop, where the song ends, and its own title and artist rule.
3. Then the page's JSON-LD `lyrics.text`, then the shape finder run per candidate container, with Readability's class words and link density as tie-breaks.
4. `lines.rs` drops chord lines by ChordPro's two tests (spaces against letters, more than 40% of words chords), `N.C.`, `(2x)`, tablature and `Intro : G D` lines, keeps section labels as `[Reff]` style lines, and drops hymn verse numbers and a trailing credit only when a check proves them.

Letras answers 403 to a program, so its selector is tested on a made-up page only. Tests use made-up words in each site's shape; no page is kept in the repository.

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
| 5 | Kidung.web.id | one page a book, 22 books | the page, `.syair-line` | the church hymn books, among them Batak Toba (BE), Nias (BZ), Toraja (NK), Dayak Ngaju (UKP), Javanese (KPJ, KPK, KPKA), Sundanese (KKB), Balinese (KP) and Manado Malay (KLIK) | `/nyanyian/cari` disallowed and never asked |
| 6 | Blogs: Soul Spiritual Song, Christian Song Lyric, Artikel Kasih | Blogger's own feed | the post | 5,780 | Blogger's `/search` disallowed and never asked |
| 7 | Regional blogs: Toraja, Dawan, Simalungun, Sangihe, Biak, Lani, Ambai | the feed, or the blog's pages | the post | 900 | as above |
| 8 | Karo (Kitab Ende-Enden GBKP) and Pakpak (Ende GKPPD) | one page or file a book | the same page or file | 222 and 577 | none found |

Twelve books of Kidung.web.id show titles without words (DSL, KPP, KPS, KSM, MB, MZ, MK, STB, BLP, KMM, PS, BBT) and are left out.

Titles tried by title alone, exact match, 10 Indonesian and 10 English worship songs: LirikLaguKristen.ID 8 and 9, Gema SABDA 6 and 3, Songbase 0 and 5. Not in any: "Kunyanyikan Kasih SetiaMu", "Way Maker". Twenty pop titles found no pop song in them, only Christian songs of the same name.

`assets/blocked.txt` names the few secular and holiday songs LirikLaguKristen.ID holds. Add a line when another turns up.

Measured 2026-12-31 on 24,712 titles and 12,428 pages: 6,000 titles typed without accents, with a letter missing or behind "lirik lagu rohani" gave the right song first 5,872 times. Of 253 regional titles found by a browser search, in 23 languages and dialects, 238 are found and read. Rote, Sabu and Kupang Malay have no source; a pasted address is read.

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

5. `lines.rs` also reads lone verse numbers, "Back to Reff" lines, mistyped labels, words cut in syllables, and a translation printed under the last verse. A page that names no part takes the names from the same song at another source (`parts.rs`). When none names them, `artosia_core::marks` weighs the signs of a chorus. The weights were learnt on 4,329 songs whose pages name their parts, or number every verse, and tested on songs held back from the learning: with the page's names hidden it named 57 of 100 choruses, 90 of 100 it named were right, and it wrongly named a chorus in 11 of about 400 hymns that have verses only (about 3 in 100). Those parts are outlined in the preview, and a press turns one into the chorus or back.
6. `artosia_core::spelling` mends Indonesian and English spelling, tells each change, and leaves regional languages as written.

Letras answers 403 to a program, so its selector is tested on a made-up page only. Tests use made-up words in each site's shape; no page is kept in the repository.

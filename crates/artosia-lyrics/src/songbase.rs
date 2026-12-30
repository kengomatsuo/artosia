//! Songbase (<https://songbase.life>), whose README invites other programs to use its API. It
//! answers a whole language at once with the words in it, so each language wanted is one kept
//! file, asked afterwards only for what changed.
//!
//! `GET /api/v2/app_data?language=<name>&updated_at=<ms>` gives `songs` (`id`, `title`,
//! `lyrics`), `destroyed.songs` (ids) and `songCount`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::text::tidy;
use crate::titles::{keep, kept};
use crate::{Fetched, LyricsError, http};

pub(crate) const NAME: &str = "Songbase";
pub(crate) const HOST: &str = "songbase.life";
const API: &str = "https://songbase.life/api/v2/app_data";
const FILE: &str = "songbase-";
/// Changes are asked for from a day before the last time, in case the two clocks differ.
const OVERLAP: u64 = 86_400_000;

/// The languages with enough songs to be worth a file, by code, and the name the API knows.
const LANGUAGES: [(&str, &str); 13] = [
    ("en", "english"),
    ("pt", "português"),
    ("ko", "한국어"),
    ("es", "español"),
    ("zh-Hant", "繁體中文"),
    ("de", "deutsch"),
    ("fr", "français"),
    ("nl", "nederlands"),
    ("el", "greek"),
    ("id", "bahasa indonesia"),
    ("it", "italiano"),
    ("tr", "türkçe"),
    ("ms", "bahasa malaysia"),
];

/// A language kept on disk.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Book {
    /// The day it was last asked for, counted from 1970.
    read_on: i64,
    /// When it was last asked for, in milliseconds since 1970.
    asked: u64,
    songs: Vec<Record>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    id: u64,
    title: String,
    lyrics: String,
}

#[derive(Deserialize)]
struct Answer {
    songs: Vec<Record>,
    destroyed: Destroyed,
    #[serde(rename = "songCount")]
    count: usize,
}

#[derive(Deserialize)]
struct Destroyed {
    songs: Vec<u64>,
}

/// What the index needs of one song.
pub(crate) struct Entry {
    pub title: String,
    pub path: String,
    /// The first sung line when the title is something else: many people know a hymn by it.
    pub first_line: String,
}

/// The part of a language code before its script or country.
pub(crate) fn primary(code: &str) -> &str {
    code.split(['-', '_']).next().unwrap_or(code)
}

/// The codes of `languages` that Songbase has, each once, in the order given.
pub(crate) fn wanted(languages: &[String]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for language in languages {
        for (code, _) in LANGUAGES.iter().filter(|(code, _)| primary(code) == primary(language)) {
            if !out.contains(code) {
                out.push(code);
            }
        }
    }
    out
}

fn file(dir: &Path, code: &str) -> PathBuf {
    dir.join(format!("{FILE}{code}.json"))
}

/// The kept songs of a language and the day they were read.
pub(crate) fn load(dir: &Path, code: &str) -> Option<(i64, Vec<Entry>)> {
    let book: Book = kept(&file(dir, code))?;
    Some((book.read_on, book.entries()))
}

/// Reads a language again: only what changed when some of it is kept. `now` is in milliseconds.
pub(crate) fn refresh(dir: &Path, code: &str, today: i64, now: u64) -> Result<Vec<Entry>, LyricsError> {
    let Some((_, name)) = LANGUAGES.iter().find(|(known, _)| *known == code) else { return Ok(Vec::new()) };
    let ask = |since: u64| -> Result<Answer, LyricsError> {
        let answer = http::list(API, &[("language", name), ("updated_at", &since.to_string())], "")?;
        let body = answer.map(|answer| answer.body).unwrap_or_default();
        serde_json::from_str(&body).map_err(|why| LyricsError::BadAnswer(why.to_string()))
    };
    let mut book: Book = kept(&file(dir, code)).unwrap_or_default();
    let answer = ask(book.asked.saturating_sub(OVERLAP))?;
    if !book.take(answer) {
        // A song that moved to another language is in neither list: only a whole read drops it.
        book.songs.clear();
        book.take(ask(0)?);
    }
    (book.read_on, book.asked) = (today, now);
    // A copy that cannot be kept is read again next time.
    let _ = keep(&file(dir, code), &book);
    Ok(book.entries())
}

/// The words of the song at `url`, from whichever kept language holds it.
pub(crate) fn words(dir: &Path, url: &str) -> Result<Fetched, LyricsError> {
    let id: u64 = url.split("://").nth(1).and_then(|rest| rest.split(['/', '?', '#']).nth(1)).and_then(|id| id.parse().ok()).ok_or(LyricsError::NotFound)?;
    let song = LANGUAGES.iter().filter_map(|(code, _)| kept::<Book>(&file(dir, code))).find_map(|book| book.songs.into_iter().find(|song| song.id == id)).ok_or(LyricsError::NotFound)?;
    let text = sung(&song.lyrics);
    if text.is_empty() {
        return Err(LyricsError::NotFound);
    }
    Ok(Fetched { title: song.title.trim().to_string(), artist: String::new(), text, source: NAME.to_string(), url: url.to_string() })
}

impl Book {
    /// Takes in an answer; false when the songs held are then not as many as the site has.
    fn take(&mut self, answer: Answer) -> bool {
        self.songs.retain(|song| !answer.destroyed.songs.contains(&song.id));
        let mut places: std::collections::HashMap<u64, usize> = self.songs.iter().enumerate().map(|(at, song)| (song.id, at)).collect();
        for song in answer.songs {
            match places.get(&song.id) {
                Some(&at) => self.songs[at] = song,
                None => {
                    places.insert(song.id, self.songs.len());
                    self.songs.push(song);
                }
            }
        }
        self.songs.len() == answer.count
    }

    fn entries(&self) -> Vec<Entry> {
        let entry = |song: &Record| {
            let title = song.title.trim().to_string();
            let first_line = blocks(&song.lyrics).into_iter().flat_map(|block| block.lines).next().filter(|line| !line.starts_with(&title)).unwrap_or_default();
            Entry { title, path: format!("/{}", song.id), first_line }
        };
        self.songs.iter().map(entry).filter(|entry| !entry.title.is_empty()).collect()
    }
}

/// Lines sung together, with a blank line on each side.
struct Block {
    chorus: bool,
    /// The verse number written over it.
    number: Option<u32>,
    lines: Vec<String>,
}

/// The song in blocks. Songbase's own reading of its text (`SongDisplay.jsx`): `###` starts
/// another tune's copy of the words, `#` a note, a number alone is a verse's, two spaces before a
/// line make it the chorus, and square brackets hold a chord.
fn blocks(lyrics: &str) -> Vec<Block> {
    let first_tune = lyrics.split("###").find(|tune| !tune.trim().is_empty()).unwrap_or_default();
    // What follows `###` on its line names the tune.
    let first_tune = if lyrics.trim_start().starts_with("###") { first_tune.split_once('\n').map_or("", |(_, words)| words) } else { first_tune };
    let mut out: Vec<Block> = Vec::new();
    let mut number: Option<u32> = None;
    let mut open = false;
    for raw in first_tune.lines() {
        let line = without_chords(raw);
        if raw.starts_with('#') || (line.starts_with('<') && line.ends_with('>')) {
            continue;
        }
        if let Ok(verse) = line.parse::<u32>() {
            (number, open) = (Some(verse), false);
            continue;
        }
        if line.is_empty() {
            open = false;
            continue;
        }
        let chorus = raw.starts_with("  ") || raw.starts_with('\t');
        match out.last_mut().filter(|block| open && block.chorus == chorus) {
            Some(block) => block.lines.push(line),
            None => out.push(Block { chorus, number: number.take(), lines: vec![line] }),
        }
        open = true;
    }
    out
}

/// A line's words alone: chords and the stars of bold and slanted text taken out.
fn without_chords(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some((before, after)) = rest.split_once('[') {
        let Some((_, after)) = after.split_once(']') else { break };
        out.push_str(before);
        rest = after;
    }
    out.push_str(rest);
    out.replace('*', "").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The words as text with section headings. Verses are named once the chorus is, because a stanza
/// with no name after a chorus reads as more of the chorus.
fn sung(lyrics: &str) -> String {
    let blocks = blocks(lyrics);
    let named = blocks.iter().any(|block| block.chorus || block.number.is_some());
    let numbered = blocks.iter().any(|block| block.number.is_some());
    let mut parts: Vec<String> = Vec::new();
    let mut verse = 0;
    let mut before: Option<bool> = None;
    for block in &blocks {
        // The second paragraph of a chorus, or of a verse in a song that numbers its verses.
        let more = before == Some(block.chorus) && block.number.is_none() && (block.chorus || numbered);
        let words = block.lines.join("\n");
        parts.push(if !named || more {
            words
        } else if block.chorus {
            format!("[Chorus]\n{words}")
        } else {
            verse = block.number.unwrap_or(verse + 1);
            format!("[Verse {verse}]\n{words}")
        });
        before = Some(block.chorus);
    }
    tidy(&parts.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARKED: &str = "# capo 2\n1\nAl[G]pha line [C]one\nBeta []line\n\n  Gam[D]ma *line*\n  Delta line\n\n2\nEta line\n\nTheta line\n\n###Other tune\n1\nLain sekali";

    fn answer(songs: &[(u64, &str)], gone: &[u64], count: usize) -> Answer {
        Answer { songs: songs.iter().map(|(id, title)| Record { id: *id, title: title.to_string(), lyrics: String::new() }).collect(), destroyed: Destroyed { songs: gone.to_vec() }, count }
    }

    #[test]
    fn chords_notes_and_other_tunes_go_and_parts_are_named() {
        assert_eq!(sung(MARKED), "[Verse 1]\nAlpha line one\nBeta line\n\n[Chorus]\nGamma line\nDelta line\n\n[Verse 2]\nEta line\n\nTheta line");
        assert_eq!(sung("###First tune\nAlpha\n###Second tune\nBeta"), "Alpha");
    }

    #[test]
    fn a_song_with_no_marks_keeps_plain_stanzas_and_a_chorus_alone_names_the_verses() {
        assert_eq!(sung("Alpha\nBeta\n\nGamma"), "Alpha\nBeta\n\nGamma");
        assert_eq!(sung("Alpha\n  Beta\nGamma\n\nDelta"), "[Verse 1]\nAlpha\n\n[Chorus]\nBeta\n\n[Verse 2]\nGamma\n\n[Verse 3]\nDelta");
        assert_eq!(sung("# only a note"), "");
    }

    #[test]
    fn an_answer_changes_adds_and_drops_and_a_wrong_count_is_told() {
        let mut book = Book::default();
        assert!(book.take(answer(&[(1, "One"), (2, "Two")], &[], 2)));
        assert!(book.take(answer(&[(2, "Two again"), (3, "Three")], &[1], 2)));
        assert_eq!(book.songs.iter().map(|song| song.title.as_str()).collect::<Vec<_>>(), ["Two again", "Three"]);
        assert!(!book.take(answer(&[], &[], 1)), "a song left this language without being destroyed");
    }

    #[test]
    fn the_window_s_and_the_church_s_languages_are_asked_for_once_each() {
        let list = |codes: &[&str]| wanted(&codes.iter().map(|code| code.to_string()).collect::<Vec<_>>());
        assert_eq!(list(&["pt-BR", "id", "pt", "zh-Hans", "ja", "vi"]), ["pt", "id", "zh-Hant"]);
        assert!(list(&[]).is_empty());
    }

    #[test]
    fn a_kept_language_answers_titles_and_words() {
        let dir = std::env::temp_dir().join(format!("artosia-songbase-{}", std::process::id()));
        let book = Book { read_on: 7, asked: 9, songs: vec![Record { id: 12, title: "Lantern Song".into(), lyrics: MARKED.into() }] };
        keep(&file(&dir, "en"), &book).unwrap();
        let (read_on, entries) = load(&dir, "en").unwrap();
        assert_eq!((read_on, entries[0].path.as_str(), entries[0].first_line.as_str()), (7, "/12", "Alpha line one"));
        let song = words(&dir, "https://songbase.life/12?tune=0").unwrap();
        assert_eq!((song.title.as_str(), song.source.as_str()), ("Lantern Song", NAME));
        assert!(song.text.starts_with("[Verse 1]\nAlpha line one"));
        assert_eq!(words(&dir, "https://songbase.life/13"), Err(LyricsError::NotFound));
        assert_eq!(words(&dir, "https://songbase.life/books"), Err(LyricsError::NotFound));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

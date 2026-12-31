//! Keeps every source's titles on disk and reads each again once a week, so a search needs no
//! internet after the first reading.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::index::{Index, Title};
use crate::lists::{self, LISTS, List, Listed};
use crate::{LyricsError, songbase};

/// The lists' titles; Songbase's languages have a file each beside it.
const FILE: &str = "titles.json";
const FRESH_DAYS: i64 = 7;
const DAY: u64 = 86_400_000;

/// How far a reading of the titles has got.
pub struct Reading {
    /// The titles, when there are more or newer ones than before.
    pub index: Option<Index>,
    /// The first thing that went wrong, told when the reading is over.
    pub problem: Option<LyricsError>,
    pub done: bool,
}

/// One source's titles as they were last read.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Shelf {
    /// The day, counted from 1970.
    read_on: i64,
    etag: String,
    songs: Vec<Listed>,
}

/// Everything known while a reading runs.
#[derive(Default)]
struct Shelves {
    /// By the source's name.
    lists: BTreeMap<String, Shelf>,
    /// Songbase's languages: the code, the day, the titles.
    books: Vec<(&'static str, i64, Vec<songbase::Entry>)>,
}

impl Shelves {
    /// One index of it all, in the order the sources are preferred.
    fn index(&self, whole: bool) -> Option<Index> {
        let mut titles: Vec<Title> = Vec::new();
        for (at, list) in LISTS.iter().enumerate() {
            let songs = self.lists.get(list.name).into_iter().flat_map(|shelf| &shelf.songs);
            titles.extend(songs.filter(|song| !lists::is_blocked(&song.path)).map(|song| Title::listed(list, song)));
            // Songbase stands after the two Indonesian lists.
            if at == 1 {
                titles.extend(self.books.iter().flat_map(|(code, _, songs)| songs.iter().map(|song| Title::of_songbase(code, song))));
            }
        }
        (!titles.is_empty()).then(|| Index::new(titles, whole))
    }
}

/// Whether what was read on a day is due again. A day in the future means a clock was wrong.
fn is_stale(read_on: i64, today: i64) -> bool {
    !(0..FRESH_DAYS).contains(&(today - read_on))
}

/// Reads one JSON file; `None` when it is missing or unreadable, so it is read from its source again.
pub(crate) fn kept<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Writes one JSON file whole or not at all.
pub(crate) fn keep<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let partial = path.with_extension("partial");
    std::fs::write(&partial, serde_json::to_vec(value).map_err(std::io::Error::other)?)?;
    std::fs::rename(&partial, path)
}

/// One source, or one language of Songbase, that is due to be read.
#[derive(Clone, Copy)]
enum Due {
    List(&'static List),
    Book(&'static str),
}

/// What a source answered; `None` for a list that is still the one kept.
enum Came {
    List(&'static List, Option<lists::Fresh>),
    Book(&'static str, Vec<songbase::Entry>),
}

impl Due {
    fn read(self, etag: &str, dir: &Path, today: i64, now: u64) -> Result<Came, LyricsError> {
        match self {
            Due::List(list) => (list.read)(list, etag).map(|fresh| Came::List(list, fresh)),
            Due::Book(code) => songbase::refresh(dir, code, today, now).map(|songs| Came::Book(code, songs)),
        }
    }
}

impl Shelves {
    /// Takes in what a source answered and keeps it in `dir`; false when nothing changed.
    fn take(&mut self, came: Came, dir: &Path, today: i64) -> bool {
        match came {
            Came::List(list, fresh) => {
                let changed = fresh.is_some();
                if let Some(fresh) = fresh {
                    self.lists.insert(list.name.to_string(), Shelf { read_on: today, etag: fresh.etag, songs: fresh.songs });
                } else if let Some(shelf) = self.lists.get_mut(list.name) {
                    shelf.read_on = today;
                }
                // A copy that cannot be kept is read again next time.
                let _ = keep(&dir.join(FILE), &self.lists);
                changed
            }
            Came::Book(code, songs) => {
                self.books.retain(|(have, ..)| *have != code);
                self.books.push((code, today, songs));
                true
            }
        }
    }
}

/// Tells the titles kept in `dir`, then reads each source that is a week old or missing and tells
/// again after each. `languages` are those of the window and of the church's songs: only these are
/// read from Songbase, which answers with the words. All sites are asked at once, each at its own
/// pace, so the first time takes as long as the longest list, under a minute.
pub fn read_titles(dir: &Path, languages: &[String], tell: &mut dyn FnMut(Reading)) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(0));
    let today = i64::try_from(now / DAY).unwrap_or(0);
    let codes = songbase::wanted(languages);
    let books = codes.iter().filter_map(|code| songbase::load(dir, code).map(|(day, songs)| (*code, day, songs))).collect();
    let mut shelves = Shelves { lists: kept(&dir.join(FILE)).unwrap_or_default(), books };

    let mut due: Vec<Due> = LISTS.iter().map(Due::List).chain(codes.iter().copied().map(Due::Book)).collect();
    due.retain(|due| {
        let read_on = match due {
            Due::List(list) => shelves.lists.get(list.name).map(|shelf| shelf.read_on),
            Due::Book(code) => shelves.books.iter().find(|(have, ..)| have == code).map(|(_, day, _)| *day),
        };
        read_on.is_none_or(|day| is_stale(day, today))
    });
    // Once every source has answered, a song that is not found is not still on its way.
    let index = |shelves: &Shelves| shelves.index(shelves.lists.len() >= LISTS.len() && shelves.books.len() >= codes.len());

    if let Some(index) = index(&shelves) {
        tell(Reading { index: Some(index), problem: None, done: due.is_empty() });
        if due.is_empty() {
            return;
        }
    }
    let mut problem: Option<LyricsError> = None;
    std::thread::scope(|scope| {
        let (sender, answers) = std::sync::mpsc::channel();
        for one in due {
            let sender = sender.clone();
            let etag = match one {
                Due::List(list) => shelves.lists.get(list.name).map(|shelf| shelf.etag.clone()).unwrap_or_default(),
                Due::Book(_) => String::new(),
            };
            scope.spawn(move || sender.send(one.read(&etag, dir, today, now)));
        }
        drop(sender);
        for answer in answers {
            match answer {
                Ok(came) => {
                    if shelves.take(came, dir, today) {
                        tell(Reading { index: index(&shelves), problem: None, done: false });
                    }
                }
                Err(why) => problem = problem.take().or(Some(why)),
            }
        }
    });
    tell(Reading { index: None, problem, done: true });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(title: &str, path: &str) -> Listed {
        Listed { title: title.to_string(), path: path.to_string(), lang: String::new() }
    }

    fn folder(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("artosia-titles-{name}-{}", std::process::id()))
    }

    #[test]
    fn a_reading_is_fresh_for_a_week_and_never_from_the_future() {
        assert!(!is_stale(100, 100) && !is_stale(100, 106));
        assert!(is_stale(100, 107) && is_stale(101, 100));
    }

    #[test]
    fn kept_titles_survive_a_save_and_a_broken_file_is_read_again() {
        let dir = folder("kept");
        let path = dir.join("a").join(FILE);
        let lists = BTreeMap::from([("Gema SABDA".to_string(), Shelf { read_on: 3, etag: "x".into(), songs: vec![listed("KJ 004. Lagu Empat", "/kj_004")] })]);
        keep(&path, &lists).unwrap();
        assert_eq!(kept::<BTreeMap<String, Shelf>>(&path), Some(lists));
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(kept::<BTreeMap<String, Shelf>>(&path), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn titles_that_are_all_fresh_are_told_once_and_nobody_is_asked() {
        let dir = folder("fresh");
        let today = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64 / DAY).unwrap();
        let lists: BTreeMap<String, Shelf> =
            LISTS.iter().map(|list| (list.name.to_string(), Shelf { read_on: today, etag: String::new(), songs: vec![listed("Lagu Contoh", "/lagu-contoh/"), listed("Auld Contoh", "/auld-lang-syne/")] })).collect();
        keep(&dir.join(FILE), &lists).unwrap();
        let mut readings = Vec::new();
        read_titles(&dir, &["ja".to_string()], &mut |reading| readings.push(reading));
        assert_eq!(readings.len(), 1);
        assert!(readings[0].done && readings[0].problem.is_none());
        let index = readings[0].index.as_ref().unwrap();
        assert!(index.whole());
        assert!(crate::browse("auld contoh", Some(index), &[]).is_empty(), "a blocked song is never offered");
        assert_eq!(crate::browse("lagu contoh", Some(index), &[])[0].source, "LirikLaguKristen.ID");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

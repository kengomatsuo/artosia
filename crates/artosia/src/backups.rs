//! The library's safety copies: one a day by itself and one before each import, in `backups` beside
//! the library, and the way back to one of them.
//!
//! A copy is put back when Artosia next starts, never while it runs: a service may be going on, and
//! what the window holds in memory would be written over it.

use std::path::{Path, PathBuf};

use artosia_core::backup::{self, Backup, Why};
use artosia_core::store::Store;

use crate::state::App;
use crate::strings as t;

/// How many days the settings list; the folder holds the rest.
const SHOWN: usize = 5;
/// Names the copy to put back, beside the library, until the next start has done it.
const WAITING: &str = "restore-next.txt";

/// What the start did to the library before the window opened, by the day of the copy it used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// The copy the person asked for is back.
    Restored(String),
    /// The library no longer opened, so its newest copy took its place.
    Mended(String),
}

fn folder(library: &Path) -> PathBuf {
    library.join("backups")
}

/// Today as the copies are named.
fn today(now: f64) -> String {
    let day = crate::calendar::civil_at(now);
    format!("{:04}-{:02}-{:02}", day.year, day.month, day.day)
}

/// "28 December 2026", from the day in a copy's name.
fn in_words(day: &str) -> String {
    let mut parts = day.split('-').filter_map(|part| part.parse::<u16>().ok());
    match (parts.next(), parts.next(), parts.next()) {
        (Some(year), Some(month @ 1..=12), Some(date)) => t::date_long(date as u8, t::MONTHS()[usize::from(month) - 1], i32::from(year)),
        _ => day.to_string(),
    }
}

/// Opens the library in `library`, first putting back the copy that waits, and falling back to the
/// newest sound copy when the file itself no longer opens.
pub fn open(library: &Path, now: f64) -> (Result<Store, String>, Option<Done>) {
    let (file, waiting, day) = (library.join("library.db"), library.join(WAITING), today(now));
    let problem = match Store::open(&file) {
        Ok(mut store) => {
            let asked = std::fs::read_to_string(&waiting).ok();
            let _ = std::fs::remove_file(&waiting);
            let copy = asked.and_then(|name| backup::list(&folder(library)).into_iter().find(|copy| copy.path.file_name().is_some_and(|have| have.to_string_lossy() == name.trim())));
            let done = copy.filter(|copy| store.restore(&copy.path, &folder(library), &day).is_ok()).map(|copy| Done::Restored(copy.day));
            return (Ok(store), done);
        }
        Err(error) => error.to_string(),
    };
    for copy in backup::list(&folder(library)) {
        if backup::replace_broken(&file, &copy.path, &day).is_ok()
            && let Ok(store) = Store::open(&file)
        {
            return (Ok(store), Some(Done::Mended(copy.day)));
        }
    }
    (Err(problem), None)
}

impl App {
    fn backup_folder(&self) -> Option<PathBuf> {
        self.folder.as_deref().map(folder)
    }

    /// Right after the start: today's copy, and what became of the library before the window opened.
    pub fn greet_library(&mut self, done: Option<Done>) {
        self.back_up(Why::Daily);
        let unread: usize = self.store.unread().iter().map(|(_, count)| count).sum();
        match done {
            Some(Done::Restored(day)) => self.say(t::backup_back(&in_words(&day)), None),
            Some(Done::Mended(day)) => self.say(t::backup_mended(&in_words(&day)), None),
            None if unread > 0 => self.say(t::library_unread(unread), None),
            None => {}
        }
        self.list_backups();
    }

    /// A copy of the library as it is saved now. A disk that refuses is told once, as any save is.
    pub fn back_up(&mut self, why: Why) {
        let Some(folder) = self.backup_folder() else { return };
        if self.store.backup(&folder, &today(self.now), why).is_err() {
            self.say(t::SAVE_FAILED(), None);
        }
        self.list_backups();
    }

    fn list_backups(&mut self) {
        let mut copies = self.backup_folder().map(|folder| backup::list(&folder)).unwrap_or_default();
        copies.truncate(SHOWN);
        self.backups = copies;
    }

    /// Puts this copy back when Artosia next starts.
    pub fn restore_next(&mut self, copy: &Backup) {
        let (Some(library), Some(name)) = (self.folder.clone(), copy.path.file_name()) else { return };
        match std::fs::write(library.join(WAITING), name.to_string_lossy().as_bytes()) {
            Ok(()) => self.say(t::backup_waits(&in_words(&copy.day)), None),
            Err(_) => self.say(t::SAVE_FAILED(), None),
        }
    }

    /// Every song as OpenLyrics files in one zip, which Artosia, OpenLP and others read.
    pub fn save_all_songs(&mut self, to: &Path) {
        match artosia_core::openlyrics::write_zip(&self.songs, to) {
            Ok(count) => self.say(t::songs_saved_all(count), None),
            Err(_) => self.say(t::SAVE_FAILED(), None),
        }
    }
}

/// A copy's line in the settings.
pub fn title(copy: &Backup) -> String {
    in_words(&copy.day)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use artosia_core::song::Song;

    /// 28 December 2026, noon.
    const NOON: f64 = 1_798_455_600.0;

    fn library(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("artosia-backups-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn with_song(library: &Path, title: &str) -> Store {
        let store = open(library, NOON).0.unwrap();
        store.save_song(&mut Song { title: title.into(), lyrics: "[1]\nbaris contoh\n".into(), ..Song::default() }).unwrap();
        store
    }

    #[test]
    fn a_copy_that_was_asked_for_is_back_after_the_next_start_and_only_once() {
        let library = library("asked");
        let store = with_song(&library, "Lagu Contoh");
        let copy = store.backup(&folder(&library), "2026-12-28", Why::Daily).unwrap().unwrap();
        let id = store.songs().unwrap()[0].id;
        store.delete_song(id).unwrap();
        drop(store);
        std::fs::write(library.join(WAITING), copy.file_name().unwrap().to_string_lossy().as_bytes()).unwrap();
        let (store, done) = open(&library, NOON);
        assert_eq!(done, Some(Done::Restored("2026-12-28".into())));
        assert_eq!(store.unwrap().songs().unwrap()[0].title, "Lagu Contoh");
        assert_eq!(open(&library, NOON).1, None);
        let _ = std::fs::remove_dir_all(&library);
    }

    #[test]
    fn a_library_that_no_longer_opens_is_mended_from_its_newest_copy_and_the_broken_file_is_kept() {
        let library = library("broken");
        let store = with_song(&library, "Lagu Contoh");
        store.backup(&folder(&library), "2026-12-28", Why::Daily).unwrap();
        drop(store);
        std::fs::write(library.join("library.db"), vec![7u8; 8192]).unwrap();
        let (store, done) = open(&library, NOON);
        assert_eq!(done, Some(Done::Mended("2026-12-28".into())));
        assert_eq!(store.unwrap().songs().unwrap().len(), 1);
        assert!(std::fs::read_dir(&library).unwrap().flatten().any(|file| file.file_name().to_string_lossy().starts_with("library-broken-")));
        let _ = std::fs::remove_dir_all(&library);
    }
}

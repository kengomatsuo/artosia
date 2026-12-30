//! Copies of the library, so a failed disk, a bad import or a slip of the hand never costs a
//! church its songs: one a day and one before each import, each a whole library file of its own.
//!
//! A copy is SQLite's own `VACUUM INTO`, which reads the library as one moment while it is in use
//! and leaves out what was deleted. It is written under another name, brought to the disk and only
//! then given its own, so a copy that stopped half way is never listed. A copy holds everything the
//! library does, the streaming key included.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

use crate::store::{Store, StoreError};

/// The newest daily copies that stay: two weeks of a church that opens Artosia every day, a season
/// of one that opens it on Sundays.
pub const KEEP_DAILY: usize = 14;
/// The newest copies made before an import, and before a restore, that stay of each.
pub const KEEP_OTHERS: usize = 30;

const PREFIX: &str = "artosia-";

/// Why a copy was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Daily,
    BeforeImport,
    /// What the library held when another copy was put in its place.
    BeforeRestore,
}

impl Why {
    const ALL: [Why; 3] = [Why::Daily, Why::BeforeImport, Why::BeforeRestore];

    fn word(self) -> &'static str {
        match self {
            Why::Daily => "daily",
            Why::BeforeImport => "import",
            Why::BeforeRestore => "restore",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backup {
    pub path: PathBuf,
    /// The day it was made, year-month-day.
    pub day: String,
    pub why: Why,
    /// Its place among the copies of that day and kind, from 1.
    pub number: u32,
    pub bytes: u64,
}

#[derive(Debug)]
pub enum BackupError {
    Store(StoreError),
    File(io::Error),
    /// The file chosen to restore is damaged or no library.
    NotALibrary,
}

impl std::fmt::Display for BackupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BackupError::Store(error) => write!(f, "{error}"),
            BackupError::File(error) => write!(f, "backup file: {error}"),
            BackupError::NotALibrary => write!(f, "the backup is damaged or no library"),
        }
    }
}

impl std::error::Error for BackupError {}

impl From<StoreError> for BackupError {
    fn from(error: StoreError) -> Self {
        BackupError::Store(error)
    }
}

impl From<rusqlite::Error> for BackupError {
    fn from(error: rusqlite::Error) -> Self {
        BackupError::Store(error.into())
    }
}

impl From<io::Error> for BackupError {
    fn from(error: io::Error) -> Self {
        BackupError::File(error)
    }
}

type Result<T> = std::result::Result<T, BackupError>;

/// Reads `artosia-2026-12-30-import-2.db`.
fn read_name(path: &Path) -> Option<(String, Why, u32)> {
    let rest = path.file_name()?.to_str()?.strip_prefix(PREFIX)?.strip_suffix(".db")?;
    let (day, rest) = (rest.get(..10)?, rest.get(10..)?.strip_prefix('-')?);
    let day = crate::plan::valid_date(day)?;
    let (word, number) = rest.split_once('-')?;
    Some((day, Why::ALL.into_iter().find(|why| why.word() == word)?, number.parse().ok()?))
}

/// The copies in a folder, the newest first; none when there is no such folder.
pub fn list(folder: &Path) -> Vec<Backup> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut found: Vec<(std::time::SystemTime, Backup)> = entries
        .filter_map(|entry| {
            let path = entry.path();
            let (day, why, number) = read_name(&path)?;
            let about = entry.metadata().ok()?;
            Some((about.modified().unwrap_or(std::time::UNIX_EPOCH), Backup { path, day, why, number, bytes: about.len() }))
        })
        .collect();
    // The day in the name leads: a folder copied to another disk has one time for every file.
    found.sort_by(|(a_time, a), (b_time, b)| (&b.day, b_time, b.number).cmp(&(&a.day, a_time, a.number)));
    found.into_iter().map(|(_, backup)| backup).collect()
}

/// Opens a copy to read, once it is known to be a sound library.
fn sound(path: &Path) -> Result<Connection> {
    if !path.is_file() {
        return Err(BackupError::NotALibrary);
    }
    let check = || -> rusqlite::Result<Connection> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let said: String = db.query_row("pragma quick_check(1)", [], |row| row.get(0))?;
        db.query_row("select (select count(*) from songs) + (select count(*) from plans) + (select count(*) from settings)", [], |row| row.get::<_, i64>(0))?;
        if said == "ok" { Ok(db) } else { Err(rusqlite::Error::InvalidQuery) }
    };
    check().map_err(|_| BackupError::NotALibrary)
}

/// Brings a file's bytes to the disk, so a power cut after it has its name cannot leave it empty.
fn settle(path: &Path) -> io::Result<()> {
    std::fs::OpenOptions::new().write(true).open(path)?.sync_all()
}

impl Store {
    /// Copies the library into `folder` and lets the oldest copies of the kind go. `day` is today as
    /// year-month-day. None when today's daily copy is there already.
    pub fn backup(&self, folder: &Path, day: &str, why: Why) -> Result<Option<PathBuf>> {
        let of_kind = || list(folder).into_iter().filter(|backup| backup.why == why).collect::<Vec<_>>();
        let last = of_kind().iter().filter(|backup| backup.day == day).map(|backup| backup.number).max().unwrap_or(0);
        if why == Why::Daily && last > 0 {
            return Ok(None);
        }
        std::fs::create_dir_all(folder)?;
        let partial = folder.join(format!("{PREFIX}{}.partial", std::process::id()));
        let _ = std::fs::remove_file(&partial);
        let named = partial.to_str().ok_or_else(|| io::Error::other("the folder's name cannot be written as text"))?;
        let target = folder.join(format!("{PREFIX}{day}-{}-{}.db", why.word(), last + 1));
        let written = self.db.execute("vacuum into ?1", [named]).map_err(BackupError::from).and_then(|_| {
            settle(&partial)?;
            Ok(std::fs::rename(&partial, &target)?)
        });
        if let Err(error) = written {
            let _ = std::fs::remove_file(&partial);
            return Err(error);
        }
        let keep = if why == Why::Daily { KEEP_DAILY } else { KEEP_OTHERS };
        for old in of_kind().into_iter().skip(keep) {
            let _ = std::fs::remove_file(old.path);
        }
        Ok(Some(target))
    }

    /// Puts a copy in the place of everything the library holds now, which is itself copied into
    /// `folder` first. Nothing changes when the copy is damaged or that first copy fails. The
    /// caller reads the library again afterwards.
    pub fn restore(&mut self, backup: &Path, folder: &Path, day: &str) -> Result<()> {
        let from = sound(backup)?;
        self.backup(folder, day, Why::BeforeRestore)?;
        rusqlite::backup::Backup::new(&from, &mut self.db)?.run_to_completion(i32::MAX, Duration::from_millis(50), None)?;
        // The copy may be from an older Artosia.
        Ok(Store::upgrade(&self.db)?)
    }
}

/// Puts a copy in the place of a library file that no longer opens, while no [`Store`] has it open.
/// The broken file is kept beside it, and its new path is returned; None when there was no file.
pub fn replace_broken(library: &Path, backup: &Path, day: &str) -> Result<Option<PathBuf>> {
    drop(sound(backup)?);
    let beside = |path: &Path, end: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(end);
        PathBuf::from(name)
    };
    // The new file is whole on the disk before the old one is touched.
    let partial = beside(library, ".partial");
    std::fs::copy(backup, &partial)?;
    settle(&partial)?;
    let aside = (1u32..).map(|number| library.with_file_name(format!("library-broken-{day}-{number}.db"))).find(|path| !path.exists());
    let aside = aside.filter(|_| library.exists());
    if let Some(aside) = &aside {
        std::fs::rename(library, aside)?;
    }
    // A journal left by a crash belongs to the broken file: SQLite would play it into the new one.
    let journal = beside(library, "-journal");
    match &aside {
        Some(aside) if journal.exists() => std::fs::rename(&journal, beside(aside, "-journal"))?,
        None if journal.exists() => std::fs::remove_file(&journal)?,
        _ => {}
    }
    std::fs::rename(&partial, library)?;
    Ok(aside)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::Song;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("artosia-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("{error}"));
        folder
    }

    fn library(folder: &Path, titles: &[&str]) -> Store {
        let store = Store::open(&folder.join("library.db")).unwrap_or_else(|error| panic!("{error}"));
        for title in titles {
            store.save_song(&mut Song { title: (*title).into(), lyrics: "[1]\nMade up\n".into(), ..Song::default() }).unwrap_or_else(|error| panic!("{error}"));
        }
        store
    }

    fn titles(store: &Store) -> Vec<String> {
        store.songs().unwrap_or_default().into_iter().map(|song| song.title).collect()
    }

    #[test]
    fn one_copy_a_day_and_one_before_each_import_and_the_oldest_go() {
        let folder = scratch("keep");
        let store = library(&folder, &["One"]);
        let backups = folder.join("backups");
        assert!(store.backup(&backups, "2026-11-01", Why::Daily).is_ok_and(|made| made.is_some()));
        assert!(store.backup(&backups, "2026-11-01", Why::Daily).is_ok_and(|made| made.is_none()), "today's is there");
        for _ in 0..2 {
            assert!(store.backup(&backups, "2026-11-01", Why::BeforeImport).is_ok_and(|made| made.is_some()));
        }
        for day in 2..=20 {
            assert!(store.backup(&backups, &format!("2026-11-{day:02}"), Why::Daily).is_ok());
        }
        let found = list(&backups);
        let daily: Vec<&str> = found.iter().filter(|backup| backup.why == Why::Daily).map(|backup| backup.day.as_str()).collect();
        assert_eq!((daily.len(), daily[0], daily[13]), (KEEP_DAILY, "2026-11-20", "2026-11-07"));
        let imports: Vec<u32> = found.iter().filter(|backup| backup.why == Why::BeforeImport).map(|backup| backup.number).collect();
        assert_eq!(imports, [2, 1], "a daily copy never pushes out one made before an import");
        assert!(found.iter().all(|backup| backup.bytes > 0));
        // Another file in the folder is neither listed nor touched.
        std::fs::write(backups.join("artosia-notes.db"), b"x").unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(list(&backups).len(), found.len());
        drop(store);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_copy_is_restored_into_the_open_library_and_what_it_replaced_is_kept() {
        let folder = scratch("restore");
        let backups = folder.join("backups");
        let mut store = library(&folder, &["One", "Two"]);
        let copy = store.backup(&backups, "2026-11-01", Why::BeforeImport).ok().flatten().unwrap_or_else(|| panic!("a copy"));
        for song in store.songs().unwrap_or_default() {
            store.delete_song(song.id).unwrap_or_else(|error| panic!("{error}"));
        }
        store.save_song(&mut Song { title: "Wrong".into(), ..Song::default() }).unwrap_or_else(|error| panic!("{error}"));
        store.restore(&copy, &backups, "2026-11-02").unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(titles(&store), ["One", "Two"]);
        // It is in the file, and so is the way back.
        drop(store);
        let mut store = library(&folder, &[]);
        assert_eq!(titles(&store), ["One", "Two"]);
        let before = list(&backups).into_iter().find(|backup| backup.why == Why::BeforeRestore).unwrap_or_else(|| panic!("the way back"));
        store.restore(&before.path, &backups, "2026-11-02").unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(titles(&store), ["Wrong"]);
        drop(store);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_damaged_copy_changes_nothing() {
        let folder = scratch("damaged");
        let backups = folder.join("backups");
        let mut store = library(&folder, &["One"]);
        let bad = folder.join("bad.db");
        std::fs::write(&bad, b"no database at all, but long enough to be looked at").unwrap_or_else(|error| panic!("{error}"));
        assert!(matches!(store.restore(&bad, &backups, "2026-11-01"), Err(BackupError::NotALibrary)));
        assert!(matches!(store.restore(&folder.join("missing.db"), &backups, "2026-11-01"), Err(BackupError::NotALibrary)));
        // A sound database that is no library is refused too.
        let other = folder.join("other.db");
        Connection::open(&other).and_then(|db| db.execute_batch("create table x (y)")).unwrap_or_else(|error| panic!("{error}"));
        assert!(matches!(replace_broken(&folder.join("library.db"), &other, "2026-11-01"), Err(BackupError::NotALibrary)));
        assert_eq!((titles(&store), list(&backups).len()), (vec!["One".to_string()], 0));
        drop(store);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_library_that_no_longer_opens_is_replaced_and_kept() {
        let folder = scratch("broken");
        let backups = folder.join("backups");
        let file = folder.join("library.db");
        let store = library(&folder, &["One"]);
        let copy = store.backup(&backups, "2026-11-01", Why::Daily).ok().flatten().unwrap_or_else(|| panic!("a copy"));
        drop(store);
        std::fs::write(&file, b"broken by a failing disk, and no database any more").unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(folder.join("library.db-journal"), b"left over").unwrap_or_else(|error| panic!("{error}"));
        assert!(Store::open(&file).is_err());
        let aside = replace_broken(&file, &copy, "2026-11-02").ok().flatten().unwrap_or_else(|| panic!("the broken file is kept"));
        assert!(std::fs::read(&aside).is_ok_and(|bytes| bytes.starts_with(b"broken")));
        assert!(!folder.join("library.db-journal").exists());
        assert_eq!(titles(&library(&folder, &[])), ["One"]);
        let _ = std::fs::remove_dir_all(&folder);
    }
}

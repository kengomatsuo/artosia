//! Bringing a library over from EasiSlides 5, and the Bible that ships inside Artosia.
//!
//! EasiSlides keeps its data folder in `InitialConfig.xml` under the local app-data folder:
//! songs in `Admin/Databases/*.db` (one `items` table) and Bibles as MyBible modules in
//! `Admin/HolyBibles`. Read on 2026-11-10 from an EasiSlides 5.2 install.

use std::io::Read;
use std::path::{Path, PathBuf};

use quick_xml::events::Event;

use crate::bible::{Bible, BibleError, Verse};
use crate::song::{Song, Translation, heading, parse_lyrics, write_lyrics};

/// Picture files a plan or a background takes.
pub const PICTURE_FILES: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "gif"];
/// Video files the projector plays.
pub const VIDEO_FILES: &[&str] = &["mp4", "mov", "mkv", "webm", "avi", "m4v", "wmv"];
/// Sound files the projector plays.
pub const AUDIO_FILES: &[&str] = &["mp3", "wav", "ogg", "flac", "m4a", "aac", "opus"];

/// What a file or folder holds, for a drop on the window or a file handed to the program at
/// start (GESTURES1): each kind goes to the import that already reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dropped {
    /// Songs: an OpenLyrics or EasiSlides export XML file, a zip of them or a folder of them.
    Songs,
    /// An EasiSlides data folder or one of its song databases.
    EasiSlides,
    /// A Bible: a MyBible module, an XML Bible, USFM, or a zip of either.
    Bible,
    /// A PowerPoint file, imported as slides.
    PowerPoint,
    /// A list of people: a spreadsheet, a CSV file or a Word table.
    People,
    Picture,
    Video,
    Audio,
    /// Nothing Artosia reads.
    Unknown,
}

/// What an XML file holds, by its first kilobytes. EasiSlides' own export has `<SongNumber>`s.
fn sniff_xml(file: impl Read) -> Dropped {
    let mut head = Vec::new();
    let _ = file.take(8192).read_to_end(&mut head);
    let head = crate::bible_file::text_of(head).to_ascii_lowercase();
    if ["openlyrics", "<song", "<easislides", "<easyslides"].iter().any(|sign| head.contains(sign)) {
        Dropped::Songs
    } else if ["<usfx", "<bible", "<xmlbible", "<osis"].iter().any(|sign| head.contains(sign)) {
        Dropped::Bible
    } else {
        Dropped::Unknown
    }
}

/// Tells what `path` holds, by its kind and, for XML and zip files, by what is inside: an XML
/// file can be a song or a Bible, and a zip can hold either.
pub fn sniff(path: &Path) -> Dropped {
    if path.is_dir() {
        if !easislides_song_files(path).is_empty() {
            return Dropped::EasiSlides;
        }
        if has_files(path, &["xml"]) || has_files(&path.join("songs"), &["xml"]) {
            return Dropped::Songs;
        }
        if !bible_files(path).is_empty() {
            return Dropped::Bible;
        }
        return Dropped::Unknown;
    }
    let kind = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    let kind = kind.as_str();
    match kind {
        "pptx" | "pptm" | "ppsx" | "ppsm" | "potx" | "potm" | "ppt" | "pps" | "pot" | "odp" => Dropped::PowerPoint,
        "csv" | "xlsx" | "docx" => Dropped::People,
        "sqlite3" | "mybible" | "usfm" | "sfm" => Dropped::Bible,
        "db" => Dropped::EasiSlides,
        "xml" => std::fs::File::open(path).map_or(Dropped::Unknown, sniff_xml),
        "zip" => {
            let Some(mut archive) = std::fs::File::open(path).ok().and_then(|file| zip::ZipArchive::new(std::io::BufReader::new(file)).ok()) else { return Dropped::Unknown };
            let names: Vec<String> = archive.file_names().filter_map(|name| name.ok()).map(|name| name.to_ascii_lowercase()).collect();
            if names.iter().any(|name| name.ends_with(".usfm") || name.ends_with(".sfm")) {
                return Dropped::Bible;
            }
            // eBible's zip holds its Bible beside small XML files about it: the first file that
            // says what it is speaks for the zip.
            let mut found = Dropped::Unknown;
            for index in 0..archive.len() {
                let Ok(entry) = archive.by_index(index) else { continue };
                if !entry.name().is_ok_and(|name| name.to_ascii_lowercase().ends_with(".xml")) {
                    continue;
                }
                match sniff_xml(entry) {
                    Dropped::Unknown => found = Dropped::Songs,
                    known => return known,
                }
            }
            found
        }
        _ if PICTURE_FILES.contains(&kind) => Dropped::Picture,
        _ if VIDEO_FILES.contains(&kind) => Dropped::Video,
        _ if AUDIO_FILES.contains(&kind) => Dropped::Audio,
        _ => Dropped::Unknown,
    }
}

/// The EasiSlides data folder on this computer, if EasiSlides was ever set up here.
pub fn easislides_folder() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let config = Path::new(&local).join("Easyslides").join("InitialConfig.xml");
        if let Ok(xml) = std::fs::read_to_string(config)
            && let Some(location) = between(&xml, "<DataLocation>", "</DataLocation>") {
                candidates.push(PathBuf::from(location.trim()));
            }
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        candidates.push(Path::new(&home).join("Documents").join("EasyslidesData"));
    }
    candidates.into_iter().find(|folder| folder.join("Admin").join("Databases").is_dir())
}

fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = text.find(open)? + open.len();
    let end = text[start..].find(close)? + start;
    Some(&text[start..end])
}

fn files_with(folder: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().and_then(|e| e.to_str()).is_some_and(|e| extensions.iter().any(|want| want.eq_ignore_ascii_case(e)))
        })
        .collect();
    found.sort();
    found
}

/// The most a packed song file may unpack to. A church's whole library is a few megabytes; the
/// limit is there for a file that is something else.
const UNPACKED_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

/// What a person picked as the place their songs are, as a folder to read: a folder as it is,
/// a zip unpacked into a scratch folder of the system's temporary files, and any other file as
/// the folder that holds it. A downloaded library arrives as one zip, and a folder chooser
/// shows no zip, so a person who had just downloaded theirs saw an empty Downloads folder.
pub fn as_folder(picked: &Path) -> std::io::Result<PathBuf> {
    if picked.is_dir() {
        return Ok(picked.to_path_buf());
    }
    if !picked.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        return picked.parent().map(Path::to_path_buf).ok_or_else(|| std::io::Error::other("no folder"));
    }
    let other = |error: zip::result::ZipError| std::io::Error::other(error.to_string());
    let mut archive = zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(picked)?)).map_err(other)?;
    let name = picked.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let into = std::env::temp_dir().join(format!("artosia-unpacked-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&into);
    std::fs::create_dir_all(&into)?;
    let mut total = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(other)?;
        // A name that climbs out of the folder is left out, as are a Mac's own side files.
        let Some(inside) = entry.enclosed_name() else { continue };
        if inside.components().any(|part| part.as_os_str() == "__MACOSX") {
            continue;
        }
        let to = into.join(inside);
        if entry.is_dir() {
            std::fs::create_dir_all(&to)?;
            continue;
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Counted as it is written: the size a zip states may be anything.
        total += std::io::copy(&mut entry.by_ref().take(UNPACKED_LIMIT - total + 1), &mut std::fs::File::create(&to)?)?;
        if total > UNPACKED_LIMIT {
            let _ = std::fs::remove_dir_all(&into);
            return Err(std::io::Error::other("too large"));
        }
    }
    Ok(into)
}

/// How many folders deep a picked folder is searched for its library.
const DEPTH: usize = 3;

/// The picked folder, or the nearest folder inside it, that `holds` accepts. Windows' Extract
/// All puts a zip's own folder inside one of the same name, so a person picks the outer one.
pub fn find_within(folder: &Path, holds: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let mut level = vec![folder.to_path_buf()];
    for depth in 0..=DEPTH {
        if let Some(found) = level.iter().find(|dir| holds(dir)) {
            return Some(found.clone());
        }
        if depth == DEPTH {
            break;
        }
        let mut next: Vec<PathBuf> = level
            .iter()
            .flat_map(|dir| std::fs::read_dir(dir).into_iter().flatten().flatten())
            .map(|entry| entry.path())
            .filter(|path| path.is_dir() && !path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.')))
            .collect();
        next.sort();
        level = next;
    }
    None
}

/// Whether a folder directly holds files of one of these kinds.
pub fn has_files(folder: &Path, extensions: &[&str]) -> bool {
    !files_with(folder, extensions).is_empty()
}

/// The song databases inside an EasiSlides data folder, or one a few folders inside it.
pub fn easislides_song_files(folder: &Path) -> Vec<PathBuf> {
    let databases = |dir: &Path| dir.join("Admin").join("Databases");
    find_within(folder, |dir| has_files(&databases(dir), &["db"])).map(|dir| files_with(&databases(&dir), &["db"])).unwrap_or_default()
}

/// How many songs an EasiSlides data folder holds, counted without reading them, so the first
/// run can say "961 songs found" at once. A database that cannot be read counts for none.
pub fn easislides_song_count(folder: &Path) -> usize {
    easislides_song_files(folder)
        .iter()
        .filter_map(|file| {
            let db = rusqlite::Connection::open_with_flags(file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
            db.query_row("select count(*) from items where trim(coalesce(title1, '')) != ''", [], |row| row.get::<_, i64>(0)).ok()
        })
        .map(|count| usize::try_from(count).unwrap_or(0))
        .sum()
}

/// The MyBible modules inside an EasiSlides data folder.
pub fn easislides_bible_files(folder: &Path) -> Vec<PathBuf> {
    files_with(&folder.join("Admin").join("HolyBibles"), &["sqlite3"])
}

/// Every MyBible module in a folder.
pub fn bible_files(folder: &Path) -> Vec<PathBuf> {
    files_with(folder, &["sqlite3", "mybible"])
}

/// A song from EasiSlides' contents: its second region is the second language, and it names neither.
fn easislides_song(contents: &str) -> Song {
    let (lyrics, second) = split_regions(contents);
    // EasiSlides keys a song by title and author; it has no id that outlives a rename.
    Song { lyrics, translations: if second.is_empty() { Vec::new() } else { vec![Translation { lang: String::new(), text: second }] }, ..Song::default() }
}

/// The songs of the XML file EasiSlides' own Export writes: a root `<EasiSlides>` with one
/// `<Item>` for each song (docs/easislides-format.md). None when it is not such a file.
pub fn read_easislides_export(xml: &str) -> Option<Vec<Song>> {
    let mut reader = quick_xml::Reader::from_str(xml.trim_start_matches('\u{feff}'));
    let mut songs: Vec<Song> = Vec::new();
    let mut fields: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut text = String::new();
    let mut rooted = false;
    loop {
        match reader.read_event().ok()? {
            Event::Start(start) => {
                let name = start.local_name().as_ref().to_ascii_lowercase();
                if !rooted && !matches!(name.as_str(), "easislides" | "easyslides") {
                    return None;
                }
                rooted = true;
                text.clear();
            }
            Event::Text(content) => text.push_str(&content),
            Event::CData(content) => text.push_str(&content),
            Event::GeneralRef(entity) => {
                if let Ok(Some(character)) = entity.resolve_char_ref() {
                    text.push(character);
                } else if let Some(value) = quick_xml::escape::resolve_predefined_entity(&entity) {
                    text.push_str(value);
                }
            }
            Event::End(end) => {
                let name = end.local_name().as_ref().to_ascii_lowercase();
                if name != "item" {
                    fields.insert(name, std::mem::take(&mut text));
                    continue;
                }
                let mut field = |name: &str| fields.remove(name).unwrap_or_default().trim().to_string();
                let title = field("title1");
                let rights = [field("copyright"), field("licenceadmin1"), field("licenceadmin2")];
                if !title.is_empty() {
                    songs.push(Song {
                        title,
                        alt_title: field("title2"),
                        number: field("songnumber").parse().unwrap_or(0),
                        order: field("sequence"),
                        author: field("writer"),
                        copyright: rights.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", "),
                        key: field("musickey"),
                        ..easislides_song(&field("contents"))
                    });
                }
                fields.clear();
            }
            Event::Eof => return rooted.then_some(songs),
            _ => {}
        }
    }
}

/// Reads the songs of one EasiSlides database. Lyrics already use `[1]` and `[chorus]`
/// markers; a `[region 2]` marker starts the second language.
pub fn read_easislides_songs(path: &Path) -> Result<Vec<Song>, rusqlite::Error> {
    let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut statement = db.prepare(
        "select coalesce(title1, ''), coalesce(title2, ''), cast(coalesce(songnumber, 0) as integer), coalesce(contents, ''), coalesce(sequence, ''),
                coalesce(author, ''), coalesce(copyright, ''), coalesce(songkey, ''), coalesce(cclisongnumber, '')
         from items order by title1 collate nocase",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(Song {
            title: row.get::<_, String>(0)?.trim().to_string(),
            alt_title: row.get::<_, String>(1)?.trim().to_string(),
            number: u32::try_from(row.get::<_, i64>(2)?).unwrap_or(0),
            order: row.get::<_, String>(4)?.trim().to_string(),
            author: row.get::<_, String>(5)?.trim().to_string(),
            copyright: row.get::<_, String>(6)?.trim().to_string(),
            key: row.get::<_, String>(7)?.trim().to_string(),
            ccli: row.get::<_, String>(8)?.trim().to_string(),
            ..easislides_song(&row.get::<_, String>(3)?)
        })
    })?;
    let mut songs = Vec::new();
    for row in rows {
        let song = row?;
        if !song.title.is_empty() {
            songs.push(song);
        }
    }
    Ok(songs)
}

/// Splits EasiSlides contents into the first and second language and tidies both. One
/// `[region 2]` parts the whole song in two; several part each section, and the next section's
/// mark is back in the first language (as OpenLP's `easyslides.py` reads them).
fn split_regions(contents: &str) -> (String, String) {
    let text = contents.replace("\r\n", "\n").replace('\r', "\n");
    let region = |line: &str| line.trim().to_lowercase().strip_prefix("[region").and_then(|rest| rest.strip_suffix(']')).and_then(|number| number.trim().parse::<u8>().ok());
    let in_sections = text.lines().filter(|line| region(line) == Some(2)).count() > 1;
    let mut sides = [String::new(), String::new()];
    let (mut side, mut mark) = (0, "");
    for line in text.lines() {
        if let Some(number) = region(line) {
            side = usize::from(number > 1);
            if !in_sections || side == 0 {
                continue;
            }
            // The second language's words stand under the mark of the section they are in.
            sides[side].push_str(mark);
        } else {
            if in_sections && heading(line).is_some() {
                (side, mark) = (0, line);
            }
            sides[side].push_str(line);
        }
        sides[side].push('\n');
    }
    let [first, second] = sides.map(|part| if part.trim().is_empty() { String::new() } else { write_lyrics(&parse_lyrics(&part)) });
    (first, second)
}

/// The King James Version (public domain), packed into the program as gzipped lines of
/// `book<TAB>chapter<TAB>verse<TAB>text`. Made by `tools/make-bible-asset.py`.
const KJV: &[u8] = include_bytes!("../assets/kjv.tsv.gz");

/// The Bible every install starts with.
pub fn bundled_bible() -> Result<Bible, BibleError> {
    let mut text = String::new();
    if flate2::read::GzDecoder::new(KJV).read_to_string(&mut text).is_err() {
        return Err(BibleError::Empty);
    }
    let mut verses = Vec::with_capacity(31_200);
    for line in text.lines() {
        let mut fields = line.splitn(4, '\t');
        let (Some(book), Some(chapter), Some(verse), Some(body)) = (fields.next(), fields.next(), fields.next(), fields.next()) else {
            continue;
        };
        let (Ok(book), Ok(chapter), Ok(verse)) = (book.parse::<u8>(), chapter.parse::<u16>(), verse.parse::<u16>()) else {
            continue;
        };
        verses.push(Verse { book, chapter, verse, text: body.into() });
    }
    Bible::from_parts("KJV".to_string(), Some("King James Version".to_string()), "English".to_string(), Vec::new(), verses)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_dropped_file_is_told_by_its_kind_and_an_xml_or_zip_by_what_it_holds() {
        let dir = std::env::temp_dir().join(format!("artosia-sniff-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        let write = |name: &str, body: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, body).unwrap_or_else(|e| panic!("{e}"));
            path
        };
        assert_eq!(sniff(&write("a.xml", b"<?xml version='1.0'?><song xmlns='http://openlyrics.info/namespace/2009/song'>")), Dropped::Songs);
        assert_eq!(sniff(&write("b.xml", b"<?xml version='1.0'?><usfx>")), Dropped::Bible);
        assert_eq!(sniff(&write("c.xml", b"<?xml version='1.0'?><bible translation='x'>")), Dropped::Bible);
        assert_eq!(sniff(&write("d.xml", b"<?xml version='1.0'?><other/>")), Dropped::Unknown);
        assert_eq!(sniff(&write("e.PPTX", b"")), Dropped::PowerPoint);
        assert_eq!(sniff(&write("f.csv", b"")), Dropped::People);
        assert_eq!(sniff(&write("g.JPG", b"")), Dropped::Picture);
        assert_eq!(sniff(&write("h.mp4", b"")), Dropped::Video);
        assert_eq!(sniff(&write("i.mp3", b"")), Dropped::Audio);
        assert_eq!(sniff(&write("j.SQLite3", b"")), Dropped::Bible);
        assert_eq!(sniff(&write("k.exe", b"")), Dropped::Unknown);
        let zipped = |name: &str, inner: &str| {
            let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            writer.start_file(inner, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).unwrap_or_else(|e| panic!("{e}"));
            std::io::Write::write_all(&mut writer, b"x").unwrap_or_else(|e| panic!("{e}"));
            write(name, &writer.finish().unwrap_or_else(|e| panic!("{e}")).into_inner())
        };
        assert_eq!(sniff(&zipped("songs.zip", "songs/a.xml")), Dropped::Songs);
        assert_eq!(sniff(&zipped("bible.zip", "GEN.usfm")), Dropped::Bible);
        // Other programs' Bibles, EasiSlides' own export, and eBible's zip with its files about the Bible first.
        assert_eq!(sniff(&write("l.xml", b"<?xml version='1.0'?><XMLBIBLE biblename='x'>")), Dropped::Bible);
        assert_eq!(sniff(&write("m.xml", b"<osis xmlns='x'><osisText>")), Dropped::Bible);
        assert_eq!(sniff(&write("n.xml", b"<?xml version='1.0'?><EasiSlides><Item>")), Dropped::Songs);
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, body) in [("aametadata.xml", "<DBLMetadata/>"), ("xx_usfx.xml", "<usfx><book id=\"GEN\">")] {
            writer.start_file(name, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).unwrap_or_else(|e| panic!("{e}"));
            std::io::Write::write_all(&mut writer, body.as_bytes()).unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(sniff(&write("xx_usfx.zip", &writer.finish().unwrap_or_else(|e| panic!("{e}")).into_inner())), Dropped::Bible);
        let songs = dir.join("folder");
        std::fs::create_dir_all(&songs).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(songs.join("x.xml"), b"<song/>").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(sniff(&songs), Dropped::Songs);
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    #[test]
    fn a_zip_is_read_as_the_folder_it_packs() {
        use std::io::Write;
        let scratch = std::env::temp_dir().join(format!("artosia-zip-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&scratch);
        std::fs::create_dir_all(&scratch).unwrap_or_else(|error| panic!("{error}"));
        let packed = scratch.join("Songs of ours.zip");
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&packed).unwrap_or_else(|error| panic!("{error}")));
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, body) in [("songs/one.xml", "<song/>"), ("songs/two.xml", "<song/>"), ("__MACOSX/songs/._one.xml", "x"), ("../outside.xml", "x")] {
            writer.start_file(name, options).unwrap_or_else(|error| panic!("{error}"));
            writer.write_all(body.as_bytes()).unwrap_or_else(|error| panic!("{error}"));
        }
        writer.finish().unwrap_or_else(|error| panic!("{error}"));

        let folder = as_folder(&packed).unwrap_or_else(|error| panic!("{error}"));
        assert!(has_files(&folder.join("songs"), &["xml"]));
        assert_eq!(files_with(&folder.join("songs"), &["xml"]).len(), 2);
        assert!(!folder.join("__MACOSX").exists(), "a Mac's side files stay out");
        assert!(!folder.parent().is_some_and(|above| above.join("outside.xml").exists()), "nothing is written outside the folder");
        // A folder is itself, a single song file is the folder that holds it, and a file that is no zip fails.
        assert_eq!(as_folder(&scratch).ok(), Some(scratch.clone()));
        assert_eq!(as_folder(&folder.join("songs").join("one.xml")).ok(), Some(folder.join("songs")));
        std::fs::write(scratch.join("not really.zip"), b"no zip at all").unwrap_or_else(|error| panic!("{error}"));
        assert!(as_folder(&scratch.join("not really.zip")).is_err());
        let _ = std::fs::remove_dir_all(&folder);
        let _ = std::fs::remove_dir_all(&scratch);
    }

    #[test]
    fn the_bundled_bible_is_whole() {
        let bible = bundled_bible().unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(bible.books().len(), 66);
        assert_eq!(bible.all_verses().len(), 31_102);
        let guess = &bible.guess("gen 1 1")[0];
        assert!(bible.verses(&guess.reference)[0].text.starts_with("In the beginning"));
        assert_eq!(bible.format(&bible.guess("ps 117")[0].reference), "Psalms 117");
    }

    #[test]
    fn the_bundled_bible_is_searchable() {
        let bible = bundled_bible().unwrap_or_else(|error| panic!("{error}"));
        let hits = bible.search("in the begining god created", 3);
        let first = &bible.all_verses()[hits[0].index];
        assert_eq!((first.book, first.chapter, first.verse), (1, 1, 1));
    }

    #[test]
    fn the_songs_of_an_easislides_folder_are_counted_without_reading_them() {
        let folder = std::env::temp_dir().join(format!("artosia-easi-count-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let databases = folder.join("Admin").join("Databases");
        std::fs::create_dir_all(&databases).unwrap_or_else(|error| panic!("{error}"));
        for (name, titles) in [("a.db", &["One", "Two", ""][..]), ("b.db", &["Three"][..])] {
            let db = rusqlite::Connection::open(databases.join(name)).unwrap_or_else(|error| panic!("{error}"));
            db.execute("create table items (title1 text)", []).unwrap_or_else(|error| panic!("{error}"));
            for title in titles {
                db.execute("insert into items (title1) values (?1)", [title]).unwrap_or_else(|error| panic!("{error}"));
            }
        }
        std::fs::write(databases.join("broken.db"), b"not a database").unwrap_or_else(|error| panic!("{error}"));
        // Three titled songs; the untitled row is skipped as the reader skips it, and the broken file counts none.
        assert_eq!(easislides_song_count(&folder), 3);
        assert_eq!(easislides_song_count(&folder.join("missing")), 0);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn region_two_becomes_the_second_language() {
        let (first, second) = split_regions("[1]\r\nline one\r\n[region 2]\r\n[1]\r\nbaris satu\r\n");
        assert_eq!(first, "[1]\nline one\n");
        assert_eq!(second, "[1]\nbaris satu\n");
        // A region in each section: the words of both languages keep their section.
        let (first, second) = split_regions("[1]\na\n[region 2]\nb\n[chorus]\nc\n[region 2]\nd\n");
        assert_eq!((first.as_str(), second.as_str()), ("[1]\na\n[chorus]\nc\n", "[1]\nb\n[chorus]\nd\n"));
    }

    #[test]
    fn easislides_own_export_file_is_read() {
        let xml = "\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?><EasiSlides><Item><Title1>Made &amp; up</Title1><Title2>Second title</Title2><Folder>Folder 1</Folder><SongNumber>12</SongNumber>\
                   <Contents>first line\r\nsecond line\r\n\r\n[chorus]\r\nthird line</Contents><Sequence>1,c</Sequence><Writer>A. Writer</Writer><Copyright>Free</Copyright><LicenceAdmin1>Nobody</LicenceAdmin1><MusicKey>G</MusicKey></Item>\
                   <Item><Title1></Title1><Contents>no title</Contents></Item><Item><Title1>Next</Title1><Contents>[1]\none\n[region 2]\nsatu</Contents></Item></EasiSlides>";
        let songs = read_easislides_export(xml).unwrap_or_default();
        assert_eq!(songs.len(), 2);
        assert_eq!((songs[0].title.as_str(), songs[0].alt_title.as_str(), songs[0].number, songs[0].order.as_str()), ("Made & up", "Second title", 12, "1,c"));
        assert_eq!((songs[0].author.as_str(), songs[0].copyright.as_str(), songs[0].key.as_str()), ("A. Writer", "Free, Nobody", "G"));
        assert_eq!(songs[0].lyrics, "[1]\nfirst line\nsecond line\n[chorus]\nthird line\n");
        assert_eq!((songs[1].author.as_str(), songs[1].translations[0].text.as_str()), ("", "[1]\nsatu\n"));
        assert!(read_easislides_export("<song><title1>x</title1></song>").is_none());
    }

    #[test]
    fn a_song_with_no_title_never_stops_an_easislides_library() {
        let folder = std::env::temp_dir().join(format!("artosia-easi-null-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("{error}"));
        let file = folder.join("songs.db");
        let db = rusqlite::Connection::open(&file).unwrap_or_else(|error| panic!("{error}"));
        db.execute_batch(
            "create table items (title1 text, title2 text, songnumber text, contents text, sequence text, author text, copyright text, songkey text, cclisongnumber text);
             insert into items (title1, songnumber, contents) values ('Made up', '7', '[1]\none'), (null, null, '[1]\ntwo');",
        )
        .unwrap_or_else(|error| panic!("{error}"));
        drop(db);
        let songs = read_easislides_songs(&file).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(songs.iter().map(|song| (song.title.as_str(), song.number)).collect::<Vec<_>>(), [("Made up", 7)]);
    }

    #[test]
    fn an_easislides_song_keeps_its_second_region_as_a_further_language() {
        let folder = std::env::temp_dir().join(format!("artosia-easi-two-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("{error}"));
        let file = folder.join("songs.db");
        let db = rusqlite::Connection::open(&file).unwrap_or_else(|error| panic!("{error}"));
        db.execute("create table items (title1 text, title2 text, songnumber integer, contents text, sequence text, author text, copyright text, songkey text, cclisongnumber text)", [])
            .unwrap_or_else(|error| panic!("{error}"));
        db.execute("insert into items values ('Made up', '', 1, '[1]\r\nline one\r\n[region 2]\r\n[1]\r\nbaris satu\r\n', '', '', '', '', '')", [])
            .unwrap_or_else(|error| panic!("{error}"));
        drop(db);
        let songs = read_easislides_songs(&file).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(songs[0].lyrics, "[1]\nline one\n");
        assert_eq!(songs[0].translations, [Translation { lang: String::new(), text: "[1]\nbaris satu\n".into() }]);
    }
}

//! Bibles: MyBible modules read into memory, references typed loosely, and text search.
//!
//! A MyBible module is a SQLite file with `info`, `books` and `verses` tables; EasiSlides
//! ships its Bibles in this format and thousands more exist. Artosia reads the file once and
//! keeps the active translation in memory (about 5 MB), so a lookup never touches the disk.

use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::search::{TextIndex, tokens};
use crate::text::{edit_distance, half_width, highlight_ranges, normalize, typo_budget};

/// MyBible's book numbers for the 66 books, in canonical order.
const MYBIBLE_NUMBERS: [u16; 66] = [
    10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160, 190, 220, 230, 240, 250, 260, 290, 300, 310, 330, 340, 350, 360, 370, 380, 390, 400, 410, 420, 430, 440, 450, 460, 470, 480, 490, 500, 510, 520, 530, 540, 550, 560,
    570, 580, 590, 600, 610, 620, 630, 640, 650, 660, 670, 680, 690, 700, 710, 720, 730,
];

/// English names and the short forms people type, spaces removed. The first alias is the
/// full name; a prefix of any alias also matches.
const BOOKS: [(&str, &[&str]); 66] = [
    ("Genesis", &["genesis", "gn"]),
    ("Exodus", &["exodus", "exod"]),
    ("Leviticus", &["leviticus", "lv"]),
    ("Numbers", &["numbers", "nm", "nb"]),
    ("Deuteronomy", &["deuteronomy", "dt"]),
    ("Joshua", &["joshua", "jsh"]),
    ("Judges", &["judges", "jdg", "jg"]),
    ("Ruth", &["ruth", "rth"]),
    ("1 Samuel", &["1samuel", "1sm"]),
    ("2 Samuel", &["2samuel", "2sm"]),
    ("1 Kings", &["1kings", "1kgs"]),
    ("2 Kings", &["2kings", "2kgs"]),
    ("1 Chronicles", &["1chronicles"]),
    ("2 Chronicles", &["2chronicles"]),
    ("Ezra", &["ezra"]),
    ("Nehemiah", &["nehemiah"]),
    ("Esther", &["esther"]),
    ("Job", &["job", "jb"]),
    ("Psalms", &["psalms", "psalm", "pslm", "psm", "pss"]),
    ("Proverbs", &["proverbs", "prv"]),
    ("Ecclesiastes", &["ecclesiastes", "qoheleth"]),
    ("Song of Songs", &["songofsongs", "songofsolomon", "sos", "canticles"]),
    ("Isaiah", &["isaiah"]),
    ("Jeremiah", &["jeremiah", "jr"]),
    ("Lamentations", &["lamentations"]),
    ("Ezekiel", &["ezekiel", "ezk"]),
    ("Daniel", &["daniel", "dn"]),
    ("Hosea", &["hosea"]),
    ("Joel", &["joel", "jl"]),
    ("Amos", &["amos"]),
    ("Obadiah", &["obadiah"]),
    ("Jonah", &["jonah", "jnh"]),
    ("Micah", &["micah"]),
    ("Nahum", &["nahum"]),
    ("Habakkuk", &["habakkuk"]),
    ("Zephaniah", &["zephaniah", "zp"]),
    ("Haggai", &["haggai", "hg"]),
    ("Zechariah", &["zechariah", "zc"]),
    ("Malachi", &["malachi", "ml"]),
    ("Matthew", &["matthew", "mt"]),
    ("Mark", &["mark", "mk", "mrk"]),
    ("Luke", &["luke", "lk"]),
    ("John", &["john", "jn", "jhn"]),
    ("Acts", &["acts"]),
    ("Romans", &["romans", "rm"]),
    ("1 Corinthians", &["1corinthians"]),
    ("2 Corinthians", &["2corinthians"]),
    ("Galatians", &["galatians"]),
    ("Ephesians", &["ephesians"]),
    ("Philippians", &["philippians", "php"]),
    ("Colossians", &["colossians"]),
    ("1 Thessalonians", &["1thessalonians", "1ths"]),
    ("2 Thessalonians", &["2thessalonians", "2ths"]),
    ("1 Timothy", &["1timothy", "1tm"]),
    ("2 Timothy", &["2timothy", "2tm"]),
    ("Titus", &["titus"]),
    ("Philemon", &["philemon", "phm", "phlm"]),
    ("Hebrews", &["hebrews"]),
    ("James", &["james", "jas", "jms"]),
    ("1 Peter", &["1peter", "1pt"]),
    ("2 Peter", &["2peter", "2pt"]),
    ("1 John", &["1john", "1jn"]),
    ("2 John", &["2john", "2jn"]),
    ("3 John", &["3john", "3jn"]),
    ("Jude", &["jude"]),
    ("Revelation", &["revelation", "rv", "apocalypse"]),
];

/// Indonesian book names and abbreviations, spaces and hyphens removed, in canonical order.
/// Full names are the 66 names in the book list of LAI's own Bible search page
/// (https://www.alkitab.or.id/cari-alkitab/tb/kejadian/1, read 2026-11-11). The short forms are
/// the "LAI" columns of SABDA Labs' abbreviation table (https://labs.sabda.org/Singkatan, read
/// 2026-11-11: three letters such as `kej`, and consonant skeletons such as `kjdn`, `mzm`,
/// `why`, `flp`). Names are facts, so this is a list and not Bible text. A short form that two
/// books share (`nhm` for Nehemia and Nahum, `ams` for Amsal and Amos) is left to the prefix rule.
const BOOKS_ID: [&[&str]; 66] = [
    &["kejadian", "kjdn", "kjd"],
    &["keluaran", "klrn", "klr"],
    &["imamat", "immt", "imm"],
    &["bilangan", "blngn", "bln"],
    &["ulangan", "ulngn", "uln"],
    &["yosua", "ys"],
    &["hakimhakim", "hkmhkm", "hkm"],
    &["rut", "rt"],
    &["1samuel", "1sml", "1sm"],
    &["2samuel", "2sml", "2sm"],
    &["1rajaraja", "1rjrj", "1rj"],
    &["2rajaraja", "2rjrj", "2rj"],
    &["1tawarikh", "1twrkh", "1tw"],
    &["2tawarikh", "2twrkh", "2tw"],
    &["ezra", "ezr"],
    &["nehemia"],
    &["ester", "estr"],
    &["ayub", "ayb"],
    &["mazmur", "mzmr", "mzm", "mz"],
    &["amsal", "amsl"],
    &["pengkhotbah", "pengkotbah", "pngktbh", "pkh"],
    &["kidungagung", "kdngagng", "kdn"],
    &["yesaya", "ysy"],
    &["yeremia", "yrm"],
    &["ratapan", "rtpn", "rtp"],
    &["yehezkiel", "yhzkl", "yhz"],
    &["daniel", "dnl"],
    &["hosea", "hs"],
    &["yoel", "yl"],
    &["amos"],
    &["obaja", "obj"],
    &["yunus", "yns"],
    &["mikha", "mika", "mkh"],
    &["nahum"],
    &["habakuk", "hbkk", "hbk"],
    &["zefanya", "zfny", "zfn"],
    &["hagai", "hg"],
    &["zakharia", "zakaria", "zkhr"],
    &["maleakhi", "maleaki", "mlkh", "mlk"],
    &["matius", "mts"],
    &["markus", "mrks", "mrk"],
    &["lukas", "lks"],
    &["yohanes", "yhns", "yhn"],
    &["kisahpararasul", "kisah", "kshprrsl", "ksh"],
    &["roma", "rm"],
    &["1korintus", "1krnts", "1kr"],
    &["2korintus", "2krnts", "2kr"],
    &["galatia", "glt"],
    &["efesus", "efss", "efs"],
    &["filipi", "flp"],
    &["kolose", "kls"],
    &["1tesalonika", "1tslnk", "1ts"],
    &["2tesalonika", "2tslnk", "2ts"],
    &["1timotius", "1tmts", "1tm"],
    &["2timotius", "2tmts", "2tm"],
    &["titus", "tts"],
    &["filemon", "flmn", "flm"],
    &["ibrani", "ibrn"],
    &["yakobus", "ykbs", "ykb"],
    &["1petrus", "1ptrs", "1pt"],
    &["2petrus", "2ptrs", "2pt"],
    &["1yohanes", "1yhns", "1yhn"],
    &["2yohanes", "2yhns", "2yhn"],
    &["3yohanes", "3yhns", "3yhn"],
    &["yudas", "yds"],
    &["wahyu", "why", "wh"],
];

/// The Indonesian names as a slide prints them, in canonical order: the first alias of each
/// row of `BOOKS_ID` with its spaces, hyphens and capitals back (same source, same day).
const NAMES_ID: [&str; 66] = [
    "Kejadian",
    "Keluaran",
    "Imamat",
    "Bilangan",
    "Ulangan",
    "Yosua",
    "Hakim-hakim",
    "Rut",
    "1 Samuel",
    "2 Samuel",
    "1 Raja-raja",
    "2 Raja-raja",
    "1 Tawarikh",
    "2 Tawarikh",
    "Ezra",
    "Nehemia",
    "Ester",
    "Ayub",
    "Mazmur",
    "Amsal",
    "Pengkhotbah",
    "Kidung Agung",
    "Yesaya",
    "Yeremia",
    "Ratapan",
    "Yehezkiel",
    "Daniel",
    "Hosea",
    "Yoel",
    "Amos",
    "Obaja",
    "Yunus",
    "Mikha",
    "Nahum",
    "Habakuk",
    "Zefanya",
    "Hagai",
    "Zakharia",
    "Maleakhi",
    "Matius",
    "Markus",
    "Lukas",
    "Yohanes",
    "Kisah Para Rasul",
    "Roma",
    "1 Korintus",
    "2 Korintus",
    "Galatia",
    "Efesus",
    "Filipi",
    "Kolose",
    "1 Tesalonika",
    "2 Tesalonika",
    "1 Timotius",
    "2 Timotius",
    "Titus",
    "Filemon",
    "Ibrani",
    "Yakobus",
    "1 Petrus",
    "2 Petrus",
    "1 Yohanes",
    "2 Yohanes",
    "3 Yohanes",
    "Yudas",
    "Wahyu",
];

/// Whether a Bible's language field says Indonesian. MyBible modules write `id` or `in`,
/// Beblia's files and eBible's catalogue write the word.
fn is_indonesian(language: &str) -> bool {
    matches!(language.trim().to_ascii_lowercase().as_str(), "id" | "in" | "ind" | "indonesian" | "indonesia" | "bahasa indonesia")
}

/// The name of book 1..=66 for a Bible that names no books itself, in that Bible's language
/// when this program knows the language's names, and in English otherwise. Beblia's files
/// carry no book names at all, so an Indonesian Bible from there read Genesis and Psalms.
pub fn book_name(book: u8, language: &str) -> &'static str {
    let at = usize::from(book).wrapping_sub(1);
    if is_indonesian(language) { NAMES_ID.get(at).copied().unwrap_or("") } else { english_name(book) }
}

/// Books in the order a short prefix should prefer them: "jo" means John before Joshua.
const POPULAR: [u8; 30] = [43, 19, 40, 45, 1, 42, 20, 23, 44, 46, 41, 49, 50, 58, 66, 59, 2, 47, 48, 62, 51, 60, 5, 24, 55, 54, 52, 27, 6, 18];

/// The book a file calls by one of its full names or short forms, in English or Indonesian.
pub(crate) fn book_named(name: &str) -> Option<u8> {
    let name = normalize(name).replace(' ', "");
    (0..BOOKS.len()).find(|at| BOOKS[*at].1.iter().chain(BOOKS_ID[*at]).any(|alias| *alias == name)).map(|at| at as u8 + 1)
}

/// What stands between two numbers of a typed reference, the weakest first: where two of them
/// meet, as in "16 节 - 18", the stronger one is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Join {
    Space,
    /// From a chapter to its verse.
    Colon,
    /// One more verse, not the ones between.
    List,
    Dash,
}

/// Words said before a chapter or a verse number, accents folded: they carry no name.
const COUNTED: [&str; 19] = ["chapter", "chapters", "chap", "ch", "pasal", "bab", "capitulo", "cap", "chapitre", "chuong", "verse", "verses", "v", "vv", "vs", "ayat", "ay", "versiculo", "verset"];

/// The same for the writing with no spaces between words, each with what it says.
const SIGNS: [(&str, Join); 22] = [
    ("章", Join::Colon),
    ("篇", Join::Colon),
    ("編", Join::Colon),
    ("장", Join::Colon),
    ("편", Join::Colon),
    ("节", Join::Colon),
    ("節", Join::Colon),
    ("절", Join::Colon),
    ("第", Join::Space),
    ("제", Join::Space),
    ("まで", Join::Space),
    ("까지", Join::Space),
    ("から", Join::Dash),
    ("부터", Join::Dash),
    ("에서", Join::Dash),
    ("到", Join::Dash),
    ("至", Join::Dash),
    ("和", Join::List),
    ("及", Join::List),
    ("と", Join::List),
    ("와", Join::List),
    ("과", Join::List),
];

/// What a word between the numbers of a reference says; None for a word that is no part of one.
fn join_of(word: &str) -> Option<Join> {
    let word = normalize(word).replace(' ', "");
    if word.is_ascii() {
        return match word.as_str() {
            "to" | "through" | "until" | "sampai" | "hingga" | "hasta" | "den" => Some(Join::Dash),
            "and" | "dan" | "y" | "et" | "e" | "va" => Some(Join::List),
            word => COUNTED.contains(&word).then_some(Join::Colon),
        };
    }
    let (mut left, mut join) = (word.as_str(), Join::Space);
    while !left.is_empty() {
        let (sign, says) = SIGNS.iter().find(|(sign, _)| left.starts_with(sign))?;
        join = join.max(*says);
        left = &left[sign.len()..];
    }
    Some(join)
}

/// The numbers after a book's name, each with what stands before it. None when a word among them
/// means this is a search for words, not a reference.
fn numbers_of(text: &str) -> Option<Vec<(Join, u16)>> {
    let mut out = Vec::new();
    let mut join = Join::Space;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c.is_ascii_digit() {
            let length = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
            out.push((join, rest[..length].parse().unwrap_or(u16::MAX)));
            join = Join::Space;
            rest = &rest[length..];
            // "16a" is the first half of verse 16.
            if rest.starts_with(['a', 'b', 'c']) && !rest[1..].starts_with(char::is_alphanumeric) {
                rest = &rest[1..];
            }
        } else if c.is_alphabetic() {
            let length = rest.find(|c: char| !c.is_alphabetic()).unwrap_or(rest.len());
            join = join.max(join_of(&rest[..length])?);
            rest = &rest[length..];
        } else {
            join = join.max(match c {
                ':' | '.' => Join::Colon,
                ',' | ';' | '\u{3001}' => Join::List,
                '-' | '~' | '\u{2010}'..='\u{2014}' | '\u{2212}' | '\u{301c}' => Join::Dash,
                _ => Join::Space,
            });
            rest = &rest[c.len_utf8()..];
        }
    }
    Some(out)
}

/// The passages the numbers name in a book, best first: more than one for a list of verses, since
/// "16,18" leaves out 17. Empty when the book has no such place.
fn passages(info: &BookInfo, typed: &[(Join, u16)]) -> Vec<Reference> {
    let book = info.number;
    let chapters = info.chapters.len() as u16;
    let last = |chapter: u16| info.chapters.get(usize::from(chapter).wrapping_sub(1)).copied().unwrap_or(0);
    let whole = |from: u16, to: u16| Reference { book, chapter: from, verse: 1, end_chapter: to, end_verse: last(to).max(1) };
    let Some(&(_, first)) = typed.first() else { return if chapters == 0 { Vec::new() } else { vec![whole(1, 1)] } };
    let second = typed.get(1).map(|(join, _)| *join);
    let mut numbers = typed.to_vec();
    // "jude 5" is verse 5 of the only chapter.
    if chapters == 1 && second != Some(Join::Colon) && (first != 1 || second == Some(Join::Dash)) {
        numbers[0].0 = Join::Colon;
        numbers.insert(0, (Join::Space, 1));
    }
    let mut chapter = numbers[0].1;
    if chapter == 0 || chapter > chapters {
        return Vec::new();
    }
    match numbers[1..] {
        [] => return vec![whole(chapter, chapter)],
        // "john 3-4" is two chapters; the verse is offered after them, for a dash typed for a colon.
        [(Join::Dash, to)] if to > chapter && to <= chapters => {
            let mut found = vec![whole(chapter, to)];
            found.extend((to <= last(chapter)).then(|| Reference::single(book, chapter, to)));
            return found;
        }
        _ => {}
    }
    let mut found: Vec<Reference> = Vec::new();
    let mut at = 1;
    while let Some(&(join, number)) = numbers.get(at) {
        at += 1;
        let mut verse = number;
        // After a list a chapter may come with its verse: "3:16, 4:1".
        if let (Join::List, true, Some(&(Join::Colon, inside))) = (join, !found.is_empty(), numbers.get(at)) {
            (chapter, verse) = (number, inside);
            at += 1;
        }
        if verse == 0 || verse > last(chapter) {
            break;
        }
        let mut reference = Reference::single(book, chapter, verse);
        if let Some(&(between @ (Join::Dash | Join::Space), end)) = numbers.get(at) {
            at += 1;
            match numbers.get(at) {
                Some(&(next, end_verse)) if next == Join::Colon || (between, next) == (Join::Space, Join::Space) => {
                    at += 1;
                    if end < chapter || end > chapters {
                        break;
                    }
                    reference.end_chapter = end;
                    reference.end_verse = end_verse.clamp(1, last(end).max(1));
                    chapter = end;
                }
                _ => reference.end_verse = end.clamp(verse, last(chapter)),
            }
        }
        found.push(reference);
    }
    found
}

/// The English name of book 1..=66.
pub fn english_name(book: u8) -> &'static str {
    BOOKS.get(usize::from(book).wrapping_sub(1)).map(|entry| entry.0).unwrap_or("")
}

/// A colour group for the book grid: law, history, wisdom, prophets, gospels, letters, vision.
pub fn book_group(book: u8) -> u8 {
    match book {
        1..=5 => 0,
        6..=17 => 1,
        18..=22 => 2,
        23..=39 => 3,
        40..=44 => 4,
        45..=65 => 5,
        _ => 6,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Reference {
    /// 1..=66.
    pub book: u8,
    pub chapter: u16,
    pub verse: u16,
    pub end_chapter: u16,
    pub end_verse: u16,
}

impl Reference {
    pub fn single(book: u8, chapter: u16, verse: u16) -> Reference {
        Reference { book, chapter, verse, end_chapter: chapter, end_verse: verse }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verse {
    pub book: u8,
    pub chapter: u16,
    pub verse: u16,
    pub text: Box<str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BookInfo {
    pub number: u8,
    pub name: String,
    pub short: String,
    /// Verse count of each chapter; index 0 is chapter 1.
    pub chapters: Vec<u16>,
}

/// A reference read from loose typing, with how sure the reading is.
#[derive(Clone, Debug, PartialEq)]
pub struct Guess {
    pub reference: Reference,
    pub score: f32,
    /// No verse was typed, so the reference covers the chapter.
    pub whole_chapter: bool,
    /// No chapter was typed either.
    pub book_only: bool,
}

impl Guess {
    /// The letters typed begin no name of the book: they were taken for a misspelling of one.
    pub fn misspelt(&self) -> bool {
        self.score < 0.9
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct VerseHit {
    /// Index into [`Bible::all_verses`].
    pub index: usize,
    pub ranges: Vec<Range<usize>>,
    /// The verse holds every word of the query.
    pub complete: bool,
    /// The verse holds the query's words as typed, next to each other and in order.
    pub phrase: bool,
}

/// The most numbers one typed reference may hold.
const MAX_NUMBERS: usize = 12;

#[derive(Debug)]
pub enum BibleError {
    Sqlite(rusqlite::Error),
    Empty,
}

impl std::fmt::Display for BibleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BibleError::Sqlite(error) => write!(f, "could not read the Bible file: {error}"),
            BibleError::Empty => write!(f, "the file holds no Bible verses"),
        }
    }
}

impl std::error::Error for BibleError {}

impl From<rusqlite::Error> for BibleError {
    fn from(error: rusqlite::Error) -> Self {
        BibleError::Sqlite(error)
    }
}

/// One translation, held in memory.
pub struct Bible {
    /// The module's code, its file name in capitals: what settings and plans keep.
    pub code: String,
    /// What a slide's caption calls it, the code people know: "TB". It is `code` unless the
    /// module, or the repository file it came from, says another (`indonesian.sqlite3` is the
    /// Terjemahan Baru).
    pub short: String,
    pub name: String,
    pub language: String,
    books: Vec<BookInfo>,
    verses: Vec<Verse>,
    /// The verses a translation gives as one, "16-17", by their first number: the last number.
    bridges: HashMap<(u8, u16, u16), u16>,
    index: OnceLock<TextIndex>,
}

/// MyBible's marks whose content is no verse text: Strong's numbers, word forms, footnote marks,
/// notes and headings (the format's own document, section "Text formatting", read 2026-12-30).
const UNSAID: [&str; 5] = ["S", "m", "f", "n", "h"];

/// Removes MyBible markup and the stray CSV quoting some modules carry.
fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut dropped = false;
    loop {
        let open = rest.find('<').unwrap_or(rest.len());
        let mut words = &rest[..open];
        // What was taken out stood before a comma: the space in front of it goes too.
        if dropped && words.trim_start().starts_with([',', '.', ';', ':', '!', '?', ')']) {
            out.truncate(out.trim_end().len());
            words = words.trim_start();
        }
        dropped &= words.trim().is_empty();
        out.extend(words.chars().filter(|c| *c != '\u{b6}'));
        rest = &rest[open..];
        if rest.is_empty() {
            break;
        }
        let close = rest.find('>').filter(|_| rest[1..].starts_with(|c: char| c == '/' || c.is_ascii_alphabetic()));
        let Some(close) = close else {
            // A sign on its own, not a tag.
            out.push('<');
            rest = &rest[1..];
            continue;
        };
        let tag = &rest[1..close];
        let name = tag.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("");
        rest = &rest[close + 1..];
        if UNSAID.contains(&name) && !tag.ends_with('/') {
            let end = format!("</{name}>");
            if let Some(at) = rest.find(&end) {
                rest = &rest[at + end.len()..];
                dropped = true;
            }
        } else if matches!(name, "br" | "pb" | "p" | "t") {
            out.push(' ');
        }
    }
    let trimmed = out.trim();
    let unquoted = match trimmed.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) {
        Some(inner) if trimmed.len() >= 2 => inner.replace("\"\"", "\""),
        _ => trimmed.to_string(),
    };
    unquoted.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// MyBible's number for book 1..=66.
pub(crate) fn mybible_number(book: u8) -> u16 {
    MYBIBLE_NUMBERS.get(usize::from(book).wrapping_sub(1)).copied().unwrap_or(0)
}

fn canonical(mybible_number: u16) -> Option<u8> {
    MYBIBLE_NUMBERS.iter().position(|&n| n == mybible_number).map(|at| at as u8 + 1)
}

/// A translation's code, name and language, read without loading its verses.
pub fn describe(path: &Path) -> Result<(String, String, String), BibleError> {
    let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let info = |key: &str| -> String { db.query_row("select value from info where name = ?1", [key], |row| row.get::<_, String>(0)).unwrap_or_default() };
    db.query_row("select count(*) from verses limit 1", [], |row| row.get::<_, i64>(0))?;
    let code = path.file_stem().map(|stem| stem.to_string_lossy().to_uppercase()).unwrap_or_default();
    let name = info("description");
    Ok((code.clone(), if name.is_empty() { code } else { name }, info("language")))
}

/// The code people call an installed module by: the module's own `short_code` row (kept since
/// 0.1.18), else the code of the repository file it came from. Empty when neither says.
pub fn short_code(path: &Path) -> String {
    let own = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .ok()
        .and_then(|db| db.query_row("select value from info where name = 'short_code'", [], |row| row.get::<_, String>(0)).ok())
        .map(|code| code.trim().to_string())
        .unwrap_or_default();
    if !own.is_empty() {
        return own;
    }
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    crate::beblia::known_by_module(&stem).map(|known| known.code.clone()).unwrap_or_default()
}

impl Bible {
    /// Reads a MyBible module. `code` falls back to the file stem in capitals.
    pub fn open(path: &Path) -> Result<Bible, BibleError> {
        let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let info = |key: &str| -> String { db.query_row("select value from info where name = ?1", [key], |row| row.get::<_, String>(0)).unwrap_or_default() };
        let code = path.file_stem().map(|stem| stem.to_string_lossy().to_uppercase()).unwrap_or_default();
        let mut names: Vec<(u8, String, String)> = Vec::new();
        {
            let mut statement = db.prepare("select book_number, short_name, long_name from books order by book_number")?;
            let rows = statement.query_map([], |row| Ok((row.get::<_, f64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))?;
            for row in rows {
                let (number, short, long) = row?;
                if let Some(book) = canonical(number as u16) {
                    names.push((book, long.trim().to_string(), short.trim().to_string()));
                }
            }
        }
        let mut verses: Vec<Verse> = Vec::new();
        {
            let mut statement = db.prepare("select book_number, chapter, verse, text from verses order by book_number, chapter, verse")?;
            let rows = statement.query_map([], |row| Ok((row.get::<_, f64>(0)?, row.get::<_, f64>(1)?, row.get::<_, f64>(2)?, row.get::<_, String>(3)?)))?;
            for row in rows {
                let (number, chapter, verse, text) = row?;
                let Some(book) = canonical(number as u16) else { continue };
                let text = clean(&text);
                if text.is_empty() || chapter < 1.0 || verse < 1.0 {
                    continue;
                }
                verses.push(Verse { book, chapter: chapter as u16, verse: verse as u16, text: text.into_boxed_str() });
            }
        }
        let name = info("description");
        let mut bible = Bible::from_parts(code, if name.is_empty() { None } else { Some(name) }, info("language"), names, verses)?;
        // A module installed since 0.1.18 says its own short code.
        let short = info("short_code");
        if !short.trim().is_empty() {
            bible.short = short.trim().to_string();
        }
        // Only a module Artosia converted has this table.
        if let Ok(mut statement) = db.prepare("select book_number, chapter, verse, last from bridges") {
            let rows = statement.query_map([], |row| Ok((row.get::<_, u16>(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?;
            for row in rows {
                let (number, chapter, verse, last) = row?;
                if let Some(book) = canonical(number) {
                    bible.bridge(book, chapter, verse, last);
                }
            }
        }
        Ok(bible)
    }

    /// Notes that the text of `verse` is that of the verses up to `last` too.
    fn bridge(&mut self, book: u8, chapter: u16, verse: u16, last: u16) {
        self.bridges.insert((book, chapter, verse), last);
        let verses = self.books.iter_mut().find(|info| info.number == book).and_then(|info| info.chapters.get_mut(usize::from(chapter).wrapping_sub(1)));
        if let Some(count) = verses {
            *count = (*count).max(last);
        }
    }

    /// The last verse number a verse's text covers: its own, or 17 for a verse given as "16-17".
    pub fn last_of(&self, verse: &Verse) -> u16 {
        self.bridges.get(&(verse.book, verse.chapter, verse.verse)).copied().unwrap_or(verse.verse)
    }

    /// Builds a translation from verses already in canonical order.
    pub fn from_parts(code: String, name: Option<String>, language: String, names: Vec<(u8, String, String)>, mut verses: Vec<Verse>) -> Result<Bible, BibleError> {
        if verses.is_empty() {
            return Err(BibleError::Empty);
        }
        verses.sort_by_key(|verse| (verse.book, verse.chapter, verse.verse));
        let mut books: Vec<BookInfo> = Vec::new();
        for verse in &verses {
            if books.last().map(|book| book.number) != Some(verse.book) {
                let own = names.iter().find(|entry| entry.0 == verse.book);
                books.push(BookInfo {
                    number: verse.book,
                    name: own.map(|entry| entry.1.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| book_name(verse.book, &language).to_string()),
                    short: own.map(|entry| entry.2.clone()).unwrap_or_default(),
                    chapters: Vec::new(),
                });
            }
            if let Some(book) = books.last_mut() {
                let chapter = usize::from(verse.chapter);
                if book.chapters.len() < chapter {
                    book.chapters.resize(chapter, 0);
                }
                book.chapters[chapter - 1] = book.chapters[chapter - 1].max(verse.verse);
            }
        }
        let name = name.unwrap_or_else(|| code.clone());
        let short = crate::beblia::known_by_module(&code).map(|known| known.code.clone()).filter(|short| !short.is_empty()).unwrap_or_else(|| code.clone());
        Ok(Bible { code, short, name, language, books, verses, bridges: HashMap::new(), index: OnceLock::new() })
    }

    pub fn books(&self) -> &[BookInfo] {
        &self.books
    }

    pub fn book(&self, number: u8) -> Option<&BookInfo> {
        self.books.iter().find(|book| book.number == number)
    }

    pub fn all_verses(&self) -> &[Verse] {
        &self.verses
    }

    fn position(&self, book: u8, chapter: u16, verse: u16) -> usize {
        self.verses.partition_point(|v| (v.book, v.chapter, v.verse) < (book, chapter, verse))
    }

    /// The verses a reference covers, in order. A verse the translation gives together with the
    /// one before it is found there: many Indonesian Bibles print "16-17" as one verse, and a
    /// module holds it under 16 alone.
    pub fn verses(&self, reference: &Reference) -> &[Verse] {
        let place = (reference.book, reference.chapter, reference.verse);
        let mut start = self.position(place.0, place.1, place.2);
        let is_there = self.verses.get(start).is_some_and(|verse| (verse.book, verse.chapter, verse.verse) == place);
        let before = start.checked_sub(1).map(|at| &self.verses[at]);
        if !is_there && before.is_some_and(|verse| (verse.book, verse.chapter) == (place.0, place.1)) {
            start -= 1;
        }
        let end = self.position(reference.book, reference.end_chapter, reference.end_verse.saturating_add(1));
        if start >= end { &[] } else { &self.verses[start..end] }
    }

    /// The reference with the next verse of the same book added; None at the book's end.
    pub fn extended(&self, reference: &Reference) -> Option<Reference> {
        let after = self.position(reference.book, reference.end_chapter, reference.end_verse.saturating_add(1));
        let next = self.verses.get(after).filter(|verse| verse.book == reference.book)?;
        Some(Reference { end_chapter: next.chapter, end_verse: next.verse, ..*reference })
    }

    /// "John 3:16", "John 3:16-18", "John 3", "John 3:16-4:2", using this translation's book names.
    pub fn format(&self, reference: &Reference) -> String {
        let name = self.book(reference.book).map(|book| book.name.as_str()).unwrap_or_else(|| english_name(reference.book));
        let last = self.book(reference.book).and_then(|book| book.chapters.get(usize::from(reference.chapter).wrapping_sub(1)).copied()).unwrap_or(0);
        if reference.end_chapter != reference.chapter {
            format!("{name} {}:{}-{}:{}", reference.chapter, reference.verse, reference.end_chapter, reference.end_verse)
        } else if reference.verse == 1 && reference.end_verse >= last && last > 1 {
            format!("{name} {}", reference.chapter)
        } else if reference.end_verse != reference.verse {
            format!("{name} {}:{}-{}", reference.chapter, reference.verse, reference.end_verse)
        } else {
            format!("{name} {}:{}", reference.chapter, reference.verse)
        }
    }

    /// Scores every book against a typed name with its spaces removed.
    fn match_books(&self, typed: &str) -> Vec<(u8, f32)> {
        let typed_chars = typed.chars().count();
        let ordinal = typed.chars().next().filter(char::is_ascii_digit);
        let mut out: Vec<(u8, f32)> = Vec::new();
        for info in &self.books {
            let at = usize::from(info.number) - 1;
            let own = [normalize(&info.name).replace(' ', ""), normalize(&info.short).replace(' ', "")];
            let aliases = BOOKS[at].1.iter().chain(BOOKS_ID[at]).map(|alias| (*alias).to_string()).chain(own);
            let mut best = 0f32;
            for alias in aliases {
                if alias.is_empty() || ordinal != alias.chars().next().filter(char::is_ascii_digit) {
                    continue;
                }
                let quality = if alias == typed {
                    1.0
                } else if alias.starts_with(typed) {
                    0.9
                } else if edit_distance(typed, &alias, typo_budget(typed_chars)).is_some_and(|_| typed_chars >= 4) {
                    0.6
                } else if typed_chars >= 4 && alias.chars().count() > typed_chars {
                    let head: String = alias.chars().take(typed_chars).collect();
                    if edit_distance(typed, &head, 1).is_some() { 0.5 } else { 0.0 }
                } else {
                    0.0
                };
                best = best.max(quality);
            }
            if best > 0.0 {
                let rank = POPULAR.iter().position(|&book| book == info.number).unwrap_or(POPULAR.len() + at);
                out.push((info.number, best + 0.08 * (1.0 - rank as f32 / 100.0)));
            }
        }
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        out
    }

    /// Reads a reference as it is being typed: "joh 3 16", "1 pet 3:3-7", "ps23", "rom 8,28",
    /// "yohanes pasal 3 ayat 16", "约翰福音3章16节". A list such as "3:16,18" gives a guess for each
    /// of its passages, the first typed first. Returns nothing unless the text is a book name
    /// followed only by numbers and the words said with them.
    pub fn guess(&self, query: &str) -> Vec<Guess> {
        let text = half_width(query).to_lowercase();
        let text = text.trim();
        // A leading 1 to 5 belongs to the book when letters follow it: "1 john", "5. Mose".
        let counted = text.starts_with(|c: char| c.is_ascii_digit());
        let (mut book, mut rest) = (String::new(), text);
        if counted {
            if !text.starts_with(['1', '2', '3', '4', '5']) {
                return Vec::new();
            }
            book.push_str(&text[..1]);
            rest = &text[1..];
            // "1st", "2nd", "3rd": the suffix is not part of the name.
            if let Some(after) = ["st", "nd", "rd"].iter().find_map(|suffix| rest.strip_prefix(suffix)).filter(|after| !after.starts_with(char::is_alphanumeric)) {
                rest = after;
            }
            rest = rest.trim_start_matches(|c: char| !c.is_alphanumeric());
            if !rest.starts_with(char::is_alphabetic) {
                return Vec::new();
            }
        }
        let (name, numbers) = rest.split_at(rest.find(|c: char| c.is_ascii_digit()).unwrap_or(rest.len()));
        let words: Vec<String> = name.split(|c: char| !c.is_alphanumeric() && c != '\'').map(|word| normalize(word).replace(' ', "")).filter(|word| !word.is_empty()).collect();
        for (at, word) in words.iter().enumerate() {
            let ordinal = match word.as_str() {
                "first" | "i" => "1",
                "second" | "ii" => "2",
                "third" | "iii" => "3",
                _ => "",
            };
            if at == 0 && !counted && words.len() > 1 && !ordinal.is_empty() {
                book.push_str(ordinal);
            } else if at == 0 || !COUNTED.contains(&word.as_str()) {
                book.push_str(word);
            }
        }
        // "约翰福音第3章": the sign that counts the chapter is not part of the name.
        if !numbers.is_empty() && book.chars().count() > 1 {
            book.truncate(book.trim_end_matches(['第', '제']).len());
        }
        let Some(numbers) = numbers_of(numbers).filter(|numbers| numbers.len() <= MAX_NUMBERS) else { return Vec::new() };
        if book.is_empty() || book.chars().all(|c| c.is_ascii_digit()) {
            return Vec::new();
        }
        let mut out: Vec<Guess> = Vec::new();
        for (number, score) in self.match_books(&book).into_iter().take(6) {
            let Some(info) = self.book(number) else { continue };
            let found = passages(info, &numbers);
            // Only the book people mean lists all it was asked for; another gives its first.
            let shown = if out.is_empty() { found.len() } else { 1 };
            let only_verse = info.chapters.len() == 1 && numbers.first().is_some_and(|(_, first)| *first != 1);
            out.extend(found.into_iter().take(shown).map(|reference| Guess { reference, score, whole_chapter: numbers.len() <= 1 && !only_verse, book_only: numbers.is_empty() }));
        }
        out
    }

    /// Builds the word index now; call from a worker thread so the first search is instant.
    pub fn warm(&self) {
        self.index();
    }

    fn index(&self) -> &TextIndex {
        self.index.get_or_init(|| TextIndex::build(self.verses.iter().map(|verse| &*verse.text)))
    }

    /// Verses holding the typed words, typos forgiven; an exact phrase comes first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<VerseHit> {
        let tokens = tokens(query);
        if tokens.is_empty() {
            return Vec::new();
        }
        // The phrase stands on whole words, except that the last may still be being typed.
        let phrase = format!(" {}", tokens.join(" "));
        let ended = format!("{phrase} ");
        let mut scored: Vec<(f32, usize, bool, bool)> = self
            .index()
            .query(&tokens)
            .into_iter()
            .take_while(|hit| usize::from(hit.matched) * 2 > tokens.len() || tokens.len() == 1)
            .enumerate()
            // Every verse that holds all the words is read for the phrase: the one typed may stand
            // after hundreds that only share its common words.
            .take_while(|(n, hit)| *n < 400 || (*n < 3000 && tokens.len() > 1 && usize::from(hit.matched) == tokens.len()))
            .map(|(_, hit)| {
                let text = format!(" {} ", normalize(&self.verses[hit.entry as usize].text));
                let whole = usize::from(hit.matched) == tokens.len();
                let together = whole && text.contains(&phrase);
                let bonus = match (together && tokens.len() > 1, text.contains(&ended)) {
                    (true, true) => 3.0,
                    (true, false) => 2.0,
                    _ => 0.0,
                };
                (hit.score + f32::from(hit.matched) * 2.0 + bonus, hit.entry as usize, whole, together)
            })
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        scored.into_iter().take(limit).map(|(_, index, complete, phrase)| VerseHit { index, ranges: highlight_ranges(&self.verses[index].text, &tokens), complete, phrase }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> Bible {
        let verse = |book: u8, chapter: u16, verse: u16, text: &str| Verse { book, chapter, verse, text: text.into() };
        let mut verses = vec![
            verse(1, 1, 1, "Opening line of the first book."),
            verse(1, 1, 2, "Second line of the first book."),
            verse(1, 2, 1, "A new chapter starts here."),
            verse(18, 1, 1, "A patient man lived in the east."),
            verse(18, 1, 2, "He had sons and daughters."),
            verse(19, 23, 1, "The shepherd leads me beside quiet water."),
            verse(19, 23, 2, "He restores what was worn thin."),
            verse(43, 3, 16, "So great a love was shown to the world."),
            verse(43, 3, 17, "Not to judge it but to rescue it."),
            verse(43, 3, 18, "Whoever trusts is not judged."),
            verse(43, 4, 1, "A journey north through the hills."),
            verse(43, 4, 2, "Though the students did the washing."),
            verse(6, 1, 1, "After the leader died a new one rose."),
            verse(6, 1, 2, "Now cross the river with the people."),
            verse(65, 1, 5, "A reminder of what was once known."),
            verse(60, 3, 3, "Let beauty be more than braided hair."),
            verse(62, 4, 8, "Whoever does not love has not known."),
        ];
        for chapter in 1..=22u16 {
            verses.push(verse(19, chapter, 1, "Filler line for an earlier psalm."));
        }
        for v in 1..=15u16 {
            verses.push(verse(43, 3, v, "An earlier line of the third chapter."));
        }
        for v in 1..=4u16 {
            verses.push(verse(65, 1, v, "Opening lines of a short letter."));
        }
        Bible::from_parts("TST".into(), None, "English".into(), Vec::new(), verses).unwrap_or_else(|_| unreachable!())
    }

    fn top(bible: &Bible, query: &str) -> Option<String> {
        bible.guess(query).first().map(|guess| bible.format(&guess.reference))
    }

    #[test]
    fn loose_references_are_read() {
        let bible = tiny();
        assert_eq!(top(&bible, "john 3:16").as_deref(), Some("John 3:16"));
        assert_eq!(top(&bible, "joh 3,16-18").as_deref(), Some("John 3:16-18"));
        assert_eq!(top(&bible, "jn3 16").as_deref(), Some("John 3:16"));
        assert_eq!(top(&bible, "1 pet 3 3").as_deref(), Some("1 Peter 3:3"));
        assert_eq!(top(&bible, "1pet3:3").as_deref(), Some("1 Peter 3:3"));
        assert_eq!(top(&bible, "first john 4 8").as_deref(), Some("1 John 4:8"));
        assert_eq!(top(&bible, "1st john 4:8").as_deref(), Some("1 John 4:8"));
        assert_eq!(top(&bible, "ps 23").as_deref(), Some("Psalms 23"));
        assert_eq!(top(&bible, "john 3:16-4:2").as_deref(), Some("John 3:16-4:2"));
    }

    #[test]
    fn a_short_prefix_prefers_the_book_people_mean() {
        let bible = tiny();
        assert_eq!(top(&bible, "jo 3 16").as_deref(), Some("John 3:16"));
        assert_eq!(top(&bible, "jos").as_deref(), Some("Joshua 1"));
        assert_eq!(top(&bible, "job").as_deref(), Some("Job 1"));
    }

    #[test]
    fn typos_in_book_names_are_forgiven() {
        let bible = tiny();
        assert_eq!(top(&bible, "jhon 3 16").as_deref(), Some("John 3:16"));
        assert_eq!(top(&bible, "pslams 23 1").as_deref(), Some("Psalms 23:1"));
    }

    #[test]
    fn one_chapter_books_take_a_bare_verse() {
        let bible = tiny();
        assert_eq!(top(&bible, "jude 5").as_deref(), Some("Jude 1:5"));
    }

    #[test]
    fn words_after_numbers_are_not_a_reference() {
        let bible = tiny();
        assert!(bible.guess("john 3 love").is_empty());
        assert!(bible.guess("316").is_empty());
        assert!(bible.guess("quiet water").is_empty());
    }

    #[test]
    fn verses_that_do_not_exist_are_dropped() {
        let bible = tiny();
        assert!(bible.guess("john 99").is_empty());
        assert!(bible.guess("john 3 99").is_empty());
        // An end past the chapter is pulled back to its last verse.
        assert_eq!(top(&bible, "john 3 16-99").as_deref(), Some("John 3:16-18"));
    }

    fn all(bible: &Bible, query: &str) -> Vec<String> {
        bible.guess(query).iter().map(|guess| bible.format(&guess.reference)).collect()
    }

    #[test]
    fn a_list_gives_each_passage_and_never_the_verses_between() {
        let bible = tiny();
        assert_eq!(all(&bible, "john 3:16,18"), ["John 3:16", "John 3:18"]);
        assert_eq!(all(&bible, "john 3:16-17; 4:1 and 2"), ["John 3:16-17", "John 4:1", "John 4:2"]);
        assert_eq!(all(&bible, "john 3,16"), ["John 3:16"], "after the chapter a comma is a colon");
        // Two chapters, and the verse for a dash typed for a colon.
        assert_eq!(all(&bible, "john 3-4")[0], "John 3:1-4:2");
        assert_eq!(all(&bible, "john 3-16"), ["John 3:16"]);
        assert_eq!(all(&bible, "jude 1-3"), ["Jude 1:1-3"]);
    }

    #[test]
    fn chapter_and_verse_words_and_full_width_digits_are_read() {
        let verse = |book: u8, chapter: u16, verse: u16| Verse { book, chapter, verse, text: "Made up words.".into() };
        let mut verses: Vec<Verse> = (1..=18).map(|v| verse(43, 3, v)).collect();
        verses.extend((1..=9).map(|v| verse(5, 6, v)));
        verses.extend((1..=9).map(|v| verse(47, 1, v)));
        let bible = |names: Vec<(u8, &str, &str)>| {
            let names = names.into_iter().map(|(book, name, short)| (book, name.to_string(), short.to_string())).collect();
            Bible::from_parts("TST".into(), None, String::new(), names, verses.clone()).unwrap_or_else(|_| unreachable!())
        };
        let chinese = bible(vec![(43, "约翰福音", "约")]);
        for typed in ["约翰福音 3:16", "约翰福音3章16节", "约翰福音第3章第16节", "约3：16", "约 ３:１６"] {
            assert_eq!(all(&chinese, typed), ["约翰福音 3:16"], "{typed}");
        }
        assert_eq!(all(&chinese, "约翰福音3章16至18节"), ["约翰福音 3:16-18"]);
        let korean = bible(vec![(43, "요한복음", "요")]);
        assert_eq!(all(&korean, "요한복음 3장 16절"), ["요한복음 3:16"]);
        let japanese = bible(vec![(43, "ヨハネによる福音書", "ヨハ")]);
        assert_eq!(all(&japanese, "ヨハネ３章１６〜１８節"), ["ヨハネによる福音書 3:16-18"]);
        let german = bible(vec![(5, "5. Mose", "5Mo")]);
        assert_eq!(all(&german, "5. Mose 6:4"), ["5. Mose 6:4"]);
        assert_eq!(top(&german, "yohanes pasal 3 ayat 16 sampai 18").as_deref(), Some("John 3:16-18"));
        assert_eq!(top(&german, "john chapter 3 verse 16b").as_deref(), Some("John 3:16"));
        assert_eq!(top(&german, "II Kor 1:4").as_deref(), Some("2 Corinthians 1:4"));
        // A word that is no part of a reference still makes it a search.
        assert!(german.guess("john 3 sons").is_empty() && german.guess("john 3章love").is_empty());
    }

    #[test]
    fn a_verse_given_with_the_one_before_it_is_found_there() {
        let verse = |verse: u16| Verse { book: 43, chapter: 3, verse, text: format!("Words {verse}.").into() };
        let mut bible = Bible::from_parts("TST".into(), None, String::new(), Vec::new(), [1, 15, 16, 18].map(verse).to_vec()).unwrap_or_else(|_| unreachable!());
        let found = |bible: &Bible, typed: &str| bible.guess(typed).first().map(|guess| bible.verses(&guess.reference).iter().map(|v| v.verse).collect::<Vec<_>>()).unwrap_or_default();
        assert_eq!((found(&bible, "john 3:17"), found(&bible, "john 3:17-18"), found(&bible, "john 3:18")), (vec![16], vec![16, 18], vec![18]));
        // When the module says so, the last verse of a chapter may be the second of a pair.
        assert!(bible.guess("john 3:19").is_empty());
        bible.bridge(43, 3, 18, 19);
        assert_eq!(found(&bible, "john 3:19"), [18]);
        let deck = crate::deck::passage_deck(&bible, &Reference::single(43, 3, 19), None, 1);
        assert_eq!((deck.slides[0].caption.as_str(), deck.slides[0].short.as_str()), ("John 3:18-19 TST", "18-19"));
    }

    #[test]
    fn a_phrase_stands_on_whole_words() {
        let verse = |verse: u16, text: &str| Verse { book: 43, chapter: 3, verse, text: text.into() };
        let bible = Bible::from_parts("TST".into(), None, String::new(), Vec::new(), vec![verse(1, "Then it is in the house."), verse(2, "Fear not, it is I.")]).unwrap_or_else(|_| unreachable!());
        let hits = bible.search("it is i", 5);
        assert_eq!((bible.all_verses()[hits[0].index].verse, hits.len()), (2, 2));
        assert!(hits[1].phrase, "the last word may still be being typed");
    }

    #[test]
    fn a_reference_returns_its_verses() {
        let bible = tiny();
        let guess = &bible.guess("john 3:16-4:1")[0];
        let texts: Vec<u16> = bible.verses(&guess.reference).iter().map(|v| v.verse).collect();
        assert_eq!(texts, [16, 17, 18, 1]);
    }

    #[test]
    fn text_search_forgives_typos_and_prefers_phrases() {
        let bible = tiny();
        let hits = bible.search("quiet watr", 5);
        let first = &bible.all_verses()[hits[0].index];
        assert_eq!((first.book, first.chapter, first.verse), (19, 23, 1));
        let hits = bible.search("first book", 5);
        assert_eq!(hits.len(), 2);
    }

    /// A Bible that holds only the passages the Indonesian typing tests ask for.
    fn five_passages() -> Bible {
        let verse = |book: u8, chapter: u16, verse: u16| Verse { book, chapter, verse, text: "Made up words.".into() };
        let mut verses = vec![verse(1, 1, 1), verse(1, 1, 2), verse(43, 3, 16), verse(66, 21, 1), verse(66, 21, 2), verse(66, 21, 3)];
        verses.extend((1..=8).map(|v| verse(46, 13, v)));
        verses.extend((1..=6).map(|v| verse(19, 23, v)));
        Bible::from_parts("TST".into(), None, "Indonesian".into(), Vec::new(), verses).unwrap_or_else(|_| unreachable!())
    }

    #[test]
    fn indonesian_book_names_are_read() {
        let bible = five_passages();
        assert_eq!(top(&bible, "Yoh 3:16").as_deref(), Some("Yohanes 3:16"));
        assert_eq!(top(&bible, "Mazmur 23").as_deref(), Some("Mazmur 23"));
        assert_eq!(top(&bible, "1 Kor 13 4-7").as_deref(), Some("1 Korintus 13:4-7"));
        assert_eq!(top(&bible, "Kej 1 1").as_deref(), Some("Kejadian 1:1"));
        assert_eq!(top(&bible, "Wahyu 21").as_deref(), Some("Wahyu 21"));
        assert_eq!(top(&bible, "yohanes 3 16").as_deref(), Some("Yohanes 3:16"));
        assert_eq!(top(&bible, "Mzm 23 1").as_deref(), Some("Mazmur 23:1"));
        assert_eq!(top(&bible, "Why 21 1-2").as_deref(), Some("Wahyu 21:1-2"));
        assert_eq!(top(&bible, "1kor13:4").as_deref(), Some("1 Korintus 13:4"));
        // The English names still find their books in an Indonesian Bible.
        assert_eq!(top(&bible, "John 3:16").as_deref(), Some("Yohanes 3:16"));
    }

    /// The printed Indonesian names are the typed ones with their spaces and hyphens back, so
    /// the two lists cannot drift apart; a Bible in another language keeps the English names.
    #[test]
    fn a_bible_without_book_names_names_them_in_its_language() {
        for (at, name) in NAMES_ID.iter().enumerate() {
            let typed: String = name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
            assert_eq!(typed, BOOKS_ID[at][0], "book {}", at + 1);
        }
        assert_eq!((book_name(19, "Indonesian"), book_name(19, "id"), book_name(19, "ind")), ("Mazmur", "Mazmur", "Mazmur"));
        assert_eq!((book_name(19, "English"), book_name(19, ""), book_name(19, "Basque")), ("Psalms", "Psalms", "Psalms"));
        assert_eq!(book_name(0, "Indonesian"), "");
    }

    #[test]
    fn every_indonesian_book_has_its_own_name_as_first_alias() {
        let mut seen = std::collections::HashSet::new();
        for names in BOOKS_ID {
            assert!(seen.insert(names[0]), "{} appears twice", names[0]);
        }
        assert_eq!(seen.len(), 66);
    }

    #[test]
    fn markup_and_csv_quotes_are_removed() {
        assert_eq!(clean("\"And he said, \"\"Go\"\"; so they went.\""), "And he said, \"Go\"; so they went.");
        assert_eq!(clean("In <i>the</i> beginning<pb/>  God"), "In the beginning God");
        // What stands inside a number, a note or a heading is not the verse's, and a line break parts two words.
        assert_eq!(clean("<h>A heading</h>Made up<S>7225</S> words<S>430</S> <m>N-NSM</m>, here<f>[1]</f>.<br/>More<n>a note</n>"), "Made up words, here. More");
        assert_eq!(clean("Less < more"), "Less < more");
    }
}

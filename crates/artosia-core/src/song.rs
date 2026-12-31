//! Songs: lyrics kept as plain text with section markers, split into sections and slides.
//!
//! The marker text is what a volunteer edits. A line holding only `[1]`, `[chorus]`,
//! `[bridge 2]`, `Verse 1` or `Chorus:` starts a section; this is the EasiSlides convention,
//! widened to the headings lyric websites use. Inside a marked section a blank line starts
//! a new slide; with no markers at all a blank line starts a verse.

use serde::{Deserialize, Serialize};

use crate::text::half_width;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SectionKind {
    Verse,
    PreChorus,
    Chorus,
    Bridge,
    Intro,
    Ending,
    Other,
}

/// One section tag: a kind and its number (Verse 2, Chorus 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Tag {
    pub kind: SectionKind,
    pub number: u8,
}

impl Tag {
    pub const fn new(kind: SectionKind, number: u8) -> Tag {
        Tag { kind, number }
    }

    /// The label a volunteer reads: "Verse 2", "Chorus", "Chorus 2".
    pub fn label(&self) -> String {
        let name = match self.kind {
            SectionKind::Verse => "Verse",
            SectionKind::PreChorus => "Pre-chorus",
            SectionKind::Chorus => "Chorus",
            SectionKind::Bridge => "Bridge",
            SectionKind::Intro => "Intro",
            SectionKind::Ending => "Ending",
            SectionKind::Other => "Part",
        };
        let numbered = self.kind == SectionKind::Verse || self.number > 1;
        if numbered { format!("{name} {}", self.number) } else { name.to_string() }
    }

    /// The chip text for arrangement strips: "V2", "C", "B".
    pub fn short(&self) -> String {
        let letter = match self.kind {
            SectionKind::Verse => "V",
            SectionKind::PreChorus => "P",
            SectionKind::Chorus => "C",
            SectionKind::Bridge => "B",
            SectionKind::Intro => "I",
            SectionKind::Ending => "E",
            SectionKind::Other => "X",
        };
        let numbered = self.kind == SectionKind::Verse || self.number > 1;
        if numbered { format!("{letter}{}", self.number) } else { letter.to_string() }
    }

    /// One word of the typed play order: the window's word with its number attached ("Bait1",
    /// "Reff"), when the reader knows the word, else the short code ("V1", "C").
    pub fn order_word(&self) -> String {
        let local = MARKER_WORDS.with(|words| {
            let words = words.borrow();
            let word = words.as_ref()?.get(self.kind as usize)?.trim().to_string();
            if word.is_empty() || word.contains(char::is_whitespace) {
                return None;
            }
            let numbered = matches!(self.kind, SectionKind::Verse | SectionKind::Other) || self.number > 1;
            // One word of the order has no space in it, whatever the pattern puts there.
            let text = if numbered { numbered_name(&word, self.number).split_whitespace().collect() } else { word };
            (parse_tag(&text) == Some(*self)).then_some(text)
        });
        local.unwrap_or_else(|| self.short())
    }

    /// The marker line written back into lyrics text: in the words of the window's language
    /// when it gave some and they read back as this very section, else in the plain form.
    pub fn marker(&self) -> String {
        let local = MARKER_WORDS.with(|words| {
            let words = words.borrow();
            let word = words.as_ref()?.get(self.kind as usize)?.trim().to_string();
            if word.is_empty() {
                return None;
            }
            let numbered = matches!(self.kind, SectionKind::Verse | SectionKind::Other) || self.number > 1;
            let text = if numbered { numbered_name(&word, self.number) } else { word };
            (parse_tag(&text) == Some(*self)).then(|| format!("[{text}]"))
        });
        if let Some(local) = local {
            return local;
        }
        match self.kind {
            SectionKind::Verse => format!("[{}]", self.number),
            SectionKind::PreChorus if self.number > 1 => format!("[prechorus {}]", self.number),
            SectionKind::PreChorus => "[prechorus]".to_string(),
            SectionKind::Chorus if self.number > 1 => format!("[chorus {}]", self.number),
            SectionKind::Chorus => "[chorus]".to_string(),
            SectionKind::Bridge if self.number > 1 => format!("[bridge {}]", self.number),
            SectionKind::Bridge => "[bridge]".to_string(),
            SectionKind::Intro if self.number > 1 => format!("[intro {}]", self.number),
            SectionKind::Intro => "[intro]".to_string(),
            SectionKind::Ending if self.number > 1 => format!("[ending {}]", self.number),
            SectionKind::Ending => "[ending]".to_string(),
            SectionKind::Other => format!("[part {}]", self.number),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub tag: Tag,
    pub lines: Vec<String>,
    /// Indexes into `lines` where the writer started a new slide.
    pub breaks: Vec<usize>,
}

impl Section {
    /// The section's words as a part card edits them: one line each, an empty line where a
    /// slide starts.
    pub fn body(&self) -> String {
        let mut out = String::new();
        for (at, line) in self.lines.iter().enumerate() {
            if at > 0 {
                out.push('\n');
                if self.breaks.contains(&at) {
                    out.push('\n');
                }
            }
            out.push_str(line);
        }
        out
    }

    /// A section from a part card's words, read as `body` writes them: an empty line starts a
    /// slide, and empty lines at the start or end start nothing.
    pub fn from_body(tag: Tag, body: &str) -> Section {
        let mut section = Section { tag, lines: Vec::new(), breaks: Vec::new() };
        let mut gap = false;
        for line in body.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                gap = true;
                continue;
            }
            if gap && !section.lines.is_empty() && section.breaks.last() != Some(&section.lines.len()) {
                section.breaks.push(section.lines.len());
            }
            gap = false;
            section.lines.push(trimmed.to_string());
        }
        section
    }

    /// The section's lines as the writer grouped them into slides.
    pub fn groups(&self) -> Vec<&[String]> {
        let mut out = Vec::with_capacity(self.breaks.len() + 1);
        let mut from = 0;
        for &at in &self.breaks {
            if at > from && at < self.lines.len() {
                out.push(&self.lines[from..at]);
                from = at;
            }
        }
        out.push(&self.lines[from..]);
        out
    }

    /// The slides of this section: the writer's groups, each split evenly when longer than
    /// `max_lines`.
    pub fn slides(&self, max_lines: usize) -> Vec<Vec<String>> {
        self.groups().into_iter().flat_map(|group| split_lines(group, max_lines)).collect()
    }
}

/// One further language of a song.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Translation {
    /// A BCP 47 tag; empty when unknown. A transliteration carries the script it is written in
    /// (`ja-Latn`) and is kept apart from every language's words.
    pub lang: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Song {
    pub id: i64,
    pub title: String,
    pub alt_title: String,
    pub author: String,
    pub copyright: String,
    pub ccli: String,
    pub key: String,
    pub number: u32,
    /// Lyrics with section markers, in the song's first language.
    pub lyrics: String,
    /// The first language's code, a BCP 47 tag such as `id` or `zh-Hans`; empty when unknown.
    #[serde(default)]
    pub lang: String,
    /// Further languages, each the same sections with the same markers. They hold only what
    /// was typed, pasted or imported: nothing here is ever generated.
    #[serde(default)]
    pub translations: Vec<Translation>,
    /// Play order as short tags separated by spaces or commas ("V1 C V2 C B C"); empty plays
    /// the sections as written.
    pub order: String,
    /// The id the song has in the library it was imported from, such as an OpenLyrics file
    /// name; empty for songs written here. A later import with the same id updates the song.
    #[serde(default)]
    pub source: String,
    /// The song was changed in Artosia after it was imported, so a later import leaves it alone.
    #[serde(default)]
    pub edited: bool,
}

thread_local! {
    /// What the window's language calls each kind of section, in the order of `SectionKind`.
    static MARKER_WORDS: std::cell::RefCell<Option<[String; 7]>> = const { std::cell::RefCell::new(None) };
}

thread_local! {
    /// How the window's language joins a part's name to its number: `{name} {number}` where
    /// none is given, `{number}{name}` where the number is said first.
    static MARKER_PATTERN: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Sets the pattern a numbered marker is written with on this thread; None is the name, a
/// space and the number.
pub fn set_marker_pattern(pattern: Option<String>) {
    MARKER_PATTERN.with(|slot| *slot.borrow_mut() = pattern.filter(|pattern| pattern.contains("{name}") && pattern.contains("{number}")));
}

fn numbered_name(word: &str, number: u8) -> String {
    MARKER_PATTERN.with(|slot| match slot.borrow().as_deref() {
        Some(pattern) => pattern.replace("{name}", word).replace("{number}", &number.to_string()),
        None => format!("{word} {number}"),
    })
}

/// Sets the words markers are written with on this thread, one for each `SectionKind` in its
/// order: a volunteer who presses the button that reads Reff sees `[Reff]` appear, not
/// `[chorus]`. None writes the plain form (`[1]`, `[chorus]`). Either form is read back, in
/// any language, so a library never depends on the language it was written under.
pub fn set_marker_words(words: Option<[String; 7]>) {
    MARKER_WORDS.with(|slot| *slot.borrow_mut() = words);
}

/// The words each language of the window uses for the kinds of section, learned once at start
/// so that a marker written under one language reads under every other.
static LEARNED: std::sync::RwLock<Vec<(String, SectionKind)>> = std::sync::RwLock::new(Vec::new());

const KINDS: [SectionKind; 7] = [SectionKind::Verse, SectionKind::PreChorus, SectionKind::Chorus, SectionKind::Bridge, SectionKind::Intro, SectionKind::Ending, SectionKind::Other];

/// A section's name as the reader compares it: lower case with no space, hyphen or full stop,
/// so "Pre-coro", "pre coro" and "Precoro" are one word.
fn plain(word: &str) -> String {
    word.to_lowercase().chars().filter(|c| !c.is_whitespace() && *c != '-' && *c != '.').collect()
}

/// Teaches the reader one language's seven words, in the order of `SectionKind`. A word that
/// already means a kind keeps its first meaning.
pub fn learn_marker_words(words: &[String; 7]) {
    let mut learned = LEARNED.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    for (word, kind) in words.iter().zip(KINDS) {
        let word = plain(word);
        if !word.is_empty() && built_in_kind(&word).is_none() && !learned.iter().any(|(known, _)| *known == word) {
            learned.push((word, kind));
        }
    }
}

fn learned_kind(word: &str) -> Option<SectionKind> {
    LEARNED.read().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().find(|(known, _)| known == word).map(|(_, kind)| *kind)
}

fn kind_from_word(word: &str) -> Option<SectionKind> {
    built_in_kind(word).or_else(|| learned_kind(word))
}

/// The kinds under the names every version reads: a song marked in a word an earlier version of Artosia
/// used, such as the katakana ones, still finds its parts after the word changes.
fn built_in_kind(word: &str) -> Option<SectionKind> {
    Some(match word {
        "verse" | "v" | "vers" | "stanza" | "bait" | "ayat" => SectionKind::Verse,
        "chorus" | "c" | "refrain" | "refrein" | "reffrain" | "ref" | "refr" | "reff" | "kor" | "koor" | "chor"
        // As they are mistyped on the web.
        | "reef" | "reefrain" | "reefrein" | "reffren" | "refren" | "rff" | "chours" | "chrous" | "corus" => SectionKind::Chorus,
        "prechorus" | "pre" | "p" | "prareff" | "pra" | "プレサビ" | "프리코러스" | "預副歌" => SectionKind::PreChorus,
        "bridge" | "b" | "jembatan" => SectionKind::Bridge,
        "intro" | "i" | "イントロ" | "pembuka" => SectionKind::Intro,
        "ending" | "end" | "outro" | "tag" | "coda" | "アウトロ" | "penutup" | "akhir" | "e" => SectionKind::Ending,
        "part" | "x" | "o" | "other" | "パート" | "파트" | "bagian" | "interlude" | "instrumental" | "solo" | "vamp" | "hook" => SectionKind::Other,
        _ => return None,
    })
}

/// The number a Chinese or Japanese numeral of one character says.
fn numeral(c: char) -> Option<char> {
    "一二三四五六七八九".chars().zip('1'..='9').find(|(have, _)| *have == c).map(|(_, digit)| digit)
}

/// Reads a tag from marker text such as "1", "chorus 2", "Verse 3", "pre-chorus".
pub fn parse_tag(text: &str) -> Option<Tag> {
    let mut cleaned: String = half_width(text)
        .trim()
        .trim_end_matches(':')
        .chars()
        .filter(|c| *c != '-' && *c != '.')
        .collect::<String>()
        .to_lowercase();
    // "主歌一" is "主歌1".
    if let Some(digit) = cleaned.chars().last().and_then(numeral) {
        cleaned.pop();
        cleaned.push(digit);
    }
    let parts: Vec<&str> = cleaned.split_whitespace().collect();
    let (last, before) = parts.split_last()?;
    if let Ok(number) = last.parse::<u8>()
        && before.is_empty()
    {
        return Some(Tag::new(SectionKind::Verse, number.max(1)));
    }
    // A name may be several words ("pre chorus"); a number after it is its own last word.
    let second = (!before.is_empty() && last.parse::<u8>().is_ok()).then_some(*last);
    let name: String = if second.is_some() { before.concat() } else { parts.concat() };
    // "chorus2" and "v1" carry their number without a space.
    let split = name.find(|c: char| c.is_ascii_digit()).unwrap_or(name.len());
    let (word, digits) = name.split_at(split);
    if word.is_empty() {
        // A language that says the number first writes "1절"; only a learned word may follow a
        // number, so a singer's note such as "2x" stays a lyric.
        let after = name.trim_start_matches(|c: char| c.is_ascii_digit());
        let number = name[..name.len() - after.len()].parse::<u8>().ok()?;
        return (second.is_none()).then(|| learned_kind(after)).flatten().map(|kind| Tag::new(kind, number.max(1)));
    }
    let kind = kind_from_word(word)?;
    let number = match (digits.is_empty(), second) {
        (false, None) => digits.parse::<u8>().ok()?,
        (true, Some(n)) => n.parse::<u8>().ok()?,
        (true, None) => 1,
        (false, Some(_)) => return None,
    };
    Some(Tag::new(kind, number.max(1)))
}

/// How many times a note such as `x2`, `(2x)`, `[repeat x3]` or `(2 kali)` says to sing.
/// `bracketed` lets the word alone, `(repeat)`, mean twice.
fn times_of(note: &str, bracketed: bool) -> Option<u8> {
    let note = half_width(note).to_lowercase().replace('\u{d7}', "x").replace("kali", "x");
    let mut note: &str = note.trim().trim_end_matches([':', '.']).trim();
    let whole = note;
    for word in ["diulangi", "diulang", "ulangi", "ulang", "repeat"] {
        note = note.strip_prefix(word).or_else(|| note.strip_suffix(word)).unwrap_or(note).trim();
    }
    if note.is_empty() {
        return (bracketed && !whole.is_empty()).then_some(2);
    }
    let digits = note.strip_prefix('x').or_else(|| note.strip_suffix('x'))?.trim();
    digits.parse::<u8>().ok().filter(|times| digits.len() == 1 && *times >= 2)
}

/// A line without the repeat note at its end, and how many times the note says. Nothing is left
/// of a line that is only a note.
fn split_repeat(line: &str) -> (&str, Option<u8>) {
    let line = line.trim();
    // "amen (2x)." ends the sentence after the note.
    let line = line.strip_suffix('.').filter(|rest| rest.ends_with(')')).unwrap_or(line);
    if let Some(times) = times_of(line, false) {
        return ("", Some(times));
    }
    let bracketed = line.strip_suffix([')', ']', '\u{ff09}', '\u{ff3d}', '】']).and_then(|rest| rest.rfind(['(', '[', '\u{ff08}', '\u{ff3b}', '【']).map(|at| (at, rest)));
    if let Some((at, rest)) = bracketed {
        let inner = rest[at..].trim_start_matches(['(', '[', '\u{ff08}', '\u{ff3b}', '【']);
        if let Some(times) = times_of(inner, true) {
            return (line[..at].trim_end(), Some(times));
        }
    }
    let Some((before, last)) = line.rsplit_once(char::is_whitespace) else { return (line, None) };
    // "words 5 X" has its number apart.
    if last.eq_ignore_ascii_case("x")
        && let Some((words, number)) = before.trim_end().rsplit_once(char::is_whitespace)
        && let Some(times) = times_of(&format!("{number}x"), false)
    {
        return (words.trim_end(), Some(times));
    }
    match times_of(last, false) {
        Some(times) => (before.trim_end(), Some(times)),
        None => (line, None),
    }
}

/// A line that is only a section heading, bracketed or as lyric sites write it.
pub fn heading(line: &str) -> Option<Tag> {
    read_heading(line).map(|(tag, _)| tag)
}

/// A heading and how many times it says its part is sung: `[Chorus x2]`, `Reff (2x)`.
fn read_heading(line: &str) -> Option<(Tag, u8)> {
    let line = half_width(line);
    let (line, times) = split_repeat(line.trim().trim_end_matches(':'));
    let line = line.trim_end_matches(':').trim_end();
    if let Some(inner) = inside(line, '[', ']') {
        let (name, within) = split_repeat(inner);
        // "Verse 1: a singer" and "Verse 1 (men)" name the part before the note.
        let short = name.split([':', '(']).next().unwrap_or(name).split(" - ").next().unwrap_or(name);
        return parse_tag(name).or_else(|| parse_tag(short)).map(|tag| (tag, times.or(within).unwrap_or(1)));
    }
    if let Some(inner) = inside(line, '(', ')') {
        let (name, within) = split_repeat(inner);
        // A bare number is a note to the singer and one letter is a sign such as a copyright's.
        let named = name.chars().filter(|c| c.is_alphabetic()).count() > 1 || (name.chars().count() > 1 && name.starts_with(|c: char| c.is_alphabetic()));
        return parse_tag(name).filter(|_| named).map(|tag| (tag, times.or(within).unwrap_or(1)));
    }
    bare_heading(line).map(|tag| (tag, times.unwrap_or(1)))
}

/// What one pair of brackets round a whole line holds.
fn inside(line: &str, open: char, close: char) -> Option<&str> {
    line.strip_prefix(open).and_then(|rest| rest.strip_suffix(close)).filter(|inner| !inner.contains([open, close]))
}

/// A line in square brackets that names no part, such as `[All]` or `[G] [D]`: a note to the
/// players, never words to sing.
fn is_aside(line: &str) -> bool {
    let line = half_width(line);
    inside(line.trim(), '[', ']').is_some() || (line.trim().starts_with('[') && is_chord_line(&line))
}

/// A line nobody sings: a repeat note or an aside.
pub(crate) fn is_note(line: &str) -> bool {
    matches!(split_repeat(line), ("", Some(_))) || (heading(line).is_none() && is_aside(line))
}

fn bare_heading(line: &str) -> Option<Tag> {
    // A bare heading must name its kind in full, so a lyric line such as "I" or "End" stays a lyric.
    let lower = line.to_lowercase();
    let word = lower.split(|c: char| c.is_whitespace() || c.is_ascii_digit()).next().unwrap_or("");
    let full = matches!(
        word,
        "verse" | "chorus" | "refrain" | "bridge" | "intro" | "outro" | "ending" | "pre-chorus" | "prechorus" | "tag" | "reff" | "bait" | "koor" | "jembatan" | "pembuka" | "penutup"
    );
    // A learned name counts as a bare heading too, when it is more than one letter.
    let learned = || {
        let name = plain(lower.trim_end_matches(|c: char| c.is_ascii_digit() || c.is_whitespace() || numeral(c).is_some()));
        // With its number said first, "2절", one letter is a name too.
        let counted = lower.trim_start_matches(|c: char| c.is_ascii_digit());
        (name.chars().count() > 1 && learned_kind(&name).is_some()) || (counted != lower && learned_kind(&plain(counted)).is_some())
    };
    if line.chars().count() <= 16 && (full || learned()) { parse_tag(line) } else { None }
}

/// Lines as one run of lower-case words, so two singings of a part compare equal whatever their
/// case, punctuation and spacing.
pub(crate) fn words_key(lines: &[String]) -> String {
    let mut words: Vec<String> = Vec::new();
    for line in lines {
        words.extend(line.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_lowercase));
    }
    words.join(" ")
}

/// A section as its mark names it, before parts that share a mark are told apart.
struct Raw {
    section: Section,
    /// It stands under a mark; one without is counted as a verse.
    marked: bool,
    /// How many times its mark says it is sung, and how many times with the note under it.
    said: u8,
    times: u8,
}

impl Raw {
    fn new(tag: Tag, marked: bool, said: u8) -> Raw {
        Raw { section: Section { tag, lines: Vec::new(), breaks: Vec::new() }, marked, said, times: said }
    }

    fn mark(&self) -> (bool, Tag) {
        (self.marked, self.section.tag)
    }
}

fn read_raw(lyrics: &str) -> Vec<Raw> {
    let marked = lyrics.lines().any(|line| heading(line).is_some());
    let mut raws: Vec<Raw> = Vec::new();
    let mut verse = 0u8;
    let mut open = false;
    for line in lyrics.lines() {
        if let Some((tag, times)) = read_heading(line) {
            raws.push(Raw::new(tag, true, times));
            open = true;
            continue;
        }
        let (words, repeat) = split_repeat(line);
        if let (true, Some(times)) = (words.is_empty(), repeat) {
            // Under a part of one slide the note means the part; under one of several it could
            // mean any of them and is only left out.
            if let Some(raw) = raws.last_mut().filter(|raw| raw.section.breaks.iter().all(|at| *at >= raw.section.lines.len())) {
                raw.times = raw.said.max(times);
                if raw.section.lines.is_empty() {
                    raw.said = raw.times;
                }
            }
            continue;
        }
        if words.is_empty() {
            if !marked {
                open = false;
            } else if let Some(section) = raws.last_mut().map(|raw| &mut raw.section).filter(|section| open && !section.lines.is_empty()) {
                // A blank line inside a marked section is where the next slide starts.
                if section.breaks.last() != Some(&section.lines.len()) {
                    section.breaks.push(section.lines.len());
                }
            }
            continue;
        }
        if is_aside(line) {
            continue;
        }
        if !open {
            verse = verse.saturating_add(1);
            raws.push(Raw::new(Tag::new(SectionKind::Verse, verse), false, 1));
            open = true;
        }
        if let Some(raw) = raws.last_mut() {
            raw.section.lines.push(words.to_string());
            raw.times = raw.said;
        }
    }
    for Raw { section, .. } in &mut raws {
        // A break after the last line starts nothing.
        let count = section.lines.len();
        section.breaks.retain(|at| *at < count);
    }
    raws
}

/// Splits marker text into sections. Blank lines inside a marked section are dropped.
pub fn parse_lyrics(lyrics: &str) -> Vec<Section> {
    parse_texts(&[lyrics]).pop().unwrap_or_default()
}

/// The sections of each language of a song, the first language first, where one tag is one part:
/// two parts under one mark with different words, such as two bridges, get a number each, the
/// same number in every language. A part sung again word for word keeps its tag. Lyric sites end
/// a song with a last chorus that is worded differently, and found by its mark alone it would
/// show the first chorus again.
pub fn parse_texts(texts: &[&str]) -> Vec<Vec<Section>> {
    let read: Vec<Vec<Raw>> = texts.iter().map(|text| read_raw(text)).collect();
    // A mark with no words under it asks for the part again, so it takes no part in the numbering.
    let parts: Vec<Vec<&Raw>> = read.iter().map(|raws| raws.iter().filter(|raw| !raw.section.lines.is_empty()).collect()).collect();
    let mut used: std::collections::HashSet<Tag> = parts.iter().flatten().map(|raw| raw.section.tag).collect();
    let mut free = |kind: SectionKind| {
        let tag = (1..=u8::MAX).map(|number| Tag::new(kind, number)).find(|tag| !used.contains(tag)).unwrap_or(Tag::new(kind, u8::MAX));
        used.insert(tag);
        tag
    };
    // Which of the parts under this one's mark it is, and how many there are.
    let place = |raws: &[&Raw], at: usize| {
        let same = |raw: &&&Raw| raw.mark() == raws[at].mark();
        (raws[..at].iter().filter(same).count(), raws.iter().filter(same).count())
    };
    let nth = |raws: &[&Raw], mark: (bool, Tag), n: usize| raws.iter().enumerate().filter(|(_, raw)| raw.mark() == mark).nth(n).map(|(at, _)| at);
    let key = |raw: &Raw| words_key(&raw.section.lines);
    // A verse counted because it has no mark gives way to one that is marked with its number.
    let own = |raws: &[&Raw], at: usize| raws[at].marked || !raws.iter().any(|raw| raw.marked && raw.section.tag == raws[at].section.tag);
    let mut tags: Vec<Vec<Tag>> = Vec::with_capacity(parts.len());
    for (language, raws) in parts.iter().enumerate() {
        let mut given: Vec<Tag> = Vec::with_capacity(raws.len());
        for at in 0..raws.len() {
            let (n, count) = place(raws, at);
            let mark = raws[at].mark();
            let first = (language > 0).then(|| (&parts[0], &tags[0]));
            let from_first = first.and_then(|(first, tags)| {
                let theirs = nth(first, mark, n).filter(|there| place(first, *there).1 == count)?;
                Some(tags[theirs])
            });
            // Sung before in the same words, in this language and in each that has as many.
            let again = || {
                (0..n).filter_map(|earlier| nth(raws, mark, earlier)).find(|earlier| {
                    key(raws[*earlier]) == key(raws[at])
                        && (language > 0 || parts[1..].iter().all(|other| match (nth(other, mark, place(raws, *earlier).0), nth(other, mark, n)) {
                            (Some(before), Some(now)) if place(other, now).1 == count => key(other[before]) == key(other[now]),
                            _ => true,
                        }))
                })
            };
            let beside = || first.and_then(|(first, tags)| tags.get(at).copied().filter(|tag| tag.kind == mark.1.kind && first.len() == raws.len() && !given.contains(tag)));
            let tag = if let Some(tag) = from_first {
                tag
            } else if n == 0 && own(raws, at) {
                mark.1
            } else if let Some(earlier) = again() {
                given[earlier]
            } else if let Some(tag) = beside() {
                tag
            } else {
                free(mark.1.kind)
            };
            given.push(tag);
        }
        tags.push(given);
    }
    read.into_iter()
        .zip(tags)
        .map(|(raws, tags)| {
            let mut tags = tags.into_iter();
            let mut sections: Vec<Section> = Vec::new();
            for raw in raws {
                let section = if raw.section.lines.is_empty() {
                    // An interlude is played again, not sung again.
                    sections.iter().find(|earlier| earlier.tag == raw.section.tag && earlier.tag.kind != SectionKind::Other).cloned()
                } else {
                    tags.next().map(|tag| Section { tag, ..raw.section })
                };
                if let Some(section) = section {
                    sections.extend(std::iter::repeat_n(section, usize::from(raw.times)));
                }
            }
            sections
        })
        .collect()
}

/// Writes sections back as marker text.
pub fn write_lyrics(sections: &[Section]) -> String {
    let mut out = String::new();
    for section in sections {
        out.push_str(&section.tag.marker());
        out.push('\n');
        for (at, line) in section.lines.iter().enumerate() {
            if section.breaks.contains(&at) {
                out.push('\n');
            }
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Reads a play order. Accepts "V1 C V2" and EasiSlides' "1,c,2,c,b,t,e". In the EasiSlides
/// database read on 2026-11-10, `t` appears only in songs with a `[chorus 2]` and `e` only in
/// songs with an `[ending]`; `q` and `w` are its second pre-chorus and second bridge, as
/// OpenLP's importer reads them.
///
/// A star repeats: "C*2" sings the chorus twice, and a lone "*3" sings the section before it
/// three times in all. That is Artosia's own marker; EasiSlides has none.
pub fn parse_order(order: &str) -> Vec<Tag> {
    let mut out: Vec<Tag> = Vec::new();
    for token in half_width(order).split(|c: char| c == ',' || c.is_whitespace()).filter(|token| !token.is_empty()) {
        let lower = token.to_lowercase();
        let (name, times) = match lower.split_once(['*', '\u{d7}']) {
            Some((name, times)) => (name, times.parse::<usize>().unwrap_or(1).clamp(1, 9)),
            None => (lower.as_str(), 1),
        };
        let tag = match name {
            "" => out.last().copied(),
            "t" => Some(Tag::new(SectionKind::Chorus, 2)),
            "q" => Some(Tag::new(SectionKind::PreChorus, 2)),
            "w" => Some(Tag::new(SectionKind::Bridge, 2)),
            other => parse_tag(other),
        };
        let Some(tag) = tag else { continue };
        // A lone "*2" already has its first singing in the list.
        let more = if name.is_empty() { times - 1 } else { times };
        out.extend(std::iter::repeat_n(tag, more));
    }
    out
}

/// Writes a play order as text, "V1 C*2 V2", folding a section sung several times in a row.
pub fn write_order(tags: &[Tag]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    while at < tags.len() {
        let run = tags[at..].iter().take_while(|tag| **tag == tags[at]).count();
        out.push(if run > 1 { format!("{}*{run}", tags[at].order_word()) } else { tags[at].order_word() });
        at += run;
    }
    out.join(" ")
}

fn is_chord(token: &str) -> bool {
    let Some(rest) = token.strip_prefix(|c: char| ('A'..='G').contains(&c)) else { return false };
    let rest = rest.trim_start_matches(['#', 'b']);
    let (quality, bass) = rest.split_once('/').unwrap_or((rest, ""));
    let known = ["", "m", "maj", "min", "sus", "dim", "aug", "add", "M"];
    let quality = quality.trim_end_matches(|c: char| c.is_ascii_digit());
    let bass_ok = bass.is_empty() || (bass.len() <= 2 && bass.starts_with(|c: char| ('A'..='G').contains(&c)));
    known.contains(&quality) && bass_ok
}

/// Whether a line holds only chord names, as a chord sheet writes above each lyric line.
fn is_chord_line(line: &str) -> bool {
    let tokens: Vec<&str> = line.split_whitespace().filter(|token| *token != "|" && *token != "-").map(|token| inside(token, '[', ']').unwrap_or(token)).collect();
    tokens.len() >= 2 && tokens.iter().all(|token| is_chord(token))
}

/// A line without the chords written among its words, `[G]like [D/F#]this`.
fn without_chords(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let chord = rest[open + 1..].find(']').map(|length| open + 1 + length).filter(|close| is_chord(&rest[open + 1..*close]));
        let upto = chord.map_or(open + 1, |close| close + 1);
        out.push_str(&rest[..if chord.is_some() { open } else { upto }]);
        rest = &rest[upto..];
    }
    out + rest
}

/// Cleans words pasted from anywhere: headings such as "Verse 1" or "Reff:" become markers,
/// chord lines go, stray spaces go, and unmarked verses are numbered.
///
/// Words with no heading at all keep their stanzas unmarked: `marks::propose` offers them
/// marks, and numbering them here would call a chorus sung three times "Verse 2, 4 and 6".
pub fn tidy_lyrics(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let kept: Vec<String> = text.lines().filter(|line| !is_chord_line(line)).map(|line| if heading(line).is_some() { line.to_string() } else { without_chords(line) }).collect();
    if !kept.iter().any(|line| heading(line).is_some()) {
        let mut out = String::new();
        let mut gap = false;
        for line in kept.iter().map(|line| line.trim()) {
            if line.is_empty() {
                gap = !out.is_empty();
                continue;
            }
            if gap {
                out.push('\n');
                gap = false;
            }
            out.push_str(line);
            out.push('\n');
        }
        return out;
    }
    write_lyrics(&parse_lyrics(&kept.join("\n")))
}

impl Song {
    pub fn sections(&self) -> Vec<Section> {
        self.parsed().swap_remove(0)
    }

    /// The sections of every language, in the order of [`Self::texts`]; one tag is the same part
    /// in all of them.
    pub fn parsed(&self) -> Vec<Vec<Section>> {
        parse_texts(&self.texts().map(|(_, text)| text).collect::<Vec<_>>())
    }

    /// Every language's words, the first language first, as (code, marker text).
    pub fn texts(&self) -> impl Iterator<Item = (&str, &str)> {
        std::iter::once((self.lang.as_str(), self.lyrics.as_str())).chain(self.translations.iter().map(|t| (t.lang.as_str(), t.text.as_str())))
    }

    /// Every language as (code, words), owned, for an editor to hold and give back to `set_texts`.
    pub fn owned_texts(&self) -> Vec<(String, String)> {
        self.texts().map(|(code, words)| (code.to_string(), words.to_string())).collect()
    }

    /// Sets every language from `texts`, the first language first. A further language with no
    /// code and no words is nothing and is left out; one with a code is kept even with no words
    /// yet, so a language added in the editor stays until it is removed.
    pub fn set_texts(&mut self, texts: &[(String, String)]) {
        let mut each = texts.iter();
        if let Some((code, words)) = each.next() {
            self.lang = code.clone();
            self.lyrics = words.clone();
        }
        self.translations = each.filter(|(code, words)| !code.is_empty() || !words.trim().is_empty()).map(|(lang, text)| Translation { lang: lang.clone(), text: text.clone() }).collect();
    }

    /// Sections in the order they are sung: the written order, or `order` when it names
    /// sections that exist. Tags the song lacks are skipped.
    pub fn arranged(&self) -> Vec<Section> {
        let sections = self.sections();
        let order = parse_order(&self.order);
        if order.is_empty() {
            return sections;
        }
        let arranged: Vec<Section> =
            order.iter().filter_map(|tag| sections.iter().find(|section| section.tag == *tag).cloned()).collect();
        if arranged.is_empty() { sections } else { arranged }
    }

    /// The order with the chorus sung after every verse, for hymns written verse, chorus, verse.
    pub fn order_with_repeated_chorus(&self) -> Option<String> {
        let sections = self.sections();
        let chorus = sections.iter().find(|section| section.tag.kind == SectionKind::Chorus)?.tag;
        let mut order: Vec<String> = Vec::new();
        for section in &sections {
            if section.tag == chorus {
                continue;
            }
            order.push(section.tag.short());
            if section.tag.kind == SectionKind::Verse {
                order.push(chorus.short());
            }
        }
        Some(order.join(" "))
    }

    /// The first lyric line, a fallback title for pasted text.
    pub fn first_line(&self) -> Option<String> {
        self.sections().first().and_then(|section| section.lines.first().cloned())
    }
}

/// Splits a section's lines into slides of at most `max_lines`, keeping the pieces even:
/// six lines at a limit of four become three and three, never four and two.
pub fn split_lines(lines: &[String], max_lines: usize) -> Vec<Vec<String>> {
    if max_lines == 0 || lines.len() <= max_lines {
        return vec![lines.to_vec()];
    }
    let pieces = lines.len().div_ceil(max_lines);
    let base = lines.len() / pieces;
    let extra = lines.len() % pieces;
    let mut out = Vec::with_capacity(pieces);
    let mut at = 0;
    for piece in 0..pieces {
        let take = base + usize::from(piece < extra);
        out.push(lines[at..at + take].to_vec());
        at += take;
    }
    out
}

/// Builds a song from pasted text: the first line is the title when a blank line follows it.
pub fn song_from_paste(text: &str) -> Song {
    let text = text.replace("\r\n", "\n");
    let mut lines = text.lines().skip_while(|line| line.trim().is_empty());
    let first = lines.next().unwrap_or("").trim().to_string();
    let rest: Vec<&str> = lines.collect();
    let titled = rest.first().is_some_and(|line| line.trim().is_empty()) && heading(&first).is_none();
    let (title, body) = if titled {
        (first, rest.join("\n"))
    } else {
        let body = std::iter::once(first.as_str()).chain(rest.iter().copied()).collect::<Vec<_>>().join("\n");
        (String::new(), body)
    };
    let mut song = Song { title, lyrics: tidy_lyrics(&body), ..Song::default() };
    if song.title.is_empty() {
        song.title = song.first_line().unwrap_or_default();
    }
    song
}

#[cfg(test)]
mod body_tests {
    use super::*;

    #[test]
    fn a_part_body_round_trips_with_its_slide_breaks() {
        let lyrics = "[1]\nFirst line\nSecond line\n\nThird line\n[chorus]\nShine on\n";
        let sections = parse_lyrics(lyrics);
        assert_eq!(sections[0].body(), "First line\nSecond line\n\nThird line");
        let back = Section::from_body(sections[0].tag, &sections[0].body());
        assert_eq!(back, sections[0]);
        // Extra empty lines start one slide, and none at the ends.
        let loose = Section::from_body(Tag::new(SectionKind::Verse, 1), "\n\nA\n\n\n\nB\n\n");
        assert_eq!(loose.lines, ["A", "B"]);
        assert_eq!(loose.breaks, [1]);
        // A body written back keeps every other section as it was.
        let mut changed = sections.clone();
        changed[0] = Section::from_body(changed[0].tag, "New words");
        assert_eq!(parse_lyrics(&write_lyrics(&changed))[1], sections[1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Markers written in a language's own words read back as the same sections, and a word
    /// the reader does not know falls back to the plain form.
    #[test]
    fn markers_are_written_in_the_window_s_words_and_read_back() {
        let words = ["Bait", "Pra-reff", "Reff", "Bridge", "Intro", "Ending", "Lainnya"].map(String::from);
        let order: [SectionKind; 7] = [SectionKind::Verse, SectionKind::PreChorus, SectionKind::Chorus, SectionKind::Bridge, SectionKind::Intro, SectionKind::Ending, SectionKind::Other];
        // The words are given in the order of the kinds themselves.
        for (at, kind) in order.iter().enumerate() {
            assert_eq!(*kind as usize, at);
        }
        set_marker_words(Some(words));
        assert_eq!(Tag::new(SectionKind::Verse, 2).marker(), "[Bait 2]");
        assert_eq!(Tag::new(SectionKind::Chorus, 1).marker(), "[Reff]");
        assert_eq!(Tag::new(SectionKind::PreChorus, 1).marker(), "[Pra-reff]");
        // "Lainnya" is not a word the reader knows, so that kind keeps the plain form.
        assert_eq!(Tag::new(SectionKind::Other, 1).marker(), "[part 1]");
        for tag in [Tag::new(SectionKind::Verse, 2), Tag::new(SectionKind::Chorus, 1), Tag::new(SectionKind::Chorus, 2), Tag::new(SectionKind::PreChorus, 1), Tag::new(SectionKind::Bridge, 1)] {
            assert_eq!(heading(&tag.marker()), Some(tag));
        }
        // The typed order uses the same words, and reads them back.
        let order = [Tag::new(SectionKind::Verse, 1), Tag::new(SectionKind::Chorus, 1), Tag::new(SectionKind::Chorus, 1), Tag::new(SectionKind::Verse, 2), Tag::new(SectionKind::Bridge, 1)];
        let written = write_order(&order);
        assert_eq!(written, "Bait1 Reff*2 Bait2 Bridge");
        assert_eq!(parse_order(&written), order);
        set_marker_words(None);
        assert_eq!(Tag::new(SectionKind::Chorus, 1).marker(), "[chorus]");
        assert_eq!(write_order(&order), "V1 C*2 V2 B");
    }

    /// The words a church writes above a stanza: the lyrics box shows `[Bait 1]` and `[Reff]`
    /// as its example in Indonesian, so both must mean what `[1]` and `[chorus]` mean.
    #[test]
    fn indonesian_marker_words_are_read() {
        let song = Song { lyrics: "[Bait 1]\nsatu\n\n[Reff]\ndua\n\n[bait 2]\ntiga\n\n[REFF]\ndua\n".into(), ..Song::default() };
        let tags: Vec<Tag> = song.sections().iter().map(|section| section.tag).collect();
        assert_eq!(tags, [Tag::new(SectionKind::Verse, 1), Tag::new(SectionKind::Chorus, 1), Tag::new(SectionKind::Verse, 2), Tag::new(SectionKind::Chorus, 1)]);
    }

    const MARKED: &str = "[1]\nFirst light on the hill\nSecond line here\n[chorus]\nSing it out\nSing it loud\n[2]\nAnother verse\n";

    fn parts(text: &str) -> Vec<(String, String)> {
        parse_lyrics(text).iter().map(|section| (section.tag.short(), section.lines.join("/"))).collect()
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(tag, words)| (tag.to_string(), words.to_string())).collect()
    }

    #[test]
    fn two_parts_under_one_mark_are_two_parts_unless_their_words_are_the_same() {
        assert_eq!(parts("[1]\nA\n[bridge]\nB one\n[bridge]\nB two\n[bridge 2]\nB three\n"), pairs(&[("V1", "A"), ("B", "B one"), ("B3", "B two"), ("B2", "B three")]));
        assert_eq!(parts("[Outro]\nout words\n[Tag]\ntag words\n"), pairs(&[("E", "out words"), ("E2", "tag words")]));
        assert_eq!(parts("[chorus]\nSing it out!\n[2]\nB\n[chorus]\nsing it out\n"), pairs(&[("C", "Sing it out!"), ("V2", "B"), ("C", "sing it out")]));
        // Words above the first mark are a part of their own and leave the marked verse its number.
        assert_eq!(parts("Loose words\n[1]\nThe verse\n"), pairs(&[("V2", "Loose words"), ("V1", "The verse")]));
        // What is written back reads as the same parts.
        let text = "[1]\nA\n[ending]\nB\n[ending]\nC\n[intro]\nD\n[intro]\nE\n";
        assert_eq!(parse_lyrics(&write_lyrics(&parse_lyrics(text))), parse_lyrics(text));
    }

    #[test]
    fn a_part_has_one_number_in_every_language() {
        let tags = |texts: &[&str]| parse_texts(texts).iter().map(|sections| sections.iter().map(|section| section.tag.short()).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>();
        assert_eq!(tags(&["[chorus]\na\n[1]\nv\n[chorus]\nb\n", "[1]\nV\n[chorus]\nA\n[chorus]\nB\n"]), ["C V1 C2", "V1 C C2"]);
        // The same words in one language and other words in the next are still two parts.
        assert_eq!(tags(&["[chorus]\na\n[chorus]\na\n", "[chorus]\nA\n[chorus]\nB\n"]), ["C C2", "C C2"]);
        // A language that writes the chorus once has it for every time it is sung.
        assert_eq!(tags(&["[chorus]\na\n[1]\nv\n[chorus]\na\n", "[chorus]\nA\n[1]\nV\n"]), ["C V1 C", "C V1"]);
        // One language was written back with its new number and the other not yet.
        assert_eq!(tags(&["[chorus]\na\n[chorus 2]\nb\n", "[chorus]\nA\n[chorus]\nB\n"]), ["C C2", "C C2"]);
    }

    #[test]
    fn a_repeat_note_repeats_its_part_or_goes_and_is_never_sung() {
        assert_eq!(parts("a1\na2\n(x2)\n\nb1\nb2\n\nc1\n"), pairs(&[("V1", "a1/a2"), ("V1", "a1/a2"), ("V2", "b1/b2"), ("V3", "c1")]));
        assert_eq!(parts("[Verse 1]\nA\n[Chorus x2]\nB\n[Verse 2: A singer]\nC\n[Instrumental]\n[All]\n"), pairs(&[("V1", "A"), ("C", "B"), ("C", "B"), ("V2", "C")]));
        assert_eq!(parts("Reff (2x):\nB\n\nBait 2\nC 2x\nD\n"), pairs(&[("C", "B"), ("C", "B"), ("V2", "C/D")]));
        // Under a part of two slides the note could mean either, so it only goes.
        assert_eq!(parts("[chorus]\na\n\nb\n[x2]\n"), pairs(&[("C", "a/b")]));
        // A mark with no words asks for the part it names again.
        assert_eq!(parts("[chorus]\na\n[1]\nb\n[Chorus \u{d7}2]\n\n[2]\nc\n[Bridge]\n"), pairs(&[("C", "a"), ("V1", "b"), ("C", "a"), ("C", "a"), ("V2", "c")]));
        for note in ["x2", "2x", "(2 x)", "[Repeat x3]", "(ulangi 2x)", "(2 kali)", "（ｘ２）", "(repeat)"] {
            assert_eq!(split_repeat(note).0, "", "{note}");
        }
        for line in ["(oh, oh)", "Repeat the sounding", "ulang", "Take 2", "x10", "(1x)"] {
            assert_eq!(split_repeat(line), (line, None), "{line}");
        }
        assert_eq!((heading("(c)"), heading("(x2)"), heading("[x2]"), heading("(Chorus)")), (None, None, None, Some(Tag::new(SectionKind::Chorus, 1))));
    }

    #[test]
    fn a_heading_in_full_width_marks_and_east_asian_numbers_is_read() {
        learn_marker_words(&["主歌", "导歌", "副歌", "桥段", "前奏", "结尾", "其他"].map(String::from));
        learn_marker_words(&["절", "후렴 앞", "후렴", "브리지", "전주", "마무리", "부분"].map(String::from));
        learn_marker_words(&["番", "サビ前", "サビ", "ブリッジ", "前奏", "結び", "部分"].map(String::from));
        let chorus = Some(Tag::new(SectionKind::Chorus, 1));
        for line in ["副歌", "副歌：", "【副歌】", "（副歌）", "［副歌：］", "후렴：", "サビ："] {
            assert_eq!(heading(line), chorus, "{line}");
        }
        for (line, number) in [("１番", 1), ("2절", 2), ("主歌二", 2), ("主歌２：", 2), ("【主歌 3】", 3)] {
            assert_eq!(heading(line), Some(Tag::new(SectionKind::Verse, number)), "{line}");
        }
        assert_eq!(heading("二"), None);
        assert_eq!(parse_order("主歌1，副歌×2"), [Tag::new(SectionKind::Verse, 1), Tag::new(SectionKind::Chorus, 1), Tag::new(SectionKind::Chorus, 1)]);
    }

    #[test]
    fn easislides_second_pre_chorus_and_bridge_are_in_the_order() {
        let tag = Tag::new;
        assert_eq!(parse_order("p,q,b,w,t,e"), [tag(SectionKind::PreChorus, 1), tag(SectionKind::PreChorus, 2), tag(SectionKind::Bridge, 1), tag(SectionKind::Bridge, 2), tag(SectionKind::Chorus, 2), tag(SectionKind::Ending, 1)]);
    }

    #[test]
    fn chords_among_the_words_go_when_tidying() {
        assert_eq!(tidy_lyrics("[Verse 1]\n[G]Walk the [D/F#]road\n[Em] [C]\nand [on]\n"), "[1]\nWalk the road\nand [on]\n");
    }

    #[test]
    fn a_star_in_the_order_repeats_a_section() {
        let chorus = Tag::new(SectionKind::Chorus, 1);
        let verse = Tag::new(SectionKind::Verse, 1);
        assert_eq!(parse_order("V1 C*2"), [verse, chorus, chorus]);
        assert_eq!(parse_order("V1 C *3"), [verse, chorus, chorus, chorus]);
        assert_eq!(write_order(&[verse, chorus, chorus, verse]), "V1 C*2 V1");
        assert_eq!(parse_order(&write_order(&[verse, chorus, chorus])), [verse, chorus, chorus]);
    }

    #[test]
    fn tidying_makes_markers_and_drops_chords() {
        let pasted = "Verse 1\nG   D/F#  Em\nWalk the long road   \nA single line\n\n\nReff:\nC G\nSing it once more\n";
        assert_eq!(tidy_lyrics(pasted), "[1]\nWalk the long road\nA single line\n[chorus]\nSing it once more\n");
        // A line of words that happen to start with chord letters stays.
        assert_eq!(tidy_lyrics("[1]\nA Friend Goes Before\n"), "[1]\nA Friend Goes Before\n");
    }

    #[test]
    fn tidying_words_with_no_heading_keeps_the_stanzas_unmarked() {
        let pasted = "G   D\nFirst line  \nSecond line\n\n\n\nThird line\n\n";
        assert_eq!(tidy_lyrics(pasted), "First line\nSecond line\n\nThird line\n");
        assert_eq!(song_from_paste("Title\n\nOne\nTwo\n\nThree").lyrics, "One\nTwo\n\nThree\n");
    }

    #[test]
    fn bracket_markers_split_sections() {
        let sections = parse_lyrics(MARKED);
        let labels: Vec<String> = sections.iter().map(|s| s.tag.label()).collect();
        assert_eq!(labels, ["Verse 1", "Chorus", "Verse 2"]);
        assert_eq!(sections[1].lines, ["Sing it out", "Sing it loud"]);
    }

    #[test]
    fn web_headings_and_blank_lines_work() {
        let sections = parse_lyrics("Verse 1\nOne\nTwo\n\nChorus:\nThree\n\nBridge\nFour");
        let labels: Vec<String> = sections.iter().map(|s| s.tag.label()).collect();
        assert_eq!(labels, ["Verse 1", "Chorus", "Bridge"]);
    }

    #[test]
    fn unmarked_text_splits_on_blank_lines() {
        let sections = parse_lyrics("One\nTwo\n\nThree\nFour\n\n\nFive");
        assert_eq!(sections.len(), 3);
        assert_eq!(sections[2].tag, Tag::new(SectionKind::Verse, 3));
    }

    #[test]
    fn a_lyric_line_that_looks_like_a_letter_stays_a_lyric() {
        let sections = parse_lyrics("[1]\nI\nEnd of the road\n");
        assert_eq!(sections[0].lines, ["I", "End of the road"]);
    }

    #[test]
    fn order_follows_easislides_letters() {
        let song = Song { lyrics: format!("{MARKED}[chorus 2]\nLast time\n"), order: "1,c,2,t".into(), ..Song::default() };
        let labels: Vec<String> = song.arranged().iter().map(|s| s.tag.label()).collect();
        assert_eq!(labels, ["Verse 1", "Chorus", "Verse 2", "Chorus 2"]);
    }

    #[test]
    fn an_order_naming_missing_sections_falls_back() {
        let song = Song { lyrics: MARKED.into(), order: "B B".into(), ..Song::default() };
        assert_eq!(song.arranged().len(), 3);
    }

    #[test]
    fn chorus_repeats_after_each_verse() {
        let song = Song { lyrics: MARKED.into(), ..Song::default() };
        assert_eq!(song.order_with_repeated_chorus().as_deref(), Some("V1 C V2 C"));
    }

    #[test]
    fn long_sections_split_evenly() {
        let lines: Vec<String> = (1..=6).map(|n| n.to_string()).collect();
        let slides = split_lines(&lines, 4);
        assert_eq!(slides.iter().map(Vec::len).collect::<Vec<_>>(), [3, 3]);
        assert_eq!(split_lines(&lines, 0).len(), 1);
    }

    #[test]
    fn the_editor_gives_every_language_back_and_keeps_a_named_empty_one() {
        let mut song = Song { lang: "id".into(), lyrics: "[1]\nsatu\n".into(), ..Song::default() };
        let mut texts = song.owned_texts();
        assert_eq!(texts, [("id".to_string(), "[1]\nsatu\n".to_string())]);
        texts.push(("en".into(), String::new()));
        texts.push((String::new(), String::new()));
        texts.push((String::new(), "[1]\nuno\n".into()));
        song.set_texts(&texts);
        assert_eq!(song.translations, [Translation { lang: "en".into(), text: String::new() }, Translation { lang: String::new(), text: "[1]\nuno\n".into() }]);
        assert_eq!(song.owned_texts().len(), 3);
        // The first language's code and words are the song's own.
        song.set_texts(&[("zh-Hans".into(), "x".into())]);
        assert_eq!((song.lang.as_str(), song.lyrics.as_str(), song.translations.len()), ("zh-Hans", "x", 0));
    }

    #[test]
    fn markers_round_trip() {
        assert_eq!(write_lyrics(&parse_lyrics(MARKED)), MARKED);
    }

    #[test]
    fn a_blank_line_inside_a_section_starts_a_slide() {
        let text = "[1]\none\ntwo\n\nthree\n[chorus]\nfour\n\n\nfive\n\n";
        let sections = parse_lyrics(text);
        assert_eq!(sections.len(), 2);
        assert_eq!(sections[0].slides(4), [vec!["one".to_string(), "two".to_string()], vec!["three".to_string()]]);
        assert_eq!(sections[1].slides(4).len(), 2);
        assert_eq!(write_lyrics(&sections), "[1]\none\ntwo\n\nthree\n[chorus]\nfour\n\nfive\n");
    }

    #[test]
    fn pasted_text_takes_its_title_from_the_first_line() {
        let song = song_from_paste("Hill Song\n\nVerse 1\nFirst light\n\nChorus\nSing it out");
        assert_eq!(song.title, "Hill Song");
        assert_eq!(song.sections().len(), 2);
        let untitled = song_from_paste("First light\nSecond line\n\nThird");
        assert_eq!(untitled.title, "First light");
    }

    #[test]
    fn a_learned_language_s_section_names_are_read_and_written_back() {
        let words = ["Estrofa", "Pre-coro", "Coro", "Puente", "Intro", "Final", "Parte"].map(String::from);
        learn_marker_words(&words);
        learn_marker_words(&["主歌", "导歌", "副歌", "桥段", "前奏", "结尾", "其他"].map(String::from));
        learn_marker_words(&["Lời", "Tiền điệp", "Điệp khúc", "Đoạn nối", "Dạo đầu", "Đoạn kết", "Phần khác"].map(String::from));
        learn_marker_words(&["절", "프리코러스", "후렴", "브리지", "전주", "마무리", "파트"].map(String::from));
        let tag = |kind, number| Some(Tag::new(kind, number));
        assert_eq!(parse_tag("Estrofa 2"), tag(SectionKind::Verse, 2));
        assert_eq!(parse_tag("pre coro"), tag(SectionKind::PreChorus, 1));
        assert_eq!(parse_tag("Coro"), tag(SectionKind::Chorus, 1));
        assert_eq!(parse_tag("主歌1"), tag(SectionKind::Verse, 1));
        assert_eq!(parse_tag("副歌 2"), tag(SectionKind::Chorus, 2));
        assert_eq!(parse_tag("Điệp khúc 2"), tag(SectionKind::Chorus, 2));
        assert_eq!(parse_tag("Đoạn nối"), tag(SectionKind::Bridge, 1));
        assert_eq!(parse_tag("2절"), tag(SectionKind::Verse, 2));
        assert_eq!(parse_tag("절 3"), tag(SectionKind::Verse, 3));
        // What is no section name stays a lyric: a repeat note, a sung line in brackets.
        assert_eq!(parse_tag("2x"), None);
        assert_eq!(parse_tag("oh oh oh"), None);
        assert_eq!(heading("Coro:"), tag(SectionKind::Chorus, 1));
        assert_eq!(heading("[Final]"), tag(SectionKind::Ending, 1));
        assert_eq!(heading("절"), None, "one letter alone is a lyric");
        // The window's own words are written when they read back as the same section.
        set_marker_words(Some(words));
        assert_eq!(Tag::new(SectionKind::Verse, 2).marker(), "[Estrofa 2]");
        assert_eq!(Tag::new(SectionKind::PreChorus, 1).marker(), "[Pre-coro]");
        assert_eq!(Tag::new(SectionKind::Chorus, 1).order_word(), "Coro");
        // A language that says the number first writes it first, and it still reads back.
        learn_marker_words(&["番", "プレサビ", "サビ", "ブリッジ", "イントロ", "アウトロ", "パート"].map(String::from));
        set_marker_words(Some(["番", "プレサビ", "サビ", "ブリッジ", "イントロ", "アウトロ", "パート"].map(String::from)));
        set_marker_pattern(Some("{number}{name}".to_string()));
        assert_eq!(Tag::new(SectionKind::Verse, 1).marker(), "[1番]");
        assert_eq!(Tag::new(SectionKind::Chorus, 2).marker(), "[2サビ]");
        assert_eq!(Tag::new(SectionKind::Chorus, 1).marker(), "[サビ]");
        assert_eq!(Tag::new(SectionKind::Verse, 2).order_word(), "2番");
        assert_eq!(parse_tag("1番"), tag(SectionKind::Verse, 1));
        set_marker_pattern(None);
        set_marker_words(None);
        assert_eq!(Tag::new(SectionKind::Verse, 2).marker(), "[2]");
        // Words the reader always knew keep their meaning.
        assert_eq!(parse_tag("chorus 2"), tag(SectionKind::Chorus, 2));
        assert_eq!(parse_tag("v1"), tag(SectionKind::Verse, 1));
        assert_eq!(parse_tag("pre-chorus"), tag(SectionKind::PreChorus, 1));
        assert_eq!(parse_tag("verse 3 extra"), None);
    }
}

//! Sorting the lines of text taken from a page: sung, section label, chords or noise, and
//! gathering the sung ones into stanzas.
//!
//! Chord lines follow ChordPro's two tests (A2Crd): spaces at least as many as the other
//! characters, or more than 40% of the words parse as chords.

use artosia_core::marks::{ANOTHER_TUNE, apart};
use artosia_core::spelling::{Tongue, regional, tongue};
use artosia_core::text::normalize;

use crate::index::hymn_number;
use crate::text::tidy;

/// A line longer than this, on a page we do not know, is prose and never a sung line.
const LONGEST_LINE: usize = 90;
/// Fewer sung lines than this, on a page we do not know, is a caption or a menu.
pub(crate) const FEWEST_LINES: usize = 4;
/// More blank lines than this in a row end a song.
const MOST_BLANKS: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Line {
    Blank,
    /// Chords, tablature, a repeat mark, a scripture reference: not sung, no break.
    Drop,
    /// Prose, a caption or a pointer to another page: the song cannot run through it.
    Break,
    /// A section label such as `Reff` or `Bait 2`.
    Label(String),
    /// `Back to Reff`: the chorus of before is sung here.
    Again,
    Sung(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stanza {
    pub label: Option<String>,
    pub lines: Vec<String>,
    /// `Reff` with no words, under a verse: the chorus of before is sung again here.
    pub again: bool,
}

/// Section words that mark sung parts.
const SUNG_LABELS: &[&str] = &[
    "verse", "ayat", "bait", "couplet", "bridge", "chorus", "reff", "reffrain", "refrain", "refrein", "refr", "ref", "kor", "koor", "tag", "hook",
    "reef", "reefrain", "reefrein", "reffren", "refren", "rff", "chours", "chrous", "corus", "vers", "bride",
];
/// Section words that mark parts nobody sings the words of.
const PLAIN_LABELS: &[&str] = &["intro", "interlude", "instrumental", "instrumentals", "outro", "coda", "ending", "solo", "musik", "int", "breakdown"];
const CHORUS_WORDS: &[&str] = &["chorus", "reff", "reffrain", "refrain", "refrein", "refr", "ref", "kor", "koor", "reef", "reefrain", "reefrein", "reffren", "refren", "rff", "chours", "chrous", "corus"];
/// Starts of lines that end a song on an unknown page.
const ASIDES: &[&str] = &[
    "foto:", "sumber:", "baca juga", "lihat juga", "gambar:", "image:", "source:", "iklan", "advertisement", "postingan serupa", "ikuti kami", "lirik lagu", "lirik & video", "download lagu", "download midi", "memuat data", "bagikan ini", "share this",
];
/// Starts of a credit or source line, dropped only at the end of the words.
const CREDITS: &[&str] = &[
    "©", "(c)", "copyright", "cipt", "pencipta", "lirik oleh", "lagu oleh", "lyrics by", "words and music", "words by", "music by",
    "written by", "composed", "sumber", "source", "ccli", "songwriter", "ciptaan", "judul:", "judul :", "vocal", "vokal", "artis:", "artist:", "penyanyi", "album:", "album :", "info:", "info :", "gbu", "syair:", "syair dan lagu", "lagu dan syair", "lagu:", "catatan:",
];
/// Starts of a line about how to play, not about what is sung.
const META: &[&str] = &["capo", "kunci dasar", "kunci:", "nada dasar", "tempo", "bpm", "tuning", "key:", "pentatonik"];
/// First words of a line that tells the band to repeat a part ("Back to Reff").
const REPEATS: &[&str] = &["back", "kembali", "balik", "sule", "ulangi", "ulang", "diulang", "repeat", "go", "ke", "to"];
/// What else such a line holds beside names of parts and numbers. "Repeat the sounding joy" is sung.
const REPEAT_WORDS: &[&str] = &["to", "ke", "lako", "dari", "from", "lagu", "awal", "semua", "all", "and", "dan", "the", "x", "kali", "times", "lagi", "again"];

/// Sorts one line of text. `trusted` is a container a site's selector chose: prose and
/// captions there are dropped instead of ending the song.
pub(crate) fn classify(raw: &str, trusted: bool, out: &mut Vec<Line>) {
    let named = vietnamese_label(raw.trim());
    let raw = &without_marks(named.as_deref().unwrap_or(raw));
    let line = raw.trim();
    if line.is_empty() {
        out.push(Line::Blank);
        return;
    }
    let lower = line.to_lowercase();
    // "LYRIC_LINE_1", "Lirik": what a page's own template or heading left among the words.
    if is_version(&lower) {
        out.push(Line::Blank);
        return;
    }
    if is_template(line) {
        out.push(Line::Drop);
        return;
    }
    if let Some(chorus) = direction(&lower) {
        out.push(if chorus { Line::Again } else { Line::Drop });
        return;
    }
    if let Some(label) = label_of(line) {
        match label.sung {
            true => out.push(Line::Label(label.text)),
            false => out.push(Line::Blank),
        }
        if let Some(rest) = label.rest {
            classify(&rest, trusted, out);
        }
        return;
    }
    let starts = |list: &[&str]| list.iter().any(|word| lower.starts_with(word));
    if is_underline(line)
        || is_tab(line)
        || is_chord_line(raw)
        || starts(META)
        || is_reference(line)
        || is_key(&lower)
        || !line.chars().any(char::is_alphabetic)
    {
        out.push(Line::Drop);
    } else if starts(ASIDES) || ["klik di", "klick di"].iter().any(|press| line.to_lowercase().contains(press)) || line.contains("://") || line.contains('©') {
        out.push(if trusted { Line::Drop } else { Line::Break });
    } else if !trusted && line.chars().count() > LONGEST_LINE {
        out.push(Line::Break);
    } else {
        out.push(Line::Sung(line.split_whitespace().collect::<Vec<_>>().join(" ")));
    }
}

/// A line without what a typist drew round its words: a star before it, a row of dots after it, a
/// brace that says how often it is sung (`words }2x`), and the direction `D.C. al fine`.
fn without_marks(raw: &str) -> String {
    let mut line = raw.trim_end().trim_end_matches('*').trim_end();
    let lower = line.to_ascii_lowercase();
    for direction in [" d.c. al fine", " d.s. al fine", " d.c. al coda", " d.s. al coda"] {
        if lower.ends_with(direction) {
            line = line[..line.len() - direction.len()].trim_end();
        }
    }
    let bare = line.trim_end_matches(['.', '…']);
    if line.len() - bare.len() > 3 {
        line = bare.trim_end();
    }
    let starred = line.trim_start().trim_start_matches(['*', '>']);
    if starred.len() < line.trim_start().len() && starred.contains(char::is_alphabetic) {
        line = starred.trim_start();
    }
    // The note at the end: digits and an x, with a brace or bracket before or after them.
    let open = line.trim_end_matches([')', '}', ']', ' ']);
    let count = open.trim_end_matches(['x', 'X']);
    let words = count.trim_end().trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &count.trim_end()[words.len()..];
    if count.len() < open.len() && digits.len() == 1 && words.trim_end().ends_with([')', '}', ']', '.']) && words.contains(char::is_alphabetic) && !words.trim_start().starts_with(['(', '[']) {
        let words = words.trim_end().trim_end_matches([')', '}', ']', '.', ' ']);
        return format!("{words} ({digits}x)");
    }
    line.to_string()
}

/// Whether a line only tells the band to repeat a part, and whether that part is the chorus.
fn direction(lower: &str) -> Option<bool> {
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    let named = |word: &&str| SUNG_LABELS.contains(word) || PLAIN_LABELS.contains(word);
    let counted = |word: &&str| word.trim_matches('x').chars().all(|c| c.is_ascii_digit());
    let (first, rest) = words.split_first()?;
    if !REPEATS.contains(first) || !rest.iter().all(|word| named(word) || counted(word) || REPEATS.contains(word) || REPEAT_WORDS.contains(word)) {
        return None;
    }
    // "Kembali" alone may be a line of the song.
    let says_part = rest.iter().any(named);
    (says_part || matches!(*first, "ulangi" | "ulang" | "diulang" | "repeat") || (*first == "sule" && !rest.is_empty())).then(|| rest.iter().any(|word| CHORUS_WORDS.contains(word)))
}

/// `(English Version)`, `Versi Indonesia:` over the words in another language.
fn is_version(lower: &str) -> bool {
    let bare = lower.trim_matches(|c: char| !c.is_alphanumeric());
    bare.split(' ').count() <= 3 && (bare.ends_with(" version") || bare.starts_with("versi ") || bare.starts_with("bahasa "))
}

fn is_template(line: &str) -> bool {
    let named = line.contains('_') && line.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    named || line.contains("___") || matches!(line.trim_end_matches(':').to_lowercase().as_str(), "lirik" | "lyrics" | "lirik lagu" | "chord" | "chords" | "lirik dan chord")
}

/// The two headings of a Vietnamese hymn page, `Câu 2` and `Điệp khúc`, in the words the song
/// reader knows.
fn vietnamese_label(line: &str) -> Option<String> {
    let lower = line.to_lowercase();
    if lower == "điệp khúc" {
        return Some("Chorus".to_string());
    }
    lower.strip_prefix("câu ").filter(|number| !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())).map(|number| format!("Verse {number}"))
}

struct Label {
    text: String,
    sung: bool,
    /// What follows the label on its line, when that is words.
    rest: Option<String>,
}

/// `Reff`, `Chorus :`, `[Verse 1: Name]`, `Bait 2`, `Intro : G D Am C`, `Reff: words`.
fn label_of(line: &str) -> Option<Label> {
    let (inner, bracketed) = if line.starts_with(['[', '(', '{']) {
        // `[Chorus]`, `((Reff)) 3x`: only marks may follow the closing bracket.
        let body = line.trim_start_matches(['[', '(', '{']);
        let end = body.find([']', ')', '}'])?;
        let tail = body[end..].trim_start_matches([']', ')', '}']).trim();
        if !(tail.is_empty() || is_chords_or_marks(tail)) {
            return None;
        }
        (body[..end].trim(), true)
    } else {
        (line, false)
    };
    let word_end = inner.find(|c: char| !(c.is_alphabetic() || c == '-')).unwrap_or(inner.len());
    let (word, mut after) = inner.split_at(word_end);
    let key = word.to_lowercase().replace('-', "");
    // "Pre Chorus", "Pra-reff": a prefix word then a chorus word.
    let mut text = word.to_string();
    let mut key_final = key.clone();
    if matches!(key.as_str(), "pre" | "pra" | "post") {
        let next = after.trim_start();
        let end = next.find(|c: char| !c.is_alphabetic()).unwrap_or(next.len());
        if CHORUS_WORDS.contains(&next[..end].to_lowercase().as_str()) {
            text = format!("{word} {}", &next[..end]);
            key_final = "chorus".to_string();
            after = &next[end..];
        }
    } else if let Some(tail) = key.strip_prefix("pre").or_else(|| key.strip_prefix("pra")).or_else(|| key.strip_prefix("post"))
        && CHORUS_WORDS.contains(&tail)
    {
        key_final = "chorus".to_string();
    }
    let sung = SUNG_LABELS.contains(&key_final.as_str());
    if !sung && !PLAIN_LABELS.contains(&key_final.as_str()) {
        return None;
    }
    let after = after.trim_start();
    let digits = after.find(|c: char| !c.is_ascii_digit()).unwrap_or(after.len());
    if digits > 0 {
        text = format!("{text} {}", &after[..digits]);
    }
    let after = &after[digits..];
    let colon = after.trim_start().starts_with([':', '.']);
    let rest = after.trim_start().trim_start_matches([':', '.']).trim();
    let rest = if rest.is_empty() || bracketed || is_chords_or_marks(rest) {
        None
    } else if colon {
        Some(rest.to_string())
    } else {
        return None;
    };
    Some(Label { text, sung, rest })
}

/// Underline: a line of only `-`, `=`, `_` or `*`.
fn is_underline(line: &str) -> bool {
    line.chars().count() >= 3 && line.chars().all(|c| matches!(c, '-' | '=' | '_' | '*' | '~' | '.'))
}

/// Tablature: 80% of the characters are `.`, `-`, `|` or digits, or a string name opens it.
fn is_tab(line: &str) -> bool {
    let chars: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
    let tabby = chars.iter().filter(|c| matches!(c, '.' | '-' | '|') || c.is_ascii_digit()).count();
    let dashes = chars.iter().any(|c| matches!(c, '-' | '|'));
    let string_name = matches!(chars.as_slice(), [s, p, ..] if "eEBGDAa".contains(*s) && matches!(p, '|' | ':'));
    dashes && ((chars.len() >= 6 && tabby * 5 >= chars.len() * 4) || (string_name && line.contains('-')))
}

/// `do = bes`, `c= do`, `do=es; 4/4`: the key a hymn stands in.
fn is_key(lower: &str) -> bool {
    let bare = lower.replace([' ', '(', ')'], "");
    ["do=", "1=", "i="].iter().any(|key| bare.starts_with(key)) || bare.find("=do").is_some_and(|at| at <= 3)
}

/// `[ Mzm 104:1-7 ]`: a scripture reference a hymn page puts between verses.
fn is_reference(line: &str) -> bool {
    // "(Mazmur 150)", never "(kata kata)".
    let round = line.strip_prefix('(').and_then(|l| l.strip_suffix(')')).filter(|l| l.ends_with(|c: char| c.is_ascii_digit()) && !l.starts_with(['x', 'X']));
    let Some(inner) = round.or_else(|| line.strip_prefix('[').and_then(|l| l.strip_suffix(']'))) else {
        // "R.L.569", "L.N.No.21": the same hymn in another book.
        return !line.contains(' ') && line.contains('.') && line.starts_with(char::is_uppercase) && line.ends_with(|c: char| c.is_ascii_digit());
    };
    let inner = inner.trim();
    inner.chars().next().is_some_and(|c| c.is_alphanumeric()) && inner.chars().any(|c| c.is_ascii_digit()) && inner.chars().any(char::is_alphabetic)
}

/// A chord line by ChordPro's two tests, or a line of only marks (`N.C.`, `(2x)`, `x2`).
fn is_chord_line(raw: &str) -> bool {
    let spaces = raw.chars().filter(|c| matches!(c, ' ' | '\t')).count();
    let others = raw.chars().filter(|c| !c.is_whitespace()).count();
    spaces >= others || is_chords_or_marks(raw) || chord_share(raw)
}

/// More than 40% of the words that are not marks are chords. One chord among words is not
/// enough ("A song", "Am I"): the line needs two, or to be that one word.
fn chord_share(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().filter(|w| !is_mark(w)).collect();
    let chords = words.iter().filter(|w| is_chord(w)).count();
    (chords >= 2 || words.len() == 1) && chords > 0 && chords * 5 > words.len() * 2
}

/// Every word is a chord or a mark, and at least one word is there.
fn is_chords_or_marks(text: &str) -> bool {
    let mut words = text.split_whitespace().peekable();
    words.peek().is_some() && words.all(|w| is_mark(w) || is_chord(w))
}

/// Marks that sit in a chord line: bars, `N.C.`, repeat counts.
fn is_mark(word: &str) -> bool {
    let core = word.trim_matches(['(', ')', ':']);
    if core.is_empty() || core.chars().all(|c| matches!(c, '|' | '/' | '-' | '.' | '%' | '*' | '~')) {
        return true;
    }
    if matches!(core.to_ascii_lowercase().as_str(), "n.c." | "n.c" | "nc" | "x") {
        return true;
    }
    let repeat = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    match core.strip_prefix(['x', 'X']).or_else(|| core.strip_suffix(['x', 'X'])) {
        Some(count) => repeat(count),
        None => false,
    }
}

/// A chord: root, quality, extensions (`7`, `sus4`, `add9`, `b5`, `#9`), optional bass.
pub(crate) fn is_chord(word: &str) -> bool {
    let word = word.trim_matches(['|', ':', ',']);
    let (main, bass) = match word.split_once('/') {
        Some((main, bass)) => (main, Some(bass)),
        None => (word, None),
    };
    let Some(mut rest) = strip_note(main) else { return false };
    for quality in ["maj", "min", "dim", "aug", "m", "M", "+"] {
        if let Some(after) = rest.strip_prefix(quality) {
            rest = after;
            break;
        }
    }
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        rest = if digits > 0 {
            &rest[digits..]
        } else if let Some(after) = ["sus", "add", "maj", "dim", "aug", "no"].iter().find_map(|w| rest.strip_prefix(w)) {
            after
        } else if let Some(after) = rest.strip_prefix(['b', '#']).filter(|a| a.starts_with(|c: char| c.is_ascii_digit())) {
            after
        } else if let Some(after) = rest.strip_prefix(['(', ')', ',', '+', '-']) {
            after
        } else {
            return false;
        };
    }
    bass.is_none_or(|bass| strip_note(bass).is_some_and(str::is_empty))
}

/// The text after a note name `A` to `G` with an optional `#` or `b`.
fn strip_note(part: &str) -> Option<&str> {
    let rest = part.strip_prefix(['A', 'B', 'C', 'D', 'E', 'F', 'G'])?;
    Some(rest.strip_prefix(['#', 'b']).unwrap_or(rest))
}

/// The lines of a text with what belongs together on one: a verse's number that stands alone goes
/// before the verse, and a line cut into syllables for its notes (`Ti - ka- ra- ko- mi`) is whole.
fn prepared(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut waiting: Option<String> = None;
    let mut last = 0;
    let lines = text.lines().flat_map(|line| {
        // "... tanah ini.2. Ajarlah", "... tanah ini2. Ajarlah": the break between two verses was lost.
        let at = line.match_indices(". ").map(|(dot, _)| dot).find(|dot| {
            let before = line[..*dot].trim_end_matches(|c: char| c.is_ascii_digit());
            dot - before.len() == 1 && before.len() > 8 && !before.ends_with(' ') && line[dot + 2..].starts_with(char::is_uppercase)
        });
        let (head, tail) = at.map_or((line, None), |dot| (&line[..dot - 1], Some(&line[dot - 1..])));
        std::iter::once(head).chain(tail)
    });
    for raw in lines {
        let line = raw.trim();
        let digits = line.trim_end_matches(['.', ')']);
        let number = digits.parse::<u32>().ok().filter(|number| digits.len() <= 2 && (last + 1..=last + 2).contains(number));
        if let Some(number) = number {
            last = number;
            waiting = Some(format!("{number}. "));
            out.push(String::new());
        } else if is_pointer(line) && !out.is_empty() {
            out.extend([String::new(), line.to_string()]);
        } else if let Some(before) = waiting.take_if(|_| !line.is_empty()) {
            out.push(before + &unhyphened(line));
        } else {
            if let Some(number) = verse_number(line).filter(|(number, marked, _)| *marked && *number == last + 1) {
                last = number.0;
            }
            out.push(unhyphened(raw));
        }
    }
    out
}

/// Three hyphens with a space beside them, or more, are syllables and not joined words.
fn unhyphened(line: &str) -> String {
    let spaced = line.matches("- ").count() + line.matches(" -").count() - line.matches(" - ").count();
    if spaced < 3 || !line.contains(char::is_alphabetic) {
        return line.to_string();
    }
    line.split('-').map(str::trim).collect::<Vec<_>>().concat()
}

/// The best run of lines on an unknown page: the most sung lines with no break through them.
pub(crate) fn best_run(text: &str) -> Option<Vec<Stanza>> {
    let mut lines = Vec::new();
    prepared(text).iter().for_each(|raw| classify(raw, false, &mut lines));
    let mut best: Option<(usize, &[Line])> = None;
    let mut start = 0;
    let mut sung = 0;
    let mut blanks = 0;
    for at in 0..=lines.len() {
        let line = lines.get(at);
        blanks = if line == Some(&Line::Blank) { blanks + 1 } else { 0 };
        if line.is_some() && line != Some(&Line::Break) && blanks <= MOST_BLANKS {
            sung += usize::from(matches!(line, Some(Line::Sung(_))));
            continue;
        }
        if best.is_none_or(|(most, _)| sung > most) {
            best = Some((sung, &lines[start..at]));
        }
        start = at + 1;
        sung = 0;
        blanks = 0;
    }
    let (sung, run) = best?;
    (sung >= FEWEST_LINES).then(|| finish(stanzas(run)))
}

/// The words of a trusted container or a structured field.
pub(crate) fn trusted(text: &str) -> Vec<Stanza> {
    let mut lines = Vec::new();
    prepared(text).iter().for_each(|raw| classify(raw, true, &mut lines));
    finish(stanzas(&lines))
}

pub(crate) fn sung_count(stanzas: &[Stanza]) -> usize {
    stanzas.iter().map(|s| s.lines.len()).sum()
}

fn is_chorus(label: &str) -> bool {
    let word: String = label.chars().take_while(|c| c.is_alphabetic()).collect();
    CHORUS_WORDS.contains(&word.to_lowercase().as_str())
}

fn stanzas(lines: &[Line]) -> Vec<Stanza> {
    let mut out: Vec<Stanza> = Vec::new();
    let mut open = false;
    let chorus_came = |out: &[Stanza]| out.iter().any(|s| !s.lines.is_empty() && s.label.as_deref().is_some_and(is_chorus));
    for (at, line) in lines.iter().enumerate() {
        match line {
            Line::Blank => open = out.last().is_some_and(|s| s.lines.is_empty() && s.label.is_some() && !s.again),
            // Right under a verse and with nothing under itself, it asks for the chorus again.
            Line::Label(text)
                if is_chorus(text)
                    && at > 0
                    && matches!(lines[at - 1], Line::Sung(_))
                    && !matches!(lines.get(at + 1), Some(Line::Sung(_)))
                    && chorus_came(&out) =>
            {
                out.push(Stanza { label: Some(text.clone()), lines: Vec::new(), again: true });
                open = false;
            }
            Line::Label(text) => {
                match out.last_mut() {
                    Some(last) if last.lines.is_empty() && !last.again => last.label = Some(text.clone()),
                    _ => out.push(Stanza { label: Some(text.clone()), lines: Vec::new(), again: false }),
                }
                open = true;
            }
            Line::Sung(text) => {
                if !open || out.is_empty() {
                    out.push(Stanza { label: None, lines: Vec::new(), again: false });
                }
                open = true;
                if let Some(last) = out.last_mut() {
                    last.lines.push(text.clone());
                }
            }
            Line::Again => {
                if chorus_came(&out) {
                    out.push(Stanza { label: Some("Reff".to_string()), lines: Vec::new(), again: true });
                }
                open = false;
            }
            Line::Drop | Line::Break => {}
        }
    }
    out
}

/// Drops hymn verse numbers and trailing credits, each only when a check proves it.
fn finish(stanzas: Vec<Stanza>) -> Vec<Stanza> {
    let mut stanzas = cut_at_numbers(without_credits(stanzas));
    strip_verse_numbers(&mut stanzas);
    let mut stanzas = cut_at_translation(stanzas);
    name_verses(&mut stanzas);
    stanzas
}

/// Drops the credits over the words, and those and the way to the next song under them.
fn without_credits(mut stanzas: Vec<Stanza>) -> Vec<Stanza> {
    // "446. JUDUL" and its words are the next song of a book.
    if let Some(next) = stanzas.iter().skip(1).position(|stanza| stanza.lines.first().is_some_and(|line| is_pointer(line))) {
        stanzas.truncate(next + 1);
    }
    if stanzas.len() > 2 && stanzas.last().is_some_and(|last| last.label.is_none() && last.lines.len() == 1 && verse_number(&last.lines[0]).is_none() && last.lines[0].split(|c: char| !c.is_ascii_digit()).any(|number| number.len() > 1)) {
        stanzas.pop();
    }
    while let Some(last) = stanzas.last_mut() {
        while last.lines.last().is_some_and(|line| is_credit(line) || is_pointer(line) || is_other_book(line)) {
            last.lines.pop();
        }
        if last.lines.is_empty() && !last.again {
            stanzas.pop();
        } else {
            break;
        }
    }
    if let Some(first) = stanzas.first_mut() {
        let credits = first.lines.iter().take_while(|line| is_credit(line)).count();
        first.lines.drain(..credits);
    }
    stanzas.retain(|s| !s.lines.is_empty() || s.again);
    stanzas
}

/// Without the song's own name where it stands alone over the words.
pub(crate) fn without_title(mut stanzas: Vec<Stanza>, title: &str) -> Vec<Stanza> {
    let bare = |text: &str| normalize(text).replace(' ', "");
    let alone = stanzas.first().is_some_and(|first| first.lines.len() == 1 && bare(&first.lines[0]).contains(&bare(title)) && first.lines[0].chars().count() < title.chars().count() * 2 + 12);
    if alone && stanzas.len() > 1 && !title.is_empty() {
        let first = stanzas.remove(0);
        if stanzas[0].label.is_none() {
            stanzas[0].label = first.label;
        }
    }
    stanzas
}

/// A stanza for each verse where a page runs its numbered verses on without a blank line. The
/// numbers prove it: they count from 1 through the whole song.
fn cut_at_numbers(mut stanzas: Vec<Stanza>) -> Vec<Stanza> {
    let marked = |line: &String| verse_number(line).filter(|(_, marked, _)| *marked).map(|(number, ..)| number);
    // "85. Judul" over the first verse is the song's own number and name.
    if stanzas.first().and_then(|first| first.lines.first()).and_then(marked).is_some()
        && stanzas.iter().flat_map(|stanza| &stanza.lines).skip(1).take(2).any(|line| marked(line) == Some(1))
    {
        stanzas[0].lines.remove(0);
    }
    let numbers: Vec<u32> = stanzas.iter().flat_map(|stanza| &stanza.lines).filter_map(marked).collect();
    // The first verse may have lost its number; a page in two languages counts them twice.
    let begins = numbers.first() == Some(&2) && stanzas.first().is_some_and(|stanza| stanza.label.is_none() && stanza.lines.first().is_some_and(|line| marked(line).is_none()));
    let mut last = u32::from(begins);
    let counted = numbers.iter().all(|number| {
        // One number may be missing.
        let next = (last + 1..=last + 2).contains(number) || (*number == 1 && last > 1);
        last = *number;
        next
    });
    if numbers.len() + usize::from(begins) < 2 || !counted {
        return stanzas;
    }
    if begins {
        stanzas[0].lines[0].insert_str(0, "1. ");
    }
    let mut out: Vec<Stanza> = Vec::new();
    for stanza in stanzas {
        let Stanza { label, lines, again } = stanza;
        out.push(Stanza { label, lines: Vec::new(), again });
        for line in lines {
            if marked(&line).is_some() && out.last().is_some_and(|last| !last.lines.is_empty()) {
                out.push(Stanza { label: None, lines: Vec::new(), again: false });
            }
            if let Some(last) = out.last_mut() {
                last.lines.push(line);
            }
        }
    }
    out
}

/// Parts a verse from its Indonesian translation, which a regional hymn book prints right under it.
fn cut_at_translation(stanzas: Vec<Stanza>) -> Vec<Stanza> {
    // Verses of one length, and the last of them with the whole song in Indonesian under it.
    let verse = stanzas.first().map_or(0, |stanza| stanza.lines.len());
    let even = verse > 1 && stanzas.len() > 1 && stanzas[..stanzas.len() - 1].iter().all(|stanza| stanza.lines.len() == verse);
    let last = stanzas.len().saturating_sub(1);
    let sung = stanzas.iter().take(last).flat_map(|stanza| stanza.lines.iter().map(String::as_str)).collect::<Vec<_>>().join(" ");
    let mut out = Vec::new();
    for (place, mut stanza) in stanzas.into_iter().enumerate() {
        let theirs: Vec<bool> = stanza.lines.iter().map(|line| tongue(line) == Some(Tongue::Indonesian)).collect();
        let count = |of: &[bool], want: bool| of.iter().filter(|one| **one == want).count();
        let translated = |at: usize| tongue(&stanza.lines[at..].join(" ")) == Some(Tongue::Indonesian);
        let under = (even && place == last && stanza.lines.len() > verse * 2 && (regional(&sung) || (last > 1 && tongue(&sung).is_none())) && translated(verse)).then_some(verse);
        let best = (3..theirs.len().saturating_sub(2)).max_by_key(|at| (count(&theirs[..*at], false) + count(&theirs[*at..], true), theirs[*at]));
        let apart = |at: usize| {
            let (own, other) = if regional(&stanza.lines[..at].join(" ")) && translated(at) { (75, 40) } else { (90, 70) };
            count(&theirs[..at], false) * 100 >= at * own && count(&theirs[at..], true) * 100 >= (theirs.len() - at) * other
        };
        let tail = under.or_else(|| best.filter(|at| apart(*at))).map(|at| stanza.lines.split_off(at)).unwrap_or_default();
        // Words with no name under a named verse would be taken for more of it.
        let number = stanza.label.as_deref().and_then(|label| label.strip_prefix("Verse ")?.parse::<usize>().ok());
        out.push(stanza);
        let length = if verse > 1 && tail.len().is_multiple_of(verse) { verse } else { tail.len().max(1) };
        out.extend(tail.chunks(length).zip(1..).map(|(lines, next)| Stanza { label: number.map(|number| format!("Verse {}", number + next)), lines: lines.to_vec(), again: false }));
    }
    out
}

/// `Nama; PKJ 056 Judul`: the same tune in another hymn book.
fn is_other_book(line: &str) -> bool {
    let words: Vec<&str> = line.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    // "R.L.No.394"
    let initials = line.split(' ').any(|word| word.matches('.').count() >= 2 && word.starts_with(char::is_uppercase)) && line.ends_with(|c: char| c.is_ascii_digit());
    initials || words.windows(2).any(|pair| hymn_number(&format!("{} {}", pair[0], pair[1])).is_some() && pair[0].chars().all(char::is_uppercase))
}

/// `406. Judul` after the last verse, with an arrow or not: the way to the next song.
fn is_pointer(line: &str) -> bool {
    let bare = line.trim_start_matches(|c: char| !c.is_alphanumeric());
    let digits = bare.find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
    digits == 3 && bare[digits..].starts_with(". ")
}

fn is_credit(line: &str) -> bool {
    let lower = line.to_lowercase();
    // "Lagu William GT 1883": a year tells such a line from a sung one.
    let dated = || lower.split(|c: char| !c.is_ascii_digit()).any(|part| part.len() == 4 && part.starts_with('1'));
    CREDITS.iter().any(|word| lower.starts_with(word)) || (["lagu ", "syair "].iter().any(|word| lower.starts_with(word)) && dated())
}

/// The number a line begins with, whether `.` or `)` follows it, and where the words begin.
fn verse_number(line: &str) -> Option<(u32, bool, usize)> {
    let digits = line.find(|c: char| !c.is_ascii_digit())?;
    let (n, rest) = line.split_at(digits);
    let marked = rest.trim_start().starts_with(['.', ')']);
    let after = rest.trim_start_matches(['.', ')', ' ']);
    let gap = line.len() - after.len();
    ((1..=3).contains(&digits) && (marked || rest.starts_with(' ')) && after.chars().any(char::is_alphabetic)).then(|| (n.parse().unwrap_or(0), marked, gap))
}

/// `3. words` to `words` in every stanza that has a number, when those numbers run 1, 2, 3...
/// in order (a lone `1` needs a `.` or `)` after it), or only rise and each has its mark.
///
/// The number is the stanza's name where another stanza has one, or where all are numbered: a
/// verse with none under `Reff` reads as more of the chorus.
fn strip_verse_numbers(stanzas: &mut [Stanza]) {
    let found: Vec<(usize, u32, bool, usize)> = stanzas
        .iter()
        .enumerate()
        .filter_map(|(at, s)| s.lines.first().and_then(|l| verse_number(l)).filter(|(n, ..)| *n < 100).map(|(n, marked, gap)| (at, n, marked, gap)))
        .collect();
    let counted = found.iter().enumerate().all(|(i, (_, n, _, _))| *n as usize == i + 1);
    let rising = found.iter().all(|(_, _, marked, _)| *marked) && found.windows(2).all(|pair| pair[0].1 < pair[1].1);
    let proven = !found.is_empty() && ((counted && (found.len() > 1 || found[0].2)) || (rising && found.len() > 1));
    if proven {
        let named = stanzas.iter().any(|stanza| stanza.label.is_some()) || (found.len() > 1 && found.len() == stanzas.len());
        for (at, n, _, gap) in found {
            stanzas[at].lines[0] = stanzas[at].lines[0][gap..].to_string();
            if named && stanzas[at].label.is_none() {
                stanzas[at].label = Some(format!("Verse {n}"));
            }
        }
    }
}

/// On a page that names only its chorus, a stanza after the chorus is the next verse when it is
/// sung to the tune of the first; left without a name it would read as more of the chorus.
fn name_verses(stanzas: &mut [Stanza]) {
    let chorus = |stanza: &Stanza| stanza.label.as_deref().is_some_and(is_chorus);
    if !stanzas.iter().any(chorus) || stanzas.iter().any(|stanza| stanza.label.is_some() && !chorus(stanza)) {
        return;
    }
    let Some(first) = stanzas.iter().find(|stanza| stanza.label.is_none()).map(|stanza| stanza.lines.clone()) else { return };
    let mut number = 0;
    let mut before_chorus = true;
    for at in 0..stanzas.len() {
        if chorus(&stanzas[at]) {
            before_chorus = false;
            continue;
        }
        let sung_again = stanzas.get(at + 1).is_some_and(chorus);
        // What stands before the chorus is one verse, however many slides the page breaks it in.
        if before_chorus {
            if number == 0 {
                number = 1;
                stanzas[at].label = Some("Verse 1".to_string());
            }
        } else if sung_again || apart(&first, &stanzas[at].lines) <= ANOTHER_TUNE {
            number += 1;
            stanzas[at].label = Some(format!("Verse {number}"));
        }
    }
}

/// Stanzas as blank-line separated text; a label is a `[Reff]` line the song reader knows.
pub(crate) fn render(stanzas: &[Stanza]) -> String {
    let parts: Vec<String> = stanzas
        .iter()
        .map(|s| match &s.label {
            Some(label) => format!("[{label}]\n{}", s.lines.join("\n")),
            None => s.lines.join("\n"),
        })
        .collect();
    tidy(&parts.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str, trusted: bool) -> Vec<Line> {
        let mut out = Vec::new();
        text.lines().for_each(|l| classify(l, trusted, &mut out));
        out
    }

    #[test]
    fn a_repeat_direction_is_dropped_and_never_sung() {
        for line in ["Back to Reff", "Back to *, Reff", "Kembali ke Reff", "Ulangi reff 2x", "(Repeat chorus)", ">> kembali ke reff"] {
            assert_eq!(kinds(line, true), vec![Line::Again], "{line}");
        }
        assert_eq!(kinds("Repeat verse 1", true), vec![Line::Drop]);
        assert!(matches!(kinds("Repeat the sounding joy", true)[..], [Line::Sung(_)]));
        // A sung line that merely holds the words stays sung.
        assert!(matches!(kinds("Bawa aku kembali ke rumah-Mu", true)[..], [Line::Sung(_)]));
    }

    #[test]
    fn real_chord_shapes_parse_and_words_do_not() {
        for chord in ["C", "C7sus4", "Cm7b5", "Gadd9", "D/F#", "Bbmaj7", "F#m7", "Asus4", "Em", "G/B", "C#dim", "Abm", "Cmaj7", "E7#9", "D(add9)"] {
            assert!(is_chord(chord), "{chord}");
        }
        for word in ["Dia", "Aku", "Bad", "Add", "Cab", "God", "Be", "love", "am", "Gloria"] {
            assert!(!is_chord(word), "{word}");
        }
    }

    #[test]
    fn chord_lines_fall_by_space_ratio_or_chord_share() {
        assert!(is_chord_line("            C        Cmaj7"));
        assert!(is_chord_line("C Dm Em F G Am Bdim"));
        assert!(is_chord_line("G  D  tinggi"), "two of three words are chords");
        assert!(!is_chord_line("A Friend Goes Before"));
        assert!(!is_chord_line("Dia baik"));
        assert!(is_chord_line("N.C.") && is_chord_line("(2x)") && is_chord_line("x2") && is_chord_line("| C | G |"));
    }

    #[test]
    fn labels_noise_and_sung_lines_are_told_apart() {
        let lines = kinds("Intro : G D Am C\nReff:\n[Verse 1: Someone]\nBait 2\n-----\ne|--3--0--|\nCapo 2nd fret\n[ Mzm 104:1-7 ]\nBait pertama kali\nSumber: situs\nIntro", false);
        assert_eq!(
            lines,
            [
                Line::Blank,
                Line::Label("Reff".into()),
                Line::Label("Verse 1".into()),
                Line::Label("Bait 2".into()),
                Line::Drop,
                Line::Drop,
                Line::Drop,
                Line::Drop,
                Line::Sung("Bait pertama kali".into()),
                Line::Break,
                Line::Blank,
            ]
        );
        assert_eq!(kinds("((Chorus)) 3x
[Post-Chorus]
[Instrumentals]
(kata kata)", true), [Line::Label("Chorus".into()), Line::Label("Post-Chorus".into()), Line::Blank, Line::Sung("(kata kata)".into())]);
        assert_eq!(kinds("Reff: kata kata", true), [Line::Label("Reff".into()), Line::Sung("kata kata".into())]);
    }

    #[test]
    fn a_hymn_printed_without_blank_lines_is_cut_at_its_numbers() {
        let read = |text: &str| render(&trusted(text));
        assert_eq!(read("407. Judul Contoh\ndo = bes\n1. satu dua\ntiga\n2. empat lima\nenam\nLagu Contoh GT 1883\n<< 406. Lain 408. Lagi"), "[Verse 1]\nsatu dua\ntiga\n\n[Verse 2]\nempat lima\nenam");
        assert_eq!(read("1.\nsatu dua\ntiga\n2.\nempat lima\nR.L.569"), "[Verse 1]\nsatu dua\ntiga\n\n[Verse 2]\nempat lima");
        assert_eq!(read("Ciptaan. Nama Contoh\n\nTi - ka- ra- ko- mi, e min- tu\nsatu-satu dua"), "Tikarakomi, e mintu\nsatu-satu dua");
        assert_eq!(read("REEF. SATU DUA\nTIGA"), "[REEF]\nSATU DUA\nTIGA");
    }

    #[test]
    fn verse_numbers_go_only_when_they_run_in_order() {
        let mut lines = Vec::new();
        for text in ["1. Satu dua\ntiga empat", "", "Reff", "Lima enam", "", "2. Tujuh delapan", "", "3 Sembilan sepuluh"] {
            text.lines().for_each(|l| classify(l, true, &mut lines));
            if text.is_empty() {
                lines.push(Line::Blank);
            }
        }
        let done = finish(stanzas(&lines));
        assert_eq!(done[0].lines[0], "Satu dua");
        assert_eq!(done[2].lines[0], "Tujuh delapan");
        assert_eq!(done[3].lines[0], "Sembilan sepuluh");
        let mut odd = stanzas(&kinds("2 menjadi satu\n\n5 lagi disini", true));
        strip_verse_numbers(&mut odd);
        assert_eq!(odd[0].lines[0], "2 menjadi satu");
        let mut lone = stanzas(&kinds("1 Korintus kata\nbaris dua", true));
        strip_verse_numbers(&mut lone);
        assert_eq!(lone[0].lines[0], "1 Korintus kata");
    }

    #[test]
    fn a_translation_under_the_last_verse_is_verses_of_its_own() {
        let kept = trusted("1. Sim nu lamp ka hiji\nSing sing ku teh\n\n2. Lamp nu sim ka dua\nAnu teh sing sing\nKasih Tuhan yang pertama\nuntuk kami semua\nKasih Tuhan yang kedua\nuntuk kita semua");
        assert_eq!(kept.iter().map(|stanza| (stanza.label.as_deref(), stanza.lines.len())).collect::<Vec<_>>(), [(Some("Verse 1"), 2), (Some("Verse 2"), 2), (Some("Verse 3"), 2), (Some("Verse 4"), 2)]);
    }

    #[test]
    fn a_trailing_credit_goes_and_a_middle_one_stays() {
        let kept = trusted("Baris satu\nBaris dua\n\nCipt. Seseorang\nBaris tiga\n\n(c) Contoh Musik");
        assert_eq!(render(&kept), "Baris satu\nBaris dua\n\nCipt. Seseorang\nBaris tiga");
    }

    #[test]
    fn the_best_run_skips_menus_prose_and_chords() {
        let prose = "Artikel ini panjang sekali dan menjelaskan latar belakang lagu ini dengan banyak kalimat yang tidak dinyanyikan.";
        let text = format!("Beranda\nMasuk\n{prose}\nBaris satu\nG D\nBaris dua\n\nReff\nBaris tiga\nBaris empat\n{prose}\nSatu\nDua");
        let run = best_run(&text).unwrap();
        assert_eq!(render(&run), "[Verse 1]\nBaris satu\nBaris dua\n\n[Reff]\nBaris tiga\nBaris empat");
        assert_eq!(best_run("Satu\nDua\nTiga"), None);
    }
}

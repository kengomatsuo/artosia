//! Spelling of song words that come from the web, in Indonesian and English.
//!
//! Lyrics pages are typed by hand: `gerbangNya` where Indonesian spelling (EYD) writes
//! `gerbang-Nya`, `Sbab` for the sung `S'bab`, `didalam` for `di dalam`. [`mend`] rewrites only
//! what a rule or the checked list in `assets/misspelt.txt` is sure of. A guess by the nearest
//! known word was measured on 8,000 songs and is not used: most of what it changed was right
//! (`makam`, `chanted`).
//!
//! A stanza is mended only in the language it is written in, so the words of a Batak or Nias
//! song are never read as misspelt Indonesian. Syllables are never added or taken away: a
//! vowel left out for the tune gets its apostrophe, not its vowel.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tongue {
    Indonesian,
    English,
}

/// Words of the grammar and of worship that nearly every stanza has, and the other language has not.
const INDONESIAN: &str = "yang dan di ke dari tuhan yesus engkau kau aku ku mu dalam bagi untuk dengan hatiku hidupku allah bapa kasih segala kami kita akan pada tak tiada bila semua oleh roh kudus hanya sungguh ini itu ada kar'na s'lalu t'lah 'ku tidak padamu bagimu namamu namanya dia";
const ENGLISH: &str = "the and you your my me i of to is in for with all we our lord god jesus on be will are his he that it love holy from when this have thy thee";

/// English words no language of Indonesia has: "i", "in", "do" and "me" are Batak too.
const ENGLISH_ALONE: &str = "the and you your lord god of love is with for this";
/// Small words of the Batak languages, Nias, Javanese, Sundanese and Toraja, which share many
/// others with Indonesian.
const REGIONAL: &str = "ma do ni pe na sai au ho hita hami ham in on i si bai bani tu dohot ale sian ing kang lan sing gusti kula paduka wonten punika nu anu ka sareng jeung anjeun abdi teh kana ba wa ya'o yaugo si'o khoma khoda to tu te pa puang lako anna nasang kumua dibata kam bas man kai ras";

/// Places and times `di` and `ke` stand apart from. Verbs such as `disalib` and `dibawa` are not here.
const PLACES: &str = "atas dalam sini sana situ mana bumi surga sorga hati tengah tengah-tengah depan hadapan hadirat bawah antara dunia langit setiap tiap sisi samping dekat dekatku dekatmu dekatnya seluruh segala luar belakang puncak saat waktu tempat rumah jalan kaki hidup jiwa takhta tangan kayu belakang tepi ujung";

/// Names written with a capital wherever they stand.
const NAMES: &str = "yesus kristus tuhan allah jesus christ";

fn set(words: &'static str) -> HashSet<&'static str> {
    words.split_whitespace().collect()
}

fn lexicon(tongue: Tongue) -> &'static HashSet<&'static str> {
    static BOTH: OnceLock<[HashSet<&'static str>; 2]> = OnceLock::new();
    &BOTH.get_or_init(|| [set(INDONESIAN), set(ENGLISH)])[tongue as usize]
}

/// `wrong right` a line, under `[id]` and `[en]`.
fn misspelt(tongue: Tongue) -> &'static HashMap<&'static str, &'static str> {
    static BOTH: OnceLock<[HashMap<&'static str, &'static str>; 2]> = OnceLock::new();
    &BOTH.get_or_init(|| {
        let text = include_str!("../assets/misspelt.txt");
        let (id, en) = text.split_once("[en]").unwrap_or((text, ""));
        [id, en].map(|part| part.lines().filter(|line| !line.starts_with(['#', '['])).filter_map(|line| line.trim().split_once(' ')).collect())
    })[tongue as usize]
}

/// Indonesian words with `e` as their second letter, the vowel singers leave out.
fn with_e() -> &'static HashSet<&'static str> {
    static WORDS: OnceLock<HashSet<&'static str>> = OnceLock::new();
    WORDS.get_or_init(|| set(include_str!("../assets/words-with-e.txt")))
}

fn words(text: &str) -> impl Iterator<Item = String> {
    text.split(|c: char| !(c.is_alphabetic() || is_apostrophe(c))).filter(|word| word.chars().any(char::is_alphabetic)).map(|word| straight(&word.to_lowercase()))
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’' | '‘' | '`' | '´')
}

fn straight(word: &str) -> String {
    word.chars().map(|c| if is_apostrophe(c) { '\'' } else { c }).collect()
}

/// How many words there are, how many belong to each language's own common words, and how many
/// to a regional language's.
fn shares(text: &str) -> (usize, [usize; 3]) {
    static OTHERS: OnceLock<HashSet<&'static str>> = OnceLock::new();
    let others = OTHERS.get_or_init(|| set(REGIONAL));
    let mut hits = [0; 3];
    let mut count = 0;
    for word in words(text) {
        count += 1;
        hits[2] += usize::from(others.contains(word.as_str()));
        for tongue in [Tongue::Indonesian, Tongue::English] {
            let own = lexicon(tongue);
            let stem = || word.strip_suffix("nya").or_else(|| word.strip_suffix("mu")).or_else(|| word.strip_suffix("ku"));
            hits[tongue as usize] += usize::from(own.contains(word.as_str()) || (tongue == Tongue::Indonesian && stem().is_some_and(|stem| own.contains(stem))));
        }
    }
    (count, hits)
}

/// The language some words are in, when it is Indonesian or English beyond doubt.
pub fn tongue(text: &str) -> Option<Tongue> {
    let (count, [id, en, other]) = shares(text);
    let clear = |own: usize, other: usize| count >= 3 && own * 8 >= count && own > other * 2;
    if clear(id, en.max(other)) {
        Some(Tongue::Indonesian)
    } else if clear(en, id) && words(text).any(|word| ENGLISH_ALONE.split(' ').any(|own| own == word)) {
        Some(Tongue::English)
    } else {
        None
    }
}

/// Whether some words are in a regional language of Indonesia beyond doubt.
pub fn regional(text: &str) -> bool {
    let (count, [id, _, other]) = shares(text);
    count >= 3 && other * 10 >= count && other > id * 2
}

/// One word or pair of words spelt anew.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub was: String,
    pub now: String,
}

/// `text` with its spelling mended, and what was changed, each change once.
pub fn mend(text: &str) -> (String, Vec<Fix>) {
    let mut fixes: Vec<Fix> = Vec::new();
    let quiet = without_shouting(text);
    let text = quiet.as_deref().unwrap_or(text);
    let stanzas: Vec<String> = text
        .split("\n\n")
        .map(|stanza| match tongue(stanza) {
            Some(tongue) => stanza.split('\n').map(|line| if line.starts_with('[') { line.to_string() } else { mend_line(line, tongue, &mut fixes) }).collect::<Vec<_>>().join("\n"),
            None => stanza.to_string(),
        })
        .collect();
    (stanzas.join("\n\n"), fixes)
}

/// A title in the spelling of its song: a title alone is too short to say its language.
pub fn mend_title(title: &str, song: &str) -> String {
    let mut fixes = Vec::new();
    match tongue(title).or_else(|| tongue(song)) {
        Some(tongue) => mend_line(title, tongue, &mut fixes),
        None => title.to_string(),
    }
}

fn mend_line(line: &str, tongue: Tongue, fixes: &mut Vec<Fix>) -> String {
    let mut out: Vec<String> = Vec::new();
    for token in spaced(line).split_whitespace() {
        let start = token.find(char::is_alphabetic).unwrap_or(token.len());
        let end = token.rfind(char::is_alphabetic).map_or(start, |at| at + token[at..].chars().next().map_or(0, char::len_utf8));
        // An apostrophe before a word is part of it: 'ku.
        let word = &token[start..end];
        // "hadirat Nya" is one word.
        if tongue == Tongue::Indonesian
            && start == 0
            && matches!(word, "Nya" | "Mu")
            && let Some(before) = out.last_mut().filter(|before| before.ends_with(|c: char| c.is_ascii_lowercase()))
        {
            let last = before.rsplit(' ').next().unwrap_or(before).to_string();
            note(fixes, &format!("{last} {word}"), &format!("{last}-{word}"));
            before.push('-');
            before.push_str(token);
            continue;
        }
        let now = mend_word(word, tongue);
        if now != word {
            note(fixes, word, &now);
        }
        out.push(format!("{}{now}{}", &token[..start], &token[end..]));
    }
    out.join(" ")
}

fn note(fixes: &mut Vec<Fix>, was: &str, now: &str) {
    if !fixes.iter().any(|fix| fix.was == was) {
        fixes.push(Fix { was: was.to_string(), now: now.to_string() });
    }
}

/// A space after a comma or full stop that has a word on both sides, and none before one.
fn spaced(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len() + 4);
    for (at, &c) in chars.iter().enumerate() {
        if c == ' ' && matches!(chars.get(at + 1), Some(',' | ';' | '!' | '?')) && at > 0 && chars[at - 1].is_alphabetic() {
            continue;
        }
        out.push(c);
        let whole = |from: usize, step: isize| (0..3).all(|n| chars.get(from.wrapping_add_signed(step * n)).is_some_and(|c| c.is_alphabetic()));
        if matches!(c, ',' | ';' | '!' | '?' | '.') && at > 0 && whole(at + 1, 1) && (c != '.' || whole(at - 1, -1)) && chars[at - 1].is_alphabetic() {
            out.push(' ');
        }
    }
    out
}

fn mend_word(word: &str, tongue: Tongue) -> String {
    let lower = straight(&word.to_lowercase());
    if let Some(right) = misspelt(tongue).get(lower.as_str()) {
        return as_cased(word, right);
    }
    // kemulian-Nya
    if let Some((head, tail)) = word.split_once('-')
        && let Some(right) = misspelt(tongue).get(straight(&head.to_lowercase()).as_str())
    {
        return format!("{}-{tail}", as_cased(head, right));
    }
    if tongue == Tongue::English {
        return if word == "i" { "I".to_string() } else { named(word) };
    }
    // An apostrophe that a site stored in another alphabet: `ëku`.
    if let Some(rest) = word.strip_prefix('ë') {
        return format!("'{}", mend_word(rest, tongue));
    }
    if let Some(at) = god_ending(word) {
        return format!("{}-{}", mend_word(&word[..at], tongue), &word[at..]);
    }
    let stem = |rest: &str| {
        let places = set_of_places();
        places.contains(rest) || ["ku", "mu", "nya"].iter().any(|ending| rest.strip_suffix(ending).is_some_and(|stem| places.contains(stem)))
    };
    // `keluar`, to go out, is a word of its own.
    if let Some(rest) = lower.strip_prefix("di").or_else(|| lower.strip_prefix("ke").filter(|rest| *rest != "luar"))
        && stem(rest)
        && word.is_ascii()
    {
        return format!("{} {}", &word[..2], &word[2..]);
    }
    elided(word, &lower).unwrap_or_else(|| named(word))
}

fn set_of_places() -> &'static HashSet<&'static str> {
    static WORDS: OnceLock<HashSet<&'static str>> = OnceLock::new();
    WORDS.get_or_init(|| set(PLACES))
}

fn named(word: &str) -> String {
    if word.starts_with(char::is_lowercase) && NAMES.split(' ').any(|name| name == word) { capital(word) } else { word.to_string() }
}

/// Where `Nya`, `Mu` or `Ku` for God begins at the end of a word written without its hyphen.
fn god_ending(word: &str) -> Option<usize> {
    let base = ["lah", "kah", "pun"].iter().find_map(|particle| word.strip_suffix(particle)).unwrap_or(word);
    ["Nya", "Mu", "Ku"].iter().filter_map(|ending| base.strip_suffix(ending)).find(|before| before.chars().count() >= 2 && before.ends_with(char::is_lowercase)).map(str::len)
}

/// `Sbab` as `S'bab`: a sung word without its first `e`. Where the consonants left cannot be
/// sung together (`mmberi`), the `e` was only not typed and comes back.
fn elided(word: &str, lower: &str) -> Option<String> {
    let letters: Vec<char> = lower.chars().collect();
    let consonant = |at: usize| letters.get(at).is_some_and(|c| c.is_ascii_lowercase() && !"aeiou".contains(*c));
    // `ngeri` is a word: `ng` and `ny` begin one as they are.
    if !(consonant(0) && consonant(1)) || lower.starts_with("ng") || lower.starts_with("ny") || !with_e().contains(format!("{}e{}", letters[0], &lower[1..]).as_str()) {
        return None;
    }
    let sung = !consonant(2) || (letters[1] == 'n' && matches!(letters[2], 'g' | 'y') && !consonant(3));
    Some(format!("{}{}{}", &word[..1], if sung { "'" } else { "e" }, &word[1..]))
}

fn capital(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// `right` with the capitals of `word`.
fn as_cased(word: &str, right: &str) -> String {
    if word.chars().count() > 1 && word.chars().all(|c| !c.is_lowercase()) {
        right.to_uppercase()
    } else if word.starts_with(char::is_uppercase) {
        capital(right)
    } else {
        right.to_string()
    }
}

/// A song typed all in capitals, written as sentences. Indonesian keeps its capitals when no
/// hyphen says which `-MU` and `-NYA` mean God.
fn without_shouting(text: &str) -> Option<String> {
    let sung = || text.lines().filter(|line| !line.starts_with('['));
    let (upper, all) = sung().flat_map(str::chars).filter(|c| c.is_alphabetic()).fold((0, 0), |(upper, all), c| (upper + usize::from(c.is_uppercase()), all + 1));
    if all < 40 || upper * 10 < all * 9 {
        return None;
    }
    let lower = text.to_lowercase();
    let known = tongue(&lower)?;
    if known == Tongue::Indonesian && !["-mu", "-nya", "-ku"].iter().any(|ending| lower.contains(ending)) && words(&lower).any(|word| word.ends_with("mu") || word.ends_with("nya")) {
        return None;
    }
    let names = ["tuhan", "yesus", "allah", "kristus", "jesus", "christ", "god", "lord", "bapa", "roh", "kudus", "haleluya", "hallelujah", "i"];
    let lines = text.lines().map(|line| {
        if line.starts_with('[') {
            return line.to_string();
        }
        let line = line.to_lowercase();
        let mut out = String::with_capacity(line.len());
        let mut first = true;
        for part in line.split_inclusive(|c: char| !(c.is_alphabetic() || is_apostrophe(c))) {
            let word = part.trim_end_matches(|c: char| !c.is_alphabetic());
            let own = known == Tongue::Indonesian && out.ends_with('-') && matches!(word, "mu" | "nya" | "ku");
            let head = first && word.chars().any(char::is_alphabetic);
            if own || head || names.contains(&word) && (word != "i" || known == Tongue::English) {
                let at = part.find(char::is_alphabetic).unwrap_or(0);
                out.push_str(&part[..at]);
                out.push_str(&capital(&part[at..]));
            } else {
                out.push_str(part);
            }
            first &= !head;
        }
        out
    });
    Some(lines.collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mended(text: &str) -> String {
        mend(text).0
    }

    #[test]
    fn indonesian_is_written_as_eyd_writes_it_and_sung_as_it_was() {
        for (page, right) in [
            ("Ku masuk gerbangNya dengan syukur di hatiku", "Ku masuk gerbang-Nya dengan syukur di hatiku"),
            ("Sbab Tuhan baik, pnuh kasihMulah aku", "S'bab Tuhan baik, p'nuh kasih-Mulah aku"),
            ("Aku di hadirat Nya, didalam rumahMu", "Aku di hadirat-Nya, di dalam rumah-Mu"),
            ("Dia disalib dan dibawa ke atas bagi kita", "Dia disalib dan dibawa ke atas bagi kita"),
            ("Di jalan yang ngeri ëku dan Tuhan", "Di jalan yang ngeri 'ku dan Tuhan"),
            ("Sunggu besar kemulian-Nya bagi kita", "Sungguh besar kemuliaan-Nya bagi kita"),
            ("Aku mmberi yang terbaik bagi yesus", "Aku memberi yang terbaik bagi Yesus"),
        ] {
            assert_eq!(mended(page), right);
        }
    }

    #[test]
    fn another_language_is_left_as_it_is_written() {
        let batak = "Sai puji ma Debata\nSiala asi ni rohaNa\nSlamat ma hita saluhutna";
        assert_eq!(mend(batak), (batak.to_string(), Vec::new()));
    }

    #[test]
    fn each_change_is_told_once() {
        let (_, fixes) = mend("Kasih-Mu Tuhan bagiku, namaMu\nnamaMu di hatiku Tuhan");
        assert_eq!(fixes, [Fix { was: "namaMu".into(), now: "nama-Mu".into() }]);
    }

    #[test]
    fn a_song_in_capitals_is_written_as_sentences_when_its_hyphens_say_who_is_meant() {
        assert_eq!(mended("AKU DATANG KEPADA-MU YA TUHAN\nDI HATIKU HANYA ADA KASIH-MU"), "Aku datang kepada-Mu ya Tuhan\nDi hatiku hanya ada kasih-Mu");
        let unsure = "AKU DATANG KEPADAMU YA TUHAN\nDI HATIKU HANYA ADA KASIHMU";
        assert_eq!(mended(unsure), unsure);
    }
}

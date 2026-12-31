//! Proposed section marks for lyrics that have none.
//!
//! A song's words are plain text with marker lines (`[1]`, `[chorus]`). Words pasted from a
//! song sheet or fetched from the web have no markers, so the whole song is one run of verses
//! and nothing can jump to the chorus. [`propose`] reads the text and says what every stanza
//! would be, and [`Proposal::changes`] turns that into the marker lines to write. Nothing is
//! written by this module: a person presses a button first.
//!
//! A stanza is a run of lines parted from the next by a blank line. The rules, in this order:
//!
//! 1. **A name the writer put in the text is read.** A line of its own such as `Reff`,
//!    `Bait 2`, `Chorus:`, `Bridge` or `[chorus]` marks the stanza under it, and so does a name
//!    before the first line (`Reff: words`). These are the words `heading` knows, which include
//!    the Indonesian ones a volunteer types (`reff`, `bait`, `ayat`, `jembatan`, `pembuka`,
//!    `penutup`). The proposal says so with [`Basis::Named`], and a name before the first line
//!    is the only one it rewrites.
//! 2. **A stanza that comes back word for word is the chorus.** Case, punctuation and spacing
//!    are ignored. When several stanzas repeat, the one sung most often is the chorus, the
//!    earliest on a tie. A stanza that repeats a stanza marked by hand takes that stanza's mark.
//! 3. **Sung once, the chorus is the stanza that says the title or is sung to another pattern**, when no
//!    stanza repeats or is named and the signs together make it likely (`likely_chorus`). A page that gives the song in two languages one
//!    after the other has a chorus in each, at the same place.
//! 4. **A short stanza that comes once late in the song is a bridge**, when the song has a
//!    chorus and at least four stanzas: it has fewer lines than the median of the stanzas sung once
//!    and starts in the last third. Only the first such stanza is a bridge.
//! 5. **The rest are verses, numbered in the order they come.** A verse that repeats an earlier
//!    verse keeps its number. A number a mark in the text already uses is skipped, so the
//!    proposal fits around it.
//!
//! A stanza that is already under a mark keeps it. After a mark, a stanza with none is one of
//! that mark's slides (that is how `parse_lyrics` reads it), unless fewer than half of the
//! stanzas are marked: then the text is mostly unmarked, and each unmarked stanza is proposed
//! for. A stanza before the first mark is always proposed for.
//!
//! Lines that end every stanza alike are the chorus written out after each verse: they are cut
//! off as stanzas of their own before the rules run.
//!
//! What it cannot tell: a pre-chorus from a verse (neither repeats on its own), an intro or an
//! ending from a bridge or a verse, a chorus sung once that neither says the title nor differs
//! from the verses in shape, a chorus whose second singing is
//! worded differently, and a repeated verse from a chorus when the verse is sung more often.
//! Those come out as verses, and the person picks the right kind for the stanza.

use std::collections::{HashMap, HashSet};

use crate::song::{SectionKind, Tag, heading, is_note, words_key};
use crate::spelling::tongue;
use crate::text::normalize;

/// Why a stanza has its tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basis {
    /// A marker line already in the text, such as `[chorus]`.
    Marked,
    /// A name the writer put in the text: `Reff`, `Bait 2`, `Chorus:`.
    Named,
    /// The stanza is sung again word for word.
    Repeat,
    /// The one later stanza that says the title.
    Title,
    /// Its syllables run differently from the verses, which are alike.
    Shape,
    /// A short stanza that comes once, late in the song.
    Bridge,
    /// The next verse in order.
    Order,
}

/// One stanza and the tag it has or would get.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stanza {
    pub tag: Tag,
    pub basis: Basis,
    /// Byte offset of the stanza's first line, which is its marker line when it has one.
    pub start: usize,
    /// Byte offset just after the stanza's last line, before its line break.
    pub end: usize,
    /// How many lyric lines it has.
    pub lines: usize,
    /// A written name before the first line, in bytes up to and including the colon and the
    /// spaces after it: the part the marker replaces.
    prefix: Option<usize>,
    key: String,
}

impl Stanza {
    /// The stanza has no marker line yet: writing the proposal adds one.
    pub fn is_pending(&self) -> bool {
        !matches!(self.basis, Basis::Marked | Basis::Named) || self.prefix.is_some()
    }

    /// The stanza has no mark of any kind, so the person may choose one for it.
    pub fn is_unmarked(&self) -> bool {
        !matches!(self.basis, Basis::Marked | Basis::Named)
    }
}

/// One edit of the text: replace `remove` bytes at `at` with `insert`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub at: usize,
    pub remove: usize,
    pub insert: String,
}

/// What every stanza of a text would be.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Proposal {
    pub stanzas: Vec<Stanza>,
}

struct Raw {
    start: usize,
    end: usize,
    mark: Option<(Tag, Basis)>,
    prefix: Option<usize>,
    body: Vec<String>,
    /// Where each line of `body` starts and ends in the text.
    at: Vec<(usize, usize)>,
    /// Only a marker line so far; lyric lines after a blank line still belong to it.
    heading_only: bool,
}

/// `Reff: words` read as a name and the words after it.
fn name_before_words(line: &str) -> Option<(Tag, usize)> {
    let colon = line.find(':')?;
    let rest = line[colon + 1..].trim_start();
    if rest.is_empty() || line[..colon].trim().is_empty() {
        return None;
    }
    let tag = heading(&line[..colon])?;
    Some((tag, line.len() - rest.len()))
}

fn split_stanzas(text: &str) -> Vec<Raw> {
    let mut raws: Vec<Raw> = Vec::new();
    let mut gap = false;
    let mut at = 0;
    for full in text.split_inclusive('\n') {
        let start = at;
        at += full.len();
        let line = full.trim_end_matches(['\n', '\r']);
        let end = start + line.len();
        if line.trim().is_empty() {
            gap = true;
            continue;
        }
        if let Some(tag) = heading(line) {
            let basis = if line.trim_start().starts_with(['[', '(']) { Basis::Marked } else { Basis::Named };
            raws.push(Raw { start, end, mark: Some((tag, basis)), prefix: None, body: Vec::new(), at: Vec::new(), heading_only: true });
            gap = false;
            continue;
        }
        // A note such as "(x2)" or "[All]" is no line of a stanza and starts none.
        if is_note(line) {
            continue;
        }
        let continues = match raws.last() {
            Some(last) => !gap || last.heading_only,
            None => false,
        };
        if let (true, Some(last)) = (continues, raws.last_mut()) {
            last.body.push(line.trim().to_string());
            last.at.push((start, end));
            last.end = end;
            last.heading_only = false;
        } else {
            let mut raw = Raw { start, end, mark: None, prefix: None, body: vec![line.trim().to_string()], at: vec![(start, end)], heading_only: false };
            if let Some((tag, prefix)) = name_before_words(line) {
                raw.mark = Some((tag, Basis::Named));
                raw.prefix = Some(prefix);
                raw.body = vec![line[prefix..].trim().to_string()];
            }
            raws.push(raw);
        }
        gap = false;
    }
    raws.retain(|raw| !raw.body.is_empty());
    raws
}

/// Fewer lines than this at the end of every stanza are a line the verses share, not a chorus.
const FEWEST_SHARED: usize = 2;

/// Cuts off the lines every stanza ends with: a chorus written out after each verse.
fn cut_shared_ending(raws: Vec<Raw>) -> Vec<Raw> {
    let shortest = raws.iter().map(|raw| raw.body.len()).min().unwrap_or(0);
    if raws.len() < 2 || raws.iter().any(|raw| raw.mark.is_some()) {
        return raws;
    }
    let same = |back: usize| {
        let key = |raw: &Raw| words_key(&raw.body[raw.body.len() - back..][..1]);
        let first = key(&raws[0]);
        raws.iter().all(|raw| key(raw) == first)
    };
    let shared = (1..shortest).take_while(|back| same(*back)).count();
    // Stanzas that are all one stanza, or verses of one line, have no such ending.
    if shared < FEWEST_SHARED || shortest - shared < FEWEST_SHARED {
        return raws;
    }
    raws.into_iter()
        .flat_map(|mut verse| {
            let from = verse.body.len() - shared;
            let (body, at) = (verse.body.split_off(from), verse.at.split_off(from));
            let end = std::mem::replace(&mut verse.end, verse.at[from - 1].1);
            let chorus = Raw { start: at[0].0, end, mark: None, prefix: None, body, at, heading_only: false };
            [verse, chorus]
        })
        .collect()
}

/// A title as words only: without its number in a hymn book, and cut where a second name, a
/// singer or a note begins.
fn title_keys(title: &str) -> Vec<String> {
    let title = book_number(title).map_or(title, |end| &title[end..]);
    let parts = title.split(['(', '-', '|', '"', '\u{2013}', '\u{201c}', '\u{201d}', ':']);
    // Shorter than this it is a word any verse may say.
    parts.map(words_only).filter(|key| key.chars().count() >= 5).collect()
}

/// Where the name begins in a title that opens with its book and number, such as `KJ. 258 - `.
fn book_number(title: &str) -> Option<usize> {
    let book = title.find(|c: char| !(c.is_ascii_alphabetic() || c == '.')).filter(|end| (2..=5).contains(end))?;
    let from = book + (title[book..].len() - title[book..].trim_start().len());
    let digits = from + title[from..].find(|c: char| !c.is_ascii_digit()).filter(|count| *count > 0)?;
    let letter = title[digits..].strip_prefix(|c: char| c.is_ascii_lowercase()).unwrap_or(&title[digits..]);
    let rest = letter.trim_start().strip_prefix(['.', '-'])?;
    Some(title.len() - rest.trim_start().len())
}

/// Letters and digits alone, without accents.
fn words_only(text: &str) -> String {
    normalize(text).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// How far two stanzas are from being sung to the same tune, from 0 up: the syllables that differ
/// line by line, as a share of the longer one's. Verses of one song were 0.04 to 0.2 apart.
pub fn apart(a: &[String], b: &[String]) -> f32 {
    let count = |lines: &[String]| lines.iter().map(|line| syllables(line) as i32).collect::<Vec<_>>();
    let (a, b) = (count(a), count(b));
    let (one, other) = (a.iter().sum::<i32>(), b.iter().sum::<i32>());
    let longer = one.max(other).max(1) as f32;
    if a.len() == b.len() {
        a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum::<i32>() as f32 / longer
    } else {
        ANOTHER_TUNE + (one - other).abs() as f32 / longer
    }
}

/// Stanzas further apart than this are not verses of one tune.
pub const ANOTHER_TUNE: f32 = 0.15;

/// Close enough for comparing two stanzas of one language: a vowel is a syllable, a pair such as
/// `ai` that ends a word is one, and a letter of a script without vowels is one.
fn syllables(line: &str) -> usize {
    let vowel = |c: char| "aeiouy".contains(c);
    line.to_lowercase()
        .split(|c: char| !(c.is_alphabetic() || c == '\'' || c == '\u{2019}'))
        .filter(|word| word.chars().any(char::is_alphabetic))
        .map(|word| {
            if !word.chars().any(|c| c.is_ascii_alphabetic()) {
                return word.chars().count();
            }
            let vowels = word.chars().filter(|c| vowel(*c)).count();
            vowels.saturating_sub(usize::from(word.ends_with("ai") || word.ends_with("au"))).max(1)
        })
        .sum()
}

/// The chorus of a song that sings it only once on the page, one for each language of the page.
fn sung_once(raws: &[Raw], title: &str) -> Vec<(usize, Basis)> {
    let tongues: Vec<_> = raws.iter().map(|raw| tongue(&raw.body.join("\n"))).collect();
    let half = raws.len() / 2;
    let twice = raws.len() >= 4 && raws.len().is_multiple_of(2) && tongues[..half].iter().all(|one| one.is_some() && *one == tongues[0]) && tongues[half..].iter().all(|one| one.is_some() && *one == tongues[half]) && tongues[0] != tongues[half];
    let size = if twice { half } else { raws.len() };
    let blocks = (0..raws.len()).step_by(size.max(1));
    let found = blocks.clone().find_map(|from| likely_chorus(&raws[from..from + size], title));
    found.map_or(Vec::new(), |(at, basis)| blocks.map(|from| (from + at, basis)).collect())
}

/// More stanzas than this are several songs on one page.
const MOST_STANZAS: usize = 12;

/// The chorus is named only when it is this likely.
const SURE: f32 = 0.7;

/// The stanza that is the chorus, when the signs make it likely enough.
///
/// Every sign has a weight learnt from songs whose pages name their parts
/// (`artosia-lyrics/README.md`); the likelihoods of all stanzas and of "none of them" add up to one.
fn likely_chorus(raws: &[Raw], title: &str) -> Option<(usize, Basis)> {
    let count = raws.len();
    if !(2..=MOST_STANZAS).contains(&count) {
        return None;
    }
    let names = title_keys(title);
    let named_by: HashSet<String> = normalize(title).split(|c: char| !c.is_alphanumeric()).filter(|word| word.chars().count() > 2).map(str::to_string).collect();
    let said: Vec<String> = raws.iter().map(|raw| words_only(&raw.body.join(" "))).collect();
    let says_title: Vec<bool> = said.iter().map(|said| names.iter().any(|name| said.contains(name.as_str()))).collect();
    let title_share: Vec<f32> = raws
        .iter()
        .map(|raw| {
            let text = normalize(&raw.body.join(" "));
            let words: HashSet<&str> = text.split(|c: char| !c.is_alphanumeric()).collect();
            named_by.iter().filter(|word| words.contains(word.as_str())).count() as f32 / named_by.len().max(1) as f32
        })
        .collect();
    let sung: Vec<f32> = raws.iter().map(|raw| raw.body.iter().map(|line| syllables(line)).sum::<usize>().max(1) as f32).collect();
    // Lines that begin with the same two words as another line of the stanza.
    let echoes: Vec<f32> = raws
        .iter()
        .map(|raw| {
            let begins: HashSet<String> = raw.body.iter().map(|line| normalize(line).split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).take(2).collect::<Vec<_>>().join(" ")).collect();
            1.0 - begins.len() as f32 / raw.body.len().max(1) as f32
        })
        .collect();
    let far = |a: usize, b: usize| apart(&raws[a].body, &raws[b].body);
    let yes = |sign: bool| f32::from(u8::from(sign));
    let weigh = |at: usize| {
        let place = match (count, at) {
            (_, 0) => PLACE_FIRST,
            (2, _) => PLACE_SECOND_OF_TWO,
            (3, _) => PLACE_IN_THREE[at - 1],
            (4, _) => PLACE_IN_FOUR[at - 1],
            (_, 1..=3) => PLACE_IN_MORE[at - 1],
            _ => PLACE_LATE,
        };
        let others: Vec<usize> = (0..count).filter(|other| *other != at).collect();
        let nearest = others.iter().map(|other| far(*other, at)).fold(1.0, f32::min);
        // How alike the two most alike of the other stanzas are: the verses, when this is the chorus.
        let verses = others.iter().flat_map(|a| others.iter().filter(move |b| a < *b).map(move |b| (*a, *b))).map(|(a, b)| far(a, b)).fold(1.0, f32::min);
        let verses = if count > 2 { verses } else { 0.5 };
        let most_elsewhere = others.iter().map(|other| title_share[*other]).fold(0.0, f32::max);
        let later = at > 0;
        let signs = [
            (yes(count > 4 && at == count - 1), LAST),
            (yes(says_title[at]), SAYS_TITLE),
            (yes(says_title[at] && says_title.iter().filter(|says| **says).count() == 1), ALONE_SAYS_TITLE),
            (title_share[at] - most_elsewhere, TITLE_WORDS),
            (yes(later && says_title[0]), FIRST_SAYS_TITLE),
            (nearest, UNLIKE_OTHERS),
            (verses, OTHERS_UNLIKE),
            (yes(count > 2 && nearest > ANOTHER_TUNE && verses <= ANOTHER_TUNE), ALONE_UNLIKE),
            (yes(later && raws[at].body.len() == raws[0].body.len()), AS_MANY_LINES),
            (yes(later && far(0, at) <= 0.1), LIKE_FIRST),
            (if later { (sung[at] / sung[0]).ln().clamp(-1.0, 1.0) } else { 0.0 }, LONGER),
            (echoes[at] - if later { echoes[0] } else { 0.0 }, MORE_ECHOES),
            (echoes[at], ECHOES),
            (yes(["haleluya", "halleluya", "haleluja", "halleluja", "hosana", "hosian"].iter().any(|praise| said[at].contains(praise))), PRAISE),
        ];
        (place + signs.iter().map(|(sign, weight)| sign * weight).sum::<f32>()).exp()
    };
    let weights: Vec<f32> = (0..count).map(weigh).collect();
    let none = (NONE + NONE_BY_COUNT[count.min(5) - 2]).exp();
    let (at, best) = weights.iter().copied().enumerate().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let basis = if says_title[at] { Basis::Title } else { Basis::Shape };
    (best / (none + weights.iter().sum::<f32>()) >= SURE).then_some((at, basis))
}

/// The weights `likely_chorus` adds, as learnt; a sign above zero speaks for the chorus.
const PLACE_FIRST: f32 = -4.35;
const PLACE_SECOND_OF_TWO: f32 = 1.93;
const PLACE_LATE: f32 = -0.87;
const LAST: f32 = -0.88;
const SAYS_TITLE: f32 = 0.54;
const ALONE_SAYS_TITLE: f32 = 1.00;
const TITLE_WORDS: f32 = 0.90;
const FIRST_SAYS_TITLE: f32 = -0.74;
const UNLIKE_OTHERS: f32 = 1.60;
const OTHERS_UNLIKE: f32 = 1.76;
const ALONE_UNLIKE: f32 = 1.42;
const AS_MANY_LINES: f32 = -0.24;
const LIKE_FIRST: f32 = -1.86;
const LONGER: f32 = 0.44;
const MORE_ECHOES: f32 = 1.29;
const ECHOES: f32 = 1.08;
const PRAISE: f32 = 0.53;
const NONE: f32 = 1.32;
const PLACE_IN_THREE: [f32; 2] = [1.34, 1.27];
const PLACE_IN_FOUR: [f32; 3] = [1.39, 0.88, 0.27];
const PLACE_IN_MORE: [f32; 3] = [1.55, 1.07, 0.90];
/// For two, three, four and more stanzas.
const NONE_BY_COUNT: [f32; 4] = [-0.26, 0.68, 0.33, 0.45];

/// The next verse number after `previous` that no mark in the text uses.
fn next_verse(previous: u8, taken: &HashSet<u8>) -> u8 {
    let mut number = previous.saturating_add(1);
    while taken.contains(&number) && number < u8::MAX {
        number += 1;
    }
    number
}

/// Reads `text` and says what each stanza has or would get, for a song called `title` (empty
/// when it has no name yet). See the module's rules.
pub fn propose(text: &str, title: &str) -> Proposal {
    let mut raws = cut_shared_ending(split_stanzas(text));
    // After a mark, an unmarked stanza is one of its slides, unless the text is mostly unmarked.
    let marked = raws.iter().filter(|raw| raw.mark.is_some()).count();
    if marked > 0 && marked * 2 >= raws.len() {
        let mut seen_mark = false;
        raws.retain(|raw| {
            seen_mark |= raw.mark.is_some();
            raw.mark.is_some() || !seen_mark
        });
    }
    let keys: Vec<String> = raws.iter().map(|raw| words_key(&raw.body)).collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for key in &keys {
        *counts.entry(key.as_str()).or_default() += 1;
    }
    // Tags the writer chose, by the words they stand over.
    let mut known: HashMap<String, Tag> = HashMap::new();
    let mut taken: HashSet<u8> = HashSet::new();
    let mut taken_bridges = 0u8;
    for (raw, key) in raws.iter().zip(&keys) {
        if let Some((tag, _)) = raw.mark {
            known.entry(key.clone()).or_insert(tag);
            if tag.kind == SectionKind::Verse {
                taken.insert(tag.number);
            }
            if tag.kind == SectionKind::Bridge {
                taken_bridges = taken_bridges.max(tag.number);
            }
        }
    }
    let has_chorus_mark = raws.iter().any(|raw| raw.mark.is_some_and(|(tag, _)| tag.kind == SectionKind::Chorus));
    // The most repeated unmarked stanza is the chorus when the writer named none.
    if !has_chorus_mark {
        let mut best: Option<(&str, usize)> = None;
        for (raw, key) in raws.iter().zip(&keys) {
            let count = counts[key.as_str()];
            if raw.mark.is_none() && count >= 2 && best.is_none_or(|(_, most)| count > most) {
                best = Some((key.as_str(), count));
            }
        }
        if let Some((key, _)) = best {
            known.insert(key.to_string(), Tag::new(SectionKind::Chorus, 1));
        }
    }
    // Sung once on the page, it is found by the title or its shape.
    let mut once: HashMap<usize, (Tag, Basis)> = HashMap::new();
    if raws.iter().all(|raw| raw.mark.is_none()) && known.is_empty() {
        for (number, (at, basis)) in (1..).zip(sung_once(&raws, title)) {
            once.insert(at, (Tag::new(SectionKind::Chorus, number), basis));
        }
    }
    let has_chorus = !once.is_empty() || known.values().any(|tag| tag.kind == SectionKind::Chorus);
    // The first short stanza late in the song that is sung once is the bridge.
    let total = raws.len();
    let mut bridge_at: Option<usize> = None;
    if has_chorus && total >= 4 {
        let mut sizes: Vec<usize> = raws.iter().zip(&keys).filter(|(_, key)| counts[key.as_str()] == 1).map(|(raw, _)| raw.body.len()).collect();
        sizes.sort_unstable();
        let median = sizes.get(sizes.len() / 2).copied().unwrap_or(0);
        bridge_at = raws.iter().enumerate().position(|(at, raw)| {
            raw.mark.is_none() && !once.contains_key(&at) && counts[keys[at].as_str()] == 1 && at * 3 >= 2 * (total - 1) && raw.body.len() < median
        });
    }
    let mut stanzas = Vec::with_capacity(raws.len());
    let mut verse_of: HashMap<&str, u8> = HashMap::new();
    let mut previous_verse = 0u8;
    for (at, raw) in raws.iter().enumerate() {
        let key = keys[at].as_str();
        let (tag, basis) = match raw.mark {
            Some((tag, basis)) => {
                if tag.kind == SectionKind::Verse {
                    previous_verse = tag.number;
                }
                (tag, basis)
            }
            None if once.contains_key(&at) => once[&at],
            None => match known.get(key) {
                Some(tag) => (*tag, Basis::Repeat),
                None if bridge_at == Some(at) => (Tag::new(SectionKind::Bridge, taken_bridges + 1), Basis::Bridge),
                None => match verse_of.get(key) {
                    Some(number) => (Tag::new(SectionKind::Verse, *number), Basis::Repeat),
                    None => {
                        let number = next_verse(previous_verse, &taken);
                        previous_verse = number;
                        verse_of.insert(key, number);
                        (Tag::new(SectionKind::Verse, number), Basis::Order)
                    }
                },
            },
        };
        stanzas.push(Stanza { tag, basis, start: raw.start, end: raw.end, lines: raw.body.len(), prefix: raw.prefix, key: keys[at].clone() });
    }
    Proposal { stanzas }
}

impl Proposal {
    /// How many stanzas still need a marker line.
    pub fn pending(&self) -> usize {
        self.stanzas.iter().filter(|stanza| stanza.is_pending()).count()
    }

    /// The marker lines to write: one before each stanza that has none.
    pub fn changes(&self) -> Vec<Change> {
        self.stanzas.iter().filter(|stanza| stanza.is_pending()).map(change_of).collect()
    }

    /// Nothing in the text says what the parts are: no name, and no stanza sung again.
    pub fn is_guess(&self) -> bool {
        self.stanzas.len() > 1 && !self.stanzas.iter().any(|stanza| matches!(stanza.basis, Basis::Marked | Basis::Named | Basis::Repeat))
    }

    /// Makes the stanza a chorus, or a verse again, and numbers the parts anew in the order they come.
    pub fn turn(&mut self, stanza: usize) {
        if let Some(this) = self.stanzas.get_mut(stanza) {
            this.tag.kind = if this.tag.kind == SectionKind::Chorus { SectionKind::Verse } else { SectionKind::Chorus };
        }
        let mut counts: HashMap<SectionKind, u8> = HashMap::new();
        for stanza in &mut self.stanzas {
            let count = counts.entry(stanza.tag.kind).or_default();
            *count = count.saturating_add(1);
            stanza.tag.number = *count;
        }
    }

    /// The stanza the caret is in, for a caret at `byte`.
    pub fn stanza_at(&self, byte: usize) -> Option<usize> {
        self.stanzas.iter().position(|stanza| stanza.start <= byte && byte <= stanza.end)
    }

    /// The tag a stanza gets when a person picks `kind` for it. A verse takes the next number
    /// after the verse before it; the other kinds take the next number of their kind, and a
    /// stanza worded like one already marked that way takes its tag.
    pub fn tag_as(&self, stanza: usize, kind: SectionKind) -> Tag {
        let Some(this) = self.stanzas.get(stanza) else { return Tag::new(kind, 1) };
        let others = || self.stanzas.iter().enumerate().filter(move |(at, _)| *at != stanza).map(|(_, other)| other);
        if let Some(same) = others().find(|other| other.tag.kind == kind && other.key == this.key) {
            return same.tag;
        }
        if kind == SectionKind::Verse {
            let previous = self.stanzas[..stanza].iter().rev().find(|before| before.tag.kind == SectionKind::Verse).map_or(0, |before| before.tag.number);
            let taken: HashSet<u8> = others().filter(|other| !other.is_unmarked() && other.tag.kind == SectionKind::Verse).map(|other| other.tag.number).collect();
            return Tag::new(SectionKind::Verse, next_verse(previous, &taken));
        }
        let most = others().filter(|other| other.tag.kind == kind).map(|other| other.tag.number).max().unwrap_or(0);
        Tag::new(kind, most + 1)
    }

    /// The edit that gives one stanza `tag`.
    pub fn change_for(&self, stanza: usize, tag: Tag) -> Option<Change> {
        let stanza = self.stanzas.get(stanza)?;
        Some(Change { at: stanza.start, remove: stanza.prefix.unwrap_or(0), insert: format!("{}\n", tag.marker()) })
    }
}

fn change_of(stanza: &Stanza) -> Change {
    Change { at: stanza.start, remove: stanza.prefix.unwrap_or(0), insert: format!("{}\n", stanza.tag.marker()) }
}

/// `text` with the changes made. Changes are in text order and do not overlap.
pub fn apply(text: &str, changes: &[Change]) -> String {
    let mut out = String::with_capacity(text.len() + changes.len() * 10);
    let mut at = 0;
    for change in changes {
        let from = change.at.max(at).min(text.len());
        out.push_str(&text[at..from]);
        out.push_str(&change.insert);
        at = (from + change.remove).min(text.len());
    }
    out.push_str(&text[at..]);
    out
}

/// Where a caret at `byte` of the old text lands in the text `apply` makes, so the caret stays
/// before the same letter.
pub fn caret_after(changes: &[Change], byte: usize) -> usize {
    let mut shifted = byte as isize;
    for change in changes {
        if change.at + change.remove <= byte {
            shifted += change.insert.len() as isize - change.remove as isize;
        } else if change.at < byte {
            // Inside the replaced name: land after what replaced it.
            shifted += change.insert.len() as isize - (byte - change.at) as isize;
        }
    }
    shifted.max(0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::parse_lyrics;

    fn tags(proposal: &Proposal) -> Vec<String> {
        proposal.stanzas.iter().map(|stanza| stanza.tag.short()).collect()
    }

    fn marked(text: &str) -> String {
        let proposal = propose(text, "");
        apply(text, &proposal.changes())
    }

    fn labels(text: &str) -> Vec<String> {
        parse_lyrics(text).iter().map(|section| section.tag.label()).collect()
    }

    const THREE_VERSES: &str = "Lamps are lit along the shore\nBoats come home at the end of day\n\nHold the light up high\nSung the same each time\n\nSecond verse is new\nNothing here repeats\n\nHold the light up high\nSung the same each time\n\nThird verse is new\nStill nothing repeats\n\nhold the LIGHT up high!\nsung the same each time\n";

    #[test]
    fn a_chorus_sung_three_times_is_found() {
        let proposal = propose(THREE_VERSES, "");
        assert_eq!(tags(&proposal), ["V1", "C", "V2", "C", "V3", "C"]);
        assert_eq!(proposal.stanzas[1].basis, Basis::Repeat);
        assert_eq!(proposal.stanzas[0].basis, Basis::Order);
        assert_eq!(proposal.pending(), 6);
        // Writing it makes the song a deck with a chorus to jump to.
        assert_eq!(labels(&marked(THREE_VERSES)), ["Verse 1", "Chorus", "Verse 2", "Chorus", "Verse 3", "Chorus"]);
    }

    #[test]
    fn names_the_writer_put_in_are_read() {
        let text = "Opening lines of the first part\nGoing on a little\n\nBait 2\nSecond part words\nMore of them\n\nReff\nAll together now\nOnce more together\n";
        let proposal = propose(text, "");
        assert_eq!(tags(&proposal), ["V1", "V2", "C"]);
        assert_eq!(proposal.stanzas[1].basis, Basis::Named);
        assert_eq!(proposal.stanzas[2].basis, Basis::Named);
        // The leading stanza fits around the written Bait 2.
        assert_eq!(proposal.stanzas[0].tag.number, 1);
        assert_eq!(proposal.pending(), 1);
        assert_eq!(labels(&marked(text)), ["Verse 1", "Verse 2", "Chorus"]);
    }

    #[test]
    fn a_name_before_the_first_line_is_read_and_rewritten() {
        let text = "Reff: All together now\nOnce more together\n\nBait 1\nA verse line\nAnother";
        let proposal = propose(text, "");
        assert_eq!(tags(&proposal), ["C", "V1"]);
        assert_eq!(proposal.pending(), 1);
        assert_eq!(marked(text), "[chorus]\nAll together now\nOnce more together\n\nBait 1\nA verse line\nAnother");
    }

    #[test]
    fn indonesian_names_are_read() {
        let text = "Pembuka\nLa la la\n\nBait 1\nSatu dua\n\nJembatan\nTiga empat\n\nPenutup\nLima enam\n";
        let proposal = propose(text, "");
        assert_eq!(tags(&proposal), ["I", "V1", "B", "E"]);
        assert_eq!(proposal.pending(), 0);
    }

    #[test]
    fn a_song_already_fully_marked_proposes_nothing() {
        let text = "[1]\none\ntwo\n\nthree\n[chorus]\nfour\nfive\n\n[2]\nsix\n";
        let proposal = propose(text, "");
        assert_eq!(proposal.pending(), 0);
        assert!(proposal.changes().is_empty());
        assert_eq!(tags(&proposal), ["V1", "C", "V2"]);
        // A slide break after a mark is a slide of that mark, not a stanza to mark.
        assert_eq!(proposal.stanzas.len(), 3);
    }

    #[test]
    fn a_stanza_marked_by_hand_is_respected() {
        let text = "Alpha words\nAlpha again\n\n[chorus]\nBeta words\nBeta again\n\nGamma words\nGamma again\n\nDelta words\nDelta again\n";
        let proposal = propose(text, "");
        assert_eq!(tags(&proposal), ["V1", "C", "V2", "V3"]);
        assert_eq!(proposal.stanzas[1].basis, Basis::Marked);
        assert_eq!(proposal.pending(), 3);
        assert_eq!(labels(&marked(text)), ["Verse 1", "Chorus", "Verse 2", "Verse 3"]);
    }

    #[test]
    fn a_verse_number_the_text_uses_is_skipped() {
        let text = "Alpha words\nAlpha again\n\n[2]\nBeta words\nBeta again\n\nGamma words\nGamma again\n\nDelta words\nDelta again\n\nEpsilon\nZeta\n";
        assert_eq!(tags(&propose(text, "")), ["V1", "V2", "V3", "V4", "V5"]);
        let proposal = propose(text, "");
        assert_eq!(proposal.stanzas.iter().filter(|stanza| stanza.tag.number == 2).count(), 1);
    }

    #[test]
    fn two_stanzas_without_a_repeat_are_two_verses() {
        let proposal = propose("Only the second\nof two\n\nOnly the other\nof two\n", "");
        assert_eq!(tags(&proposal), ["V1", "V2"]);
        assert!(proposal.stanzas.iter().all(|stanza| stanza.basis == Basis::Order));
    }

    #[test]
    fn a_short_stanza_once_late_is_a_bridge() {
        let text = "First part line a\nFirst part line b\nFirst part line c\nFirst part line d\n\nSing the refrain\nSing it again\n\nSecond part line a\nSecond part line b\nSecond part line c\nSecond part line d\n\nSing the refrain\nSing it again\n\nA turn near the end\nLeading back\n";
        let proposal = propose(text, "");
        assert_eq!(tags(&proposal), ["V1", "C", "V2", "C", "B"]);
        assert_eq!(proposal.stanzas[4].basis, Basis::Bridge);
        // Without a chorus there is nothing for a bridge to lead back to.
        let plain = propose("a b c d\ne f g h\n\ni j k l\nm n o p\n\nq r s t\nu v w x\n\nshort\nline\n", "");
        assert!(plain.stanzas.iter().all(|stanza| stanza.tag.kind == SectionKind::Verse));
    }

    #[test]
    fn writing_a_proposal_leaves_the_caret_before_the_same_letter() {
        let text = "Alpha words\nAlpha again\n\nBeta words\nBeta again\n";
        let proposal = propose(text, "");
        let changes = proposal.changes();
        let written = apply(text, &changes);
        assert_eq!(written, "[1]\nAlpha words\nAlpha again\n\n[2]\nBeta words\nBeta again\n");
        let caret = text.find("Beta").unwrap() + 2;
        let moved = caret_after(&changes, caret);
        assert_eq!(&written[moved..moved + 2], "ta");
        // A caret at the very start of a stanza stays before its first letter, after the new marker.
        let start = text.find("Alpha").unwrap();
        assert!(written[caret_after(&changes, start)..].starts_with("Alpha"));
    }

    #[test]
    fn a_caret_stanza_can_be_given_any_kind() {
        let text = "Alpha words\nAlpha again\n\nBeta words\nBeta again\n\nGamma words\nGamma again\n";
        let proposal = propose(text, "");
        let at = proposal.stanza_at(text.find("Beta").unwrap() + 1).unwrap();
        assert_eq!(at, 1);
        assert_eq!(proposal.tag_as(at, SectionKind::Verse), Tag::new(SectionKind::Verse, 2));
        assert_eq!(proposal.tag_as(at, SectionKind::Chorus), Tag::new(SectionKind::Chorus, 1));
        assert_eq!(proposal.tag_as(at, SectionKind::Bridge), Tag::new(SectionKind::Bridge, 1));
        let change = proposal.change_for(at, Tag::new(SectionKind::Chorus, 1)).unwrap();
        let written = apply(text, &[change]);
        // The parser reads the stanza after a mark as that mark's second slide.
        assert_eq!(labels(&written), ["Verse 1", "Chorus"]);
        // A second chorus that is worded differently is Chorus 2.
        let again = propose(&written, "");
        let third = again.stanza_at(written.find("Gamma").unwrap()).unwrap();
        assert_eq!(again.tag_as(third, SectionKind::Chorus), Tag::new(SectionKind::Chorus, 2));
        assert_eq!(again.stanza_at(written.find("[chorus]").unwrap()), Some(1));
    }

    #[test]
    fn a_caret_between_stanzas_is_in_none() {
        let text = "Alpha\nAlpha again\n\nBeta\nBeta again\n";
        let proposal = propose(text, "");
        assert_eq!(proposal.stanza_at(text.find("\n\n").unwrap() + 1), None);
    }

    #[test]
    fn a_repeat_note_is_no_stanza_and_no_line_of_one() {
        let text = "Alpha words\nAlpha again\n(x2)\n\nBeta words\nBeta again\n\n[All]\n\nAlpha words\nAlpha again\n";
        let proposal = propose(text, "");
        assert_eq!(tags(&proposal), ["C", "V1", "C"]);
        assert_eq!(proposal.stanzas[0].lines, 2);
        assert_eq!(labels(&marked(text)), ["Chorus", "Chorus", "Verse 1", "Chorus"], "the note still says twice");
    }

    #[test]
    fn a_chorus_sung_once_is_found_by_the_title_or_its_shape() {
        let words = "Aku datang ke rumah-Mu\nDengan syukur di hatiku\n\nLentera kasih Tuhan\nTerang bagi jalanku\n\nAku pulang dari ladang\nDengan damai di hatiku\n";
        assert_eq!(tags(&propose(words, "Lentera Kasih")), ["V1", "C", "V2"]);
        let shape = "Lampu menyala di tepi laut\nPerahu pulang waktu senja\n\nTerang\nTerang selalu\n\nAngin bertiup di atas bukit\nBurung kembali ke sarangnya\n";
        assert_eq!(tags(&propose(shape, "")), ["V1", "C", "V2"]);
    }

    #[test]
    fn a_guess_is_turned_by_the_person() {
        let mut proposal = propose("Only the second\nof two\n\nOnly the other\nof two\n\nOnly the lantern\nof two\n", "");
        assert!(proposal.is_guess());
        proposal.turn(1);
        assert_eq!(tags(&proposal), ["V1", "C", "V2"]);
        proposal.turn(1);
        assert_eq!(tags(&proposal), ["V1", "V2", "V3"]);
        assert!(!propose("[1]\nOne\nTwo\n\n[chorus]\nThree\nFour\n", "").is_guess());
    }

    #[test]
    fn a_page_in_two_languages_has_a_chorus_in_each() {
        let words = "Mari kita datang kepada Tuhan\nDengan lentera di tangan\n\nSebab Tuhan terang bagi kita\nTerang bagi segala jalan\n\nCome and bring your lantern to the Lord\nCome with all of the night\n\nThe Lord is our light on the road\nHe is the light for my way\n";
        assert_eq!(tags(&propose(words, "Mari Datang (The Lord Is Our Light)")), ["V1", "C", "V2", "C2"]);
    }

    #[test]
    fn a_chorus_written_out_after_every_verse_is_cut_off_them() {
        let text = "One a\nOne b\nHold the light\nHold it high\n\nTwo a\nTwo b\nHold the light\nHold it high\n";
        assert_eq!(tags(&propose(text, "")), ["V1", "C", "V2", "C"]);
        assert_eq!(labels(&marked(text)), ["Verse 1", "Chorus", "Verse 2", "Chorus"]);
    }

    #[test]
    fn crlf_text_is_read_like_lf() {
        let lf = "Alpha words\nAlpha again\n\nBeta words\nBeta again\n";
        let crlf = lf.replace('\n', "\r\n");
        assert_eq!(tags(&propose(&crlf, "")), tags(&propose(lf, "")));
    }
}

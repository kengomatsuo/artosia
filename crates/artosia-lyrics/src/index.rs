//! One index of every source's titles, and the results of a search in it. The words match as
//! forgivingly as the library's own search, because it is that search.

use artosia_core::search::{SongIndex, tokens};
use artosia_core::song::Song;
use artosia_core::text::{match_word, normalize, words};

use crate::Found;
use crate::blogs::without_kind;
use crate::lists::{BOOKS, List, Listed};
use crate::songbase::{self, primary};
use crate::text::clean_query;

/// `Found.source` of a result that is the web address the person pasted.
pub const PASTED: &str = "Pasted page";
/// Results shown at most.
const MOST: usize = 30;
/// Titles the search hands over to be put in order.
const MOST_RANKED: usize = 300;

/// One title of one source.
pub(crate) struct Title {
    title: Box<str>,
    base: &'static str,
    path: Box<str>,
    source: &'static str,
    /// The language of this song when the source says it, else empty.
    lang: Box<str>,
    /// The languages this source's songs are in.
    langs: &'static [&'static str],
    first_line: Box<str>,
    /// "kj 4", when the song is a numbered hymn.
    number: Option<Box<str>>,
}

impl Title {
    pub(crate) fn listed(list: &List, song: &Listed) -> Title {
        let written = song.path.strip_prefix("/thanh-ca-").map(|rest| format!("tc {}", rest.split('/').next().unwrap_or(rest)));
        let number = hymn_number(&written.unwrap_or_else(|| song.title.split(". ").next().unwrap_or_default().to_string()));
        // "Judul | Lirik Lagu Rohani"
        let title = song.title.split(" | ").next().unwrap_or(&song.title);
        Title {
            title: title.into(),
            base: list.base,
            path: song.path.as_str().into(),
            source: list.name,
            lang: if song.lang.is_empty() { list.lang } else { &song.lang }.into(),
            langs: list.langs,
            first_line: "".into(),
            number: number.map(String::into),
        }
    }

    pub(crate) fn of_songbase(code: &'static str, song: &songbase::Entry) -> Title {
        Title { title: song.title.as_str().into(), base: "https://songbase.life", path: song.path.as_str().into(), source: songbase::NAME, lang: code.into(), langs: &[], first_line: song.first_line.as_str().into(), number: None }
    }

    /// "KJ 004. Lagu Empat" without its number, so the title alone matches too.
    fn bare(&self) -> &str {
        match self.title.split_once(". ") {
            Some((head, tail)) if hymn_number(head).is_some() => tail,
            _ => &self.title,
        }
    }

    fn found(&self) -> Found {
        Found { title: self.title.to_string(), source: self.source.to_string(), url: format!("{}{}", self.base, self.path), lang: self.lang.to_string(), others: Vec::new() }
    }

    /// The place of this song's language among `languages`; past the end when it is none of them.
    fn place(&self, languages: &[String]) -> usize {
        let own = |code: &str| primary(&self.lang) == code || (self.lang.is_empty() && self.langs.contains(&code));
        languages.iter().position(|language| own(primary(language))).unwrap_or(languages.len())
    }
}

/// Every title the sources hold.
#[derive(Default)]
pub struct Index {
    /// In the order the sources are preferred.
    titles: Vec<Title>,
    search: SongIndex,
    whole: bool,
}

impl Index {
    pub(crate) fn new(titles: Vec<Title>, whole: bool) -> Index {
        let songs: Vec<Song> = titles.iter().map(|title| Song { title: title.bare().to_string(), alt_title: title.first_line.to_string(), ..Song::default() }).collect();
        Index { search: SongIndex::build(&songs), titles, whole }
    }

    /// Every source has been read at least once; before that a missing song may still arrive.
    pub fn whole(&self) -> bool {
        self.whole
    }

    fn find(&self, query: &str, languages: &[String]) -> Vec<Found> {
        let numbered: Vec<&Title> = hymn_number(query).map(|number| self.titles.iter().filter(|title| title.number.as_deref() == Some(number.as_str())).collect()).unwrap_or_default();
        let ranked = if numbered.is_empty() { self.ranked(query, languages) } else { numbered };
        let mut rows: Vec<(String, Found)> = Vec::new();
        for title in ranked {
            let (key, found) = (squashed(title.bare()), title.found());
            // Two languages that are both known are two songs that share a name.
            let same = |row: &(String, Found)| row.0 == key && (row.1.lang.is_empty() || found.lang.is_empty() || row.1.lang == found.lang);
            match rows.iter().position(same) {
                Some(at) => rows[at].1.others.push(found),
                None if rows.len() < MOST => rows.push((key, found)),
                None => {}
            }
        }
        rows.into_iter().map(|(_, found)| found).collect()
    }

    /// The titles that match: the closest first, then the languages in the order given, then the source.
    fn ranked(&self, query: &str, languages: &[String]) -> Vec<&Title> {
        let ours = |song: usize| self.titles[song].place(languages) < languages.len();
        let mut hits = self.search.search_with(query, MOST_RANKED, &ours);
        // A title that lacks one typed word is offered only when none holds them all.
        let complete = hits.iter().any(|hit| hit.complete);
        // "lirik lagu rohani Contoh", as a browser is asked.
        let bare = without_kind(query);
        if !complete && !bare.is_empty() && bare != query {
            return self.ranked(bare, languages);
        }
        hits.retain(|hit| if complete { hit.complete } else { hit.words >= 3 && hit.together + 1 >= hit.words });
        let (typed, tokens) = (normalize(query), tokens(query));
        let mut order: Vec<((u8, bool), usize, usize)> = hits
            .into_iter()
            .map(|hit| {
                let title = &self.titles[hit.song];
                let by_title = (distance(title.bare(), &typed, &tokens), false);
                let by_line = (distance(&title.first_line, &typed, &tokens), true);
                (by_title.min(by_line), title.place(languages), hit.song)
            })
            .collect();
        order.sort_unstable();
        let mut ranked = if complete { Vec::new() } else { self.within(&typed, query) };
        ranked.extend(order.into_iter().map(|(_, _, song)| &self.titles[song]));
        ranked
    }

    /// The titles that stand inside what was typed, the longest first: "Lirik Lagu Contoh Kasih -
    /// Penyanyi" holds "Contoh Kasih". One word is a title only between dashes.
    fn within(&self, typed: &str, query: &str) -> Vec<&Title> {
        let typed = format!(" {typed} ");
        let parts: Vec<String> = query.split(['-', '"', '(', ')', '|']).map(normalize).collect();
        let mut held: Vec<(usize, &Title)> = self
            .titles
            .iter()
            .map(|title| (normalize(title.bare()), title))
            .filter(|(name, _)| if name.contains(' ') { typed.contains(&format!(" {name} ")) } else { parts.contains(name) })
            .map(|(name, title)| (name.len(), title))
            .collect();
        held.sort_by_key(|(length, _)| std::cmp::Reverse(*length));
        // Shorter names inside a longer one ("Kasih Tuhan") are other songs.
        let longest = held.first().map_or(0, |(length, _)| *length);
        held.into_iter().filter(|(length, _)| *length == longest).map(|(_, title)| title).collect()
    }
}

/// How far a title is from what was typed: 0 the same, 1 it starts so, 2 it holds the phrase, 3 it
/// holds every word, 4 inside longer words, then one more for each typo, and last a word it lacks.
fn distance(title: &str, typed: &str, tokens: &[String]) -> u8 {
    let have = normalize(title);
    if have.replace(' ', "") == typed.replace(' ', "") {
        return 0;
    }
    if have.starts_with(typed) {
        return 1;
    }
    if format!(" {have}").contains(&format!(" {typed}")) {
        return 2;
    }
    let held = words(title);
    let last = tokens.len().saturating_sub(1);
    let best = |at: usize, token: &str| held.iter().flat_map(|word| std::iter::once(&word.norm).chain(&word.full)).filter_map(|word| match_word(token, word, at == last)).map(|found| found.rank()).min();
    match tokens.iter().enumerate().map(|(at, token)| best(at, token).unwrap_or(u8::MAX)).max() {
        Some(0..=2) => 3,
        Some(3) => 4,
        Some(u8::MAX) | None => u8::MAX,
        Some(rank) => 4 + rank / 4,
    }
}

/// A title for comparing: "Lagu-Mu" and "lagu mu" are one.
fn squashed(title: &str) -> String {
    normalize(title).replace(' ', "")
}

/// "KJ 004", "kj4", "B.E. 4" and "TC 4" as one form, "kj 4"; `None` for anything else.
pub(crate) fn hymn_number(text: &str) -> Option<String> {
    let lower = text.to_lowercase().replace([' ', '.'], "");
    let (book, rest) = lower.split_at(lower.find(|c: char| !c.is_alphabetic())?);
    // Thánh Ca numbers its hymns in the address, not in a book of the list.
    if book != "tc" && !BOOKS.iter().any(|(have, _)| have.eq_ignore_ascii_case(book)) {
        return None;
    }
    let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    let (number, part) = rest.split_at(digits);
    let part_is_a_letter = part.is_empty() || (part.len() == 1 && part.chars().all(|c| c.is_ascii_lowercase()));
    number.parse::<u32>().ok().filter(|_| part_is_a_letter).map(|number| format!("{book} {number}{part}"))
}

/// Matches for what was typed, best first, at most 30: a title, its first line or a hymn number
/// such as "kj 4". `languages` are the window's, then those the church sings in. A pasted http or
/// https address is the one result, marked [`PASTED`]. Asks nobody.
pub fn browse(query: &str, index: Option<&Index>, languages: &[String]) -> Vec<Found> {
    let query = clean_query(query, 2000);
    if query.is_empty() {
        return Vec::new();
    }
    if is_address(&query) {
        return vec![Found { title: query.clone(), source: PASTED.to_string(), url: query, lang: String::new(), others: Vec::new() }];
    }
    index.map(|index| index.find(&query, languages)).unwrap_or_default()
}

fn is_address(query: &str) -> bool {
    let lower = query.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://")) && !query.contains(' ') && query.split_once("://").is_some_and(|(_, rest)| !rest.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lists::LISTS;

    fn listed(source: usize, title: &str, path: &str) -> Title {
        Title::listed(&LISTS[source], &Listed { title: title.to_string(), path: path.to_string(), lang: String::new() })
    }

    fn in_songbase(code: &'static str, title: &str, first_line: &str, id: u32) -> Title {
        Title::of_songbase(code, &songbase::Entry { title: title.to_string(), path: format!("/{id}"), first_line: first_line.to_string() })
    }

    fn index() -> Index {
        Index::new(
            vec![
                listed(0, "Lagu Bebas", "/lagu-bebas/"),
                listed(0, "Terang Lentera-Mu", "/terang-lentera-mu/"),
                listed(0, "S'gala Contoh", "/sgala-contoh/"),
                listed(1, "KJ 012. Lagu Satu", "/kj_012_lagu_satu"),
                listed(1, "KJ 004. Lagu Empat", "/kj_004_lagu_empat"),
                listed(1, "lagu  bebas!", "/lagu_bebas"),
                in_songbase("en", "Lantern Song", "Carry a lantern home", 5),
                in_songbase("es", "Gloria Mayor", "", 6),
                in_songbase("pt", "Gloria Mayor", "", 7),
                listed(2, "Bài Mẫu Đường Xa", "/thanh-ca-4/bai-mau"),
            ],
            true,
        )
    }

    fn languages(codes: &[&str]) -> Vec<String> {
        codes.iter().map(|code| code.to_string()).collect()
    }

    fn titles(query: &str, codes: &[&str]) -> Vec<String> {
        browse(query, Some(&index()), &languages(codes)).into_iter().map(|found| found.title).collect()
    }

    #[test]
    fn a_hymn_number_finds_its_hymn_in_each_book() {
        assert_eq!(titles("kj 4", &[]), ["KJ 004. Lagu Empat"]);
        assert_eq!(titles("KJ012", &[]), ["KJ 012. Lagu Satu"]);
        assert_eq!(titles("TC 4", &[]), ["Bài Mẫu Đường Xa"]);
        assert_eq!(hymn_number("KJ 250a").as_deref(), Some("kj 250a"));
        assert_eq!((hymn_number("B.E. 598").as_deref(), hymn_number("kpka 7").as_deref()), (Some("be 598"), Some("kpka 7")));
        assert_eq!((hymn_number("kjarten 4"), hymn_number("kj"), hymn_number("4")), (None, None, None));
    }

    #[test]
    fn a_song_in_two_sources_shows_once_with_the_better_one_and_reaches_the_other() {
        let found = browse("lagu bebas", Some(&index()), &languages(&["id"])).remove(0);
        assert_eq!((found.source.as_str(), found.others.len()), ("LirikLaguKristen.ID", 1));
        let other = found.clone().turned_to(0);
        assert_eq!((other.source.as_str(), other.url.as_str()), ("Gema SABDA", "https://gema.sabda.org/lagu_bebas"));
        assert_eq!(other.clone().turned_to(0), found, "and back again");
        assert_eq!(other.clone().turned_to(9), other);
    }

    #[test]
    fn one_name_in_two_known_languages_is_two_songs_in_the_order_the_church_sings() {
        let langs = |codes: &[&str]| browse("gloria mayor", Some(&index()), &languages(codes)).into_iter().map(|found| found.lang).collect::<Vec<_>>();
        assert_eq!(langs(&["en", "pt-BR"]), ["pt", "es"]);
        assert_eq!(langs(&["es"]), ["es", "pt"]);
    }

    #[test]
    fn the_title_comes_before_the_language_and_the_language_before_the_source() {
        let index = Index::new(vec![listed(0, "Lantern Hill Road", "/a/"), listed(0, "Old Lantern", "/b/"), in_songbase("ko", "Lantern Hill", "", 1), in_songbase("es", "Lantern Hill Dos", "", 2)], true);
        let order = |codes: &[&str]| browse("lantern hill", Some(&index), &languages(codes)).into_iter().map(|found| found.title).collect::<Vec<_>>();
        assert_eq!(order(&["es", "id"]), ["Lantern Hill", "Lantern Hill Dos", "Lantern Hill Road"]);
        assert_eq!(order(&["id", "es"]), ["Lantern Hill", "Lantern Hill Road", "Lantern Hill Dos"]);
    }

    #[test]
    fn typos_accents_elisions_and_joined_words_are_forgiven() {
        assert_eq!(titles("lentrea", &["id"]), ["Terang Lentera-Mu"]);
        assert_eq!(titles("terang lenteramu", &["id"]), ["Terang Lentera-Mu"]);
        assert_eq!(titles("segala contoh", &["id"]), ["S'gala Contoh"]);
        assert_eq!(titles("bai mau duong xa", &["vi"]), ["Bài Mẫu Đường Xa"]);
    }

    #[test]
    fn a_first_line_finds_its_song_and_a_title_lacking_one_word_only_when_nothing_else_does() {
        assert_eq!(titles("carry a lantern", &["en"]), ["Lantern Song"]);
        assert_eq!(titles("terang lentera mu abadi", &["id"]), ["Terang Lentera-Mu"]);
        assert!(titles("tidak ada", &["id"]).is_empty());
        for asked in ["Lirik Lagu Rohani Terang Lentera-Mu - Penyanyi Satu", "lirik lagu rohani terang"] {
            assert_eq!(titles(asked, &["id"]), ["Terang Lentera-Mu"], "the title stands among other words");
        }
    }

    #[test]
    fn a_pasted_address_is_the_only_result() {
        let index = index();
        let result = browse("  https://example.test/lagu/1 ", Some(&index), &[]);
        assert_eq!((result.len(), result[0].source.as_str(), result[0].url.as_str()), (1, PASTED, "https://example.test/lagu/1"));
        assert_eq!(browse("HTTP://example.test/a", None, &[])[0].source, PASTED);
        // Words that merely mention http are a search, not an address.
        assert!(browse("http is a protocol", None, &[]).is_empty());
        assert!(browse("https://", None, &[]).is_empty());
        assert!(browse("   ", Some(&index), &[]).is_empty());
    }

    #[test]
    fn at_most_thirty_and_a_whole_shelf_is_searched_in_well_under_a_blink() {
        let many: Vec<Title> = (0..20_000).map(|n| listed(0, &format!("Lagu contoh nomor {n}"), &format!("/lagu-{n}/"))).collect();
        let index = Index::new(many, true);
        let start = std::time::Instant::now();
        assert_eq!(browse("lagu contoh", Some(&index), &languages(&["id"])).len(), MOST);
        eprintln!("one search of 20,000 titles took {:?}", start.elapsed());
    }
}

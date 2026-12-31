//! Blogs of church songs, read from Blogger's own feed: titles, addresses and labels. A post's
//! title carries more than the song's name: "Lirik Lagu Rohani Bahasa Nias - Judul", "JUDUL -
//! PENYANYI", `PENYANYI "JUDUL"`, "BE 421 - JUDUL".

use serde::Deserialize;

use crate::index::hymn_number;
use crate::lists::Listed;
use crate::page;

#[derive(Deserialize)]
struct Text {
    #[serde(rename = "$t")]
    text: String,
}

#[derive(Deserialize)]
struct Link {
    rel: String,
    href: String,
}

#[derive(Deserialize)]
struct Label {
    term: String,
}

#[derive(Deserialize)]
struct Entry {
    title: Text,
    #[serde(default)]
    link: Vec<Link>,
    #[serde(default)]
    category: Vec<Label>,
    content: Option<Text>,
}

/// The posts of one part of a feed, and how many entries the part had.
pub(crate) fn posts(json: &str, base: &str) -> Option<(Vec<Listed>, usize)> {
    #[derive(Deserialize)]
    struct Feed {
        #[serde(default)]
        entry: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Answer {
        feed: Feed,
    }
    let entries = serde_json::from_str::<Answer>(json).ok()?.feed.entry;
    let count = entries.len();
    Some((entries.into_iter().filter_map(|entry| post(entry, base)).collect(), count))
}

fn post(entry: Entry, base: &str) -> Option<Listed> {
    let address = entry.link.iter().find(|link| link.rel == "alternate")?;
    let path = address.href.split_once("://")?.1.strip_prefix(page::site_of(base).as_str())?.to_string();
    let labels: Vec<String> = entry.category.iter().map(|label| page::decode(&label.term).to_lowercase()).collect();
    // A post without a title begins with it.
    let written = match (entry.title.text.trim(), &entry.content) {
        ("", Some(content)) => page::first_line(&content.text)?,
        (title, _) => page::decode(&page::decode(title)),
    };
    if !is_song(&written.to_lowercase(), &labels) {
        return None;
    }
    let lang = language(&format!("{} {}", written.to_lowercase(), labels.join(" ")));
    let title = song_title(&written, &labels);
    (title.chars().any(char::is_alphabetic)).then(|| Listed { title, path, lang: lang.to_string() })
}

/// Collections and articles stand among the songs.
fn is_song(title: &str, labels: &[String]) -> bool {
    const OTHERS: &[&str] = &[
        "kumpulan lagu",
        "kumpulan lirik",
        "artikel",
        "berita",
        "renungan",
        "lainnya",
        "maksud dari",
        "info ",
        "daftar lagu",
        "sekilas",
        "budaya",
        "cerita",
        "tempat wisata",
        "kord lagu",
        "sejarah",
        "filsafat",
        "makalah",
        "teologi",
        "bidat",
        "etika",
        "kepemimpinan",
        "eksposisi",
        "ringkasan",
    ];
    let other = |text: &str| OTHERS.iter().any(|other| text.starts_with(other));
    // "50+ Lagu Pujian"
    let counted = title.trim_start_matches(|c: char| c.is_ascii_digit() || c == '+');
    let many = counted.len() < title.len() && [" lagu", " lirik"].iter().any(|kind| counted.starts_with(kind));
    !many && !other(title) && !labels.iter().any(|label| other(label))
}

/// The regional language a title or a label names, or nothing.
fn language(text: &str) -> &'static str {
    const NAMES: &[(&str, &str)] = &[
        ("simalungun", "bts"),
        ("karo", "btx"),
        ("pakpak", "btd"),
        ("toba", "bbc"),
        ("batak", "bbc"),
        ("buku ende", "bbc"),
        ("nias", "nia"),
        ("jawa", "jv"),
        ("sunda", "su"),
        ("toraja", "sda"),
        ("bali", "ban"),
        ("dayak", "nij"),
        ("sangihe", "sxn"),
        ("biak", "bhw"),
    ];
    let words = format!(" {} ", text.split(|c: char| !c.is_alphanumeric()).collect::<Vec<_>>().join(" "));
    NAMES.iter().find(|(name, _)| words.contains(&format!(" {name} "))).map_or("", |(_, code)| code)
}

/// The song's name out of a post's title.
pub(crate) fn song_title(written: &str, labels: &[String]) -> String {
    let written = without_more(written).split_whitespace().collect::<Vec<_>>().join(" ").replace(['\u{201c}', '\u{201d}'], "\"").replace(" \u{2013} ", " - ");
    let quoted = written.split('"').nth(1).map(str::trim).filter(|quoted| quoted.chars().count() >= 4 && written.matches('"').count() >= 2);
    if let Some(quoted) = quoted {
        let before = written.split('"').next().unwrap_or_default();
        // DI NA CONTOH "LAGU BATAK"
        if without_kind(quoted).is_empty() || without_kind(quoted).to_lowercase().starts_with("sekolah minggu") {
            return cased(before);
        }
        return numbered(before, quoted);
    }
    let mut parts: Vec<&str> = written.split(" - ").map(str::trim).filter(|part| !part.is_empty()).collect();
    if let Some(first) = parts.first_mut() {
        *first = without_kind(first);
    }
    parts.retain(|part| !part.is_empty());
    if parts.len() > 1
        && let Some(number) = hymn_number(parts[0])
    {
        return numbered(&number, parts[1]);
    }
    // "Psallo 85 - Judul": a book and a number are no title.
    let is_place = |part: &str| part.rsplit_once(' ').is_some_and(|(_, last)| last.chars().all(|c| c.is_ascii_digit()));
    if parts.len() > 1 {
        let kept: Vec<&str> = parts.iter().copied().filter(|part| !is_place(part) && !labels.contains(&part.to_lowercase())).collect();
        if !kept.is_empty() {
            parts = kept;
        }
    }
    cased(parts.first().copied().unwrap_or(&written))
}

/// A title without what a page adds after the song's name: "dan Terjemahan", ", Chord dan Maknanya".
pub(crate) fn without_more(written: &str) -> &str {
    const MORE: &[&str] = &[", chord", " dan chord", " chord", " lyrics", "/terjemahan", " dan terjemahan", " & terjemahan", " dan makna", " & makna", ", makna", " lengkap dengan", " beserta", "#", "//"];
    let lower = written.to_ascii_lowercase();
    let end = MORE.iter().filter_map(|more| lower.find(more)).filter(|at| *at > 0).min().unwrap_or(written.len());
    written[..end].trim_end()
}

/// "Lirik Lagu Rohani Bahasa Nias" before a song's name, and a colon after it, are no part of it.
pub(crate) fn without_kind(part: &str) -> &str {
    const KINDS: &[&str] = &[
        "lirik",
        "lagu",
        "rohani",
        "kristen",
        "bahasa",
        "daerah",
        "nias",
        "batak",
        "papua",
        "toraja",
        "biak",
        "jawa",
        "simalungun",
        "karo",
        "versi",
        "timor",
        "dawan",
        "sangihe",
        "rote",
        "sabu",
        "dayak",
        "bali",
        "sunda",
        "pakpak",
        "ambon",
        "manado",
        "bahsa",
    ];
    let mut rest = part;
    let mut taken = 0;
    while let Some((word, after)) = Some(rest.split_once(' ').unwrap_or((rest, ""))).filter(|(word, _)| !word.is_empty()) {
        let bare = word.trim_end_matches(':').to_lowercase();
        // "Batak" may begin a title; after "Lirik Lagu" it names the language.
        if !KINDS.contains(&bare.as_str()) || (taken == 0 && !matches!(bare.as_str(), "lirik" | "lagu")) {
            break;
        }
        taken += 1;
        rest = after.trim_start();
    }
    // "Lagu Baru" is a name.
    if taken == 1 && !part.to_lowercase().starts_with("lirik") { part } else { rest }
}

/// "BE 421. Judul" when what stands before names a hymn book and a number.
fn numbered(before: &str, title: &str) -> String {
    match hymn_number(before.trim().trim_end_matches(['.', '-', ':'])) {
        Some(number) => format!("{}. {}", number.to_uppercase(), cased(title)),
        None => cased(title),
    }
}

/// A title in capitals throughout, with a capital for each word only.
fn cased(title: &str) -> String {
    let title = title.trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '-' | ','));
    if title.chars().any(char::is_lowercase) {
        return title.to_string();
    }
    let mut first = true;
    let letter = |c: char| {
        let out = if first { c.to_uppercase().to_string() } else { c.to_lowercase().to_string() };
        first = c.is_whitespace() || matches!(c, '(' | '/' | '-');
        out
    };
    title.chars().map(letter).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_post_s_title_gives_the_song_s_name_its_number_and_its_language() {
        let read = |title: &str, labels: &[&str]| {
            let labels: Vec<_> = labels.iter().map(|label| format!(r#"{{"term":"{label}"}}"#)).collect();
            let json = format!(r#"{{"feed":{{"entry":[{{"title":{{"$t":{title:?}}},"category":[{}],"link":[{{"rel":"alternate","href":"https://b.example/2020/a.html"}}]}}]}}}}"#, labels.join(","));
            posts(&json, "http://b.example").unwrap().0.pop().map(|song| (song.title, song.lang))
        };
        for (title, labels, song, lang) in [
            ("LAGU CONTOH - PENYANYI SATU", &["PENYANYI SATU"][..], "Lagu Contoh", ""),
            ("Penyanyi Satu - DUA CONTOH ", &["Penyanyi Satu"], "Dua Contoh", ""),
            ("B.E. 48 \"RIA CONTOH\"", &["LAGU BATAK"], "BE 48. Ria Contoh", "bbc"),
            ("BE 421 - RIA CONTOH", &[], "BE 421. Ria Contoh", ""),
            ("Lirik Lagu Rohani Bahasa Nias - Lagu Contoh", &["Lagu Bahasa Daerah"], "Lagu Contoh", "nia"),
            ("Lagu Rohani Papua: Mazmur Contoh", &[], "Mazmur Contoh", ""),
            ("Psallo 85 - Karena Contoh", &["Lagu Psallo"], "Karena Contoh", ""),
            ("DI NA CONTOH \"LAGU BATAK\"", &[], "Di Na Contoh", "bbc"),
            ("CONTOH MANIS \"LAGU ROHANI TIMOR\"", &[], "Contoh Manis", ""),
            ("Lirik lagu: SATU CONTOH DAN TERJEMAHAN. No. 2", &[], "Satu Contoh", ""),
            ("PENYANYI &quot;SATU CONTOH&quot;", &[], "Satu Contoh", ""),
        ] {
            assert_eq!(read(title, labels), Some((song.to_string(), lang.to_string())), "{title}");
        }
        assert_eq!((read("Kumpulan Lagu Terbaru", &[]), read("Judul", &["Artikel Rohani"]), read("50+ Lagu Pujian", &[])), (None, None, None));
    }
}

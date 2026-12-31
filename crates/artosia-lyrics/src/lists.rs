//! The three sources whose titles come from a list: LirikLaguKristen.ID's search index, Gema
//! SABDA's list pages (`/daftar_lirik`, never `/search/`, which its robots.txt closes) and the
//! hymn list of Thánh Ca Tin Lành. Titles and addresses only: no words are kept.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::{LyricsError, blogs, books, http, page};

/// More pages than this in one list means the site changed shape.
const MOST_PAGES: u32 = 120;

/// One song of a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Listed {
    pub title: String,
    /// The page's path on the site, such as `/kj_004_hai_mari_sembah`.
    pub path: String,
    /// Its language, when that is known of this song and not of the whole list.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lang: String,
}

/// A list as it was read, and the version name the site gave it.
pub(crate) struct Fresh {
    pub songs: Vec<Listed>,
    pub etag: String,
}

/// A source with a list.
pub(crate) struct List {
    pub name: &'static str,
    pub base: &'static str,
    /// The languages its songs are in, for the order of results.
    pub langs: &'static [&'static str],
    /// The language of every song, or empty when the source mixes them and does not say which.
    pub lang: &'static str,
    /// Reads it again; `None` when it is still the version named.
    pub read: fn(&List, &str) -> Result<Option<Fresh>, LyricsError>,
}

/// The books of kidung.web.id that hold words, and the language of each; empty for a book in
/// several. Its other books are lists of titles.
pub(crate) const BOOKS: [(&str, &str); 22] = [
    ("BE", "bbc"),
    ("BZ", "nia"),
    ("NK", "sda"),
    ("UKP", "nij"),
    ("KPJ", "jv"),
    ("KPK", "jv"),
    ("KPKA", "jv"),
    ("KKB", "su"),
    ("KP", "ban"),
    ("BN", "id"),
    ("KJ", "id"),
    ("NKB", "id"),
    ("PKJ", "id"),
    ("KK", "id"),
    ("GB", "id"),
    ("KPPK", "id"),
    ("KC", "id"),
    ("NR", "id"),
    ("NP", "id"),
    ("NKI", "id"),
    ("PPK", "id"),
    ("KLIK", ""),
];

const LIRIK: &str = "https://liriklagukristen.id";
const GEMA: &str = "https://gema.sabda.org";
const THANH_CA: &str = "https://thanhca.httlvn.org";

pub(crate) static LISTS: [List; 16] = [
    List { name: "LirikLaguKristen.ID", base: LIRIK, langs: &["id", "en"], lang: "", read: read_lirik },
    List { name: "Gema SABDA", base: GEMA, langs: &["id"], lang: "", read: read_gema },
    List { name: "Thánh Ca Tin Lành", base: THANH_CA, langs: &["vi"], lang: "vi", read: read_thanh_ca },
    List { name: "Kidung.web.id", base: "https://kidung.web.id", langs: &["id"], lang: "", read: read_kidung },
    List { name: "Soul Spiritual Song", base: "https://soulspiritualsong.blogspot.com", langs: &["id", "en"], lang: "", read: read_blog },
    List { name: "Christian Song Lyric", base: "https://christiansonglyrick.blogspot.com", langs: &["id", "en"], lang: "", read: read_blog },
    List { name: "Artikel Kasih", base: "https://artikelkasih.blogspot.com", langs: &["id", "en"], lang: "", read: read_blog },
    List { name: "Lirik Lagu Toraja", base: "https://kumpulanliriklagutoraja.blogspot.com", langs: &[], lang: "sda", read: read_blog },
    List { name: "Lagu Dawan", base: "https://liriklagubahasadawan.blogspot.com", langs: &[], lang: "aoz", read: read_blog },
    List { name: "Doding Haleluya", base: "https://dodinghaleluya.blogspot.com", langs: &[], lang: "bts", read: read_blog_pages },
    List { name: "Kitab Ende-Enden GBKP", base: books::KARO, langs: &[], lang: "btx", read: read_karo },
    List { name: "Ende GKPPD", base: books::PAKPAK, langs: &[], lang: "btd", read: read_pakpak },
    List { name: "Lagu Sangihe", base: "https://hendrikotakaonselang.blogspot.com", langs: &[], lang: "sxn", read: read_blog },
    List { name: "Lagu Papua (Biak)", base: "https://liriklaguversipapua.blogspot.com", langs: &[], lang: "bhw", read: read_blog },
    List { name: "Lagu Papua (Lani)", base: "https://lagurohanibahasalanipapua.blogspot.com", langs: &[], lang: "dnw", read: read_blog },
    List { name: "Lagu Papua (Ambai)", base: "https://lagurohanidaerahpapua.blogspot.com", langs: &[], lang: "amk", read: read_blog },
];

/// Whether a song is one of the few in `assets/blocked.txt`.
pub(crate) fn is_blocked(path: &str) -> bool {
    include_str!("../assets/blocked.txt").lines().any(|line| !line.starts_with('#') && line.trim() == path.trim_matches('/'))
}

fn read_lirik(_: &List, etag: &str) -> Result<Option<Fresh>, LyricsError> {
    let Some(answer) = http::list(&format!("{LIRIK}/search-index.json"), &[], etag)? else { return Ok(None) };
    Ok(Some(Fresh { songs: some(lirik_titles(&answer.body)?)?, etag: answer.etag }))
}

fn read_gema(_: &List, _: &str) -> Result<Option<Fresh>, LyricsError> {
    let hymns = http::list(&format!("{GEMA}/daftar_lirik_kidung_jemaat"), &[], "")?.map(|answer| gema_titles(&answer.body)).unwrap_or_default();
    walk(hymns, &format!("{GEMA}/daftar_lirik"), 0, gema_titles)
}

fn read_thanh_ca(_: &List, _: &str) -> Result<Option<Fresh>, LyricsError> {
    walk(Vec::new(), &format!("{THANH_CA}/thanh-ca"), 1, thanh_ca_titles)
}

/// Every book is one page of the site; its search is closed to programs and never asked.
fn read_kidung(list: &List, _: &str) -> Result<Option<Fresh>, LyricsError> {
    let mut songs = Vec::new();
    for (book, lang) in BOOKS {
        match http::list(&format!("{}/nyanyian/buku/{book}", list.base), &[], "") {
            Ok(answer) => songs.extend(answer.iter().flat_map(|answer| kidung_titles(&answer.body, book, lang))),
            // A book that was taken away takes only its own songs along.
            Err(LyricsError::NotFound | LyricsError::BadAnswer(_)) => {}
            Err(why) => return Err(why),
        }
    }
    Ok(Some(Fresh { songs: some(songs)?, etag: String::new() }))
}

fn read_blog(list: &List, _: &str) -> Result<Option<Fresh>, LyricsError> {
    read_feed(list, "/feeds/posts/summary")
}

/// A blog that keeps its songs as pages without a title: the feed must bring their first lines.
fn read_blog_pages(list: &List, _: &str) -> Result<Option<Fresh>, LyricsError> {
    read_feed(list, "/feeds/pages/default")
}

fn read_feed(list: &List, feed: &str) -> Result<Option<Fresh>, LyricsError> {
    let mut songs = Vec::new();
    let mut start = 1;
    for _ in 0..MOST_PAGES {
        let Some(answer) = http::list(&format!("{}{feed}", list.base), &[("alt", "json"), ("max-results", "150"), ("start-index", &start.to_string())], "")? else { break };
        let (more, count) = blogs::posts(&answer.body, list.base).ok_or_else(|| LyricsError::BadAnswer("the feed changed shape".to_string()))?;
        songs.extend(more);
        start += count;
        if count == 0 {
            break;
        }
    }
    Ok(Some(Fresh { songs: some(songs)?, etag: String::new() }))
}

fn read_karo(list: &List, _: &str) -> Result<Option<Fresh>, LyricsError> {
    let mut songs = Vec::new();
    for path in books::KARO_PAGES {
        songs.extend(http::list(&format!("{}{path}", list.base), &[], "")?.iter().flat_map(|answer| books::listed(&answer.body, path, "")));
    }
    Ok(Some(Fresh { songs: some(songs)?, etag: String::new() }))
}

fn read_pakpak(_: &List, etag: &str) -> Result<Option<Fresh>, LyricsError> {
    let Some(answer) = http::list(books::PAKPAK_FILE, &[], etag)? else { return Ok(None) };
    Ok(Some(Fresh { songs: some(books::listed(&answer.body, "", ""))?, etag: answer.etag }))
}

/// Adds the songs of every `?page=` of a list to `songs`. A page past the end repeats the last one
/// or is empty: nothing new means done.
fn walk(mut songs: Vec<Listed>, url: &str, first: u32, titles: fn(&str) -> Vec<Listed>) -> Result<Option<Fresh>, LyricsError> {
    let mut seen: HashSet<String> = songs.iter().map(|song| song.path.clone()).collect();
    for number in first..first + MOST_PAGES {
        let Some(answer) = http::list(url, &[("page", &number.to_string())], "")? else { break };
        let before = songs.len();
        songs.extend(titles(&answer.body).into_iter().filter(|song| seen.insert(song.path.clone())));
        if songs.len() == before {
            break;
        }
    }
    Ok(Some(Fresh { songs: some(songs)?, etag: String::new() }))
}

/// A list with no song in it is a page that changed shape, and must not replace the kept one.
fn some(songs: Vec<Listed>) -> Result<Vec<Listed>, LyricsError> {
    if songs.is_empty() { Err(LyricsError::BadAnswer("the list holds no songs".to_string())) } else { Ok(songs) }
}

/// `[{"s": page name, "t": title, "l": words}]`; the words are read past and dropped.
fn lirik_titles(json: &str) -> Result<Vec<Listed>, LyricsError> {
    #[derive(Deserialize)]
    struct Row {
        s: String,
        t: String,
    }
    let rows: Vec<Row> = serde_json::from_str(json).map_err(|why| LyricsError::BadAnswer(why.to_string()))?;
    Ok(rows.into_iter().map(|row| Listed { title: page::decode(row.t.trim()), path: format!("/{}/", row.s.trim_matches('/')), lang: String::new() }).filter(|song| !song.title.is_empty() && song.path.len() > 2).collect())
}

/// The song links of a Gema list page: `<a href="/path" hreflang="und">Title</a>`.
fn gema_titles(html: &str) -> Vec<Listed> {
    html.split("<a ").skip(1).filter(|link| link.split('>').next().is_some_and(|tag| tag.contains("hreflang=\"und\""))).filter_map(link).collect()
}

/// The hymns of a Thánh Ca list page: `<h3 class="hymn-item-title"><a href="/thanh-ca-1/name">Title</a>`.
fn thanh_ca_titles(html: &str) -> Vec<Listed> {
    html.split("hymn-item-title").skip(1).filter_map(|rest| rest.split_once("<a ").and_then(|(_, rest)| link(rest))).filter(|song| song.path.starts_with("/thanh-ca-")).collect()
}

/// The path and the text of a link, from what follows its `<a `.
fn link(rest: &str) -> Option<Listed> {
    let (tag, rest) = rest.split_once('>')?;
    let path = tag.split_once("href=\"")?.1.split('"').next()?;
    let title = page::decode(rest.split('<').next()?.trim());
    (path.starts_with('/') && !path.contains("://") && !title.is_empty()).then(|| Listed { title, path: path.to_string(), lang: String::new() })
}

/// The songs of a book's page, `<a href="/BE/20" class="lagu-judul">Title</a>`, with their numbers.
fn kidung_titles(html: &str, book: &str, lang: &str) -> Vec<Listed> {
    let songs = html.split("<a ").skip(1).filter(|rest| rest.split('>').next().is_some_and(|tag| tag.contains("lagu-judul"))).filter_map(link);
    songs
        .filter_map(|song| {
            let number = song.path.strip_prefix(&format!("/{book}/"))?.to_string();
            Some(Listed { title: format!("{book} {number}. {}", song.title), path: song.path, lang: lang.to_string() })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(title: &str, path: &str) -> Listed {
        Listed { title: title.to_string(), path: path.to_string(), lang: String::new() }
    }

    #[test]
    fn the_indonesian_index_gives_titles_and_pages_without_words() {
        let json = r#"[{"s":"lagu-contoh","t":"Lagu Contoh (Satu &amp; Dua)","l":"baris satu baris dua"},{"s":"","t":"Kosong"},{"s":"x","t":" "}]"#;
        assert_eq!(lirik_titles(json).unwrap(), [listed("Lagu Contoh (Satu & Dua)", "/lagu-contoh/")]);
        assert!(matches!(lirik_titles("<html>"), Err(LyricsError::BadAnswer(_))));
    }

    #[test]
    fn gema_links_are_read_with_their_paths() {
        let html = r#"<a href="/daftar_lirik_kidung_jemaat" class="x">Daftar</a>
            <a href="/kj_004_lagu_empat" hreflang="und">KJ 004. Lagu Empat </a>
            <a href="/ku_contoh_0" hreflang="und">&#039;Ku Contoh</a><a href="https://luar.example/x" hreflang="und">Luar</a>"#;
        assert_eq!(gema_titles(html), [listed("KJ 004. Lagu Empat", "/kj_004_lagu_empat"), listed("'Ku Contoh", "/ku_contoh_0")]);
    }

    #[test]
    fn a_vietnamese_list_page_gives_its_hymns_once_each() {
        let html = r#"<div class="hymn-item"><a href="/thanh-ca-7/bai-mau" class="hymn-iteam-no"> 007 </a>
            <h3 class="hymn-item-title my-1"><a href="/thanh-ca-7/bai-mau">B&#224;i Mẫu &amp; Thánh</a></h3></div>"#;
        assert_eq!(thanh_ca_titles(html), [listed("Bài Mẫu & Thánh", "/thanh-ca-7/bai-mau")]);
    }

    #[test]
    fn a_hymn_book_page_gives_numbered_titles_in_the_book_s_language() {
        let html = r#"<a href="/nyanyian/buku/BE">BE</a><a href="/BE/20"
                 class="lagu-judul"
                 itemprop="url">
                O Contoh              </a><a href="/BE/21" class="btn">x</a>"#;
        assert_eq!(kidung_titles(html, "BE", "bbc"), [Listed { lang: "bbc".into(), ..listed("BE 20. O Contoh", "/BE/20") }]);
    }

    #[test]
    fn an_empty_list_never_replaces_a_kept_one() {
        assert!(matches!(some(gema_titles("<p>Pindah</p>")), Err(LyricsError::BadAnswer(_))));
    }

    #[test]
    fn the_blocked_songs_are_data() {
        assert!(is_blocked("/auld-lang-syne/"));
        assert!(!is_blocked("/lagu-contoh/"));
        assert!(!is_blocked("/"));
    }
}

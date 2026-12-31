//! Hymn books that stand whole on one address: Pakpak as one JSON file, Karo as one long page.
//! A song of theirs is the address and, behind `#`, its number.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::lists::Listed;
use crate::page;

/// The Pakpak book's window; its songs stand in [`PAKPAK_FILE`] beside it.
pub(crate) const PAKPAK: &str = "https://banurea.github.io/ende-gkppd-app/app/";
pub(crate) const PAKPAK_FILE: &str = "https://banurea.github.io/ende-gkppd-app/app/assets/assets/data/lyrics.json";
pub(crate) const KARO: &str = "https://lagupeekeegbkp.blogspot.com";
pub(crate) const KARO_PAGES: [&str; 2] = ["/2014/12/lagu-kee-gbkp.html", "/2014/12/lagu-pee-gbkp.html"];

/// One song of a book: its number there, its title and its words.
pub(crate) struct Kept {
    pub number: String,
    pub title: String,
    pub words: String,
}

/// The address the song of a book is read from, and its number; `None` when `url` is no such song.
pub(crate) fn place(url: &str) -> Option<(&str, &str)> {
    let (address, number) = url.split_once('#')?;
    if address == PAKPAK {
        return Some((PAKPAK_FILE, number));
    }
    address.starts_with(KARO).then_some((address, number))
}

/// Every song of what stands at the address.
pub(crate) fn songs(body: &str) -> Vec<Kept> {
    if body.trim_start().starts_with('{') { pakpak(body) } else { karo(&page::text_at(body, "div.post-body")) }
}

/// The songs as a list keeps them, for the page at `path`.
pub(crate) fn listed(body: &str, path: &str, lang: &str) -> Vec<Listed> {
    songs(body).into_iter().map(|song| Listed { title: song.title, path: format!("{path}#{}", song.number), lang: lang.to_string() }).collect()
}

fn pakpak(json: &str) -> Vec<Kept> {
    #[derive(Deserialize)]
    struct Verse {
        #[serde(default)]
        lines: Vec<String>,
    }
    #[derive(Deserialize)]
    struct Hymn {
        name: String,
        #[serde(default)]
        verses: Vec<Verse>,
    }
    let hymns: BTreeMap<String, Hymn> = serde_json::from_str(json).unwrap_or_default();
    hymns
        .into_iter()
        .map(|(number, hymn)| Kept { number, title: hymn.name.trim().to_string(), words: hymn.verses.iter().map(|verse| verse.lines.join("\n")).collect::<Vec<_>>().join("\n\n") })
        .filter(|song| !song.title.is_empty() && !song.words.trim().is_empty())
        .collect()
}

/// `12. Title` or `PEE GBKP No. 12` with the title under it, each number one or a few past the last.
fn karo(text: &str) -> Vec<Kept> {
    let mut out: Vec<Kept> = Vec::new();
    let mut last = 0;
    for line in text.lines().map(str::trim) {
        let (headed, rest) = line.split_once("GBKP No.").map_or((false, line), |(_, rest)| (true, rest.trim()));
        let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let number = rest[..digits].parse::<u32>().ok().filter(|number| (last + 1..=last + MOST_LEFT_OUT).contains(number));
        let title = rest[digits..].trim_start_matches(['.', ' ', '\u{a0}']);
        match number {
            Some(number) if headed || (rest[digits..].starts_with('.') && title.chars().any(char::is_alphabetic)) => {
                last = number;
                out.push(Kept { number: number.to_string(), title: title.to_string(), words: String::new() });
            }
            _ => {
                let Some(song) = out.last_mut() else { continue };
                if song.title.is_empty() {
                    song.title = line.to_string();
                } else {
                    song.words.push_str(line);
                    song.words.push('\n');
                }
            }
        }
    }
    out.retain(|song| !song.title.is_empty() && !song.words.trim().is_empty());
    out
}

/// So many numbers in a row may be missing from a book.
const MOST_LEFT_OUT: u32 = 6;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_on_one_page_is_cut_at_its_numbers_and_not_at_a_verse() {
        let html = "<div class='post-body'>BUKU<br>1. Lagu Satu<br>baris a<br>1. baris b<br><br>baris c<br>3. Lagu Tiga<br>baris d<br>90. baris e</div>";
        let songs = songs(html);
        assert_eq!(songs.iter().map(|song| (song.number.as_str(), song.title.as_str())).collect::<Vec<_>>(), [("1", "Lagu Satu"), ("3", "Lagu Tiga")]);
        assert_eq!(songs[0].words.trim(), "baris a\n1. baris b\n\nbaris c");
        assert_eq!(super::songs("<div class='post-body'><b>PEE GBKP No. 1</b><div>Judul</div><div>baris</div></div>")[0].title, "Judul");
    }

    #[test]
    fn a_book_in_one_file_gives_its_songs_with_words() {
        let json = r#"{"BE1":{"name":" Judul ","verses":[{"l":"1","lines":["satu","dua"]},{"lines":["tiga"]}]},"BE2":{"name":"Kosong"}}"#;
        assert_eq!(listed(json, "/x", "btd"), [Listed { title: "Judul".into(), path: "/x#BE1".into(), lang: "btd".into() }]);
        assert_eq!(songs(json)[0].words, "satu\ndua\n\ntiga");
        assert_eq!(place(&format!("{PAKPAK}#BE1")), Some((PAKPAK_FILE, "BE1")));
        assert_eq!(place("https://contoh.example/#BE1"), None);
    }
}

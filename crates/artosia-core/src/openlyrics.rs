//! Reading OpenLyrics, the XML song format worship programs exchange (openlyrics.org).
//!
//! A `<verse name="v1" lang="id">` is a section and each `<lines>` in it is one slide, so the
//! writer's slide breaks survive. Verses that repeat a name in another `lang` are the same
//! section in another language: the first language is the song's words, and every further
//! language is a translation of its own under its `lang` tag. A verse with a `translit`
//! attribute is a transliteration and is kept under its own tag (`ja-Latn`), never merged into
//! another language's words. Comments, formatting tags and the names of chords are dropped.
//!
//! [`write`] gives a song back in the same format, so a church's songs can be taken to another
//! program or another computer.

use std::io;
use std::path::{Path, PathBuf};

use quick_xml::Reader;
use quick_xml::escape::{escape, resolve_predefined_entity};
use quick_xml::events::Event;

use crate::song::{SectionKind, Song, Tag, Translation, parse_order, parse_tag};

struct Verse {
    name: String,
    lang: String,
    /// The script a transliteration is written in; empty for the language's own words.
    translit: String,
    /// One entry per `<lines>`: the lines of a slide.
    slides: Vec<Vec<String>>,
}

impl Verse {
    /// The language tag this verse's words go under: `ja`, or `ja-Latn` for a transliteration.
    fn tag(&self) -> String {
        match (self.lang.is_empty(), self.translit.is_empty()) {
            (_, true) => self.lang.clone(),
            (true, false) => script(&self.translit),
            (false, false) => format!("{}-{}", self.lang, script(&self.translit)),
        }
    }
}

/// A script as a tag writes it: `latn` becomes `Latn`. The format's own examples name the language
/// whose readers it is spelled for instead (`translit="en"`), and others the system (`pinyin`):
/// those are Latin letters.
fn script(value: &str) -> String {
    if value.len() != 4 || !value.chars().all(|c| c.is_ascii_alphabetic()) {
        return "Latn".to_string();
    }
    let mut chars = value.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect()).unwrap_or_default()
}

fn attribute(start: &quick_xml::events::BytesStart<'_>, name: &str) -> String {
    // Verse names and language codes carry no entities, so the raw value is the value.
    start.try_get_attribute(name).ok().flatten().map(|attribute| attribute.value.to_string()).unwrap_or_default()
}

fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The tag a verse's name gives and the letter after it: `c1b` is part b of chorus 1. None for a
/// name of the writer's own.
fn read_name(name: &str) -> Option<(Tag, Option<char>)> {
    if let Some(tag) = parse_tag(name) {
        return Some((tag, None));
    }
    let letter = name.chars().last().filter(char::is_ascii_lowercase)?;
    let base = &name[..name.len() - 1];
    // Only a short name has parts: one letter and its number.
    let short = base.starts_with(|c: char| c.is_ascii_lowercase()) && base[1..].chars().all(|c| c.is_ascii_digit());
    parse_tag(base).filter(|_| short).map(|tag| (tag, Some(letter)))
}

/// The tag of every verse name of a song, and its order written with them.
///
/// OpenLP names two choruses `c1a` and `c1b` and keeps `c1` in the order, where it shows both, so
/// lettered verses are one part when the order names them as one or always one after the other.
/// Sung apart, each is a part of its own. A name nobody can read is a part too: words are never
/// left out for the name they are under.
fn read_names(names: &[String], order: &str) -> (std::collections::HashMap<String, Tag>, String) {
    let sung: Vec<String> = order.split_whitespace().map(str::to_lowercase).collect();
    let mut tags: std::collections::HashMap<String, Tag> = std::collections::HashMap::new();
    let mut used: Vec<Tag> = names.iter().filter_map(|name| read_name(name)).map(|(tag, _)| tag).collect();
    let mut free = |kind: SectionKind| {
        let tag = (1..=u8::MAX).map(|number| Tag::new(kind, number)).find(|tag| !used.contains(tag)).unwrap_or(Tag::new(kind, u8::MAX));
        used.push(tag);
        tag
    };
    // Lettered names that are sung as the part before them, and so go from the order.
    let mut joined: Vec<&String> = Vec::new();
    for (at, name) in names.iter().enumerate() {
        let Some((tag, _)) = read_name(name) else {
            tags.insert(name.clone(), free(SectionKind::Other));
            continue;
        };
        let group: Vec<usize> = (0..names.len()).filter(|other| read_name(&names[*other]).is_some_and(|(theirs, _)| theirs == tag)).collect();
        if group[0] == at {
            tags.insert(name.clone(), tag);
            continue;
        }
        let member = |sung: &String| group.iter().position(|other| names[*other] == *sung);
        let together = if sung.iter().any(|name| member(name).is_some() && read_name(name).is_some_and(|(_, letter)| letter.is_some())) {
            // Each time one is sung, the next one follows, round to the first again.
            let runs: Vec<Option<usize>> = sung.iter().map(member).collect();
            runs.iter().enumerate().all(|(place, now)| match now {
                Some(now) if now + 1 < group.len() => runs.get(place + 1) == Some(&Some(now + 1)),
                _ => true,
            }) && runs.iter().enumerate().all(|(place, now)| !matches!(now, Some(now) if *now > 0) || (place > 0 && runs[place - 1] == now.map(|now| now - 1)))
        } else {
            !sung.is_empty() || group.last().is_some_and(|last| last - group[0] + 1 == group.len())
        };
        if together {
            joined.push(name);
            tags.insert(name.clone(), tag);
        } else {
            tags.insert(name.clone(), free(tag.kind));
        }
    }
    let plain = sung.iter().all(|name| tags.get(name).is_none_or(|tag| parse_tag(name) == Some(*tag)));
    let order = if plain {
        order.to_string()
    } else {
        sung.iter().filter(|name| !joined.contains(name)).map(|name| tags.get(name).map_or_else(|| name.clone(), Tag::short)).collect::<Vec<_>>().join(" ")
    };
    (tags, order)
}

/// The marker text of the verses in one language.
fn marker_text(verses: &[&Verse], tags: &std::collections::HashMap<String, Tag>) -> String {
    let mut out = String::new();
    // The lettered parts of one section are its slides, wherever the file has them.
    let mut sections: Vec<(Tag, &str, Vec<&Vec<String>>)> = Vec::new();
    for verse in verses {
        let Some(tag) = tags.get(&verse.name) else { continue };
        match sections.iter_mut().find(|(have, name, _)| have == tag && *name != verse.name) {
            Some((_, _, slides)) => slides.extend(&verse.slides),
            None => sections.push((*tag, verse.name.as_str(), verse.slides.iter().collect())),
        }
    }
    for (tag, _, slides) in sections {
        out.push_str(&tag.marker());
        out.push('\n');
        for (at, slide) in slides.into_iter().enumerate() {
            if at > 0 {
                out.push('\n');
            }
            for line in slide {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    out
}

/// Reads one OpenLyrics document. None when it is not XML or holds no lyrics.
pub fn read(xml: &str) -> Option<Song> {
    let mut reader = Reader::from_str(xml);
    let mut path: Vec<String> = Vec::new();
    let mut titles: Vec<String> = Vec::new();
    let mut authors: Vec<String> = Vec::new();
    let mut song = Song::default();
    let mut verses: Vec<Verse> = Vec::new();
    let mut text = String::new();
    let mut lines: Vec<String> = Vec::new();
    let mut repeat = 1usize;
    // Text inside a comment is not sung. A chord stands round the words it is played over.
    let mut muted = 0usize;
    let hymn = |start: &quick_xml::events::BytesStart<'_>| attribute(start, "entry").chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u32>().unwrap_or(0);
    loop {
        let event = reader.read_event().ok()?;
        match event {
            Event::Start(start) => {
                let name = start.local_name().as_ref().to_string();
                match name.as_str() {
                    "verse" => verses.push(Verse { name: attribute(&start, "name").trim().to_lowercase(), lang: attribute(&start, "lang"), translit: attribute(&start, "translit"), slides: Vec::new() }),
                    "lines" => {
                        lines.clear();
                        text.clear();
                        repeat = attribute(&start, "repeat").parse::<usize>().unwrap_or(1).clamp(1, 9);
                    }
                    "songbook" if song.number == 0 => song.number = hymn(&start),
                    "comment" => muted += 1,
                    "title" | "author" | "copyright" | "ccliNo" | "key" | "verseOrder" => text.clear(),
                    _ => {}
                }
                path.push(name);
            }
            Event::Empty(start) => {
                if start.local_name().as_ref() == "br" && path.iter().any(|name| name == "lines") {
                    lines.push(std::mem::take(&mut text));
                } else if start.local_name().as_ref() == "songbook" && song.number == 0 {
                    song.number = hymn(&start);
                }
            }
            Event::Text(content) => {
                if muted == 0 {
                    text.push_str(&content);
                }
            }
            Event::CData(content) => {
                if muted == 0 {
                    text.push_str(&content);
                }
            }
            Event::GeneralRef(entity) => {
                if muted == 0 {
                    if let Ok(Some(character)) = entity.resolve_char_ref() {
                        text.push(character);
                    } else if let Some(value) = resolve_predefined_entity(&entity) {
                        text.push_str(value);
                    }
                }
            }
            Event::End(_) => {
                let Some(name) = path.pop() else { continue };
                match name.as_str() {
                    "comment" => muted = muted.saturating_sub(1),
                    // Version 0.7 has an element for each line.
                    "line" => lines.push(std::mem::take(&mut text)),
                    "lines" => {
                        lines.push(std::mem::take(&mut text));
                        let slide: Vec<String> = lines.drain(..).map(|line| tidy(&line)).filter(|line| !line.is_empty()).collect();
                        if let (Some(verse), false) = (verses.last_mut(), slide.is_empty()) {
                            verse.slides.extend(std::iter::repeat_n(slide, repeat));
                        }
                    }
                    "title" if !tidy(&text).is_empty() => titles.push(tidy(&text)),
                    "author" if !tidy(&text).is_empty() => authors.push(tidy(&text)),
                    "copyright" => song.copyright = tidy(&text),
                    "ccliNo" => song.ccli = tidy(&text),
                    "key" => song.key = tidy(&text),
                    "verseOrder" => song.order = tidy(&text),
                    _ => {}
                }
                if !path.iter().any(|name| name == "lines") {
                    text.clear();
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    verses.retain(|verse| !verse.slides.is_empty());
    // A language's words are the verses sharing a tag; a transliteration is its own entry under
    // its own tag, never merged into the words of the language it writes out.
    let first = verses.iter().find(|verse| verse.translit.is_empty()).or(verses.first())?.tag();
    let mut tags: Vec<String> = Vec::new();
    for verse in &verses {
        if !tags.contains(&verse.tag()) {
            tags.push(verse.tag());
        }
    }
    let mut names: Vec<String> = Vec::new();
    for verse in &verses {
        if !names.contains(&verse.name) {
            names.push(verse.name.clone());
        }
    }
    let (sections, order) = read_names(&names, &song.order);
    song.order = order;
    let text_of = |tag: &str| marker_text(&verses.iter().filter(|verse| verse.tag() == tag).collect::<Vec<_>>(), &sections);
    // `und` is the code for a language nobody named.
    let known = |tag: &str| if tag == UNNAMED { String::new() } else { tag.to_string() };
    song.lyrics = text_of(&first);
    song.lang = known(&first);
    song.translations = tags.iter().filter(|tag| **tag != first).map(|tag| Translation { lang: known(tag), text: text_of(tag) }).filter(|t| !t.text.is_empty()).collect();
    if song.lyrics.is_empty() {
        return None;
    }
    let mut titles = titles.into_iter();
    song.title = titles.next().unwrap_or_default();
    song.alt_title = titles.collect::<Vec<_>>().join(" / ");
    song.author = authors.join(", ");
    Some(song)
}

/// BCP 47's code for an undetermined language.
const UNNAMED: &str = "und";

/// A verse's name: `v1`, `c`, `b2`.
fn verse_name(tag: Tag) -> String {
    let letter = match tag.kind {
        SectionKind::Verse => 'v',
        SectionKind::PreChorus => 'p',
        SectionKind::Chorus => 'c',
        SectionKind::Bridge => 'b',
        SectionKind::Intro => 'i',
        SectionKind::Ending => 'e',
        SectionKind::Other => 'o',
    };
    if tag.kind == SectionKind::Verse || tag.number > 1 { format!("{letter}{}", tag.number) } else { letter.to_string() }
}

/// A song as an OpenLyrics 0.9 document, which [`read`] gives back as the same song.
pub fn write(song: &Song) -> String {
    // A control character may not stand in XML at all, written out or not.
    let plain = |text: &str| escape(text.chars().filter(|c| !c.is_control()).collect::<String>()).into_owned();
    let mut properties = String::new();
    let mut field = |name: &str, text: &str| {
        if !text.trim().is_empty() {
            properties.push_str(&format!("    <{name}>{}</{name}>\n", plain(text.trim())));
        }
    };
    let parsed = song.parsed();
    let written: Vec<Tag> = parsed[0].iter().map(|section| section.tag).collect();
    let mut order: Vec<Tag> = parse_order(&song.order).into_iter().filter(|tag| written.contains(tag)).collect();
    // A part sung again is written once and repeated by the order.
    if order.is_empty() && written.iter().enumerate().any(|(at, tag)| written[..at].contains(tag)) {
        order = written;
    }
    field("copyright", &song.copyright);
    field("ccliNo", &song.ccli);
    field("key", &song.key);
    field("verseOrder", &order.into_iter().map(verse_name).collect::<Vec<_>>().join(" "));
    let list = |group: &str, name: &str, values: Vec<&str>| {
        let rows: String = values.into_iter().map(str::trim).filter(|value| !value.is_empty()).map(|value| format!("<{name}>{}</{name}>", plain(value))).collect();
        if rows.is_empty() { String::new() } else { format!("    <{group}>{rows}</{group}>\n") }
    };
    let titles = list("titles", "title", std::iter::once(song.title.as_str()).chain(song.alt_title.split(" / ")).collect());
    let authors = list("authors", "author", song.author.split(", ").collect());
    let songbook = if song.number > 0 { format!("    <songbooks><songbook name=\"Artosia\" entry=\"{}\"/></songbooks>\n", song.number) } else { String::new() };
    let mut lyrics = String::new();
    for (language, ((code, _), sections)) in song.texts().zip(&parsed).enumerate() {
        let code = if code.is_empty() && language > 0 { UNNAMED } else { code };
        let (lang, translit) = code.strip_suffix("-Latn").map_or((code, ""), |lang| (lang, " translit=\"Latn\""));
        let lang = if lang.is_empty() { String::new() } else { format!(" lang=\"{}\"{translit}", plain(lang)) };
        for (at, section) in sections.iter().enumerate() {
            if sections[..at].iter().any(|earlier| earlier.tag == section.tag) {
                continue;
            }
            let slides: String = section.groups().into_iter().map(|lines| format!("<lines>{}</lines>", lines.iter().map(|line| plain(line)).collect::<Vec<_>>().join("<br/>"))).collect();
            lyrics.push_str(&format!("    <verse name=\"{}\"{lang}>{slides}</verse>\n", verse_name(section.tag)));
        }
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<song xmlns=\"http://openlyrics.info/namespace/2009/song\" version=\"0.9\" createdIn=\"Artosia\" modifiedIn=\"Artosia\">\n  <properties>\n{titles}{authors}{properties}{songbook}  </properties>\n  <lyrics>\n{lyrics}  </lyrics>\n</song>\n"
    )
}

/// The name a song's file gets, without its extension: the id it had in the library it came from,
/// so that library still knows it, else its title. The page a song was read from is no such id.
pub fn file_name(song: &Song) -> String {
    let from = if song.source.is_empty() || song.source.contains("://") { format!("{} {}", song.title, song.id) } else { song.source.clone() };
    let kept: String = from.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_') { c } else { ' ' }).collect();
    kept.split_whitespace().collect::<Vec<_>>().join("-").chars().take(80).collect()
}

/// Writes every song that has words into one zip, a file each under `songs/`, which the import
/// reads back. Returns how many went in. The zip appears whole or not at all.
pub fn write_zip(songs: &[Song], out: &Path) -> io::Result<usize> {
    let partial = out.with_extension("partial");
    let mut names: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut pack = || -> io::Result<()> {
        let mut writer = zip::ZipWriter::new(io::BufWriter::new(std::fs::File::create(&partial)?));
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for song in songs.iter().filter(|song| !song.sections().is_empty()) {
            let mut name = file_name(song);
            // Two libraries may have used one id, and Windows tells no capitals apart.
            if !names.insert(name.to_lowercase()) {
                name = format!("{name}-{}", song.id);
                names.insert(name.to_lowercase());
            }
            writer.start_file(format!("songs/{name}.xml"), options).map_err(io::Error::other)?;
            io::Write::write_all(&mut writer, write(song).as_bytes())?;
        }
        io::Write::flush(&mut writer.finish().map_err(io::Error::other)?)?;
        std::fs::rename(&partial, out)
    };
    let count = songs.iter().filter(|song| !song.sections().is_empty()).count();
    let done = pack();
    if done.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    done.map(|()| count)
}

/// What a library's `index.json` says about a song beside its XML: its kind and its other
/// titles, as Artosia's cleaned church library writes them. Missing or unreadable means none.
fn index_rows(folder: &Path) -> std::collections::HashMap<String, (String, Vec<String>)> {
    let mut out = std::collections::HashMap::new();
    let found = [folder.join("index.json"), folder.join("..").join("index.json")].into_iter().find_map(|path| std::fs::read_to_string(path).ok());
    let Some(rows) = found.and_then(|text| serde_json::from_str::<Vec<serde_json::Value>>(&text).ok()) else { return out };
    for row in rows {
        let Some(id) = row.get("id").and_then(|id| id.as_str()) else { continue };
        let kind = row.get("kind").and_then(|kind| kind.as_str()).unwrap_or("song").to_string();
        let titles = row
            .get("alt_titles")
            .and_then(|titles| titles.as_array())
            .map(|titles| titles.iter().filter_map(|title| title.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        out.insert(id.to_string(), (kind, titles));
    }
    out
}

/// The songs of one file: one for OpenLyrics, any number for EasiSlides' own export. None when it
/// is neither.
fn read_file(file: &Path) -> Option<Vec<Song>> {
    let xml = crate::bible_file::text_of(std::fs::read(file).ok()?);
    if let Some(songs) = crate::import::read_easislides_export(&xml) {
        return Some(songs);
    }
    let mut song = read(&xml)?;
    // The file name is the song's id in its library and survives a change of title.
    song.source = file.file_stem().map(|stem| stem.to_string_lossy().to_string()).unwrap_or_default();
    if song.title.is_empty() {
        song.title = song.first_line().unwrap_or_else(|| song.source.clone());
    }
    Some(vec![song])
}

/// The songs in these files, with the count that could not be read: a file dropped on the window
/// is read alone, never with the rest of its folder.
pub fn read_files(files: &[PathBuf]) -> (Vec<Song>, usize) {
    let (mut songs, mut failed) = (Vec::new(), 0);
    for file in files {
        match read_file(file) {
            Some(found) => songs.extend(found),
            None => failed += 1,
        }
    }
    (songs, failed)
}

/// Every OpenLyrics song in a folder, its `songs` subfolder, or the nearest folder inside it
/// that holds XML files, with the count of files that could not be read. Empty placeholders are skipped.
pub fn read_folder(folder: &Path) -> (Vec<Song>, usize) {
    let inner = folder.join("songs");
    let folder = if crate::import::has_files(&inner, &["xml"]) {
        inner
    } else {
        crate::import::find_within(folder, |dir| crate::import::has_files(dir, &["xml"])).unwrap_or_else(|| folder.to_path_buf())
    };
    let extras = index_rows(&folder);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("xml")))
        .collect();
    files.sort();
    let (mut songs, mut failed) = (Vec::new(), 0);
    for file in files {
        let id = file.file_stem().map(|stem| stem.to_string_lossy().to_string()).unwrap_or_default();
        let extra = extras.get(&id);
        if extra.is_some_and(|(kind, _)| kind == "empty") {
            continue;
        }
        let Some(mut found) = read_file(&file) else {
            failed += 1;
            continue;
        };
        if let (Some((_, titles)), [song]) = (extra, found.as_mut_slice()) {
            let mut all: Vec<String> = song.alt_title.split(" / ").filter(|title| !title.is_empty()).map(str::to_string).collect();
            for title in titles {
                if *title != song.title && !all.contains(title) {
                    all.push(title.clone());
                }
            }
            song.alt_title = all.join(" / ");
        }
        songs.extend(found);
    }
    (songs, failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::Languages;

    const SAMPLE: &str = r#"<?xml version='1.0' encoding='UTF-8'?>
<song xmlns="http://openlyrics.info/namespace/2009/song" version="0.9">
  <properties>
    <titles><title lang="id">Pagi di Bukit</title><title lang="en">Morning on the Hill</title></titles>
    <authors><author>A. Writer</author></authors>
    <verseOrder>v1 c v1 c</verseOrder>
  </properties>
  <lyrics>
    <verse name="v1" lang="id">
      <lines>Terang pagi <chord name="G"/>di lembah<br/>Kami bangun &amp; bernyanyi</lines>
      <lines><comment>repeat</comment>S'gala puji bagi-Mu</lines>
    </verse>
    <verse name="c" lang="id"><lines>Nyanyikanlah<br />bersama</lines></verse>
    <verse name="v1" lang="en"><lines>First light in the valley<br/>We wake and sing</lines><lines>All praise to you</lines></verse>
  </lyrics>
</song>"#;

    /// A real zip of songs, named by `ARTOSIA_SONG_ZIP`, reads as its songs. It does nothing
    /// without the variable: a church's own songs never enter the repository.
    #[test]
    fn a_real_zip_named_by_the_environment_reads() {
        let Some(zip) = std::env::var_os("ARTOSIA_SONG_ZIP") else { return };
        let folder = crate::import::as_folder(Path::new(&zip)).unwrap_or_else(|error| panic!("{error}"));
        let (songs, failed) = read_folder(&folder);
        let _ = std::fs::remove_dir_all(&folder);
        println!("{} songs read, {failed} files failed", songs.len());
        assert!(!songs.is_empty());
    }

    #[test]
    fn songs_are_found_in_the_folder_extract_all_doubles() {
        // Extract All of artosia-lagu.zip makes artosia-lagu/artosia-lagu/songs.
        let picked = std::env::temp_dir().join(format!("artosia-nested-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&picked);
        let songs = picked.join("artosia-lagu").join("songs");
        std::fs::create_dir_all(&songs).unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(songs.join("s0001-made-up.xml"), SAMPLE).unwrap_or_else(|error| panic!("{error}"));
        let (found, failed) = read_folder(&picked);
        let (deeper, _) = read_folder(&picked.join("artosia-lagu"));
        let (empty, _) = read_folder(&std::env::temp_dir().join("artosia-nested-none"));
        let _ = std::fs::remove_dir_all(&picked);
        assert_eq!((found.len(), failed, deeper.len(), empty.len()), (1, 0, 1, 0));
    }

    #[test]
    fn verses_slides_and_titles_are_read() {
        let song = read(SAMPLE).unwrap_or_default();
        assert_eq!(song.title, "Pagi di Bukit");
        assert_eq!(song.alt_title, "Morning on the Hill");
        assert_eq!(song.author, "A. Writer");
        assert_eq!(song.order, "v1 c v1 c");
        assert_eq!(song.lyrics, "[1]\nTerang pagi di lembah\nKami bangun & bernyanyi\n\nS'gala puji bagi-Mu\n[chorus]\nNyanyikanlah\nbersama\n");
        assert_eq!((song.lang.as_str(), song.translations.len()), ("id", 1));
        assert_eq!(song.translations[0].lang, "en");
        assert_eq!(song.translations[0].text, "[1]\nFirst light in the valley\nWe wake and sing\n\nAll praise to you\n");
    }

    #[test]
    fn each_lines_element_is_a_slide_and_the_second_language_follows() {
        let song = read(SAMPLE).unwrap_or_default();
        let both = Languages { shown: vec!["id".into(), "en".into()], solo: None };
        let deck = crate::deck::song_deck_in(&song, 4, "", &both, &|_| true);
        let texts: Vec<&str> = deck.slides.iter().map(|slide| slide.text.as_str()).collect();
        assert_eq!(texts.len(), 6);
        assert_eq!(texts[1], "S'gala puji bagi-Mu");
        assert_eq!(deck.slides[1].more[0].text, "All praise to you");
        assert_eq!(deck.slides[2].label, "Chorus");
    }

    #[test]
    fn every_language_is_kept_under_its_own_tag() {
        let xml = r#"<song><lyrics>
            <verse name="v1" lang="id"><lines>Satu</lines><lines>Dua</lines></verse>
            <verse name="v1" lang="en"><lines>One</lines><lines>Two</lines></verse>
            <verse name="v1" lang="jv"><lines>Siji</lines><lines>Loro</lines></verse>
        </lyrics></song>"#;
        let song = read(xml).unwrap_or_default();
        assert_eq!(song.lyrics, "[1]\nSatu\n\nDua\n");
        let tags: Vec<(&str, &str)> = song.translations.iter().map(|t| (t.lang.as_str(), t.text.as_str())).collect();
        assert_eq!(tags, [("en", "[1]\nOne\n\nTwo\n"), ("jv", "[1]\nSiji\n\nLoro\n")]);
    }

    #[test]
    fn a_transliteration_is_its_own_entry_and_never_merged() {
        let xml = r#"<song><lyrics>
            <verse name="v1" lang="ja"><lines>ひとつ</lines></verse>
            <verse name="v1" lang="ja" translit="latn"><lines>hitotsu</lines></verse>
            <verse name="v1" lang="en"><lines>One</lines></verse>
        </lyrics></song>"#;
        let song = read(xml).unwrap_or_default();
        assert_eq!((song.lang.as_str(), song.lyrics.as_str()), ("ja", "[1]\nひとつ\n"));
        let tags: Vec<(&str, &str)> = song.translations.iter().map(|t| (t.lang.as_str(), t.text.as_str())).collect();
        assert_eq!(tags, [("ja-Latn", "[1]\nhitotsu\n"), ("en", "[1]\nOne\n")]);
        // The words of "ja" hold nothing of the transliteration.
        assert!(!song.lyrics.contains("hitotsu"));
    }

    fn lyrics(order: &str, verses: &str) -> Song {
        read(&format!("<song><properties><verseOrder>{order}</verseOrder></properties><lyrics>{verses}</lyrics></song>")).unwrap_or_default()
    }

    fn verse(name: &str, words: &str) -> String {
        format!("<verse name=\"{name}\"><lines>{words}</lines></verse>")
    }

    #[test]
    fn a_verse_named_with_a_letter_or_a_word_of_its_own_keeps_its_words() {
        // As OpenLP writes a song with two choruses: the order says c1 and shows both.
        let song = lyrics("v1 c1 v2 c1", &[verse("v1", "a"), verse("c1a", "b"), verse("v2", "c"), verse("c1b", "d")].concat());
        assert_eq!((song.lyrics.as_str(), song.order.as_str()), ("[1]\na\n[chorus]\nb\n\nd\n[2]\nc\n", "v1 c1 v2 c1"));
        // Always one after the other they are one part, with or without an order.
        let pair = [verse("v1a", "a"), verse("v1b", "b"), verse("ca", "c")].concat();
        assert_eq!((lyrics("", &pair).lyrics.as_str(), lyrics("v1a v1b ca v1a v1b", &pair).order.as_str()), ("[1]\na\n\nb\n[chorus]\nc\n", "V1 C V1"));
        // Sung apart they are two, and the order says which.
        let song = lyrics("v1 c1a c1b c1a", &[verse("v1", "a"), verse("c1a", "b"), verse("c1b", "c")].concat());
        assert_eq!((song.lyrics.as_str(), song.order.as_str()), ("[1]\na\n[chorus]\nb\n[chorus 2]\nc\n", "V1 C C2 C"));
        // A name nobody knows is a part, and the order finds it.
        let song = lyrics("v1 rap", &[verse("v1", "a"), verse("rap", "b")].concat());
        assert_eq!((song.lyrics.as_str(), song.order.as_str()), ("[1]\na\n[part 1]\nb\n", "V1 X"));
        assert_eq!(song.arranged().len(), 2);
    }

    #[test]
    fn words_under_a_chord_old_line_elements_repeats_and_the_hymn_number_are_read() {
        let chords = "Made <chord root=\"C\" structure=\"dom7\">up</chord> wor<chord name=\"G\"/>ds";
        assert_eq!(lyrics("", &verse("v1", chords)).lyrics, "[1]\nMade up words\n");
        assert_eq!(lyrics("", &verse("v1", "<line>one</line><line>two<comment>x</comment></line>")).lyrics, "[1]\none\ntwo\n");
        assert_eq!(lyrics("", "<verse name=\"c\"><lines repeat=\"2\">again</lines></verse>").lyrics, "[chorus]\nagain\n\nagain\n");
        let xml = "<song><properties><songbooks><songbook name=\"x\" entry=\"153c\"/></songbooks></properties><lyrics><verse name=\"v1\"><lines>a</lines></verse></lyrics></song>";
        assert_eq!(read(xml).map(|song| song.number), Some(153));
        // Spelled for English readers, or in pinyin, it is Latin letters.
        let xml = "<song><lyrics><verse name=\"v1\" lang=\"he\"><lines>x</lines></verse><verse name=\"v1\" lang=\"he\" translit=\"en\"><lines>y</lines></verse></lyrics></song>";
        assert_eq!(read(xml).unwrap_or_default().translations[0].lang, "he-Latn");
    }

    #[test]
    fn a_song_written_out_reads_back_as_itself() {
        let song = Song {
            title: "Made & <up>".into(),
            alt_title: "Buatan / Second".into(),
            author: "A. Writer, B. Writer".into(),
            copyright: "Free \"for all\"".into(),
            ccli: "123".into(),
            key: "G".into(),
            number: 48,
            order: "V1 C*2 B2".into(),
            lyrics: "[1]\nsatu\ndua\n\ntiga\n[chorus]\nref\n[bridge]\nx\n[bridge 2]\ny\n[part 1]\nz\n".into(),
            translations: vec![
                Translation { lang: "en".into(), text: "[1]\none\ntwo\n\nthree\n[chorus]\nref en\n".into() },
                Translation { lang: "ja-Latn".into(), text: "[1]\nichi\n".into() },
                Translation { lang: String::new(), text: "[1]\nuno\n".into() },
            ],
            ..Song::default()
        };
        let back = read(&write(&song)).unwrap_or_default();
        assert_eq!(crate::song::parse_order(&back.order), crate::song::parse_order(&song.order));
        assert_eq!(Song { order: song.order.clone(), ..back }, song);
        // What a volunteer pasted with a repeat note is sung as often after it comes back.
        let pasted = Song { title: "Pasted".into(), lyrics: "Verse 1\na\n[Chorus x2]\nb\n".into(), ..Song::default() };
        let back = read(&write(&pasted)).unwrap_or_default();
        assert_eq!((back.lyrics.as_str(), back.order.as_str()), ("[1]\na\n[chorus]\nb\n", "v1 c c"));
    }

    #[test]
    fn a_zip_of_songs_is_read_back_by_the_import() {
        let folder = std::env::temp_dir().join(format!("artosia-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("{error}"));
        let song = |id: i64, title: &str, source: &str, lyrics: &str| Song { id, title: title.into(), source: source.into(), lyrics: lyrics.into(), ..Song::default() };
        let songs = [song(1, "One: a/b?", "", "[1]\na\n"), song(2, "Two", "s0001", "[1]\nb\n"), song(3, "Three", "S0001", "[1]\nc\n"), song(4, "No words", "", "")];
        let zip = folder.join("songs.zip");
        assert_eq!(write_zip(&songs, &zip).unwrap_or_default(), 3);
        assert_eq!((file_name(&songs[0]).as_str(), file_name(&songs[1]).as_str()), ("One-a-b-1", "s0001"));
        let unpacked = crate::import::as_folder(&zip).unwrap_or_else(|error| panic!("{error}"));
        let (mut found, failed) = read_folder(&unpacked);
        found.sort_by(|a, b| a.lyrics.cmp(&b.lyrics));
        assert_eq!((found.iter().map(|song| song.title.as_str()).collect::<Vec<_>>(), failed), (vec!["One: a/b?", "Two", "Three"], 0));
        assert!(!folder.join("songs.partial").exists());
        let _ = std::fs::remove_dir_all(&unpacked);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn text_that_is_not_a_song_is_refused() {
        assert!(read("not xml at all").is_none());
        assert!(read("<song><properties/></song>").is_none());
    }
}

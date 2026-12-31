//! The XML Bibles of other worship programs: Zefania (`<XMLBIBLE>`), OSIS (`<osis>`) and OpenSong
//! (`<bible><b><c><v>`). All three are books of chapters of verses under other names, so one walk
//! reads them. After OpenLP's importers `zefania.py`, `osis.py` and `opensong.py` and FreeShow's
//! converters of the same names.

use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};

use crate::bible::book_named;
use crate::bible_file::{Collector, ImportError, Parsed, attribute};

/// OSIS' names for the 66 books, in canonical order.
const OSIS: [&str; 66] = [
    "Gen", "Exod", "Lev", "Num", "Deut", "Josh", "Judg", "Ruth", "1Sam", "2Sam", "1Kgs", "2Kgs", "1Chr", "2Chr", "Ezra", "Neh", "Esth", "Job", "Ps", "Prov", "Eccl", "Song", "Isa", "Jer", "Lam", "Ezek", "Dan", "Hos", "Joel", "Amos", "Obad",
    "Jonah", "Mic", "Nah", "Hab", "Zeph", "Hag", "Zech", "Mal", "Matt", "Mark", "Luke", "John", "Acts", "Rom", "1Cor", "2Cor", "Gal", "Eph", "Phil", "Col", "1Thess", "2Thess", "1Tim", "2Tim", "Titus", "Phlm", "Heb", "Jas", "1Pet", "2Pet",
    "1John", "2John", "3John", "Jude", "Rev",
];

/// Elements whose words are no verse text.
const SKIPPED: [&str; 9] = ["note", "title", "prolog", "remark", "caption", "media", "figure", "rdg", "rdggroup"];
/// Elements that say what the file is, before its first book.
const ABOUT: [&str; 2] = ["information", "header"];

#[derive(Default)]
struct Walk {
    collector: Collector,
    parsed: Parsed,
    /// The open verse ends with its element, not with a mark of its own further on.
    contained: bool,
    about: bool,
    field: String,
    /// The root is OpenSong's, whose elements have names of one letter that mean something else in
    /// the other two.
    opensong: bool,
}

impl Walk {
    fn start_book(&mut self, book: Option<u8>, name: String, short: String) {
        self.collector.flush();
        self.collector.start_chapter("");
        self.collector.book = book;
        if let (Some(book), false) = (book, name.trim().is_empty()) {
            let short = if short.trim().is_empty() { name.clone() } else { short };
            self.parsed.names.push((book, name.trim().to_string(), short.trim().to_string()));
        }
    }

    /// OSIS writes a chapter or a verse round its words, or as a mark where it starts (`sID`) and
    /// another where it ends (`eID`). Its place is the last numbers of `Gen.1.16 Gen.1.17`.
    fn osis_place(&mut self, start: &BytesStart<'_>, empty: bool) -> Option<String> {
        if !attribute(start, "eID").is_empty() {
            self.collector.flush();
            self.collector.verse = 0;
            return None;
        }
        self.contained = !empty && attribute(start, "sID").is_empty();
        let id = attribute(start, "osisID");
        let numbers: Vec<&str> = id.split_whitespace().filter_map(|place| place.rsplit('.').next()).collect();
        Some(numbers.join("-"))
    }

    fn open(&mut self, name: &str, start: &BytesStart<'_>, empty: bool) {
        match name {
            "biblebook" => {
                let (name, short) = (attribute(start, "bname"), attribute(start, "bsname"));
                let number = attribute(start, "bnumber").trim().parse::<u8>().ok();
                self.start_book(number.or_else(|| book_named(&name)).filter(|book| (1..=66).contains(book)), name, short);
            }
            "bible" => self.opensong = true,
            "b" if self.opensong => {
                let name = attribute(start, "n");
                self.start_book(book_named(&name), name, String::new());
            }
            "div" if attribute(start, "type") == "book" => {
                let id = attribute(start, "osisID");
                self.start_book(OSIS.iter().position(|known| *known == id).map(|at| at as u8 + 1), String::new(), String::new());
            }
            "c" if self.opensong => self.collector.start_chapter(&attribute(start, "n")),
            "v" if self.opensong => {
                // `t` is the last verse of a pair given as one.
                self.collector.start_verse(&format!("{}-{}", attribute(start, "n"), attribute(start, "t")));
                self.contained = true;
            }
            "vers" => {
                self.collector.start_verse(&attribute(start, "vnumber"));
                self.contained = true;
            }
            "chapter" if !attribute(start, "cnumber").is_empty() => self.collector.start_chapter(&attribute(start, "cnumber")),
            "chapter" => {
                if let Some(place) = self.osis_place(start, empty) {
                    self.collector.start_chapter(&place);
                }
            }
            "verse" => {
                if let Some(place) = self.osis_place(start, empty) {
                    self.collector.start_verse(&place);
                }
            }
            "osistext" => self.parsed.language = attribute(start, "xml:lang"),
            "xmlbible" => self.parsed.name = attribute(start, "biblename"),
            "br" | "l" | "lb" | "lg" | "p" => self.collector.push(" "),
            _ => {}
        }
        if self.about {
            self.field.clear();
        }
    }

    fn close(&mut self, name: &str) {
        match name {
            "vers" | "v" | "verse" if self.contained => {
                self.collector.flush();
                self.collector.verse = 0;
            }
            "l" | "p" => self.collector.push(" "),
            _ => {}
        }
        if ABOUT.contains(&name) {
            self.about = false;
        }
        if !self.about {
            return;
        }
        let value = std::mem::take(&mut self.field).split_whitespace().collect::<Vec<_>>().join(" ");
        let slot = match name {
            "title" => &mut self.parsed.name,
            "language" => &mut self.parsed.language,
            "rights" => &mut self.parsed.copyright,
            _ => return,
        };
        if slot.is_empty() {
            *slot = value;
        }
    }

    fn words(&mut self, text: &str) {
        if self.about {
            self.field.push_str(text);
        } else {
            self.collector.push(text);
        }
    }
}

/// Reads a Zefania, OSIS or OpenSong Bible.
pub(crate) fn parse(xml: &str) -> Result<Parsed, ImportError> {
    let mut reader = Reader::from_str(xml.trim_start_matches('\u{feff}'));
    let mut walk = Walk::default();
    // Depth inside an element that is left out.
    let mut skipping = 0usize;
    loop {
        match reader.read_event().map_err(|error| ImportError::Read(error.to_string()))? {
            Event::Start(start) => {
                let name = start.local_name().as_ref().to_ascii_lowercase();
                if skipping > 0 || (!walk.about && SKIPPED.contains(&name.as_str())) {
                    skipping += 1;
                    continue;
                }
                walk.about |= ABOUT.contains(&name.as_str());
                walk.open(&name, &start, false);
            }
            Event::Empty(start) if skipping == 0 => walk.open(&start.local_name().as_ref().to_ascii_lowercase(), &start, true),
            Event::End(_) if skipping > 0 => skipping -= 1,
            Event::End(end) => walk.close(&end.local_name().as_ref().to_ascii_lowercase()),
            Event::Text(content) if skipping == 0 => walk.words(&content),
            Event::CData(content) if skipping == 0 => walk.words(&content),
            Event::GeneralRef(entity) if skipping == 0 => {
                if let Ok(Some(character)) = entity.resolve_char_ref() {
                    walk.words(&character.to_string());
                } else if let Some(value) = resolve_predefined_entity(&entity) {
                    walk.words(value);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    walk.collector.flush();
    if walk.collector.out.is_empty() {
        return Err(ImportError::Empty);
    }
    Ok(Parsed { verses: walk.collector.out, bridges: walk.collector.bridges, ..walk.parsed })
}

#[cfg(test)]
mod tests {
    use crate::bible_file::{ImportError, Parsed, parse_xml};

    fn read(xml: &str) -> Parsed {
        parse_xml(xml).unwrap_or_else(|error| panic!("{error}"))
    }

    fn texts(parsed: &Parsed) -> Vec<(u8, u16, u16, &str)> {
        parsed.verses.iter().map(|verse| (verse.book, verse.chapter, verse.verse, &*verse.text)).collect()
    }

    #[test]
    fn a_zefania_bible_is_read() {
        let parsed = read(
            "\u{feff}<?xml version=\"1.0\"?><XMLBIBLE biblename=\"\"><INFORMATION><title>Alkitab Buatan</title><language>IND</language><rights>Made up &amp; free</rights></INFORMATION>\
             <BIBLEBOOK bnumber=\"1\" bname=\"Kejadian\" bsname=\"Kej\"><CHAPTER cnumber=\"1\"><CAPTION vref=\"1\">A heading</CAPTION>\
             <VERS vnumber=\"1\">First <STYLE css=\"x\">made</STYLE> up<BR art=\"x-nl\"/>line<NOTE type=\"x\">a note</NOTE>.</VERS><VERS vnumber=\"2\">Second &amp; more.</VERS></CHAPTER></BIBLEBOOK>\
             <BIBLEBOOK bnumber=\"66\" bname=\"Wahyu\"><CHAPTER cnumber=\"22\"><VERS vnumber=\"21\">Last.</VERS></CHAPTER></BIBLEBOOK>\
             <BIBLEBOOK bnumber=\"70\" bname=\"Lain\"><CHAPTER cnumber=\"1\"><VERS vnumber=\"1\">Outside.</VERS></CHAPTER></BIBLEBOOK></XMLBIBLE>",
        );
        assert_eq!(texts(&parsed), [(1, 1, 1, "First made up line."), (1, 1, 2, "Second & more."), (66, 22, 21, "Last.")]);
        assert_eq!((parsed.name.as_str(), parsed.language.as_str(), parsed.copyright.as_str()), ("Alkitab Buatan", "IND", "Made up & free"));
        assert_eq!(parsed.names, [(1, "Kejadian".to_string(), "Kej".to_string()), (66, "Wahyu".to_string(), "Wahyu".to_string())]);
    }

    #[test]
    fn an_osis_bible_is_read_with_its_verses_round_the_words_or_marked_where_they_start() {
        let head = "<osis><osisText osisIDWork=\"x\" xml:lang=\"en\"><header><work osisWork=\"x\"><title>Made Up</title><rights>Free</rights></work></header>";
        let round = read(&format!(
            "{head}<div type=\"book\" osisID=\"Ps\"><title>Psalms</title><chapter osisID=\"Ps.23\"><title>A heading</title><verse osisID=\"Ps.23.1\"><l>First</l><l>line<note>a note</note>.</l></verse>\
             <verse osisID=\"Ps.23.2 Ps.23.3\">Two in one.</verse></chapter></div></osisText></osis>"
        ));
        assert_eq!(texts(&round), [(19, 23, 1, "First line."), (19, 23, 2, "Two in one.")]);
        assert_eq!((round.name.as_str(), round.language.as_str(), round.copyright.as_str(), round.bridges.as_slice()), ("Made Up", "en", "Free", &[(19, 23, 2, 3)][..]));
        let marked = read(&format!(
            "{head}<div type=\"book\" osisID=\"John\"><chapter osisID=\"John.3\" sID=\"a\"/><p><verse osisID=\"John.3.16\" sID=\"b\"/>Made <w lemma=\"x\">up</w>.<verse eID=\"b\"/> <title>Between</title>\
             <verse osisID=\"John.3.17\" sID=\"c\"/>And more.<verse eID=\"c\"/></p><chapter eID=\"a\"/></div></osisText></osis>"
        ));
        assert_eq!(texts(&marked), [(43, 3, 16, "Made up."), (43, 3, 17, "And more.")]);
    }

    #[test]
    fn an_opensong_bible_is_read_beside_a_beblia_one() {
        let parsed = read("<bible><b n=\"Genesis\"><c n=\"1\"><v n=\"1\">Made up.</v><v n=\"2\" t=\"3\">A pair.</v></c></b><b n=\"1 John\"><c n=\"4\"><v n=\"8\">More.</v></c></b></bible>");
        assert_eq!(texts(&parsed), [(1, 1, 1, "Made up."), (1, 1, 2, "A pair."), (62, 4, 8, "More.")]);
        assert_eq!(parsed.bridges, [(1, 1, 2, 3)]);
        assert!(matches!(parse_xml("<bible><b n=\"Genesis\"/></bible>"), Err(ImportError::Empty)));
        assert!(matches!(parse_xml("<song/>"), Err(ImportError::Unsupported)));
    }
}

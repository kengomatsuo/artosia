//! One slide of a .pptx as a file of its own. LibreOffice's picture export draws the first slide of
//! a document and has no way to be told another (`SdGRFFilter::Export`), so each slide is handed to
//! it as the only one.

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::Path;

use zip::ZipArchive;
use zip::write::{SimpleFileOptions, ZipWriter};

use crate::error::Error;
use crate::package::{Package, Rel};

fn zip_error(error: impl std::fmt::Display) -> Error {
    Error::Zip(error.to_string())
}

/// The elements of `xml` named `name` (whatever the prefix) that `keep` turns down, cut out of it.
fn without(xml: &str, name: &str, keep: impl Fn(&str) -> bool) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find('>') else { break };
        let tag = &rest[..=end];
        let named = tag[1..].split(|c: char| c.is_whitespace() || c == '/' || c == '>').next().unwrap_or("");
        let mut length = tag.len();
        if named.rsplit(':').next() == Some(name) {
            if !tag.ends_with("/>") {
                let close = format!("</{named}>");
                length = rest.find(&close).map_or(rest.len(), |at| at + close.len());
            }
            if !keep(tag) {
                rest = &rest[length..];
                continue;
            }
        }
        out.push_str(&rest[..length]);
        rest = &rest[length..];
    }
    out.push_str(rest);
    out
}

/// The parts of a deck, with what each slide alone needs.
pub(crate) struct Splitter {
    presentation: String,
    /// The slides in order: the relationship that names each, and its part.
    slides: Vec<(String, String)>,
    /// For each slide, the parts only it points to.
    own: Vec<HashSet<String>>,
}

fn rels_of(part: &str) -> String {
    let (folder, file) = part.rsplit_once('/').unwrap_or(("", part));
    format!("{folder}/_rels/{file}.rels")
}

impl Splitter {
    pub fn open(path: &Path) -> Result<Splitter, Error> {
        let mut package = Package::open(path)?;
        let presentation = package.main_part("ppt/presentation.xml");
        let doc = package.read_xml(&presentation)?;
        let rels = package.rels(&presentation);
        let ids = doc.child("sldIdLst").into_iter().flat_map(|list| list.children_named("sldId")).filter_map(|slide| slide.prefixed("id"));
        let slides: Vec<(String, String)> = ids.filter_map(|id| rels.iter().find(|rel| rel.id == id)).map(|rel| (rel.id.clone(), rel.target.clone())).collect();
        let held = |rels: Vec<Rel>| rels.into_iter().filter(|rel| !rel.external && rel.kind != "slideLayout" && rel.kind != "slide").map(|rel| rel.target).collect::<HashSet<_>>();
        let all: Vec<HashSet<String>> = slides.iter().map(|(_, part)| held(package.rels(part))).collect();
        // A picture of a slide can be the master's as well, and then every slide needs it.
        let parts: HashSet<&String> = slides.iter().map(|(_, part)| part).collect();
        let owners: Vec<String> = package.names().iter().filter_map(|name| name.strip_suffix(".rels")).filter_map(|name| name.split_once("_rels/")).map(|(folder, file)| format!("{folder}{file}")).collect();
        let common: HashSet<String> = owners.iter().filter(|owner| !parts.contains(owner) && **owner != presentation && !owner.contains("/notesSlides/")).flat_map(|owner| held(package.rels(owner))).collect();
        let own = all.iter().enumerate().map(|(at, mine)| mine.iter().filter(|part| !common.contains(*part) && all.iter().enumerate().all(|(other, theirs)| other == at || !theirs.contains(*part))).cloned().collect()).collect();
        Ok(Splitter { presentation, slides, own })
    }

    /// Writes the deck with its `number`th slide alone (from 1) to `target`. What only the other
    /// slides use is left out, so a deck with a film in it is not copied once per slide.
    pub fn write(&self, source: &Path, number: usize, target: &Path) -> Result<(), Error> {
        let at = number.checked_sub(1).filter(|at| *at < self.slides.len()).ok_or_else(|| Error::MissingPart(format!("slide {number}")))?;
        let (id, _) = &self.slides[at];
        let mut dropped: HashSet<String> = HashSet::new();
        for (other, (_, part)) in self.slides.iter().enumerate().filter(|(other, _)| *other != at) {
            dropped.extend([part.clone(), rels_of(part)]);
            for owned in &self.own[other] {
                dropped.extend([owned.clone(), rels_of(owned)]);
            }
        }
        let names_it = |tag: &str| tag.contains(&format!("\"{id}\"")) || tag.contains(&format!("'{id}'"));
        let presentation_rels = rels_of(&self.presentation);
        let mut from = ZipArchive::new(BufReader::new(File::open(source)?)).map_err(zip_error)?;
        let mut to = ZipWriter::new(File::create(target)?);
        for index in 0..from.len() {
            let mut entry = from.by_index(index).map_err(zip_error)?;
            let name = entry.name().map_err(zip_error)?.to_string();
            if dropped.contains(&name) {
                continue;
            }
            if name != self.presentation && name != presentation_rels {
                to.raw_copy_file(entry).map_err(zip_error)?;
                continue;
            }
            let mut xml = String::new();
            entry.read_to_string(&mut xml)?;
            let xml = if name == self.presentation {
                without(&xml, "sldId", names_it)
            } else {
                without(&xml, "Relationship", |tag| names_it(tag) || !tag.contains("/relationships/slide\""))
            };
            to.start_file(name, SimpleFileOptions::default()).map_err(zip_error)?;
            to.write_all(xml.as_bytes())?;
        }
        to.finish().map_err(zip_error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pptx::Pptx;
    use crate::test_files::pptx_bytes;

    #[test]
    fn each_file_holds_its_own_slide_and_nothing_of_the_others() {
        let folder = std::env::temp_dir().join(format!("artosia-single-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let source = folder.join("deck.pptx");
        std::fs::write(&source, pptx_bytes()).unwrap();
        let splitter = Splitter::open(&source).unwrap();
        for (number, title) in [(1, Some("Youth service")), (2, Some("Sunday times")), (3, None)] {
            let one = folder.join(format!("{number}.pptx"));
            splitter.write(&source, number, &one).unwrap();
            let deck = Pptx::open(&one).unwrap();
            assert_eq!(deck.slides.len(), 1);
            assert_eq!(deck.slides[0].title.as_deref(), title);
            let names: Vec<String> = ZipArchive::new(File::open(&one).unwrap()).unwrap().file_names().map(|name| name.unwrap().to_string()).collect();
            assert_eq!(names.iter().filter(|name| name.starts_with("ppt/slides/slide")).count(), 1, "{names:?}");
        }
        assert!(splitter.write(&source, 4, &folder.join("4.pptx")).is_err());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn an_element_is_cut_with_or_without_a_closing_tag() {
        let xml = r#"<p:l><p:sldId id="1" r:id="a"/><p:sldId id="2" r:id="b"><p:x/></p:sldId><p:sldIdx/></p:l>"#;
        assert_eq!(without(xml, "sldId", |tag| tag.contains("\"a\"")), r#"<p:l><p:sldId id="1" r:id="a"/><p:sldIdx/></p:l>"#);
        assert_eq!(without(xml, "sldId", |tag| tag.contains("\"b\"")), r#"<p:l><p:sldId id="2" r:id="b"><p:x/></p:sldId><p:sldIdx/></p:l>"#);
    }
}

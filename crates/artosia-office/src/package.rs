//! The zip container and its relationship files (`_rels/*.rels`), which say which part is
//! which. Slide order and media names come from here, never from file names.

use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek};
use std::path::Path;

use zip::ZipArchive;

use crate::error::Error;
use crate::xml::{self, Element};

/// A part is read whole; a bomb that unpacks past this is refused.
const MAX_PART: u64 = 256 * 1024 * 1024;

const OLD_CONTAINER: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// Where a package is read from: a file is never held whole, since a deck with a film in it is bigger
/// than an old computer's free memory.
pub(crate) trait Source: Read + Seek {}
impl<T: Read + Seek> Source for T {}

pub(crate) struct Package {
    archive: ZipArchive<Box<dyn Source>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Rel {
    pub id: String,
    /// The last path segment of the relationship type: `slide`, `image`, `officeDocument`.
    pub kind: String,
    /// The target as a part name in the zip, resolved against the part that owns the relationship.
    pub target: String,
    pub external: bool,
}

impl Package {
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, Error> {
        Self::from_source(Box::new(Cursor::new(bytes)))
    }

    fn from_source(source: Box<dyn Source>) -> Result<Self, Error> {
        let archive = ZipArchive::new(source).map_err(|e| Error::Zip(e.to_string()))?;
        Ok(Package { archive })
    }

    pub fn open(path: &Path) -> Result<Self, Error> {
        let mut file = File::open(path)?;
        let mut head = [0u8; 8];
        // Office keeps an encrypted document in the container of its old formats, whatever the name says.
        if file.read(&mut head)? == 8 && head == OLD_CONTAINER {
            return Err(Error::Locked);
        }
        file.rewind()?;
        Self::from_source(Box::new(BufReader::new(file)))
    }

    /// The part the package is about, or `usual` when its relationships do not say.
    pub fn main_part(&mut self, usual: &str) -> String {
        self.rels("").into_iter().find(|rel| rel.kind == "officeDocument").map_or_else(|| usual.to_string(), |rel| rel.target)
    }

    pub fn names(&self) -> Vec<String> {
        self.archive.file_names().flatten().map(|name| name.into_owned()).collect()
    }

    pub fn read(&mut self, name: &str) -> Option<Vec<u8>> {
        let file = self.archive.by_name(name).ok()?;
        let mut out = Vec::new();
        file.take(MAX_PART).read_to_end(&mut out).ok()?;
        Some(out)
    }

    pub fn read_xml(&mut self, name: &str) -> Result<Element, Error> {
        let bytes = self.read(name).ok_or_else(|| Error::MissingPart(name.to_string()))?;
        xml::parse(&bytes)
    }

    /// The relationships owned by `part` (`""` for the package itself); empty when it has none.
    pub fn rels(&mut self, part: &str) -> Vec<Rel> {
        let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
        let rels_name = if dir.is_empty() { format!("_rels/{file}.rels") } else { format!("{dir}/_rels/{file}.rels") };
        let Ok(root) = self.read_xml(&rels_name) else { return Vec::new() };
        root.children_named("Relationship")
            .filter_map(|r| {
                let target = r.attr("Target")?;
                let external = r.attr("TargetMode").is_some_and(|m| m.eq_ignore_ascii_case("External"));
                Some(Rel {
                    id: r.attr("Id")?.to_string(),
                    kind: r.attr("Type")?.rsplit('/').next().unwrap_or("").to_string(),
                    target: if external { target.to_string() } else { resolve(part, target) },
                    external,
                })
            })
            .collect()
    }
}

/// `../media/a.png` seen from `ppt/slides/slide1.xml` is `ppt/media/a.png`.
pub(crate) fn resolve(base_part: &str, target: &str) -> String {
    let target = percent_decode(target);
    let mut segments: Vec<&str> = if let Some(absolute) = target.strip_prefix('/') {
        absolute.split('/').collect()
    } else {
        let dir = base_part.rsplit_once('/').map_or("", |(d, _)| d);
        dir.split('/').filter(|s| !s.is_empty()).chain(target.split('/')).collect()
    };
    let mut out: Vec<&str> = Vec::new();
    for s in segments.drain(..) {
        match s {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    out.join("/")
}

fn percent_decode(text: &str) -> String {
    if !text.contains('%') {
        return text.to_string();
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

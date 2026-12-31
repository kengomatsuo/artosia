//! The four poster styles of an announcement (Editorial greige, Pill poster, Neon night, Split
//! panel), ported from the designer's layouts in `assets/warta/directions`.
//!
//! A layout is a function that fills a [`Sheet`], a display list in a 1920x1080 space whose every
//! number is explicit, from a slide's data and the style's tokens. [`Sheet::build`] turns the list
//! into Rune elements at the slide's size. A layout that cannot hold its rows at the floor size
//! returns [`Split`], and [`paginate`] then cuts the card into slides that can.

pub mod fit;
mod layout;

pub use layout::{Field, Fit, Layout, Line, TextBox, cut, layout, layout_typing};

mod d1;
mod d10;
mod d11;
mod d12;
mod d13;
mod d14;
mod d15;
mod d16;
mod d17;
mod d2;
mod d3;
mod d4;
mod d5;
mod d6;
mod d7;
mod d8;
mod d9;
mod data;
mod marks;

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use artosia_core::church_year::Season;
use artosia_core::deck::{Align, Face, NoticeKind, NoticeStyle, Slide};
use rune::{Color, El, Family, Icon, Pixels, SurfaceFit, TextStyle, el, icon, text};
use serde_json::Value;

use crate::fonts;
use crate::look::rgb;
use data::Data;

/// The layout could not hold its rows at the smallest size a projector can read.
#[derive(Debug)]
pub struct Split;

pub type Fits = Result<(), Split>;

/// A radial gradient over a rect: its centre in the rect (0 to 1), its radius and its stops.
type Radial = ([f32; 2], f32, Vec<(f32, Color)>);

/// The width and height of the space every layout is drawn in.
pub const W: f32 = 1920.0;
pub const H: f32 = 1080.0;

/// The pictures a slide may show beyond its look's background.
#[derive(Clone, Copy, Default)]
pub struct Pics<'a> {
    pub photo: Option<&'a Pixels>,
    /// The card's second picture; the first stands in for it when there is none.
    pub photo2: Option<&'a Pixels>,
    pub qris: Option<&'a Pixels>,
}

/// The layout families, each one file of tokens in `assets/warta/directions`.
const FAMILIES: &[(&str, &str)] = &[
    ("d1", include_str!("../../assets/warta/directions/d1.json")),
    ("d15", include_str!("../../assets/warta/directions/d15.json")),
    ("d16", include_str!("../../assets/warta/directions/d16.json")),
    ("d11", include_str!("../../assets/warta/directions/d11.json")),
    ("d12", include_str!("../../assets/warta/directions/d12.json")),
    ("d13", include_str!("../../assets/warta/directions/d13.json")),
    ("d2", include_str!("../../assets/warta/directions/d2.json")),
    ("d3", include_str!("../../assets/warta/directions/d3.json")),
    ("d4", include_str!("../../assets/warta/directions/d4.json")),
    ("d5", include_str!("../../assets/warta/directions/d5.json")),
    ("d9", include_str!("../../assets/warta/directions/d9.json")),
    ("d6", include_str!("../../assets/warta/directions/d6.json")),
    ("d7", include_str!("../../assets/warta/directions/d7.json")),
    ("d8", include_str!("../../assets/warta/directions/d8.json")),
    ("d17", include_str!("../../assets/warta/directions/d17.json")),
    ("d10", include_str!("../../assets/warta/directions/d10.json")),
    ("d14", include_str!("../../assets/warta/directions/d14.json")),
];

/// The shared tokens, each family under `families`, and every family with each colourway's
/// palette under `directions` as `family/colourway`.
fn tokens() -> &'static Value {
    static ALL: OnceLock<Value> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Value = serde_json::from_str(include_str!("../../assets/warta/shared.json")).unwrap_or(Value::Null);
        let (mut families, mut directions) = (serde_json::Map::new(), serde_json::Map::new());
        for &(family, source) in FAMILIES {
            let base: Value = serde_json::from_str(source).unwrap_or(Value::Null);
            for colourway in base["colourways"].as_array().into_iter().flatten() {
                let mut direction = base.clone();
                direction["palette"] = colourway["palette"].clone();
                directions.insert(format!("{family}/{}", colourway["id"].as_str().unwrap_or("")), direction);
            }
            families.insert(family.to_string(), base);
        }
        all["families"] = Value::Object(families);
        all["directions"] = Value::Object(directions);
        all
    })
}

fn family_of(style: NoticeStyle) -> &'static str {
    match style {
        NoticeStyle::Greige => "d1",
        NoticeStyle::Pill => "d2",
        NoticeStyle::Neon => "d3",
        NoticeStyle::Simple | NoticeStyle::SimpleDark => "d5",
        NoticeStyle::CivicBoard => "d9",
        NoticeStyle::Liturgy => "d11",
        NoticeStyle::Block => "d13",
        NoticeStyle::Glass => "d12",
        NoticeStyle::Figures => "d16",
        NoticeStyle::SerifItalic => "d6",
        NoticeStyle::SwissNumerals => "d7",
        NoticeStyle::QuietTint => "d8",
        NoticeStyle::Warm => "d17",
        NoticeStyle::Magazine => "d15",
        NoticeStyle::Diagonal => "d10",
        NoticeStyle::Glow => "d14",
        _ => "d4",
    }
}

/// The ids of a style's colourways, the design's own first.
fn colourway_ids(style: NoticeStyle) -> impl Iterator<Item = &'static str> {
    tokens()["families"][family_of(style)]["colourways"].as_array().into_iter().flatten().filter_map(|colourway| colourway["id"].as_str())
}

/// The colourway an empty name means: the first, and for Simple dark the dark one.
fn first_colourway(style: NoticeStyle) -> &'static str {
    if style == NoticeStyle::SimpleDark { "dark" } else { colourway_ids(style).next().unwrap_or("") }
}

/// The style's direction in `colourway`; an empty or unknown name is the style's first.
fn dir_of(style: NoticeStyle, colourway: &str) -> &'static Value {
    let directions = &tokens()["directions"];
    let family = family_of(style);
    let found = &directions[format!("{family}/{colourway}")];
    if !colourway.is_empty() && found.is_object() { found } else { &directions[format!("{family}/{}", first_colourway(style))] }
}

/// A colourway as a swatch draws it: its ground and its accent.
pub struct Swatch {
    pub id: &'static str,
    pub ground: Color,
    pub accent: Color,
}

/// The colourways of a poster style, the design's own first.
pub fn colourways(style: NoticeStyle) -> Vec<Swatch> {
    let keys = &tokens()["families"][family_of(style)]["swatch"];
    let (ground, accent) = (keys[0].as_str().unwrap_or(""), keys[1].as_str().unwrap_or(""));
    colourway_ids(style)
        .map(|id| {
            let palette = &dir_of(style, id)["palette"];
            Swatch { id, ground: hex(palette[ground].as_str().unwrap_or("#FF00FF")), accent: hex(palette[accent].as_str().unwrap_or("#FF00FF")) }
        })
        .collect()
}

/// The style's colourway tagged for `season` (or the nearest season that has one), if its family has one.
pub fn colourway_for_season(style: NoticeStyle, season: Season) -> Option<&'static str> {
    tokens()["families"][family_of(style)]["colourways"].as_array()?.iter().find(|colourway| colourway["season"].as_str() == Some(season.colourway_season().code()))?["id"].as_str()
}

/// Where `colourway` stands among the style's colourways; an empty or unknown name is the style's first.
pub fn colourway_at(style: NoticeStyle, colourway: &str) -> usize {
    let wanted = if colourway_ids(style).any(|id| id == colourway) { colourway } else { first_colourway(style) };
    colourway_ids(style).position(|id| id == wanted).unwrap_or(0)
}

#[derive(Clone, Copy)]
struct Metrics {
    cap: f32,
    asc: f32,
    desc: f32,
}

/// A face's cap height, ascent and descent per em, read once from its file.
fn metrics(file: &str) -> Metrics {
    static KEPT: Mutex<Option<HashMap<String, Metrics>>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(found) = kept.get_or_insert_with(HashMap::new).get(file) {
        return *found;
    }
    use read_fonts::{FontRef, TableProvider};
    let read = || -> Option<Metrics> {
        let font = FontRef::new(fonts::face_bytes(file)?).ok()?;
        let em = f32::from(font.head().ok()?.units_per_em());
        let hhea = font.hhea().ok()?;
        let cap = font.os2().ok().and_then(|os2| os2.s_cap_height()).map_or(0.7, |cap| f32::from(cap) / em);
        Some(Metrics { cap, asc: f32::from(hhea.ascender().to_i16()) / em, desc: -f32::from(hhea.descender().to_i16()) / em })
    };
    let found = read().unwrap_or(Metrics { cap: 0.7, asc: 0.95, desc: 0.25 });
    kept.get_or_insert_with(HashMap::new).insert(file.to_string(), found);
    found
}

fn interned(name: &str) -> &'static str {
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut names = NAMES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(kept) = names.iter().find(|kept| **kept == name) {
        return kept;
    }
    let kept: &'static str = Box::leak(name.to_string().into_boxed_str());
    names.push(kept);
    kept
}

/// What draws a slide in Vietnamese in place of a family that lacks its letters: the bundled face
/// nearest in character, for every text of the slide, so no word mixes two fonts. The missing file, then
/// the stand-in's family, weight, slant and file.
const VIETNAMESE: &[(&str, &str, f32, bool, &str)] = &[
    ("BodoniModaDisplay-600.ttf", "Source Serif 4 Display", 600.0, false, "SourceSerif4Display-600.ttf"),
    ("BodoniModaDisplay-600i.ttf", "Source Serif 4 Display", 400.0, true, "SourceSerif4Display-400i.ttf"),
    ("BodoniModaText-500.ttf", "Source Serif 4 Text", 400.0, false, "SourceSerif4Text-400.ttf"),
    ("BodoniModaText-700.ttf", "Source Serif 4 Text", 600.0, false, "SourceSerif4Text-600.ttf"),
    ("Cinzel-600.ttf", "Source Serif 4 Display", 600.0, false, "SourceSerif4Display-600.ttf"),
    ("Cinzel-700.ttf", "Source Serif 4 Display", 600.0, false, "SourceSerif4Display-600.ttf"),
    ("Figtree-500.ttf", "Hanken Grotesk", 500.0, false, "HankenGrotesk-500.ttf"),
    ("Figtree-700.ttf", "Hanken Grotesk", 700.0, false, "HankenGrotesk-700.ttf"),
    ("InstrumentSans-500.ttf", "Inter", 500.0, false, "Inter-500.ttf"),
    ("InstrumentSans-600.ttf", "Inter", 600.0, false, "Inter-600.ttf"),
    ("InstrumentSans-700.ttf", "Inter", 700.0, false, "Inter-700.ttf"),
    ("InstrumentSansCondensed-500.ttf", "Archivo SemiCondensed", 500.0, false, "ArchivoSemiCondensed-500.ttf"),
    ("InstrumentSansCondensed-600.ttf", "Archivo SemiCondensed", 600.0, false, "ArchivoSemiCondensed-600.ttf"),
    ("Jost-300.ttf", "Hanken Grotesk", 300.0, false, "HankenGrotesk-300.ttf"),
    ("Jost-500.ttf", "Hanken Grotesk", 500.0, false, "HankenGrotesk-500.ttf"),
    ("Jost-600.ttf", "Hanken Grotesk", 700.0, false, "HankenGrotesk-700.ttf"),
    ("LibreCaslonDisplay-400.ttf", "Source Serif 4 Display", 400.0, false, "SourceSerif4Display-400.ttf"),
    ("LibreCaslonText-400.ttf", "Source Serif 4 Text", 400.0, false, "SourceSerif4Text-400.ttf"),
    ("LibreCaslonText-400i.ttf", "Source Serif 4 Text", 400.0, true, "SourceSerif4Text-400i.ttf"),
    ("LibreCaslonText-700.ttf", "Source Serif 4 Text", 600.0, false, "SourceSerif4Text-600.ttf"),
    ("Sora-300.ttf", "Hanken Grotesk", 300.0, false, "HankenGrotesk-300.ttf"),
    ("Sora-600.ttf", "Plus Jakarta Sans", 600.0, false, "PlusJakartaSans-600.ttf"),
];

/// Every word a slide puts on the screen, to tell which letters it needs.
fn all_words(slide: &Slide) -> String {
    let words = &slide.words;
    let fixed = [&words.church_news, &words.local_time, &words.special, &words.total, &words.total_gifts, &words.account, &words.holder, &words.scan, &words.sticker];
    [&slide.heading, &slide.text, &slide.church, &slide.label].into_iter().chain(fixed).chain(&words.kinds).chain(&words.weekdays).map(String::as_str).collect::<Vec<_>>().join("\n")
}

fn number(v: &Value) -> f32 {
    v.as_f64().unwrap_or(0.0) as f32
}

fn hex(code: &str) -> Color {
    let byte = |at: usize| u8::from_str_radix(code.get(at..at + 2).unwrap_or("00"), 16).unwrap_or(0);
    rgb([byte(1), byte(3), byte(5)])
}

#[derive(Clone, Debug)]
pub struct R {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fill: Option<String>,
    rx: f32,
    op: f32,
    bw: f32,
    bc: String,
    bop: f32,
    rot: f32,
    arch: bool,
}

impl R {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> R {
        R { x, y, w, h, fill: None, rx: 0.0, op: 1.0, bw: 0.0, bc: String::new(), bop: 1.0, rot: 0.0, arch: false }
    }

    /// An open arch: round at the top by half its width, its border only on the top and the sides.
    pub fn arch(mut self) -> R {
        self.arch = true;
        self
    }

    pub fn fill(mut self, colour: &str) -> R {
        self.fill = Some(colour.to_string());
        self
    }

    pub fn rx(mut self, radius: f32) -> R {
        self.rx = radius;
        self
    }

    /// A pill: as round as it is tall.
    pub fn pill(self) -> R {
        let radius = self.h / 2.0;
        self.rx(radius)
    }

    pub fn op(mut self, opacity: f32) -> R {
        self.op = opacity;
        self
    }

    pub fn border(mut self, width: f32, colour: &str) -> R {
        self.bw = width;
        self.bc = colour.to_string();
        self
    }

    pub fn bop(mut self, opacity: f32) -> R {
        self.bop = opacity;
        self
    }

    /// Turned by `deg` degrees about its centre.
    pub fn rot(mut self, deg: f32) -> R {
        self.rot = deg;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pic {
    Photo,
    Photo2,
    Qris,
}

/// Where a covering picture sits along the side it overflows, as the designs' `preserveAspectRatio` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pos {
    Min,
    Mid,
    Max,
}

/// A picture `iw` by `ih` covering a `w` by `h` box, placed at `pos`: its left, top, width and height
/// relative to the box.
pub fn cover_at(iw: f32, ih: f32, w: f32, h: f32, pos: Pos) -> (f32, f32, f32, f32) {
    let scale = (w / iw).max(h / ih);
    let (dw, dh) = (iw * scale, ih * scale);
    let along = |room: f32| match pos {
        Pos::Min => 0.0,
        Pos::Mid => room / 2.0,
        Pos::Max => room,
    };
    (-along(dw - w), -along(dh - h), dw, dh)
}

#[derive(Clone, Debug)]
struct Im {
    pic: Pic,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rx: f32,
    contain: bool,
    pos: Pos,
}

#[derive(Clone, Debug)]
struct Tt {
    x: f32,
    y: f32,
    s: String,
    family: &'static str,
    weight: f32,
    italic: bool,
    file: String,
    size: f32,
    ls: f32,
    fill: String,
    op: f32,
    rot: f32,
    role: String,
    /// The advance of the text as set, and where it was anchored in its column.
    w: f32,
    at: At,
    maxw: Option<f32>,
}

/// A season mark: an icon of `size` at (`x`, `y`) in a colour.
#[derive(Clone, Debug)]
struct Mk {
    icon: &'static Icon,
    x: f32,
    y: f32,
    size: f32,
    fill: String,
    op: f32,
}

#[derive(Clone, Debug)]
enum Item {
    Rect(R),
    Image(Im),
    Text(Tt),
    Mark(Mk),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum At {
    Left,
    Right,
    Centre,
}

/// How a text is placed and styled over its type style.
#[derive(Clone)]
pub struct Tx {
    x: f32,
    y: f32,
    at: At,
    cy: bool,
    size: Option<f32>,
    fill: Option<String>,
    op: f32,
    font: Option<String>,
    rot: f32,
    maxw: Option<f32>,
}

impl Tx {
    pub fn l(x: f32, y: f32) -> Tx {
        Tx { x, y, at: At::Left, cy: false, size: None, fill: None, op: 1.0, font: None, rot: 0.0, maxw: None }
    }

    pub fn r(x: f32, y: f32) -> Tx {
        Tx { at: At::Right, ..Tx::l(x, y) }
    }

    pub fn c(x: f32, y: f32) -> Tx {
        Tx { at: At::Centre, ..Tx::l(x, y) }
    }

    /// `y` is the middle of the capitals, not the baseline.
    pub fn cy(mut self) -> Tx {
        self.cy = true;
        self
    }

    pub fn size(mut self, size: f32) -> Tx {
        self.size = Some(size);
        self
    }

    pub fn fill(mut self, colour: &str) -> Tx {
        self.fill = Some(colour.to_string());
        self
    }

    pub fn op(mut self, opacity: f32) -> Tx {
        self.op = opacity;
        self
    }

    pub fn font(mut self, key: &str) -> Tx {
        self.font = Some(key.to_string());
        self
    }

    pub fn rot(mut self, deg: f32) -> Tx {
        self.rot = deg;
        self
    }

    pub fn maxw(mut self, width: f32) -> Tx {
        self.maxw = Some(width);
        self
    }
}

/// Where a text was put: its left edge and width.
#[derive(Clone, Copy)]
pub struct Tm {
    pub x: f32,
    pub w: f32,
}

/// A style's type role resolved.
struct Ty {
    font: String,
    size: f32,
    ls: f32,
    caps: bool,
    color: String,
}

pub struct Sheet {
    d: &'static Value,
    items: Vec<Item>,
    /// A body's size and a title's ceiling the search of [`sheet`] is trying.
    body_px: Option<f32>,
    title_cap: Option<f32>,
    /// Draw at the floors whatever does not fit, so a card nothing can hold is still seen.
    force: bool,
    /// The type roles a card's bold or italic applies to: role, bold, italic.
    styled: Vec<(String, bool, bool)>,
    /// The season mark this card draws, if its family has a spot for one.
    mark: Option<&'static Icon>,
    /// The slide holds Vietnamese, and the writing of its Han characters.
    vietnamese: bool,
    han: Option<fonts::Han>,
}

thread_local! {
    /// A key is being typed: a slide that does not hold is drawn as it is and not cut into slides first.
    static TYPING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `build` with slides drawn for a key being typed when `typing`, as `layout_typing` works them out.
pub fn while_typing<R>(typing: bool, build: impl FnOnce() -> R) -> R {
    let before = TYPING.with(|flag| flag.replace(typing));
    let built = build();
    TYPING.with(|flag| flag.set(before));
    built
}

thread_local! {
    /// Advances already measured, by face, size and words: a balanced wrap, a size search and every
    /// layout of the same words ask for the same ones again and again.
    static ADVANCES: std::cell::RefCell<Advances> = std::cell::RefCell::new(HashMap::new());
    /// The fonts the advances above were measured with.
    static ADVANCES_OF: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Advances kept by face (family, weight, slant), size and words.
type Advances = HashMap<(&'static str, u32, bool, u32, String), f32>;

/// The least distance in px between the season mark and any text.
pub const MARK_CLEAR: f32 = 8.0;

/// The size a line that has to share its row is never set below: the look's own floor (`voices::HARD_FLOOR`).
const TEXT_FLOOR: f32 = crate::voices::HARD_FLOOR;

/// The size a body is never set below, and the least a person at the back can read.
pub const BODY_FLOOR: f32 = 40.0;

impl Sheet {
    fn new(style: NoticeStyle, colourway: &str) -> Sheet {
        // Widths taken before the window had its fonts are a fallback face's, and are let go once it has them.
        let epoch = rune::text::font_epoch();
        if ADVANCES_OF.replace(epoch) != epoch {
            ADVANCES.with(|all| all.borrow_mut().clear());
        }
        Sheet { d: dir_of(style, colourway), items: Vec::new(), body_px: None, title_cap: None, force: false, styled: Vec::new(), mark: None, vietnamese: false, han: None }
    }

    /// `found`, or the floor when a drawing is forced; the layout cannot hold it otherwise.
    pub fn must<T>(&self, found: Option<T>, floor: T) -> Result<T, Split> {
        found.or(self.force.then_some(floor)).ok_or(Split)
    }

    /// How many columns `n` names take, by the family's own table; the most it has when a drawing is forced.
    pub fn columns(&self, n: usize) -> Result<usize, Split> {
        let table = self.list("s02", "cols");
        let most = table.last().map_or(1.0, |row| row[1]);
        self.must(table.iter().find(|row| n as f32 <= row[0]).map(|row| row[1]), most).map(|cols| cols as usize)
    }

    /// Ok while `holds`, or while a drawing is forced.
    pub fn need(&self, holds: bool) -> Fits {
        if holds || self.force { Ok(()) } else { Err(Split) }
    }

    /// The font of `key` in the weight and slant a card asked for: the same family's nearest cut that
    /// is heavier or slanted, else the key itself.
    fn restyle(&self, key: &str, bold: bool, italic: bool) -> String {
        let fonts = &self.d["fonts"];
        let Some(own) = fonts.get(key) else { return key.to_string() };
        let (family, weight, slanted) = (own["family"].as_str().unwrap_or(""), number(&own["weight"]), own["italic"].as_bool().unwrap_or(false));
        let mut best: Option<(&str, f32)> = None;
        for (other, spec) in fonts.as_object().into_iter().flatten() {
            let (w, s) = (number(&spec["weight"]), spec["italic"].as_bool().unwrap_or(false));
            if spec["family"].as_str() != Some(family) || (italic && !slanted && !s) || (!italic && s != slanted) || (bold && w <= weight) {
                continue;
            }
            let near = (w - weight).abs();
            if best.is_none_or(|(_, kept)| near < kept) {
                best = Some((other, near));
            }
        }
        match best {
            Some((other, _)) => other.to_string(),
            // A family with no slanted cut is slanted by the renderer; the mark says so.
            None if italic && !slanted => format!("{key}~i"),
            None => key.to_string(),
        }
    }

    /// `key` as the card's bold and italic set it for texts of `role`.
    fn styled_key(&self, role: &str, key: &str) -> String {
        match self.styled.iter().find(|(own, ..)| own == role) {
            Some((_, bold, italic)) => self.restyle(key, *bold, *italic),
            None => key.to_string(),
        }
    }

    /// Moves the lines of the texts in `roles` across the column each was set in; Start is the style's own.
    fn align(&mut self, align: Align, roles: &[&str]) {
        if align == Align::Start {
            return;
        }
        for item in &mut self.items {
            let Item::Text(t) = item else { continue };
            let Some(max) = t.maxw.filter(|_| t.rot == 0.0 && roles.contains(&t.role.as_str())) else { continue };
            let (from, to) = match t.at {
                At::Left => (t.x, t.x + max),
                At::Right => (t.x + t.w - max, t.x + t.w),
                At::Centre => (t.x + t.w / 2.0 - max / 2.0, t.x + t.w / 2.0 + max / 2.0),
            };
            t.x = if align == Align::Centre { from + (to - from - t.w) / 2.0 } else { to - t.w };
        }
    }

    /// Sets the cells of a typed table under one another. A style draws a row of it as one line, its cells
    /// parted by a space; where every row stands on a line of its own and the columns have the room, each
    /// cell goes to its column.
    fn lay_table(&mut self, body: &str) {
        const ROLES: [&str; 2] = ["n_body", "n_body_b"];
        let rows: Vec<Vec<&str>> = body.lines().filter(|line| !line.trim().is_empty()).map(|line| line.split('\t').map(str::trim).collect()).collect();
        if rows.iter().all(|cells| cells.len() < 2) {
            return;
        }
        let lines: Vec<(usize, &Tt)> = self.items.iter().enumerate().filter_map(|(at, item)| if let Item::Text(t) = item { Some((at, t)) } else { None }).filter(|(_, t)| t.rot == 0.0 && ROLES.contains(&t.role.as_str())).collect();
        let anchor = |t: &Tt| match t.at {
            At::Left => t.x,
            At::Centre => t.x + t.w / 2.0,
            At::Right => t.x + t.w,
        };
        let Some((_, first)) = lines.first() else { return };
        if lines.len() != rows.len() || lines.iter().any(|(_, t)| (anchor(t) - anchor(first)).abs() > 1.0) {
            return;
        }
        let mut widths = vec![0f32; rows.iter().map(Vec::len).max().unwrap_or(0)];
        // A row of one cell is a heading across the table and claims no column.
        for ((_, t), cells) in lines.iter().zip(&rows).filter(|(_, cells)| cells.len() > 1) {
            for (width, cell) in widths.iter_mut().zip(cells) {
                *width = width.max(self.measure(&t.role, cell, Some(t.size), None));
            }
        }
        let gap = first.size * 1.1;
        let whole = widths.iter().sum::<f32>() + gap * (widths.len() - 1) as f32;
        if first.maxw.is_none_or(|max| whole > max) {
            return;
        }
        let left = match first.at {
            At::Left => anchor(first),
            At::Centre => anchor(first) - whole / 2.0,
            At::Right => anchor(first) - whole,
        };
        let mut set: Vec<(usize, Vec<Item>)> = Vec::new();
        for ((at, t), cells) in lines.iter().zip(&rows).filter(|(_, cells)| cells.len() > 1) {
            let mut x = left;
            let mut placed = Vec::new();
            for (width, cell) in widths.iter().zip(cells) {
                if !cell.is_empty() {
                    let s = if self.ty(&t.role).caps { cell.to_uppercase() } else { cell.to_string() };
                    placed.push(Item::Text(Tt { x, w: self.measure(&t.role, cell, Some(t.size), None), s, ..(*t).clone() }));
                }
                x += width + gap;
            }
            set.push((*at, placed));
        }
        // From the last, so the places before it stay true.
        for (at, cells) in set.into_iter().rev() {
            drop(self.items.splice(at..=at, cells));
        }
    }

    /// Makes the fonts of a type role's family follow a card's bold and italic.
    fn style_roles(&mut self, roles: &[&str], face: Face) {
        if !face.bold && !face.italic {
            return;
        }
        self.styled.extend(roles.iter().map(|role| (role.to_string(), face.bold, face.italic)));
    }

    /// A grid number.
    pub fn g(&self, key: &str) -> f32 {
        number(&self.d["grid"][key])
    }

    /// A number of the family's season-mark block.
    pub fn mk(&self, key: &str) -> f32 {
        number(&self.d["mark"][key])
    }

    /// Whether this card draws a season mark.
    pub fn has_mark(&self) -> bool {
        self.mark.is_some()
    }

    /// What a text beside the mark gives up: its width and gap, none when no mark is drawn.
    pub fn mark_reserve(&self) -> f32 {
        if self.has_mark() { self.mk("reserve") } else { 0.0 }
    }

    /// The season mark `size` across, centred on (`cx`, `cy`), in palette `role` at opacity `op`; nothing without a mark.
    pub fn put_mark(&mut self, cx: f32, cy: f32, size: f32, role: &str, op: f32) {
        let Some(icon) = self.mark else { return };
        let fill = self.c(role);
        self.items.push(Item::Mark(Mk { icon, x: ((cx - size / 2.0) * 100.0).round() / 100.0, y: ((cy - size / 2.0) * 100.0).round() / 100.0, size, fill, op }));
    }

    /// The family's mark centred on (`cx`, `cy`), at the family's size and role.
    pub fn mark_here(&mut self, cx: f32, cy: f32) {
        let (role, op) = (self.d["mark"]["role"].as_str().unwrap_or("ink").to_string(), self.d["mark"]["op"].as_f64().map_or(1.0, |op| op as f32));
        self.put_mark(cx, cy, self.mk("size"), &role, op);
    }

    /// The family's mark after a kicker that ends at `end`, one gap on and on the family's line.
    pub fn mark_after(&mut self, end: f32) {
        self.mark_here(end + self.mk("gap") + self.mk("size") / 2.0, self.mk("cy"));
    }

    /// The least distance from the season mark to any text of the sheet, with that text.
    fn mark_gap(&self) -> Option<(f32, String)> {
        let mark = self.items.iter().find_map(|item| if let Item::Mark(m) = item { Some(m) } else { None })?;
        let gap = |lo: f32, hi: f32, from: f32, to: f32| (from - hi).max(lo - to).max(0.0);
        self.items
            .iter()
            .filter_map(|item| if let Item::Text(t) = item { Some(t) } else { None })
            .map(|t| {
                // Ascenders reach 8% over the capitals' height and descenders 0.25 em under the baseline.
                let (dx, dy) = (gap(mark.x, mark.x + mark.size, t.x, t.x + t.w), gap(mark.y, mark.y + mark.size, t.y - 1.08 * metrics(&t.file).cap * t.size, t.y + 0.25 * t.size));
                (dx.hypot(dy), format!("{:?} at x {:.0} baseline {:.0} width {:.0} size {:.0}, the mark at x {:.0} y {:.0} size {:.0}", t.s, t.x, t.y, t.w, t.size, mark.x, mark.y, mark.size))
            })
            .reduce(|a, b| if b.0 < a.0 { b } else { a })
    }

    /// Leaves the season mark off a card whose text is too near it: a kicker already at its floor size cannot
    /// give the mark room, and the mark never goes over words.
    fn keep_mark_clear(&mut self) {
        if self.mark_gap().is_some_and(|(gap, _)| gap < MARK_CLEAR) {
            self.items.retain(|item| !matches!(item, Item::Mark(_)));
        }
    }

    /// A number of a slide kind's own section, such as `s01`.
    pub fn s(&self, section: &str, key: &str) -> f32 {
        number(&self.d[section][key])
    }

    /// A reader of one section's numbers that does not borrow the sheet.
    pub fn sec(&self, section: &'static str) -> impl Fn(&str) -> f32 + use<> {
        let (d, cap) = (self.d, self.title_cap);
        move |key: &str| {
            let value = number(&d[section][key]);
            match cap {
                Some(cap) if key == "title_max" => value.min(cap),
                _ => value,
            }
        }
    }

    pub fn list(&self, section: &str, key: &str) -> Vec<Vec<f32>> {
        self.d[section][key].as_array().map(|rows| rows.iter().map(|row| row.as_array().map(|cells| cells.iter().map(number).collect()).unwrap_or_default()).collect()).unwrap_or_default()
    }

    /// A number of a radial gradient's circle (`cx`, `cy`, `r`) in the sheet's space.
    pub fn glow(&self, name: &str, key: &str) -> f32 {
        number(&self.d["gradients"][name]["radial"][key])
    }

    /// The radial gradient `name` over the rect `r`: its centre in the rect (0 to 1), its radius at scale
    /// `u` and its stops, whose colours are palette keys with an alpha.
    fn radial(&self, name: &str, r: &R, u: f32) -> Option<Radial> {
        let spec = &self.d["gradients"][name];
        spec.get("radial")?;
        let stops = spec["stops"].as_array()?.iter().map(|row| Some((number(&row[0]), hex(&self.c(row[1].as_str()?)).alpha(number(&row[2]))))).collect::<Option<Vec<_>>>()?;
        Some(([(self.glow(name, "cx") - r.x) / r.w, (self.glow(name, "cy") - r.y) / r.h], self.glow(name, "r") * u, stops))
    }

    /// A palette key or a hex colour as hex.
    pub fn c(&self, key: &str) -> String {
        if key.starts_with('#') || key.starts_with("grad:") { key.to_string() } else { self.d["palette"][key].as_str().unwrap_or("#FF00FF").to_string() }
    }

    fn ty(&self, role: &str) -> Ty {
        let spec = &self.d["type"][role];
        let size = if matches!(role, "n_body" | "n_body_b") { self.body_px.unwrap_or(number(&spec["size"])) } else { number(&spec["size"]) };
        Ty { font: self.styled_key(role, spec["font"].as_str().unwrap_or("sans")), size, ls: number(&spec["ls"]), caps: spec["caps"].as_bool().unwrap_or(false), color: spec["color"].as_str().unwrap_or("ink").to_string() }
    }

    pub fn ty_size(&self, role: &str) -> f32 {
        self.ty(role).size
    }

    fn font_of(&self, key: &str) -> (&'static str, f32, bool, String) {
        let (key, slant) = key.strip_suffix("~i").map_or((key, false), |own| (own, true));
        let spec = &self.d["fonts"][key];
        let slanted = spec["italic"].as_bool().unwrap_or(false) || slant;
        let file = spec["file"].as_str().unwrap_or("");
        let (family, weight, slanted, file) = match VIETNAMESE.iter().find(|(missing, ..)| self.vietnamese && *missing == file) {
            Some(&(_, family, weight, italic, file)) => (family, weight, italic || slant, file),
            None => (spec["family"].as_str().unwrap_or(""), number(&spec["weight"]), slanted, file),
        };
        let family = match fonts::with_han(Family::Named(interned(family)), self.han) {
            Family::Named(list) => list,
            _ => interned(family),
        };
        (family, weight, slanted, file.to_string())
    }

    fn rune_style(family: &'static str, weight: f32, italic: bool, size: f32) -> TextStyle {
        let style = TextStyle::new(size, weight).family(Family::Named(family));
        if italic { style.italic() } else { style }
    }

    /// The advance of `s` in a face at `size`, with `ls` added between glyphs.
    pub fn adv(&self, font: &str, s: &str, size: f32, ls: f32) -> f32 {
        let (family, weight, italic, _) = self.font_of(font);
        let key = (family, weight as u32, italic, size.to_bits(), s.to_string());
        let kept = ADVANCES.with(|all| all.borrow().get(&key).copied());
        let width = kept.unwrap_or_else(|| {
            let width = rune::text::advance(s, Sheet::rune_style(family, weight, italic, size));
            ADVANCES.with(|all| {
                let mut all = all.borrow_mut();
                // A person typing makes new words at every key; the oldest are let go when there are too many.
                if all.len() > 60_000 {
                    all.clear();
                }
                all.insert(key, width);
            });
            width
        });
        width + ls * (s.chars().count().max(1) - 1) as f32
    }

    /// The width of `s` in a type role, optionally at another size or face.
    pub fn measure(&self, role: &str, s: &str, size: Option<f32>, font: Option<&str>) -> f32 {
        let ty = self.ty(role);
        let size = size.unwrap_or(ty.size);
        let s = if ty.caps { s.to_uppercase() } else { s.to_string() };
        self.adv(font.unwrap_or(&ty.font), &s, size, ty.ls * size)
    }

    /// What a line beside others keeps for `words` in `role`: their width and the gap before them, at
    /// most `share` of `whole`; nothing for no words.
    pub fn beside(&self, role: &str, words: &str, gap: f32, whole: f32, share: f32) -> f32 {
        if words.is_empty() { 0.0 } else { self.measure(role, words, None, None).min(whole * share) + gap }
    }

    /// The capital height of a type role's face at `size`.
    pub fn cap(&self, font: &str, size: f32) -> f32 {
        metrics(&self.font_of(font).3).cap * size
    }

    /// The face key of a role.
    pub fn face_of(&self, role: &str) -> String {
        self.ty(role).font
    }

    pub fn push(&mut self, rect: R) {
        let r = |v: f32| (v * 100.0).round() / 100.0;
        let (fill, bc) = (rect.fill.as_deref().map(|fill| self.c(fill)), if rect.bc.is_empty() { String::new() } else { self.c(&rect.bc) });
        self.items.push(Item::Rect(R { x: r(rect.x), y: r(rect.y), w: r(rect.w), h: r(rect.h), fill, bc, ..rect }));
    }

    #[allow(clippy::too_many_arguments)] // a picture's place, size, corner and fit, as the layouts name them
    pub fn image(&mut self, pic: Pic, x: f32, y: f32, w: f32, h: f32, rx: f32, contain: bool, pos: Pos) {
        self.items.push(Item::Image(Im { pic, x, y, w, h, rx, contain, pos }));
    }

    /// Puts `s` in the type role `role`. A text wider than `maxw` is set smaller to fit it, down to
    /// [`TEXT_FLOOR`], and ends in dots where even that is too wide: it never runs over what is beside it.
    pub fn text(&mut self, role: &str, s: &str, o: Tx) -> Tm {
        let ty = self.ty(role);
        let mut size = o.size.unwrap_or(ty.size);
        let mut s = if ty.caps { s.to_uppercase() } else { s.to_string() };
        let font_key = o.font.as_deref().map_or_else(|| ty.font.clone(), |own| self.styled_key(role, own));
        let (family, weight, italic, file) = self.font_of(&font_key);
        let mut w = self.adv(&font_key, &s, size, ty.ls * size);
        if let Some(max) = o.maxw.filter(|max| w > *max + 0.5) {
            size = (size * max / w).floor().max(TEXT_FLOOR.min(size));
            w = self.adv(&font_key, &s, size, ty.ls * size);
            while w > max + 0.5 && s.chars().count() > 2 {
                let kept = s.chars().count() - 1 - usize::from(s.ends_with('\u{2026}'));
                s = format!("{}\u{2026}", s.chars().take(kept).collect::<String>().trim_end());
                w = self.adv(&font_key, &s, size, ty.ls * size);
            }
        }
        let left = match o.at {
            At::Left => o.x,
            At::Right => o.x - w,
            At::Centre => o.x - w / 2.0,
        };
        let cap = metrics(&file).cap * size;
        let base = if o.cy { o.y + cap / 2.0 } else { o.y };
        let fill = self.c(o.fill.as_deref().unwrap_or(&ty.color));
        self.items.push(Item::Text(Tt {
            x: (left * 100.0).round() / 100.0,
            y: (base * 100.0).round() / 100.0,
            s,
            family,
            weight,
            italic,
            file,
            size,
            ls: ty.ls * size,
            fill,
            op: o.op,
            rot: o.rot,
            role: role.to_string(),
            w,
            at: o.at,
            maxw: o.maxw,
        }));
        Tm { x: left, w }
    }

    /// Text of a role centred on (cx, cy) and turned `deg` about that centre.
    pub fn spin(&mut self, role: &str, s: &str, cx: f32, cy: f32, deg: f32, size: Option<f32>) {
        let ty = self.ty(role);
        let z = size.unwrap_or(ty.size);
        let w = self.measure(role, s, Some(z), None);
        let cap = self.cap(&ty.font, z);
        let (c, sn) = ((deg * std::f32::consts::PI / 180.0).cos(), (deg * std::f32::consts::PI / 180.0).sin());
        let (vx, vy) = (-w / 2.0, cap / 2.0);
        let mut o = Tx::l(cx + vx * c - vy * sn, cy + vx * sn + vy * c).rot(deg);
        o.size = Some(z);
        self.text(role, s, o);
    }

    /// The display list as elements `w` by `h` points, over a ground that fills the screen.
    fn build(&self, w: f32, h: f32, pics: &Pics) -> El {
        // The whole sheet is shown on a screen of any shape: a 4:3 projector has bars of the ground above and
        // below it, never a sheet cut at its right.
        let (u, ox, oy) = fitted(w, h);
        // What reaches an edge of the sheet reaches the edge of the screen, in the sheet's own units.
        let bleed = |x: f32, y: f32, bw: f32, bh: f32| {
            let (left, top) = (if x <= 0.0 { x - ox / u } else { x }, if y <= 0.0 { y - oy / u } else { y });
            let (right, bottom) = (if x + bw >= W { x + bw + ox / u } else { x + bw }, if y + bh >= H { y + bh + oy / u } else { y + bh });
            (left, top, right - left, bottom - top)
        };
        let mut layer = el().key("warta").absolute(0.0, 0.0).size(w, h);
        let gradient = |name: &str| -> Option<(Color, Color)> {
            let stops = self.d["gradients"][name]["stops"].as_array()?;
            let at = |row: &Value| Some(hex(&self.c(row[1].as_str()?)).alpha(number(&row[2])));
            Some((at(stops.first()?)?, at(stops.last()?)?))
        };
        for (at, item) in self.items.iter().enumerate() {
            match item {
                Item::Rect(r) => {
                    let (x, y, rw, rh) = if r.rot == 0.0 && r.rx == 0.0 { bleed(r.x, r.y, r.w, r.h) } else { (r.x, r.y, r.w, r.h) };
                    let (x, y, rw, rh) = (ox + x * u, oy + y * u, rw * u, rh * u);
                    let mut e = el().key(format!("r{at}")).absolute(x, y).size(rw, rh).a11y_hidden();
                    if let Some(fill) = &r.fill {
                        let name = fill.strip_prefix("grad:");
                        if let Some((center, radius, stops)) = name.and_then(|name| self.radial(name, r, u)) {
                            e = e.radial_gradient(center, radius, stops);
                        } else {
                            match name.and_then(gradient) {
                                Some((top, bottom)) => e = e.fill(top).gradient(top, bottom),
                                None => e = e.fill(hex(fill).alpha(r.op)),
                            }
                        }
                    }
                    if r.rx > 0.0 {
                        e = e.radius(r.rx * u);
                    }
                    if r.arch {
                        let bw = (r.bw * u).max(0.5);
                        e = e.corners([rw / 2.0, rw / 2.0, 0.0, 0.0]).border_sides([bw, bw, 0.0, bw], hex(&r.bc).alpha(r.bop));
                    } else if r.bw > 0.0 {
                        e = e.border((r.bw * u).max(0.5), hex(&r.bc).alpha(r.bop));
                    }
                    if r.rot != 0.0 {
                        e = e.rotate(r.rot * std::f32::consts::PI / 180.0);
                    }
                    layer = layer.child(e);
                }
                Item::Image(im) => {
                    let pixels = match im.pic {
                        Pic::Photo => pics.photo,
                        Pic::Photo2 => pics.photo2.or(pics.photo),
                        Pic::Qris => pics.qris,
                    };
                    let (ix, iy, iw, ih) = if im.rx == 0.0 && !im.contain { bleed(im.x, im.y, im.w, im.h) } else { (im.x, im.y, im.w, im.h) };
                    let mut e = el().key(format!("i{at}")).absolute(ox + ix * u, oy + iy * u).size(iw * u, ih * u).a11y_hidden();
                    e = match pixels {
                        Some(pixels) if !im.contain && im.pos != Pos::Mid && pixels.size().0 > 0 => {
                            // A cover picture that sits at an edge is placed by hand inside a clipped box.
                            let (pw, ph) = pixels.size();
                            let (dx, dy, dw, dh) = cover_at(pw as f32, ph as f32, iw, ih, im.pos);
                            e.clip_rounded(im.rx * u).child(el().key("pic").absolute(dx * u, dy * u).size(dw * u, dh * u).pixels_fit(pixels, SurfaceFit::Fill))
                        }
                        Some(pixels) => e.pixels_fit(pixels, if im.contain { SurfaceFit::Fit } else { SurfaceFit::Fill }),
                        None => e.fill(Color::WHITE.alpha(0.12)),
                    };
                    if im.rx > 0.0 {
                        e = e.clip_rounded(im.rx * u);
                    }
                    layer = layer.child(e);
                }
                Item::Mark(m) => {
                    layer = layer.child(icon(m.icon, m.size * u).color(hex(&m.fill).alpha(m.op)).key(format!("m{at}")).absolute(ox + m.x * u, oy + m.y * u).a11y_hidden());
                }
                Item::Text(t) => {
                    let size = t.size * u;
                    let m = metrics(&t.file);
                    let lh = (size * 1.3).ceil();
                    let base_off = (lh - (m.asc + m.desc) * size) / 2.0 + m.asc * size;
                    let style = Sheet::rune_style(t.family, t.weight, t.italic, size).lh(lh).tracking(t.ls * u);
                    let mut e = text(t.s.as_str()).font(style).color(hex(&t.fill).alpha(t.op)).absolute(ox + t.x * u, oy + t.y * u - base_off).inert();
                    if t.rot != 0.0 {
                        e = e.origin(0.0, base_off / lh).rotate(t.rot * std::f32::consts::PI / 180.0);
                    }
                    layer = layer.child(e);
                }
            }
        }
        layer
    }
}

/// The scale at which the whole sheet stands in a screen `w` by `h`, and its left and top there.
fn fitted(w: f32, h: f32) -> (f32, f32, f32) {
    let u = (w / W).min(h / H);
    (u, (w - W * u) / 2.0, (h - H * u) / 2.0)
}

/// The largest whole size from `hi` down to `lo` at which `ok` holds, None when none does.
pub fn largest(hi: f32, lo: f32, ok: impl Fn(f32) -> bool) -> Option<f32> {
    largest_step(hi.floor(), lo.floor(), 1.0, ok)
}

/// The largest size from `hi` down to `lo` in steps of `step` at which `ok` holds: a size that holds keeps
/// holding as it gets smaller, so it is found by halving, a few measures where a walk down took dozens.
pub fn largest_step(hi: f32, lo: f32, step: f32, ok: impl Fn(f32) -> bool) -> Option<f32> {
    if hi < lo {
        return None;
    }
    let steps = ((hi - lo) / step).floor() as u32;
    let at = |n: u32| hi - n as f32 * step;
    if ok(at(0)) {
        return Some(at(0));
    }
    if !ok(at(steps)) {
        return None;
    }
    // at(first) does not hold and at(last) does.
    let (mut first, mut last) = (0, steps);
    while last - first > 1 {
        let mid = (first + last) / 2;
        if ok(at(mid)) { last = mid } else { first = mid }
    }
    Some(at(last))
}

/// The cap on a list's name size: `base` for a full column, growing toward `big` as fewer rows share
/// the height, so seven names are not drawn as small as thirty.
pub fn grown_size(base: f32, big: f32, avail: f32, rows: usize, ratio: f32) -> f32 {
    (avail / rows.max(1) as f32 / ratio).floor().clamp(base, big.max(base))
}

/// Whether a small label only repeats the title beside it, as "Ulang tahun" over "ULANG TAHUN".
pub fn repeats(label: &str, title: &str) -> bool {
    label.trim().to_lowercase() == title.trim().to_lowercase()
}

/// The largest size at which every name fits `width` in `role`, shortened by the ladder where it must be.
pub fn largest_name_size(sl: &Sheet, names: &[&str], role: &str, width: f32, hi: f32, lo: f32) -> Result<f32, Split> {
    sl.must(largest(hi, lo, |z| names.iter().all(|name| fit::ladder(name, width, &|s| sl.measure(role, s, Some(z), None)).is_some())), lo)
}

/// A name as it fits `width` at `size` in `role`, with whether it had to be shortened.
pub fn name_in(sl: &Sheet, name: &str, role: &str, width: f32, size: f32) -> (String, bool) {
    match fit::ladder(name, width, &|s| sl.measure(role, s, Some(size), None)) {
        Some(text) => (text.clone(), text != name),
        None => (fit::initials(name), true),
    }
}

/// `text` in balanced lines of at most `width` in a face at `size`.
pub fn paragraph(sl: &Sheet, text: &str, font: &str, size: f32, width: f32) -> Vec<String> {
    let space = sl.adv(font, " ", size, 0.0);
    let word = |s: &str| sl.adv(font, s, size, 0.0);
    fit::balanced(&fit::words(text), width, space, &word, &word).0.iter().map(|line| fit::join(line)).collect()
}

/// Each line of `text` as a paragraph in balanced lines, one after another.
pub fn paragraphs(sl: &Sheet, text: &str, font: &str, size: f32, width: f32) -> Vec<String> {
    text.lines().filter(|line| !line.trim().is_empty()).flat_map(|line| paragraph(sl, line, font, size, width)).collect()
}

/// The height one more line of text costs, as a share of its size.
pub const LINE: f32 = 1.12;

/// Each text on one line, or on balanced lines when it is wider than `width` at `z`; None when one needs more than `most`.
fn cell_lines(sl: &Sheet, role: &str, texts: &[&str], z: f32, width: f32, most: usize) -> Option<Vec<Vec<String>>> {
    let face = sl.face_of(role);
    texts
        .iter()
        .map(|text| {
            if sl.measure(role, text, Some(z), None) <= width {
                return Some(vec![(*text).to_string()]);
            }
            Some(paragraph(sl, text, &face, z, width)).filter(|lines| lines.len() <= most && (sl.force || lines.iter().all(|line| sl.measure(role, line, Some(z), None) <= width)))
        })
        .collect()
}

/// The size and lines at which `texts` fill their cells: the largest size where every text is on one line and
/// `rows_fit(size, 0)` holds; failing that, the largest where each is on at most two balanced lines, and then
/// four, and `rows_fit(size, extra)` holds, `extra` being the height of the lines after the first. When not even
/// the floor does, a forced drawing gets the floor and as many lines as it takes.
pub fn fit_cells(sl: &Sheet, role: &str, texts: &[&str], width_at: impl Fn(f32) -> f32, hi: f32, lo: f32, rows_fit: impl Fn(f32, f32) -> bool) -> Result<(f32, Vec<Vec<String>>, f32), Split> {
    let single = largest(hi, lo, |z| rows_fit(z, 0.0) && texts.iter().all(|text| sl.measure(role, text, Some(z), None) <= width_at(z)));
    if let Some(z) = single {
        return Ok((z, texts.iter().map(|text| vec![(*text).to_string()]).collect(), 0.0));
    }
    let extra = |z: f32, lines: &[Vec<String>]| lines.iter().map(Vec::len).max().unwrap_or(1).saturating_sub(1) as f32 * LINE * z;
    for most in [2, 4] {
        let held = |z: f32| cell_lines(sl, role, texts, z, width_at(z), most).filter(|lines| rows_fit(z, extra(z, lines)));
        if let Some((z, lines)) = largest(hi, lo, |z| held(z).is_some()).and_then(|z| Some((z, held(z)?))) {
            let extra = extra(z, &lines);
            return Ok((z, lines, extra));
        }
    }
    let lines = cell_lines(sl, role, texts, lo, width_at(lo), usize::MAX).filter(|_| sl.force).ok_or(Split)?;
    let extra = extra(lo, &lines);
    Ok((lo, lines, extra))
}

/// `lines` of a cell centred on `cy`, one under another.
pub fn put_lines(sl: &mut Sheet, role: &str, lines: &[String], x: f32, cy: f32, z: f32, width: f32) {
    for (at, line) in lines.iter().enumerate() {
        sl.text(role, line, Tx::l(x, cy + (at as f32 - (lines.len() as f32 - 1.0) / 2.0) * LINE * z).cy().size(z).maxw(width));
    }
}

/// Where a verse goes: its left edge, top, width and the height it may take, and the face it is set in.
pub struct VerseBox<'a> {
    pub x: f32,
    pub top: f32,
    pub w: f32,
    pub room: f32,
    pub font: &'a str,
    pub section: &'a str,
}

/// A verse set in the section's size search with its numbers raised in the same line. Returns the size.
pub fn verse(sl: &mut Sheet, verses: &[(u32, String)], b: &VerseBox) -> Result<f32, Split> {
    let (scale, gap, rise, lh) = (sl.s(b.section, "sup_scale"), sl.s(b.section, "sup_gap"), sl.s(b.section, "sup_rise"), sl.s(b.section, "lh"));
    // A verse that goes on from the slide before has no number of its own.
    let toks: Vec<fit::Tok> = verses.iter().flat_map(|(n, t)| (*n > 0).then(|| fit::Tok::Num(n.to_string())).into_iter().chain(fit::words(t))).collect();
    let lines_at = |sl: &Sheet, z: f32| {
        let space = sl.adv(b.font, " ", z, 0.0);
        let word = |s: &str| sl.adv(b.font, s, z, 0.0);
        let num = |s: &str| sl.adv(b.font, s, z * scale, 0.0) + gap * z;
        fit::balanced(&toks, b.w, space, &word, &num).0
    };
    let floor = sl.s(b.section, "size_floor");
    let z = sl.must(largest(sl.s(b.section, "size_max"), floor, |z| lines_at(sl, z).len() as f32 * lh * z <= b.room), floor)?;
    let lines = lines_at(sl, z);
    let cap = sl.cap(b.font, z);
    let space = sl.adv(b.font, " ", z, 0.0);
    for (i, line) in lines.iter().enumerate() {
        let base = b.top + (i as f32 + 0.5) * lh * z + cap / 2.0;
        let (mut x, mut run): (f32, Vec<fit::Tok>) = (b.x, Vec::new());
        let flush = |sl: &mut Sheet, x: &mut f32, run: &mut Vec<fit::Tok>| {
            if !run.is_empty() {
                let at = sl.text("verse", &fit::join(run), Tx::l(*x, base).size(z));
                *x += at.w + space;
                run.clear();
            }
        };
        for tok in line {
            match tok {
                fit::Tok::Num(n) => {
                    flush(sl, &mut x, &mut run);
                    let at = sl.text("verse_n", n, Tx::l(x, base - rise * z).size(32.0_f32.max((z * scale).round())));
                    x += at.w + gap * z;
                }
                word => run.push(word.clone()),
            }
        }
        flush(sl, &mut x, &mut run);
    }
    Ok(z)
}

/// A slide drawn in a poster style: the whole screen, its own ground included. A layout that fails
/// at the floor size is drawn again at the first half of its rows, so nothing is cut off; the loop
/// shows a card that long as several slides through [`paginate`].
pub fn draw(slide: &Slide, style: NoticeStyle, w: f32, h: f32, pics: &Pics) -> El {
    let have = data::Have { photo: pics.photo.is_some(), photo2: pics.photo2.is_some(), qris: pics.qris.is_some() };
    let typing = TYPING.with(std::cell::Cell::get);
    let sheet = sheet(slide, style, have).or_else(|split| if typing { forced(slide, style, have) } else { Err(split) }).unwrap_or_else(|_| {
        let mut half = slide.clone();
        while let Some((first, _)) = split(&half, style) {
            half = first;
            if let Ok(sheet) = sheet(&half, style, have) {
                return sheet;
            }
        }
        // What nothing can hold is drawn at its floors, so the editor still shows it.
        forced(slide, style, have).unwrap_or_else(|_| Sheet::new(style, &slide.colourway))
    });
    sheet.build(w, h, pics)
}

/// The season a card is in: today's while the church follows the year (ordinary time keeps the colourway's), else the
/// season tag of its colourway; None for a plain colourway.
pub fn season_of(slide: &Slide, style: NoticeStyle) -> Option<Season> {
    let tag = tokens()["families"][family_of(style)]["colourways"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|colourway| colourway["id"].as_str() == Some(slide.colourway.as_str()))
        .and_then(|colourway| colourway["season"].as_str())
        .and_then(Season::from_code);
    slide.season.filter(|season| *season != Season::Ordinary).or(tag)
}

/// The least distance in px between the season mark of a card and any text on its sheet (a turned text counts as
/// its box), with that text; None when the card draws no mark or does not hold in one slide.
pub fn mark_gap(slide: &Slide, style: NoticeStyle, pics: &Pics) -> Option<(f32, String)> {
    sheet(slide, style, layout::have_of(slide, pics)).ok()?.mark_gap()
}

/// The name of the mark a card draws in `style`: its season's, none in a family with no spot for one.
pub fn mark_of(slide: &Slide, style: NoticeStyle) -> Option<&'static str> {
    tokens()["families"][family_of(style)]["mark"].is_object().then_some(())?;
    artosia_core::church_year::mark_for(season_of(slide, style)?, slide.today)
}

/// The slide at the floors of its styles, whatever does not fit.
fn forced(slide: &Slide, style: NoticeStyle, have: data::Have) -> Result<Sheet, Split> {
    let floor = if slide.notice == NoticeKind::Plain { Some(plain_body_range(slide, style).1) } else { None };
    build(slide, style, have, floor, true)
}

/// The largest and smallest size a plain card's body is set in: the card's own ceiling or the
/// style's, down to the floor.
fn plain_body_range(slide: &Slide, style: NoticeStyle) -> (f32, f32) {
    let spec = number(&dir_of(style, "")["type"]["n_body"]["size"]);
    let hi = if slide.body_face.size > 0 { f32::from(slide.body_face.size) } else { spec }.floor();
    (hi, BODY_FLOOR.min(hi))
}

/// A plain card's body is set as large as its ceiling lets the whole slide hold, down to the floor.
fn sheet(slide: &Slide, style: NoticeStyle, have: data::Have) -> Result<Sheet, Split> {
    if slide.notice != NoticeKind::Plain {
        return build(slide, style, have, None, false);
    }
    let (hi, lo) = plain_body_range(slide, style);
    if let Ok(found) = build(slide, style, have, Some(hi), false) {
        return Ok(found);
    }
    let mut best = build(slide, style, have, Some(lo), false)?;
    let (mut ok, mut bad) = (lo, hi);
    while bad - ok > 1.0 {
        let mid = ((ok + bad) / 2.0).floor();
        match build(slide, style, have, Some(mid), false) {
            Ok(found) => (best, ok) = (found, mid),
            Err(_) => bad = mid,
        }
    }
    Ok(best)
}

fn build(slide: &Slide, style: NoticeStyle, have: data::Have, body: Option<f32>, force: bool) -> Result<Sheet, Split> {
    let data = Data::of(slide);
    let mut sheet = Sheet::new(style, &slide.colourway);
    (sheet.body_px, sheet.force) = (body, force);
    sheet.mark = mark_of(slide, style).and_then(marks::mark);
    let words = all_words(slide);
    (sheet.vietnamese, sheet.han) = (words.chars().any(fonts::vietnamese), fonts::Han::of(&slide.lang, &words));
    if slide.notice == NoticeKind::Plain {
        sheet.title_cap = (slide.title_face.size > 0).then(|| f32::from(slide.title_face.size));
        sheet.style_roles(&["title", "title_w", "n_title"], slide.title_face);
        sheet.style_roles(&["n_body", "n_body_b"], slide.body_face);
    }
    match style {
        NoticeStyle::Greige => d1::draw(&mut sheet, &data, have)?,
        NoticeStyle::Pill => d2::draw(&mut sheet, &data, have)?,
        NoticeStyle::Neon => d3::draw(&mut sheet, &data, have)?,
        NoticeStyle::Simple | NoticeStyle::SimpleDark => d5::draw(&mut sheet, &data, have)?,
        NoticeStyle::CivicBoard => d9::draw(&mut sheet, &data, have)?,
        NoticeStyle::Liturgy => d11::draw(&mut sheet, &data, have)?,
        NoticeStyle::Block => d13::draw(&mut sheet, &data, have)?,
        NoticeStyle::Glass => d12::draw(&mut sheet, &data, have)?,
        NoticeStyle::Figures => d16::draw(&mut sheet, &data, have)?,
        NoticeStyle::SerifItalic => d6::draw(&mut sheet, &data, have)?,
        NoticeStyle::SwissNumerals => d7::draw(&mut sheet, &data, have)?,
        NoticeStyle::QuietTint => d8::draw(&mut sheet, &data, have)?,
        NoticeStyle::Warm => d17::draw(&mut sheet, &data, have)?,
        NoticeStyle::Magazine => d15::draw(&mut sheet, &data, have)?,
        NoticeStyle::Diagonal => d10::draw(&mut sheet, &data, have)?,
        NoticeStyle::Glow => d14::draw(&mut sheet, &data, have)?,
        _ => d4::draw(&mut sheet, &data, have)?,
    }
    foot(&mut sheet, slide, style);
    if slide.notice == NoticeKind::Plain {
        sheet.align(slide.title_face.align, &["title", "title_w", "n_title"]);
        if slide.body_face.align == Align::Start {
            sheet.lay_table(&slide.text);
        }
        sheet.align(slide.body_face.align, &["n_body", "n_body_b"]);
    }
    sheet.keep_mark_clear();
    Ok(sheet)
}

/// Which part of a long card a slide is and what it holds, small at the foot of the slide.
fn foot(sheet: &mut Sheet, slide: &Slide, style: NoticeStyle) {
    let Some((at, of)) = slide.part else { return };
    let note = if slide.caption.is_empty() { format!("{at}/{of}") } else { format!("{at}/{of}  {}", slide.caption) };
    if style == NoticeStyle::CivicBoard {
        return d9::foot(sheet, slide, &note);
    }
    if style == NoticeStyle::Liturgy {
        return d11::foot(sheet, &note);
    }
    if style == NoticeStyle::Glass {
        return d12::foot(sheet, &note);
    }
    if style == NoticeStyle::Glow {
        return d14::foot(sheet, &note);
    }
    if style == NoticeStyle::Block {
        return d13::foot(sheet, slide, &note);
    }
    if style == NoticeStyle::SwissNumerals {
        return d7::foot(sheet, &note);
    }
    if style == NoticeStyle::Figures {
        return d16::foot(sheet, slide, &note);
    }
    if style == NoticeStyle::QuietTint {
        return d8::foot(sheet, &note);
    }
    if style == NoticeStyle::Warm {
        return d17::foot(sheet, &note);
    }
    if style == NoticeStyle::Magazine {
        return d15::foot(sheet, &note);
    }
    if style == NoticeStyle::Diagonal {
        return d10::foot(sheet, &note, slide.notice == NoticeKind::Money);
    }
    let (colour, x) = match style {
        NoticeStyle::Greige => ("mute", sheet.g("mx")),
        NoticeStyle::Pill => ("pill", sheet.g("mx")),
        NoticeStyle::Neon => ("white", sheet.g("mx")),
        NoticeStyle::Simple | NoticeStyle::SimpleDark => ("mute", sheet.g("mx")),
        NoticeStyle::SerifItalic => ("ink", sheet.g("mx")),
        _ => ("blue", sheet.g("mx")),
    };
    // A family with its own foot role sets the part's place in it.
    let role = if sheet.d["type"]["foot"].is_object() { "foot" } else { "kicker" };
    sheet.text(role, &note, Tx::l(x, 1040.0).cy().fill(colour));
}

/// Whether a layout holds this slide, and the least it has to give up when it does not.
pub fn holds(slide: &Slide, style: NoticeStyle) -> bool {
    sheet(slide, style, layout::have_of(slide, &Pics::default())).is_ok()
}

/// The slide in two halves of its rows, each with its place in `part`; None for a kind with no rows to cut.
/// A passage is cut between its verses, and one long verse between its words.
fn split(slide: &Slide, style: NoticeStyle) -> Option<(Slide, Slide)> {
    if slide.notice == NoticeKind::Plain {
        return cut(slide, style);
    }
    if slide.notice == NoticeKind::Verse {
        let (first, second) = match slide.verses.as_slice() {
            [] => return None,
            [(number, words)] => {
                let toks = fit::words(words);
                let (before, after) = toks.split_at(toks.len().div_ceil(2));
                if after.is_empty() {
                    return None;
                }
                (vec![(*number, fit::join(before))], vec![(0, fit::join(after))])
            }
            verses => {
                let (before, after) = verses.split_at(verses.len().div_ceil(2));
                (before.to_vec(), after.to_vec())
            }
        };
        let piece = |verses: Vec<(u32, String)>| Slide { text: verses.iter().map(|(_, words)| words.as_str()).collect::<Vec<_>>().join(" "), verses, ..slide.clone() };
        return Some((piece(first), piece(second)));
    }
    let lines: Vec<&str> = slide.text.lines().filter(|line| !line.trim().is_empty()).collect();
    let rows: Vec<&str> = lines.iter().copied().filter(|line| !line.starts_with("== ")).collect();
    let total: Option<&str> = lines.iter().copied().find(|line| line.starts_with("== "));
    if !matches!(slide.notice, NoticeKind::Schedule | NoticeKind::Birthdays | NoticeKind::Money) || rows.len() < 2 {
        return None;
    }
    let cut = rows.len().div_ceil(2);
    let piece = |from: usize, to: usize| -> Slide {
        let mut text = rows[from..to].join("\n");
        if let Some(total) = total {
            text = format!("{text}\n{total}");
        }
        let mut piece = slide.clone();
        piece.text = text;
        piece.marked = slide.marked.iter().filter(|at| (from..to).contains(at)).map(|at| at - from).collect();
        piece.dates = slide.dates.get(from..to.min(slide.dates.len())).map(<[_]>::to_vec).unwrap_or_default();
        piece
    };
    Some((piece(0, cut), piece(cut, rows.len())))
}

/// A card's pages with each long one cut into slides that hold, for the cards drawn in a poster style.
pub fn paginate_pages(pages: Vec<(usize, Slide)>, look_style: NoticeStyle) -> Vec<(usize, Slide)> {
    pages
        .into_iter()
        .flat_map(|(at, slide)| {
            let style = slide.style.unwrap_or(look_style);
            let cut = if style.is_poster() { paginate(&slide, style) } else { vec![slide] };
            cut.into_iter().map(move |slide| (at, slide))
        })
        .collect()
}

/// The slides a card needs in a poster style: itself when it fits, else halves of its rows, cut until
/// each one holds, each with its place in `part` and the range it holds in `caption`.
pub fn paginate(slide: &Slide, style: NoticeStyle) -> Vec<Slide> {
    fn go(slide: &Slide, style: NoticeStyle, out: &mut Vec<Slide>) {
        match split(slide, style).filter(|_| !holds(slide, style)) {
            Some((first, second)) => {
                go(&first, style, out);
                go(&second, style, out);
            }
            None => out.push(slide.clone()),
        }
    }
    let mut pages = Vec::new();
    go(slide, style, &mut pages);
    let count = pages.len() as u16;
    if count > 1 {
        for (at, page) in pages.iter_mut().enumerate() {
            page.part = Some((at as u16 + 1, count));
            page.caption = data::range_of(page);
        }
    }
    pages
}

#[cfg(test)]
mod tests {
    use super::*;
    use artosia_core::calendar::Date;

    #[test]
    fn a_sheet_is_whole_on_a_projector_of_any_shape() {
        assert_eq!(fitted(1920.0, 1080.0), (1.0, 0.0, 0.0));
        for (w, h) in [(1024.0, 768.0), (1280.0, 800.0), (2560.0, 1080.0)] {
            let (u, left, top) = fitted(w, h);
            assert!(left >= 0.0 && top >= 0.0 && left + W * u <= w + 0.01 && top + H * u <= h + 0.01, "{w} by {h}");
        }
    }

    #[test]
    fn the_tokens_of_all_four_directions_are_there_with_their_faces() {
        for style in [NoticeStyle::Greige, NoticeStyle::Pill, NoticeStyle::Neon, NoticeStyle::Split, NoticeStyle::Simple, NoticeStyle::SimpleDark, NoticeStyle::SwissNumerals] {
            let d = dir_of(style, "");
            assert!(d["palette"].is_object() && d["grid"]["mx"].is_number(), "{style:?}");
            for font in d["fonts"].as_object().into_iter().flatten().map(|(_, spec)| spec) {
                let file = font["file"].as_str().unwrap_or("");
                assert!(fonts::face_bytes(file).is_some(), "{file} is not bundled");
            }
        }
    }

    #[test]
    fn every_colourway_of_every_direction_reads_on_every_pair_its_layout_draws() {
        let families = tokens()["families"].as_object().expect("families");
        assert_eq!(families.len(), FAMILIES.len());
        for (family, base) in families {
            let colourways = base["colourways"].as_array().expect("colourways");
            assert!(colourways.len() >= 4, "{family} has {} colourways", colourways.len());
            let keys: Vec<&String> = colourways[0]["palette"].as_object().expect("palette").keys().collect();
            for colourway in colourways {
                let (id, palette) = (colourway["id"].as_str().unwrap_or(""), &colourway["palette"]);
                assert_eq!(palette.as_object().map(|own| own.keys().collect::<Vec<_>>()), Some(keys.clone()), "{family}/{id} has the direction's keys");
                let colour = |key: &str| crate::look::parse_hex(palette[key].as_str().unwrap_or("")).unwrap_or_else(|| panic!("{family}/{id} has no colour {key}"));
                for pair in base["pairs"].as_array().expect("pairs") {
                    let (fg, bg, kind) = (pair[0].as_str().unwrap_or(""), pair[1].as_str().unwrap_or(""), pair[2].as_str().unwrap_or(""));
                    let need = match kind {
                        "text" => 4.5,
                        "large" | "mark" => 3.0,
                        other => panic!("{family} pair kind {other}"),
                    };
                    let got = crate::look::contrast_of(colour(fg), colour(bg));
                    assert!(got >= need, "{family}/{id}: {fg} on {bg} is {got:.2}, {kind} needs {need}");
                }
            }
        }
    }

    #[test]
    fn a_colourway_picks_the_palette_a_slide_draws_and_an_unknown_one_is_the_first() {
        let own = dir_of(NoticeStyle::Greige, "")["palette"]["paper"].clone();
        assert_eq!(dir_of(NoticeStyle::Greige, "greige")["palette"]["paper"], own);
        assert_ne!(dir_of(NoticeStyle::Greige, "moss")["palette"]["paper"], own);
        assert_eq!(dir_of(NoticeStyle::Greige, "no-such")["palette"]["paper"], own);
        // Simple dark is Simple in its dark colourway, so a saved card still draws.
        assert_eq!(dir_of(NoticeStyle::SimpleDark, "")["palette"]["paper"], "#121417");
        assert_eq!(dir_of(NoticeStyle::Simple, "")["palette"]["paper"], "#FFFFFF");
        assert_eq!(colourway_at(NoticeStyle::SimpleDark, ""), 1);
        assert_eq!(colourways(NoticeStyle::Neon).len(), 9);
    }

    #[test]
    fn a_season_names_the_colourway_tagged_for_it_and_ordinary_time_gets_none() {
        assert_eq!(colourway_for_season(NoticeStyle::Greige, Season::Advent), Some("adven"));
        assert_eq!(colourway_for_season(NoticeStyle::Greige, Season::Christmas), Some("natal"));
        assert_eq!(colourway_for_season(NoticeStyle::Neon, Season::Easter), Some("paskah"));
        assert_eq!(colourway_for_season(NoticeStyle::Greige, Season::Ordinary), None);
    }

    #[test]
    fn a_covering_picture_overflows_on_its_long_side_and_sits_where_the_design_says() {
        assert_eq!(cover_at(200.0, 100.0, 100.0, 100.0, Pos::Min), (0.0, 0.0, 200.0, 100.0));
        assert_eq!(cover_at(200.0, 100.0, 100.0, 100.0, Pos::Mid), (-50.0, 0.0, 200.0, 100.0));
        assert_eq!(cover_at(200.0, 100.0, 100.0, 100.0, Pos::Max), (-100.0, 0.0, 200.0, 100.0));
        assert_eq!(cover_at(100.0, 200.0, 100.0, 100.0, Pos::Max), (0.0, -100.0, 100.0, 200.0));
    }

    #[test]
    fn a_card_with_more_rows_than_a_slide_holds_becomes_slides_with_their_places() {
        let rows: Vec<String> = (0..60).map(|at| format!("Contoh Nama Lengkap {at}\t{} November", at % 28 + 1)).collect();
        let slide = Slide { notice: NoticeKind::Birthdays, text: rows.join("\n"), ..Slide::default() };
        let (first, second) = split(&slide, NoticeStyle::Greige).expect("rows can be cut");
        assert_eq!(first.text.lines().count() + second.text.lines().count(), 60);
        assert!(split(&Slide { notice: NoticeKind::Plain, text: "a\nb".into(), ..Slide::default() }, NoticeStyle::Greige).is_none());
    }
    /// Slides of every kind with the words a real church types: long titles, a long church name, a date
    /// on every row and a highlighted week.
    fn trying(church: &str, title: &str) -> Vec<Slide> {
        let day = |day: u8| Date { year: 2026, month: 11, day };
        let base = Slide { heading: title.into(), church: church.into(), label: "Ester 8:9".into(), ..Slide::default() };
        let week = Some((day(15), day(21)));
        vec![
            Slide {
                notice: NoticeKind::Schedule,
                text: "Minggu\t07.00\tIbadah Raya\n\t09.30\tIbadah Keluarga\nRabu\t19.00\tDoa\nMinggu\t07.00\tIbadah Pemuda".into(),
                dates: vec![day(15), day(15), day(18), day(22)],
                marked: vec![1],
                week,
                ..base.clone()
            },
            Slide { notice: NoticeKind::Birthdays, text: "Ibu Contoh\t15 November\nBapak Contoh\t16 November\nAdik Contoh\t20 November".into(), dates: vec![day(15), day(16), day(20)], marked: vec![0], week, ..base.clone() },
            Slide { notice: NoticeKind::Money, text: "Persembahan umum\tRp 1.500.000\nPembangunan gedung\tRp 500.000\n== Jumlah\tRp 2.000.000".into(), ..base.clone() },
            Slide { notice: NoticeKind::Account, text: "Bank Contoh\nFR76 3000 6000 0112 3456 7890 189\nGereja Contoh\nBerita: nama dan nomor".into(), ..base.clone() },
            Slide { notice: NoticeKind::Verse, text: "Satu dua tiga".into(), verses: vec![(9, "Satu dua tiga".into())], ..base.clone() },
            Slide { notice: NoticeKind::Plain, text: "Sabtu 12 Desember\nPendaftaran di meja informasi".into(), ..base },
        ]
    }

    fn drawn(slide: &Slide, style: NoticeStyle, have: data::Have) -> Sheet {
        sheet(slide, style, have).or_else(|_| forced(slide, style, have)).unwrap_or_else(|_| panic!("{style:?} {:?} is blank", slide.notice))
    }

    fn texts(sheet: &Sheet) -> impl Iterator<Item = &Tt> {
        sheet.items.iter().filter_map(|item| if let Item::Text(t) = item { Some(t) } else { None })
    }

    #[test]
    fn no_text_runs_over_another_or_off_the_sheet() {
        let mut faults = Vec::new();
        for style in posters() {
            for title in ["Jadwal ibadah pekan ini", "Selamat ulang tahun untuk seluruh jemaat pekan ini"] {
                for slide in trying("Gereja Kristen Indonesia Jemaat Pondok Indah Jakarta Selatan", title) {
                    for photo in [false, true] {
                        let sheet = drawn(&slide, style, data::Have { photo, photo2: photo, qris: false });
                        // The letters that stand on the line, from the baseline to the capitals' height.
                        let boxes: Vec<_> = texts(&sheet).filter(|t| t.rot == 0.0 && !t.s.is_empty()).map(|t| (t.s.as_str(), t.x, t.y - metrics(&t.file).cap * t.size, t.x + t.w, t.y)).collect();
                        for (at, (words, x0, y0, x1, y1)) in boxes.iter().enumerate() {
                            if *x0 < -1.0 || *x1 > W + 1.0 || *y0 < -1.0 || *y1 > H + 1.0 {
                                faults.push(format!("{style:?} {:?} photo {photo}: {words:?} leaves the sheet, {x0:.0} to {x1:.0}, {y0:.0} to {y1:.0}", slide.notice));
                            }
                            for (other, a0, b0, a1, b1) in &boxes[at + 1..] {
                                if *x0 < a1 - 2.0 && *a0 < x1 - 2.0 && *y0 < b1 - 2.0 && *b0 < y1 - 2.0 {
                                    faults.push(format!("{style:?} {:?} photo {photo}: {words:?} over {other:?}", slide.notice));
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(faults.is_empty(), "{} faults\n{}", faults.len(), faults.join("\n"));
    }

    #[test]
    fn a_passage_of_any_length_is_shown_whole_on_as_many_slides_as_it_takes() {
        let words = (0..260).map(|n| format!("kata{n}")).collect::<Vec<_>>().join(" ");
        for style in posters() {
            let slide = Slide { notice: NoticeKind::Verse, text: words.clone(), verses: vec![(9, words.clone())], image: "photo.png".into(), ..Slide::default() };
            let pages = paginate(&slide, style);
            assert!(pages.len() > 1 && pages.iter().all(|page| holds(page, style)), "{style:?}: {} pages", pages.len());
            assert_eq!(pages.iter().map(|page| page.text.as_str()).collect::<Vec<_>>().join(" "), words, "{style:?}: no word is lost");
            let numbers: Vec<u32> = pages.iter().map(|page| page.verses[0].0).collect();
            assert!(numbers[0] == 9 && numbers[1..].iter().all(|number| *number == 0), "{style:?}: the number is written once: {numbers:?}");
        }
    }

    #[test]
    fn what_nothing_can_hold_is_still_drawn() {
        let event = "Ibadah Syukur HUT ke-50 Jemaat dan Perjamuan Kasih Bersama Seluruh Komisi ".repeat(6);
        let number = "FR76 3000 6000 0112 3456 7890 189 ".repeat(2);
        for style in posters() {
            for slide in [
                Slide { notice: NoticeKind::Schedule, text: format!("Senin\t19.00\t{event}"), dates: vec![Date { year: 2026, month: 11, day: 16 }], marked: vec![0], ..Slide::default() },
                Slide { notice: NoticeKind::Account, text: format!("Bank\n{number}\n{event}\n{event}"), ..Slide::default() },
            ] {
                assert!(texts(&drawn(&slide, style, layout::have_of(&slide, &Pics::default()))).count() > 1, "{style:?} {:?}", slide.notice);
            }
        }
    }

    #[test]
    fn a_long_row_is_on_a_slide_and_no_row_is_lost() {
        let event = "Ibadah Syukur HUT ke-50 Jemaat dan Perjamuan Kasih Bersama Seluruh Komisi dan Undangan dari Gereja Tetangga di Kota Ini ".repeat(3);
        let rows: Vec<String> = (0..10).map(|at| format!("Minggu\t0{at}.00\t{}", if at == 1 { event.trim() } else { "Doa" })).collect();
        let slide = Slide { notice: NoticeKind::Schedule, text: rows.join("\n"), ..Slide::default() };
        for style in posters() {
            let pages = paginate(&slide, style);
            assert_eq!(pages.iter().map(|page| page.text.lines().count()).sum::<usize>(), 10, "{style:?}");
            // Only a page of one row may still be past its floor; it is drawn all the same.
            assert!(pages.iter().all(|page| holds(page, style) || page.text.lines().count() == 1), "{style:?}");
        }
    }

    #[test]
    fn a_chinese_notice_wraps_inside_its_sheet() {
        let words = "本周六上午十点在教会门口集合一起前往郊外退修会场请大家自备饮水和午餐并且准时到达如有疑问请联系教会办公室".repeat(2);
        for style in posters() {
            let slide = Slide { notice: NoticeKind::Plain, heading: "教会退修会".into(), text: words.clone(), ..Slide::default() };
            let pages = paginate(&slide, style);
            assert_eq!(pages.iter().map(|page| page.text.as_str()).collect::<String>(), words, "{style:?}");
            for page in &pages {
                let sheet = drawn(page, style, layout::have_of(page, &Pics::default()));
                assert!(texts(&sheet).all(|t| t.x >= 0.0 && t.x + t.w <= W), "{style:?}");
            }
        }
    }

    #[test]
    fn a_vietnamese_slide_is_set_in_faces_that_hold_every_letter() {
        for style in posters() {
            for slide in trying("Hội Thánh Tin Lành", "Lịch thờ phượng tuần này") {
                for t in texts(&drawn(&slide, style, layout::have_of(&slide, &Pics::default()))) {
                    assert!(fonts::holds_vietnamese(&t.file), "{style:?} {:?}: {} has no Vietnamese for {:?}", slide.notice, t.file, t.s);
                }
            }
        }
    }

    fn posters() -> impl Iterator<Item = NoticeStyle> {
        NoticeStyle::ALL.iter().copied().filter(|style| style.is_poster())
    }

    fn marks_drawn(slide: &Slide, style: NoticeStyle) -> usize {
        let have = layout::have_of(slide, &Pics::default());
        sheet(slide, style, have).expect("the card holds").items.iter().filter(|item| matches!(item, Item::Mark(_))).count()
    }

    #[test]
    fn every_family_has_the_five_seasonal_colourways_and_the_other_seasons_borrow_one() {
        use artosia_core::church_year::Season::*;
        for style in posters() {
            for season in [Advent, Christmas, Lent, Easter, Pentecost] {
                let id = colourway_for_season(style, season).unwrap_or_else(|| panic!("{style:?} has no {season:?}"));
                assert!(colourway_ids(style).any(|own| own == id));
            }
            for (season, lent) in [(HolyWeek, Lent), (GoodFriday, Lent), (Epiphany, Christmas), (Ascension, Easter), (Reformation, Pentecost)] {
                assert_eq!(colourway_for_season(style, season), colourway_for_season(style, lent), "{style:?} {season:?}");
            }
            assert_eq!(colourway_for_season(style, Ordinary), None);
        }
        // The six retagged colourways kept their palettes and their ids.
        assert_eq!(colourway_for_season(NoticeStyle::Pill, Christmas), Some("mint"));
        assert_eq!(colourway_for_season(NoticeStyle::Neon, Pentecost), Some("ember"));
        assert_eq!(colourway_for_season(NoticeStyle::Split, Advent), Some("plum"));
        assert_eq!(colourway_for_season(NoticeStyle::QuietTint, Christmas), Some("mint"));
        assert_eq!(colourway_for_season(NoticeStyle::Diagonal, Advent), Some("ungu"));
        assert_eq!(colourway_for_season(NoticeStyle::Liturgy, Advent), Some("ametis"));
    }

    #[test]
    fn a_card_reports_the_season_of_its_colourway_or_the_one_the_church_year_gives_it() {
        use artosia_core::church_year::Season::*;
        let on = |colourway: &str, season, today| Slide { colourway: colourway.into(), season, today, ..Slide::default() };
        let style = NoticeStyle::SerifItalic;
        let christmas = colourway_for_season(style, Christmas).unwrap();
        // A hand-picked seasonal colourway keeps its season on any day.
        assert_eq!(season_of(&on(christmas, None, None), style), Some(Christmas));
        assert_eq!(mark_of(&on(christmas, None, Date::new(2026, 7, 1)), style), Some("christmas"));
        assert_eq!(season_of(&on("light", None, None), style), None);
        assert_eq!(mark_of(&on("light", None, None), style), None);
        // Following the year, today's season wins; ordinary time leaves the colourway's own.
        assert_eq!(season_of(&on("light", Some(Easter), None), style), Some(Easter));
        assert_eq!(mark_of(&on("light", Some(HolyWeek), None), style), Some("palm"));
        assert_eq!(season_of(&on(christmas, Some(Ordinary), None), style), Some(Christmas));
        assert_eq!(mark_of(&on("light", Some(Ordinary), None), style), None);
        // Advent counts its candles from the day, and keeps one candle outside Advent.
        let advent = colourway_for_season(style, Advent).unwrap();
        assert_eq!(mark_of(&on(advent, None, Date::new(2026, 12, 6)), style), Some("advent-2"));
        assert_eq!(mark_of(&on(advent, None, Date::new(2026, 7, 1)), style), Some("advent"));
    }

    #[test]
    fn swiss_numerals_quiet_tint_and_civic_board_draw_no_mark_in_any_season() {
        use artosia_core::church_year::Season::*;
        for style in [NoticeStyle::SwissNumerals, NoticeStyle::QuietTint, NoticeStyle::CivicBoard] {
            for colourway in colourway_ids(style) {
                for season in [None, Some(Advent), Some(Christmas), Some(Lent), Some(Easter), Some(Pentecost), Some(HolyWeek)] {
                    let slide = Slide { notice: NoticeKind::Plain, text: "Kabar".into(), colourway: colourway.into(), season, ..Slide::default() };
                    assert_eq!(mark_of(&slide, style), None, "{style:?}/{colourway}");
                    assert_eq!(marks_drawn(&slide, style), 0, "{style:?}/{colourway}");
                }
            }
        }
    }

    #[test]
    fn a_family_with_a_spot_draws_one_mark_in_a_season_and_none_without_one() {
        let (mut marked, mut plain) = (0, 0);
        for style in posters().filter(|style| !matches!(style, NoticeStyle::SwissNumerals | NoticeStyle::QuietTint | NoticeStyle::CivicBoard)) {
            for notice in [NoticeKind::Plain, NoticeKind::Birthdays] {
                let slide = |colourway: &str| Slide {
                    notice,
                    text: "Ibu Contoh	3 November
Bapak Contoh	9 November"
                        .into(),
                    church: "GKI Contoh".into(),
                    colourway: colourway.into(),
                    ..Slide::default()
                };
                let seasonal = slide(colourway_for_season(style, artosia_core::church_year::Season::Easter).unwrap());
                assert_eq!(marks_drawn(&seasonal, style), 1, "{style:?} {notice:?}");
                assert_eq!(marks_drawn(&slide(""), style), 0, "{style:?} {notice:?}");
                (marked, plain) = (marked + 1, plain + 1);
            }
        }
        assert!(marked > 0 && plain > 0);
    }

    #[test]
    fn every_season_mark_is_inside_the_painters_subset_and_leaves_its_edge_clear() {
        for name in marks::ALL {
            let icon = marks::mark(name).expect(name);
            let tags: Vec<&str> = icon.body.split('<').skip(1).map(|piece| piece.split([' ', '>', '/']).next().unwrap_or("")).filter(|tag| !tag.is_empty()).collect();
            assert!(tags.iter().all(|tag| matches!(*tag, "g" | "path" | "rect" | "circle" | "ellipse")), "{name}: {tags:?}");
            let px = 48usize;
            let ink = rune::text::icon_coverage(icon, px as u32);
            assert!(ink.iter().any(|v| *v > 0), "{name} draws nothing");
            let at = |x: usize, y: usize| ink[y * px + x];
            // One unit of the 24 grid is 2 px at 48: nothing is painted in the outer unit.
            assert!((0..px).all(|k| [0, 1, px - 2, px - 1].iter().all(|e| at(*e, k) == 0 && at(k, *e) == 0)), "{name} reaches the edge");
        }
    }
}

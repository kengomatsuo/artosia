//! The operator window's tokens: a light and a dark kit, the colours with a meaning, and the
//! icons. The window follows the computer's light or dark setting unless Look says otherwise.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use rune::{Color, Icon, TextStyle, oklch};
use rune_kit::{Kit, PaletteFocus, PaletteSeed, Radius};

static DARK: AtomicBool = AtomicBool::new(true);

/// Chooses the kit every later `kit()` call returns. The view calls it once a frame.
pub fn set_dark(dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
}

pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

/// Red means "on the projector now" and nothing else. Deep enough in both themes for white
/// words on it to read at 4.5 to 1.
pub fn live() -> Color {
    live_for(is_dark())
}

fn live_for(dark: bool) -> Color {
    if dark { oklch(0.52, 0.21, 25.0) } else { oklch(0.5, 0.21, 25.0) }
}

/// Text on a `live` fill.
pub fn on_live() -> Color {
    Color::WHITE
}

/// Yellow means a warning or something hidden from the room. A fill; text on it is black.
pub fn warn() -> Color {
    oklch(0.86, 0.16, 92.0)
}

/// A warning written as words on the window itself.
pub fn warn_ink() -> Color {
    if is_dark() { warn() } else { oklch(0.48, 0.11, 75.0) }
}

/// What is chosen, focused or running: ink on the window, as the brand's own mark is (`docs/brand.md`:
/// black or white, "no colour of its own"). Colour is kept for what it says: red is live, yellow is
/// hidden or a warning, and a section, a calendar or a fund has its own.
pub fn accent() -> Color {
    if is_dark() { CHALK } else { INK }
}

/// Text and icons on an `accent` fill.
pub fn on_accent() -> Color {
    if is_dark() { INK } else { Color::WHITE }
}

/// Chalk on the dark window, and the ink of the light one.
const CHALK: Color = Color { r: 0.905, g: 0.905, b: 0.905, a: 1.0 };
const INK: Color = Color { r: 0.0056, g: 0.0056, b: 0.0056, a: 1.0 };

/// The outline, handles and labels drawn over a slide being edited. A slide can be any colour, ink and
/// chalk among them, so what lies over one keeps a colour of its own, as every design tool's does.
pub fn pick() -> Color {
    oklch(0.55, 0.22, 262.0)
}

/// Ink or chalk, whichever reads on `fill`: for a mark or a word on a colour a person chose.
pub fn on(fill: Color) -> Color {
    let against = |ink: Color| {
        let (a, b) = (ink.luminance(), fill.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    };
    if against(INK) >= against(Color::WHITE) { INK } else { Color::WHITE }
}

/// A section colour as text or an icon on the window. The colours are picked for a dark
/// slide: on a dark window they are lifted toward white, on a light one deepened, until they
/// read there.
pub fn ink_of(color: Color) -> Color {
    ink_for(color, is_dark())
}

fn ink_for(color: Color, dark: bool) -> Color {
    if dark {
        let lift = |channel: f32| channel + (1.0 - channel) * 0.45;
        Color { r: lift(color.r), g: lift(color.g), b: lift(color.b), a: color.a }
    } else {
        Color { r: color.r * 0.24, g: color.g * 0.24, b: color.b * 0.24, a: color.a }
    }
}

fn dark_seed() -> PaletteSeed {
    PaletteSeed { bg: oklch(0.185, 0.0, 0.0), fg: CHALK, accent: CHALK }
}

fn light_seed() -> PaletteSeed {
    PaletteSeed { bg: oklch(0.985, 0.0, 0.0), fg: INK, accent: INK }
}

fn kit_of(dark: bool) -> Kit {
    let mut kit = Kit::from_palette_focus(if dark { dark_seed() } else { light_seed() }, PaletteFocus::Ink);
    if !dark {
        // The stock grey is 3.7 to 1 on the grey panels; these read at 4.5 and over.
        kit.c.text_muted = oklch(0.4, 0.0, 0.0);
        kit.c.text_faint = oklch(0.46, 0.0, 0.0);
    }
    // A knob on an ink track is the paper's colour.
    kit.c.knob_on = if dark { INK } else { Color::WHITE };
    // Knobs and buttons are flat: no sheen from top to bottom.
    kit.c.depth_top = Color::WHITE.alpha(0.0);
    // The window's own face in the kit's controls too, and corners a console's keys have.
    let face = |style: TextStyle| style.family(type_::FACE);
    let ty = &mut kit.ty;
    for style in [&mut ty.ui, &mut ty.ui_medium, &mut ty.ui_compact, &mut ty.small, &mut ty.small_medium, &mut ty.body, &mut ty.body_medium, &mut ty.text_small, &mut ty.text_small_medium, &mut ty.text_xsmall, &mut ty.text_xsmall_medium] {
        *style = face(*style);
    }
    // A switch or a box answers a press on the next frame (`ui::motion`).
    kit.motion = rune_kit::Motion { control: rune::Spring::NONE, overlay: rune::Spring::new(0.12, 0.0), disclosure: rune::Spring::NONE };
    kit.radius = Radius { xs: 1.0, sm: 2.0, md: 3.0, lg: 4.0, xl: 6.0 };
    kit
}

/// The kit for the window as it is now, light or dark.
pub fn kit() -> &'static Kit {
    static DARK_KIT: OnceLock<Kit> = OnceLock::new();
    static LIGHT_KIT: OnceLock<Kit> = OnceLock::new();
    if is_dark() { DARK_KIT.get_or_init(|| kit_of(true)) } else { LIGHT_KIT.get_or_init(|| kit_of(false)) }
}

/// The surfaces of the window, from the back of it to the front. Panels differ by tone, so
/// which panel is which reads at a glance in both themes (owner, 2026-11-10: the dark window
/// "doesn't show at all the section hierarchy").
#[derive(Clone, Copy)]
pub struct Surf {
    /// The title bar and the status bar.
    pub chrome: Color,
    /// The plan, and the strips under the two lists.
    pub side: Color,
    /// Behind an editor.
    pub work: Color,
    /// A pane lifted off the window: the two lists.
    pub raised: Color,
    /// The title strip of a panel.
    pub header: Color,
    /// The hairline between panels.
    pub edge: Color,
}

pub fn surf() -> Surf {
    surf_for(is_dark())
}

fn surf_for(dark: bool) -> Surf {
    let grey = |lightness: f32| oklch(lightness, 0.0, 0.0);
    if dark {
        Surf { chrome: grey(0.12), side: grey(0.175), work: grey(0.215), raised: grey(0.255), header: grey(0.215), edge: grey(0.0) }
    } else {
        Surf { chrome: grey(0.88), side: grey(0.935), work: grey(0.965), raised: grey(1.0), header: grey(0.965), edge: grey(0.78) }
    }
}

pub mod space {
    pub const S1: f32 = 4.0;
    pub const S2: f32 = 8.0;
    pub const S3: f32 = 12.0;
    pub const S4: f32 = 16.0;
    pub const S5: f32 = 20.0;
    pub const S6: f32 = 24.0;
}

pub mod size {
    /// How far a scrolling area fades at an edge that hides content.
    pub const FADE: f32 = 28.0;
    /// Height of every list row.
    pub const ROW: f32 = 40.0;
    /// Height of a search result, which has two lines.
    pub const RESULT: f32 = 54.0;
    pub const TOPBAR: f32 = 44.0;
    pub const STATUS: f32 = 34.0;
    /// Width of the rail of pages.
    pub const RAIL: f32 = 100.0;
    /// Width of the plan column, and the one number for it. The column was 256 in `shell.rs`
    /// while the plan's drop-down measured itself against a 272 kept here: its box ran 8 points
    /// past the column and was cut, and its list ended on the column's edge (owner, 2026-11-11:
    /// "don't let it clip right side like it does today").
    pub const PLAN: f32 = 256.0;
    /// The narrowest and widest the plan column is dragged to (GESTURES1): its buttons and the
    /// plan's box keep their measured room at the narrowest.
    pub const PLAN_MIN: f32 = 240.0;
    pub const PLAN_MAX: f32 = 520.0;
    /// The least width Preview and Live each keep, so the empty Preview's tiles and the Show
    /// button below it are never cut (measured on renders, GESTURES1).
    pub const PANE_MIN: f32 = 440.0;
    /// The width of a divider the pointer drags.
    pub const SPLITTER: f32 = 5.0;
}

/// One face for the whole window, a notice board's: Archivo, drawn half condensed, so a song's title and
/// an Indonesian label fit where a wide face was cut. Sizes step by role, and a title is told by its size
/// and weight, never by a box round it.
pub mod type_ {
    use super::TextStyle;
    pub const FACE: rune::Family = rune::Family::Named("Archivo SemiCondensed");
    const fn style(size: f32, weight: f32, line: f32) -> TextStyle {
        TextStyle::new(size, weight).family(FACE).lh(line)
    }
    pub const BODY: TextStyle = style(14.0, 400.0, 18.0);
    pub const BODY_STRONG: TextStyle = style(14.0, 600.0, 18.0);
    pub const SMALL: TextStyle = style(13.0, 400.0, 16.0);
    pub const SMALL_STRONG: TextStyle = style(13.0, 600.0, 16.0);
    pub const TINY: TextStyle = style(12.0, 600.0, 14.0);
    /// A page's or a pane's title: what it holds, read from a step back.
    pub const HEADING: TextStyle = style(21.0, 700.0, 26.0);
    pub const TITLE: TextStyle = style(16.0, 600.0, 20.0);
    pub const SEARCH: TextStyle = style(18.0, 400.0, 24.0);
    /// The place of an item in the service, as on a hymn board.
    pub const BOARD: TextStyle = style(20.0, 700.0, 24.0).features("'tnum' 1");
    pub const CLOCK: TextStyle = style(16.0, 600.0, 20.0).features("'tnum' 1");
    pub const TIMER: TextStyle = style(24.0, 700.0, 28.0).features("'tnum' 1");
}

macro_rules! icon {
    ($name:ident, $id:literal, $body:literal) => {
        pub static $name: Icon = Icon { name: $id, view: 16.0, body: $body };
    };
}

/// An icon of the editing mock's, on its 24 point grid.
macro_rules! icon24 {
    ($name:ident, $id:literal, $body:literal) => {
        pub static $name: Icon = Icon { name: $id, view: 24.0, body: concat!(r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none">"#, $body, "</g>") };
    };
}

/// Line icons on a 16 point grid, drawn for this app.
pub mod icons {
    use super::Icon;
    icon24!(UNDO_STEP, "a-undo-step", r#"<path d="M9 6.5L4.5 11 9 15.5M5 11h9a5 5 0 0 1 0 10h-3"/>"#);
    icon24!(REDO, "a-redo", r#"<path d="M15 6.5L19.5 11 15 15.5M19 11h-9a5 5 0 0 0 0 10h3"/>"#);
    icon24!(BOLD, "a-bold", r#"<path d="M7 4h6a3.5 3.5 0 0 1 0 7H7zM7 11h7a3.5 3.5 0 0 1 0 7H7z"/>"#);
    icon24!(ITALIC, "a-italic", r#"<path d="M10 4h8M6 20h8M15 4L9 20"/>"#);
    icon24!(ALIGN_L, "a-align-l", r#"<path d="M4 6h16M4 10h10M4 14h16M4 18h10"/>"#);
    icon24!(ALIGN_C, "a-align-c", r#"<path d="M4 6h16M7 10h10M4 14h16M7 18h10"/>"#);
    icon24!(ALIGN_R, "a-align-r", r#"<path d="M4 6h16M10 10h10M4 14h16M10 18h10"/>"#);
    icon24!(FIT, "a-fit", r#"<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5M9 12h6"/>"#);
    icon24!(ALERT, "a-alert", r#"<path d="M12 3.5L2.8 19.5h18.4L12 3.5zM12 10v4.5M12 17.2h.01"/>"#);
    icon24!(EXTERNAL, "a-external", r#"<path d="M14 4h6v6M20 4l-9 9M18 14v4.5a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 4 18.5v-11A1.5 1.5 0 0 1 5.5 6H10"/>"#);
    icon24!(SPLIT, "a-split", r#"<rect x="3" y="4" width="10" height="7" rx="1.5"/><rect x="11" y="13" width="10" height="7" rx="1.5"/><path d="M8 11v3a1 1 0 0 0 1 1h2"/>"#);
    icon!(SONG, "a-song", r#"<path d="M6 12.5V3.6L13 2.2V11" stroke="currentColor" stroke-linejoin="round"/><circle cx="4.3" cy="12.5" r="1.7" stroke="currentColor"/><circle cx="11.3" cy="11" r="1.7" stroke="currentColor"/>"#);
    icon!(BOOK, "a-book", r#"<path d="M8 4.5V13.5M8 4.5C7 3.5 5.2 3 2.5 3V12C5.2 12 7 12.5 8 13.5M8 4.5C9 3.5 10.8 3 13.5 3V12C10.8 12 9 12.5 8 13.5" stroke="currentColor" stroke-linejoin="round"/>"#);
    icon!(
        ANNOUNCE,
        "a-announce",
        r#"<path d="M2.5 6.5V9.5H4.5L9.5 12.5V3.5L4.5 6.5H2.5Z" stroke="currentColor" stroke-linejoin="round"/><path d="M11.8 6C12.6 6.5 13 7.2 13 8C13 8.8 12.6 9.5 11.8 10" stroke="currentColor" stroke-linecap="round"/>"#
    );
    icon!(FOLDER, "a-folder", r#"<path d="M2 4.6C2 4 2.5 3.5 3.1 3.5H6.2L7.6 5H12.9C13.5 5 14 5.5 14 6.1V11.4C14 12 13.5 12.5 12.9 12.5H3.1C2.5 12.5 2 12 2 11.4V4.6Z" stroke="currentColor" stroke-linejoin="round"/>"#);
    icon!(PLUS, "a-plus", r#"<path d="M8 3V13M3 8H13" stroke="currentColor" stroke-linecap="round"/>"#);
    icon!(CLOSE, "a-close", r#"<path d="M4 4L12 12M12 4L4 12" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.6"/>"#);
    icon!(ARROW_LEFT, "a-arrow-left", r#"<path d="M13.5 8H2.5M7 3.5L2.5 8L7 12.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    icon!(ARROW_RIGHT, "a-arrow-right", r#"<path d="M2.5 8H13.5M9 3.5L13.5 8L9 12.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    icon!(ARROW_UP, "a-arrow-up", r#"<path d="M8 13V3M4 7L8 3L12 7" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    icon!(ARROW_DOWN, "a-arrow-down", r#"<path d="M8 3V13M4 9L8 13L12 9" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    icon!(SCREEN, "a-screen", r#"<rect x="1.5" y="2.5" width="13" height="9" rx="1" stroke="currentColor"/><path d="M5.5 14H10.5M8 11.5V14" stroke="currentColor" stroke-linecap="round"/>"#);
    icon!(PENCIL, "a-pencil", r#"<path d="M2.5 13.5L3.2 10.5L10.5 3.2L12.8 5.5L5.5 12.8L2.5 13.5Z" stroke="currentColor" stroke-linejoin="round"/><path d="M9.2 4.5L11.5 6.8" stroke="currentColor"/>"#);
    icon!(TRASH, "a-trash", r#"<path d="M2.5 4.5H13.5M6 4.5V2.5H10V4.5M4 4.5L4.6 13.5H11.4L12 4.5M6.7 7V11M9.3 7V11" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    icon!(DOTS, "a-dots", r#"<circle cx="3.5" cy="8" r="1.1" fill="currentColor"/><circle cx="8" cy="8" r="1.1" fill="currentColor"/><circle cx="12.5" cy="8" r="1.1" fill="currentColor"/>"#);
    icon!(
        IMAGE,
        "a-image",
        r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1.5" stroke="currentColor"/><circle cx="5.5" cy="6.5" r="1.2" stroke="currentColor"/><path d="M2 12L6 8L9 11L11 9L14 12" stroke="currentColor" stroke-linejoin="round"/>"#
    );
    icon!(PHONE, "a-phone", r#"<rect x="4.5" y="1.5" width="7" height="13" rx="1.5" stroke="currentColor"/><path d="M7.4 12.3H8.6" stroke="currentColor" stroke-linecap="round"/>"#);
    icon!(EXPORT, "a-export", r#"<path d="M8 10.5V2.5M4.5 5.5L8 2L11.5 5.5M2.5 13.5H13.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    icon!(IMPORT, "a-import", r#"<path d="M8 2.5V10.5M4.5 7.5L8 11L11.5 7.5M2.5 13.5H13.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    icon!(
        PASTE,
        "a-paste",
        r#"<path d="M5.5 3.5H3.5V14H12.5V3.5H10.5" stroke="currentColor" stroke-linejoin="round"/><rect x="5.5" y="2" width="5" height="3" rx="0.8" stroke="currentColor"/><path d="M6 8.5H10M6 11H9" stroke="currentColor" stroke-linecap="round"/>"#
    );
    icon!(LOOK, "a-look", r#"<circle cx="8" cy="8" r="6" stroke="currentColor"/><path d="M8 2V14C4.7 14 2 11.3 2 8C2 4.7 4.7 2 8 2Z" fill="currentColor"/>"#);
    icon!(KEYBOARD, "a-keyboard", r#"<rect x="1.5" y="4" width="13" height="8.5" rx="1.5" stroke="currentColor"/><path d="M4 6.8H4.6M7 6.8H7.6M10 6.8H10.6M4.5 10H11.5" stroke="currentColor" stroke-linecap="round"/>"#);
    icon!(PLAY, "a-play", r#"<path d="M4.5 3L12.5 8L4.5 13V3Z" stroke="currentColor" stroke-linejoin="round"/>"#);
    icon!(
        HIDE,
        "a-hide",
        r#"<path d="M1.8 8C3.2 5.3 5.4 4 8 4C10.6 4 12.8 5.3 14.2 8C12.8 10.7 10.6 12 8 12C5.4 12 3.2 10.7 1.8 8Z" stroke="currentColor" stroke-linejoin="round"/><path d="M3 13L13 3" stroke="currentColor" stroke-linecap="round"/>"#
    );
    icon!(TIMER, "a-timer", r#"<circle cx="8" cy="9" r="5" stroke="currentColor"/><path d="M8 6.2V9L9.8 10.2M6.5 1.8H9.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    icon!(UNDO, "a-undo", r#"<path d="M5.5 3.5L2.5 6.5L5.5 9.5M2.5 6.5H9.5C11.7 6.5 13.5 8.1 13.5 10.2C13.5 12.2 11.7 13.5 9.5 13.5H7" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    icon!(GLOBE, "a-globe", r#"<circle cx="8" cy="8" r="6" stroke="currentColor"/><path d="M2 8H14M8 2C6 4 6 12 8 14M8 2C10 4 10 12 8 14" stroke="currentColor"/>"#);
    icon!(
        COPY,
        "a-copy",
        r#"<rect x="5.5" y="5.5" width="8" height="8" rx="1.2" stroke="currentColor"/><path d="M10.5 5.5V3.5C10.5 2.9 10.1 2.5 9.5 2.5H3.5C2.9 2.5 2.5 2.9 2.5 3.5V9.5C2.5 10.1 2.9 10.5 3.5 10.5H5.5" stroke="currentColor"/>"#
    );
    icon!(LOOP, "a-loop", r#"<path d="M3 7C3 5.3 4.3 4 6 4H12.5M10.5 2L12.5 4L10.5 6M13 9C13 10.7 11.7 12 10 12H3.5M5.5 10L3.5 12L5.5 14" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    // Artosia's mark, an A cut out of a round loaf (docs/brand.md, assets/brand/artosia-mark-mono.svg).
    icon!(LOGO, "a-logo", r#"<path d="M1.723 14.48L3.346 14.48L5.059 10.24L9.147 10.24L8.5 8.64L5.705 8.64L8 2.96L12.654 14.48L14.277 14.48A8 8 0 1 0 1.723 14.48Z" fill="currentColor"/>"#);
    icon!(
        MIC,
        "a-mic",
        r#"<rect x="6" y="1.8" width="4" height="7.4" rx="2" stroke="currentColor"/><path d="M3.5 7.5C3.5 10 5.5 11.8 8 11.8C10.5 11.8 12.5 10 12.5 7.5M8 11.8V14.2M5.8 14.2H10.2" stroke="currentColor" stroke-linecap="round"/>"#
    );
    icon!(
        GRIP,
        "a-grip",
        r#"<circle cx="6" cy="4" r="1.1" fill="currentColor"/><circle cx="10" cy="4" r="1.1" fill="currentColor"/><circle cx="6" cy="8" r="1.1" fill="currentColor"/><circle cx="10" cy="8" r="1.1" fill="currentColor"/><circle cx="6" cy="12" r="1.1" fill="currentColor"/><circle cx="10" cy="12" r="1.1" fill="currentColor"/>"#
    );
    icon!(SPACE_BAR, "a-space-bar", r#"<path d="M2.5 6.5V10H13.5V6.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    icon!(SEND, "a-send", r#"<path d="M2.5 8H10.5M7.5 4.5L11 8L7.5 11.5M13.5 3V13" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    icon!(ON_AIR, "a-on-air", r#"<circle cx="8" cy="8" r="5.5" stroke="currentColor"/><circle cx="8" cy="8" r="2.6" fill="currentColor"/>"#);
    icon!(OFF_AIR, "a-off-air", r#"<circle cx="8" cy="8" r="5.5" stroke="currentColor"/>"#);
    icon!(NO_TEXT, "a-no-text", r#"<path d="M4 4.5H12M8 4.5V12" stroke="currentColor" stroke-linecap="round"/><path d="M2.5 13.5L13.5 2.5" stroke="currentColor" stroke-linecap="round"/>"#);
    icon!(BLACK_SCREEN, "a-black-screen", r#"<rect x="2" y="3.5" width="12" height="8" rx="1.5" fill="currentColor"/><path d="M6 13.5H10" stroke="currentColor" stroke-linecap="round"/>"#);
    icon!(BADGE, "a-badge", r#"<circle cx="8" cy="7" r="4.5" stroke="currentColor"/><path d="M6 10.8L5 14L8 12.6L11 14L10 10.8" stroke="currentColor" stroke-linejoin="round"/>"#);
    icon!(
        PALETTE,
        "a-palette",
        r#"<path d="M8 2.5C4.8 2.5 2.5 4.9 2.5 7.8C2.5 10.9 5 13.5 8 13.5C9 13.5 9.4 12.9 9.4 12.2C9.4 11.2 10 10.6 11 10.6H12C13 10.6 13.5 9.9 13.5 8.5C13.5 5 11 2.5 8 2.5Z" stroke="currentColor" stroke-linejoin="round"/><circle cx="5.4" cy="7.4" r="0.9" fill="currentColor"/><circle cx="7.6" cy="5.2" r="0.9" fill="currentColor"/><circle cx="10.4" cy="6.2" r="0.9" fill="currentColor"/>"#
    );
    icon!(
        SLIDERS,
        "a-sliders",
        r#"<path d="M2.5 4.5H13.5M2.5 8H13.5M2.5 11.5H13.5" stroke="currentColor" stroke-linecap="round"/><circle cx="6" cy="4.5" r="1.6" fill="currentColor"/><circle cx="10.5" cy="8" r="1.6" fill="currentColor"/><circle cx="5" cy="11.5" r="1.6" fill="currentColor"/>"#
    );
    icon!(HISTORY, "a-history", r#"<circle cx="8" cy="8" r="5.5" stroke="currentColor"/><path d="M8 5V8L10 9.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    icon!(
        EAR,
        "a-ear",
        r#"<path d="M3.8 7.2C3.8 4.3 5.8 2.4 8.3 2.4C10.9 2.4 12.4 4.3 12.4 6.6C12.4 8.4 11.5 9.3 10.6 10.2C9.9 10.9 9.6 11.4 9.6 12C9.6 13 8.8 13.7 7.8 13.7C6.9 13.7 6.3 13.2 6.1 12.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/><path d="M6.6 7.2C6.6 6 7.4 5.2 8.4 5.2C9.4 5.2 10 6 10 6.9C10 7.8 9.3 8.1 8.9 8.7" stroke="currentColor" stroke-linecap="round"/>"#
    );
    icon!(ITEM_BEFORE, "a-item-before", r#"<path d="M4 3.5H12" stroke="currentColor" stroke-linecap="round"/><path d="M8 6.5L11.5 12H4.5Z" stroke="currentColor" stroke-linejoin="round"/>"#);
    icon!(ITEM_AFTER, "a-item-after", r#"<path d="M4 12.5H12" stroke="currentColor" stroke-linecap="round"/><path d="M8 9.5L4.5 4H11.5Z" stroke="currentColor" stroke-linejoin="round"/>"#);
    icon!(CHECK, "a-check", r#"<path d="M3 8.5L6.5 12L13 4.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    icon!(MINUS, "a-minus", r#"<path d="M3 8H13" stroke="currentColor" stroke-linecap="round"/>"#);
    icon!(CAMERA, "a-camera", r#"<rect x="1.5" y="4.5" width="9" height="7" rx="1.5" stroke="currentColor"/><path d="M10.5 7.2L14.5 5V11L10.5 8.8" stroke="currentColor" stroke-linejoin="round"/>"#);
    icon!(
        SPEAKER,
        "a-speaker",
        r#"<path d="M2.5 6.2V9.8H5L8.5 12.5V3.5L5 6.2H2.5Z" stroke="currentColor" stroke-linejoin="round"/><path d="M10.8 5.8C11.5 6.4 11.8 7.1 11.8 8C11.8 8.9 11.5 9.6 10.8 10.2M12.6 4C13.8 5 14.4 6.4 14.4 8C14.4 9.6 13.8 11 12.6 12" stroke="currentColor" stroke-linecap="round"/>"#
    );
    icon!(
        LAYERS,
        "a-layers",
        r#"<path d="M8 2L14 5.4L8 8.8L2 5.4L8 2Z" stroke="currentColor" stroke-linejoin="round"/><path d="M2 8.2L8 11.6L14 8.2M2 10.8L8 14.2L14 10.8" stroke="currentColor" stroke-linejoin="round" stroke-linecap="round"/>"#
    );
    icon!(STOP, "a-stop", r#"<rect x="4" y="4" width="8" height="8" rx="1.2" stroke="currentColor"/>"#);
    icon!(
        STREAM,
        "a-stream",
        r#"<circle cx="8" cy="8" r="1.6" fill="currentColor"/><path d="M4.6 4.6C2.7 6.5 2.7 9.5 4.6 11.4M11.4 4.6C13.3 6.5 13.3 9.5 11.4 11.4M2.4 2.6C-0.4 5.6 -0.4 10.4 2.4 13.4M13.6 2.6C16.4 5.6 16.4 10.4 13.6 13.4" stroke="currentColor" stroke-linecap="round"/>"#
    );
    icon!(
        PLAN,
        "a-plan",
        r#"<path d="M5.5 4H13.5M5.5 8H13.5M5.5 12H13.5" stroke="currentColor" stroke-linecap="round"/><circle cx="2.8" cy="4" r="0.9" fill="currentColor"/><circle cx="2.8" cy="8" r="0.9" fill="currentColor"/><circle cx="2.8" cy="12" r="0.9" fill="currentColor"/>"#
    );
    icon!(CALENDAR, "a-calendar", r#"<rect x="2" y="3" width="12" height="10.5" rx="1.5" stroke="currentColor"/><path d="M2 6.5H14M5.5 1.5V4M10.5 1.5V4" stroke="currentColor" stroke-linecap="round"/>"#);
    icon!(PERSON, "a-person", r#"<circle cx="8" cy="5.5" r="2.7" stroke="currentColor"/><path d="M2.8 13.5C3.3 10.8 5.3 9.6 8 9.6C10.7 9.6 12.7 10.8 13.2 13.5" stroke="currentColor" stroke-linecap="round"/>"#);
    icon!(COIN, "a-coin", r#"<circle cx="8" cy="8" r="5.8" stroke="currentColor"/><circle cx="8" cy="8" r="2.6" stroke="currentColor"/>"#);
    icon!(DROPPER, "a-dropper", r#"<path d="M9.5 3.2L12.8 6.5M11 2L14 5L12.6 6.4L9.6 3.4L11 2ZM9.4 4.6L3.4 10.6L2.6 13.4L5.4 12.6L11.4 6.6" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#);
    icon!(HEADING, "a-heading", r#"<path d="M2.5 8H13.5" stroke="currentColor" stroke-linecap="round"/>"#);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (a.luminance(), b.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// The house rule is 4.5 to 1 for text. A section's words and the Live pill missed it on
    /// the first dark window (3.0 to 3.7), found by measuring on 2026-11-10.
    #[test]
    fn section_chips_and_the_live_pill_read_in_both_themes() {
        for dark in [true, false] {
            let kit = kit_of(dark);
            let sf = surf_for(dark);
            assert!(contrast(Color::WHITE, live_for(dark)) >= 4.5, "white on live, dark {dark}");
            // Words, and the grey words under them, on every surface of the window.
            for (name, surface) in [("chrome", sf.chrome), ("side", sf.side), ("work", sf.work), ("raised", sf.raised), ("header", sf.header)] {
                for (ink, what) in [(kit.c.text_base, "text"), (kit.c.text_muted, "muted text")] {
                    let found = contrast(ink, surface);
                    assert!(found >= 4.5, "{what} on {name}, dark {dark}: {found:.2}");
                }
            }
            for surface in [kit.c.bg_base, kit.c.page, kit.c.layer_02, sf.side, sf.raised] {
                for group in 0..6 {
                    let found = contrast(ink_for(artosia_slides::stage::group_color(group), dark), surface);
                    assert!(found >= 4.5, "group {group} as text, dark {dark}: {found:.2}");
                }
            }
            // A plate in a colour the program gives out carries ink or white, whichever reads.
            for group in 0..6 {
                let color = artosia_slides::stage::group_color(group);
                assert!(contrast(on(color), color) >= 4.5, "on group {group}");
                let color = artosia_slides::look::rgb(crate::calendar::next_colour(group));
                assert!(contrast(on(color), color) >= 4.5, "on calendar colour {group}");
            }
        }
    }
}

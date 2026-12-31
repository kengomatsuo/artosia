//! The window's own small parts. Buttons here take keyboard focus only where asked: after a
//! click on Black, Space must still mean "next slide", not "press Black again". Dialogs and
//! the editors ask for it, so Tab reaches every button in them.

use crate::strings as t;
use rune::{Color, Cursor, El, Icon, Span, TextStyle, Tx, el, icon, rich, row, text};
use rune_kit::Kit;

use std::rc::Rc;

use crate::state::{App, Carried, Sorted};
use crate::theme::{self, icons, type_};

/// Enter presses the button that has focus, as Space does. Rune follows AppKit, where Return
/// belongs to the default button and only Space presses the focused one; this program runs
/// on Windows, where a focused button takes both (Microsoft, Keyboard accessibility: "For
/// controls that can be invoked, implement keyboard event handlers for the Spacebar and Enter
/// keys"; WAI-ARIA button pattern: "Enter: Activates the button"). A keys-only tester took
/// every dialog button for broken (2026-11-11). Hung on each element that asks for focus.
pub fn enter_key(s: &mut App, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    // The tour and the first run own Enter: it means the next card, or the page's primary button, even while another button holds the focus.
    s.tour.is_none() && s.onboard.is_none() && press_on_enter(ev, tx)
}

/// A bar of how far something is, `share` in 0..=1, or sliding while that is not known, with
/// `label` written over it. The kit's own keeps the place where the slide stopped when a
/// share arrives, so each kind is an element of its own, and its grey fades into a light window.
pub fn progress(k: &Kit, share: Option<f32>, label: Option<&str>) -> El {
    let mut inked = k.clone();
    inked.c.border_active = k.c.text_base;
    let bar = rune_kit::Progress::new(share);
    let bar = if let Some(label) = label { bar.label(label) } else { bar };
    bar.build(&inked).key(if share.is_some() { "filled" } else { "sliding" })
}

/// The same for a window with a state of its own.
pub fn press_on_enter(ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if ev.key != rune::Key::Enter || ev.mods != rune::Mods::default() {
        return false;
    }
    if !tx.key_repeat() {
        tx.send_key(rune::KeyEvent { key: rune::Key::Text(" ".into()), mods: rune::Mods::default() });
    }
    true
}

/// Enter starts a new line in a box of several lines. Rune at the pinned rev treats such a
/// box as a chat composer: Return submits and only Shift Return breaks the line
/// (`edit/input.rs`, `Block::Paragraph => out.submit = true`), so Enter did nothing at all in
/// the lyrics (found pressing real keys, 2026-11-11). Every `TextArea` calls this first in its
/// `on_key` and passes the key on as Shift Return, which the field turns into the line break.
pub fn enter_breaks_line(ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if ev.key != rune::Key::Enter || ev.mods != rune::Mods::default() {
        return false;
    }
    tx.send_key(rune::KeyEvent { key: rune::Key::Enter, mods: rune::Mods { shift: true, ..rune::Mods::default() } });
    true
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain,
    Primary,
    Ghost,
    /// A switch drawn as a button: filled with the warning colour while on.
    Toggle(bool),
    /// Filled with the accent: running now.
    Active,
}

pub struct Btn {
    label: String,
    icon: Option<&'static Icon>,
    kind: Kind,
    hint: Option<String>,
    /// An arrow key drawn as a key cap before the label, for a button an arrow key presses.
    key_icon: Option<&'static Icon>,
    height: f32,
    grow: bool,
    disabled: bool,
    help: Option<String>,
    icon_only: bool,
    focus: bool,
    /// The command this button fires, declared for the guide (`crate::guide::anchors`).
    anchor: Option<(crate::palette::Command, crate::guide::Place)>,
}

/// Text for a box that wraps. Every wrapping text of the window starts here, so a Korean word
/// is never cut in two (`artosia_core::text::keep_words`).
pub fn wrapped(words: impl Into<String>) -> El {
    text(artosia_core::text::keep_words(&words.into()).into_owned())
}

pub fn btn(label: impl Into<String>) -> Btn {
    Btn { label: label.into(), icon: None, kind: Kind::Plain, hint: None, key_icon: None, height: 32.0, grow: false, disabled: false, help: None, icon_only: false, focus: false, anchor: None }
}

impl Btn {
    /// Declares the command this button fires and where it sits, so a lesson whose step is that
    /// command can ring it. The button then carries the guide's key; a later `.key()` replaces it.
    pub fn anchor(mut self, command: crate::palette::Command, place: crate::guide::Place) -> Self {
        self.anchor = Some((command, place));
        self
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }
    pub fn ghost(mut self) -> Self {
        self.kind = Kind::Ghost;
        self
    }
    pub fn toggle(mut self, on: bool) -> Self {
        self.kind = Kind::Toggle(on);
        self
    }
    /// Fills the button with the accent while what it stands for is running, as a stream is.
    /// Red stays for what is on the projector.
    pub fn active(mut self, on: bool) -> Self {
        if on {
            self.kind = Kind::Active;
        }
        self
    }
    /// A key cap after the label, such as "F1".
    pub fn hint(mut self, keys: impl Into<String>) -> Self {
        self.hint = Some(keys.into());
        self
    }
    pub fn tall(mut self) -> Self {
        self.height = 44.0;
        self
    }
    pub fn small(mut self) -> Self {
        self.height = 26.0;
        self
    }
    pub fn grow(mut self) -> Self {
        self.grow = true;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn help(mut self, text: impl Into<String>) -> Self {
        self.help = Some(text.into());
        self
    }
    /// Lets Tab reach the button, for dialogs and editors where Space is not "next slide".
    pub fn focusable(mut self) -> Self {
        self.focus = true;
        self
    }
    /// Shows only the icon; the label still names the button for a screen reader and a tooltip.
    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }

    pub fn build(self, k: &Kit, press: impl Fn(&mut App, &mut Tx) + 'static) -> El {
        self.build_for(k, enter_key, press)
    }

    /// The same button in a window with another state, whose Enter key is `enter`.
    pub fn build_for<S: 'static>(self, k: &Kit, enter: fn(&mut S, &rune::KeyEvent, &mut Tx) -> bool, press: impl Fn(&mut S, &mut Tx) + 'static) -> El {
        let c = &k.c;
        let (fill, ink) = match self.kind {
            Kind::Plain => (c.layer_03, c.text_base),
            Kind::Primary => (c.text_base, c.page),
            Kind::Ghost => (Color::TRANSPARENT, c.text_base),
            Kind::Toggle(true) => (theme::warn(), Color::BLACK),
            Kind::Toggle(false) => (c.layer_03, c.text_base),
            Kind::Active => (theme::accent(), theme::on_accent()),
        };
        let dark_fill = matches!(self.kind, Kind::Primary | Kind::Toggle(true) | Kind::Active);
        let (hover, pressed) = if dark_fill { (Color::BLACK.alpha(0.08), Color::BLACK.alpha(0.16)) } else { (c.hover, c.pressed) };
        let font = if self.height >= 44.0 { type_::TITLE } else { type_::BODY_STRONG };
        let pad = if self.icon_only {
            0.0
        } else if self.height <= 26.0 {
            8.0
        } else {
            12.0
        };
        let mut e = row().role("button").label(self.label.clone()).h(self.height).px(pad).gap(6.0).center().radius(k.radius.md).fill(fill);
        // An icon alone is a square.
        if self.icon_only {
            e = e.w(self.height);
        }
        if let Some(i) = self.icon {
            e = e.child(icon(i, 16.0).color(ink).a11y_hidden());
        }
        if let Some(i) = self.key_icon {
            e = e.child(el().size(20.0, 18.0).center().radius(4.0).fill(ink.alpha(0.14)).child(icon(i, 12.0).color(ink)).a11y_hidden());
        }
        if !self.icon_only {
            e = e.child(text(self.label.clone()).font(font).color(ink).truncate().a11y_hidden());
        }
        let plain_key = self.hint.as_deref().is_some_and(|hint| !["Ctrl", "Shift", "Alt"].iter().any(|key| hint.split(' ').any(|token| token == *key)));
        if let Some(hint) = &self.hint {
            // A key cap on a filled button is inked for that fill, whatever the window's theme.
            let caps = |on: Option<Color>| match on {
                Some(ink) => keycap_on(hint, ink),
                None => keycap(k, hint, false),
            };
            if plain_key {
                e = e.child(caps(dark_fill.then_some(ink)));
            } else if in_reach(hint) {
                // Laid over the button, so nothing in the window moves as Ctrl goes down: over all of a
                // button with a word, and back from the right edge of an icon alone, which stands at
                // the end of its line.
                let over = if self.icon_only { el().pin(None, Some(2.0), Some(0.0), Some(2.0)).radius(k.radius.sm) } else { el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().radius(k.radius.md) };
                e = e.child(over.fill(theme::accent()).child(caps(Some(theme::on_accent()))));
            }
        }
        if self.grow {
            // A grown button shares its row; a label too long for its share is cut, never pushed past the edge.
            e = e.grow(1.0).min_w(0.0);
        }
        let tip = self.help.or(self.icon_only.then(|| self.label.clone()));
        // A chord at rest is told by the tip, so the pointer teaches it too.
        let tip = match &self.hint {
            Some(hint) if !plain_key => Some(format!("{} ({})", tip.unwrap_or_else(|| self.label.clone()), keys_in_words(hint))),
            _ => tip,
        };
        if let Some(tip) = tip {
            e = e.help(tip);
        }
        if let Some((command, place)) = self.anchor {
            e = e.key(crate::guide::anchors::mark(command, place, !self.disabled, 1));
        }
        if self.disabled {
            return e.layer_opacity(0.45).disabled(true);
        }
        if self.focus {
            e = e.focusable(true).on_key(enter);
        }
        e.hover(hover).press(pressed).cursor(Cursor::Pointer).on_press_tx(move |s: &mut S, tx: &mut Tx| {
            press(s, tx);
        })
    }
}

/// The modifiers held now, bit by bit. The view says them once a frame, as it says the theme.
static HELD: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn hold_keys(ctrl: bool, shift: bool) {
    HELD.store(u8::from(ctrl) | u8::from(shift) << 1, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the keys of `spec` can be pressed as they are printed: a plain key always, a chord once its
/// Ctrl or Shift is down, so holding Ctrl prints what Ctrl does, as Office prints its key tips.
pub fn in_reach(spec: &str) -> bool {
    let held = HELD.load(std::sync::atomic::Ordering::Relaxed);
    let has = |key: &str| spec.split(' ').any(|token| token == key);
    let (ctrl, shift) = (held & 1 != 0, held & 2 != 0);
    !has("Alt") && (ctrl || !has("Ctrl")) && (shift || !has("Shift") || has("Ctrl"))
}

/// Key caps for a chord, drawn while it is in reach and leaving no gap while it is not.
pub fn chord(k: &Kit, spec: &str) -> Option<El> {
    in_reach(spec).then(|| keycaps(k, spec, None))
}

/// Keys in words, for a tooltip: "Ctrl E".
fn keys_in_words(spec: &str) -> String {
    let mac = cfg!(target_os = "macos");
    let with_tab = spec.split(' ').any(|token| token == "Tab");
    spec.split(' ').map(|token| printed_key(token, with_tab, mac)).collect::<Vec<_>>().join(" ")
}

/// Keys as a keyboard prints them: an arrow key is its arrow, the space bar is a bar, and
/// every other key is its name (owner, 2026-11-11: "show the exact thing showing on the
/// keyboard"). `spec` is the same in every language: "Ctrl Up Down", "Shift Tab", "Space".
/// A word in lower case ("to") is set as plain text between the keys.
pub fn keycaps(k: &Kit, spec: &str, on: Option<Color>) -> El {
    let (fill, ink) = match on {
        Some(ink) => (ink.alpha(0.14), ink.alpha(0.85)),
        None => (k.c.layer_03, k.c.text_muted),
    };
    let spec = &on_this_keyboard(spec, cfg!(target_os = "macos"));
    let with_tab = spec.split([' ', ',']).any(|token| token == "Tab");
    let mut out = row().gap(3.0).center_y().a11y_hidden();
    for token in spec.split([' ', ',']).filter(|token| !token.is_empty()) {
        let cap = || el().h(18.0).min_w(18.0).px(4.0).center().radius(4.0).fill(fill);
        let arrow = |glyph: &'static Icon| cap().child(icon(glyph, 12.0).color(ink));
        out = out.child(match token {
            "Up" => arrow(&icons::ARROW_UP),
            "Down" => arrow(&icons::ARROW_DOWN),
            "Left" => arrow(&icons::ARROW_LEFT),
            "Right" => arrow(&icons::ARROW_RIGHT),
            "Space" => cap().w(34.0).child(icon(&icons::SPACE_BAR, 14.0).color(ink)),
            // The two little words between key caps are words of the language.
            "to" => text(t::KEYS_TO()).font(type_::TINY).color(ink),
            "or" => text(t::KEYS_OR()).font(type_::TINY).color(ink),
            word if word.chars().all(|c| c.is_lowercase()) && word.len() > 1 => text(word.to_string()).font(type_::TINY).color(ink),
            name => cap().child(text(printed_key(name, with_tab, cfg!(target_os = "macos")).to_string()).font(type_::TINY).color(ink)),
        });
    }
    out
}

/// The keys of a spec as this keyboard needs them pressed. The top row of a Mac's keyboard
/// does other things by default, and a function key needs Fn held with it
/// (support.apple.com/en-us/102439, read 2026-11-13), so there F4 is drawn as Fn and F4.
pub fn on_this_keyboard(spec: &str, mac: bool) -> String {
    if !mac {
        return spec.to_string();
    }
    let function_key = |token: &str| token.strip_prefix('F').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    spec.split(' ').map(|token| if function_key(token) { format!("Fn {token}") } else { token.to_string() }).collect::<Vec<_>>().join(" ")
}

/// A key's name as this computer's keyboard prints it. The table names keys as a Windows
/// keyboard does, and a Mac's differ. Its shortcut key is Command (⌘): Rune reports that key
/// as the primary modifier wherever a shortcut here says Ctrl. With Tab it is Control (⌃),
/// because Command and Tab switches programs in macOS and never reaches Artosia. The rest are
/// the marks of Apple's own list of keys (support.apple.com/en-us/102650, read 2026-11-13):
/// Option ⌥, Shift ⇧, Return ⏎ and Delete ⌫, which is a Windows keyboard's Backspace. That
/// keyboard's Delete is Fn and Delete on a Mac, where a laptop has no key of its own for it.
pub fn printed_key(name: &str, with_tab: bool, mac: bool) -> &str {
    if !mac {
        return name;
    }
    match name {
        "Ctrl" if with_tab => "⌃",
        "Ctrl" => "⌘",
        "Alt" => "⌥",
        "Shift" => "⇧",
        "Enter" => "⏎",
        "Backspace" => "⌫",
        "Delete" => "Fn ⌫",
        other => other,
    }
}

/// The key of one of the Live pane's four switches as this computer has it. They are F keys,
/// and the top row of a Mac's keyboard does other things unless Fn is held
/// (support.apple.com/en-us/102439). Presentation programs give a Mac Command keys for the
/// same switches: Proclaim has Blank on Command B, Logo on Command L and No Text on Command T
/// where its Windows keys are F10, F11 and F8, and FreeShow switches the output with Command
/// O (each program's own shortcut page, read 2026-11-13). A Mac's tile prints that key, and
/// the F key works there as well.
pub fn switch_key(function_key: &str, mac: bool) -> &str {
    if !mac {
        return function_key;
    }
    match function_key {
        "F1" => "Ctrl T",
        "F2" => "Ctrl B",
        "F3" => "Ctrl L",
        "F6" => "Ctrl O",
        other => other,
    }
}

/// A short line that names a held key ("Ctrl held"), in this keyboard's own marks.
pub fn held_key_words(line: &str) -> String {
    if cfg!(target_os = "macos") { line.replace("Ctrl", "⌘").replace("Shift", "⇧") } else { line.to_string() }
}

/// One key or chord in a small box.
pub fn keycap(k: &Kit, keys: &str, on_light: bool) -> El {
    keycaps(k, keys, on_light.then_some(Color::BLACK))
}

/// A key cap on a filled button, inked like the button's label.
fn keycap_on(keys: &str, ink: Color) -> El {
    keycaps(theme::kit(), keys, Some(ink))
}

/// How a tile is filled.
#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Plain,
    /// The one preferred action of its strip.
    Primary,
    /// A state that is on, in the colour that state has: yellow hides, red is live.
    On(Color, Color),
}

/// A button of the strips under the lists: an icon over one word, its key in a corner. Tiles
/// of one set are the same size, which comes from the strip and never from the word, so a
/// longer language changes nothing; the preferred one differs by fill, never by size (Apple's
/// guidelines on buttons: "Use style, not size, to visually distinguish the preferred choice").
pub struct Tile {
    label: String,
    icon: Option<&'static Icon>,
    /// The icon is an arrow key itself and is drawn as a key.
    key_face: bool,
    keys: Option<&'static str>,
    tone: Tone,
    height: f32,
    disabled: bool,
    help: Option<String>,
    /// How many of a plain tile's widths it takes of its row.
    share: f32,
    /// A plain tile of its row is too thin for a key in the corner: the key stands beside the icon.
    thin: bool,
}

pub fn tile(label: impl Into<String>) -> Tile {
    Tile { label: label.into(), icon: None, key_face: false, keys: None, tone: Tone::Plain, height: 64.0, disabled: false, help: None, share: 1.0, thin: false }
}

impl Tile {
    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    /// An arrow key as the tile's icon, drawn as the key it is.
    pub fn arrow_key(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self.key_face = true;
        self
    }
    pub fn keys(mut self, keys: &'static str) -> Self {
        self.keys = Some(keys);
        self
    }
    pub fn primary(mut self) -> Self {
        self.tone = Tone::Primary;
        self
    }
    /// Filled while the state it names is on.
    pub fn on(mut self, on: bool, fill: Color, ink: Color) -> Self {
        if on {
            self.tone = Tone::On(fill, ink);
        }
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }
    /// Says how wide a plain tile of the row is, in points.
    pub fn fits(mut self, width: f32) -> Self {
        self.thin = width < 60.0;
        self
    }
    pub fn share(mut self, share: f32) -> Self {
        self.share = share;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn help(mut self, text: impl Into<String>) -> Self {
        self.help = Some(text.into());
        self
    }

    pub fn build(self, k: &Kit, press: impl Fn(&mut App, &mut Tx) + 'static) -> El {
        let c = &k.c;
        let (fill, ink) = match self.tone {
            Tone::Plain => (c.layer_03, c.text_base),
            Tone::Primary => (c.text_base, c.page),
            Tone::On(fill, ink) => (fill, ink),
        };
        let filled = self.tone != Tone::Plain;
        let (hover, pressed) = if filled { (Color::BLACK.alpha(0.08), Color::BLACK.alpha(0.16)) } else { (c.hover, c.pressed) };
        let name = self.help.clone().unwrap_or_else(|| self.label.clone());
        let mut e = rune::col().role("button").label(name).h(self.height).grow(self.share).min_w(0.0).px(3.0).gap(4.0).center().radius(k.radius.md).fill(fill);
        let mut caps = self.keys.filter(|keys| in_reach(keys)).map(|keys| keycaps(k, keys, filled.then_some(ink)));
        if let Some(glyph) = self.icon {
            let face =
                if self.key_face { el().size(28.0, 24.0).center().radius(5.0).fill(ink.alpha(0.14)).child(icon(glyph, 16.0).color(ink)).a11y_hidden() } else { icon(glyph, if self.thin { 16.0 } else { 20.0 }).color(ink).a11y_hidden() };
            let beside = if self.thin { caps.take() } else { None };
            e = e.child(row().h(if self.key_face { 24.0 } else { 20.0 }).gap(3.0).center().child(face).children(beside));
        }
        // One word on one line. Words that do not fit side by side take two lines, a size
        // smaller: the tile's width is the strip's, never the word's. Chinese and Japanese break
        // between any two signs, so there a word too wide for a thin tile goes on below.
        let breaks = self.label.contains(' ') || (self.thin && self.label.chars().any(|c| ('\u{3040}'..='\u{9fff}').contains(&c)));
        let small = self.thin || self.label.chars().count() > 8;
        let label = match (small, breaks) {
            (true, true) => crate::ui::widgets::wrapped(self.label.clone()).font(type_::TINY).color(ink).w_full().align(rune::Align::Center).wrap().max_lines(2),
            (true, false) => text(self.label.clone()).font(type_::TINY).color(ink).truncate(),
            _ => text(self.label.clone()).font(type_::SMALL_STRONG).color(ink).truncate(),
        };
        e = e.child(el().w_full().center().child(label.a11y_hidden()));
        if let Some(caps) = caps {
            // The key sits in the corner, where it never changes the tile's size.
            e = e.child(el().pin(None, Some(5.0), Some(5.0), None).child(caps));
        }
        if let Some(tip) = self.help {
            e = e.help(tip);
        }
        if self.disabled {
            return e.layer_opacity(0.45).disabled(true);
        }
        e.hover(hover).press(pressed).cursor(Cursor::Pointer).on_press_tx(move |s: &mut App, tx: &mut Tx| press(s, tx))
    }
}

/// A hint line: a key cap and what it does.
pub fn key_hint(k: &Kit, keys: &str, does: &str) -> El {
    row().gap(6.0).center_y().child(keycap(k, keys, false)).child(text(does).font(type_::SMALL).color(k.c.text_muted))
}

/// The small heading over a panel section, in sentence case.
pub fn section_label(k: &Kit, label: &str) -> El {
    text(label).font(type_::SMALL_STRONG).color(k.c.text_muted)
}

/// A coloured pill naming a song section.
pub fn tag_chip(label: &str, color: Color) -> El {
    el().px(7.0).h(20.0).center().radius(2.0).fill(color).child(text(label).font(type_::TINY).color(theme::on(color)))
}

/// A section's chip: its whole name in the window's language, in the colour of its kind.
/// "V1" and "C" were a code to learn, and two native readers each said a volunteer who reads
/// Bait and Reff everywhere else never learns that C means Reff (2026-11-11). The code stays
/// only where it is typed (the song order) and where it is a key, drawn as a key.
pub fn section_chip(tag: artosia_core::song::Tag) -> El {
    tag_chip(&t::section_label(tag), artosia_slides::stage::group_color(artosia_core::deck::tag_group(tag)))
}

/// A filled pill for a state, such as "Live".
pub fn state_pill(label: &str, fill: Color, ink: Color) -> El {
    el().px(7.0).h(20.0).center().radius(2.0).fill(fill).child(text(label).font(type_::TINY).color(ink))
}

/// Text with the matched ranges set bold on a tint, for search results.
pub fn highlighted(content: &str, ranges: &[std::ops::Range<usize>], style: TextStyle, ink: Color, mark: Color) -> El {
    let spans: Vec<Span> = ranges
        .iter()
        .filter(|range| range.end <= content.len() && content.is_char_boundary(range.start) && content.is_char_boundary(range.end))
        .map(|range| {
            let mut span = Span::new(range.start, range.end).weight(700.0);
            span.color = Some(mark);
            span
        })
        .collect();
    rich(content, spans).font(style).color(ink)
}

/// Points the pointer travels before a press on a row becomes a carry, as in the kit's lists.
pub(crate) const CARRY_SLOP: f32 = 4.0;

/// Where a row carried `dy` points from place `from` would land: the number of other rows
/// whose middle it has passed. Rows may differ in height (a divider is shorter than an item).
pub(crate) fn drop_place(from: usize, dy: f32, heights: &[f32], gap: f32) -> usize {
    let middle = |index: usize| heights[..index].iter().map(|height| height + gap).sum::<f32>() + heights[index] / 2.0;
    let carried = middle(from) + dy;
    (0..heights.len()).filter(|&other| other != from && middle(other) < carried).count()
}

/// How far row `at` sits from its place while row `from` is carried `dy` toward `to`: the
/// carried row under the pointer, the rows it has passed one step toward the gap it left.
pub(crate) fn carried_shift(from: usize, to: usize, dy: f32, at: usize, heights: &[f32], gap: f32) -> f32 {
    let step = heights[from] + gap;
    if at == from {
        dy
    } else if from < at && at <= to {
        -step
    } else if to <= at && at < from {
        step
    } else {
        0.0
    }
}

/// The heights of a list's rows as last laid out, by their keys; `fallback` before the first.
pub(crate) fn row_heights(keys: impl Iterator<Item = String>, fallback: f32) -> Rc<[f32]> {
    keys.map(|key| rune::memo::window_layout(&key).map(|rect| rect[3]).unwrap_or(fallback)).collect()
}

/// A row of `list` the pointer carries to another place (GESTURES1): the rows it passes step
/// aside, and letting go moves it there. The plan has its own, which also takes a carry onto
/// Preview or Live, on the same maths.
pub fn sortable(s: &App, body: El, list: Sorted, at: usize, heights: &Rc<[f32]>, gap: f32) -> El {
    let mut body = body;
    if let Some(held) = s.carried.filter(|held| held.list == list && held.from < heights.len() && at < heights.len()) {
        body = body.offset(0.0, carried_shift(held.from, held.to, held.dy, at, heights, gap)).offset_motion(crate::ui::motion::ASIDE);
        if held.from == at {
            body = body.raise().offset_motion(rune::Anim::INSTANT).fill(theme::surf().raised).border(1.0, theme::surf().edge);
        }
    }
    let heights = heights.clone();
    body.on_drag(move |s: &mut App, drag: &mut rune::Drag, tx: &mut Tx| match drag.phase {
        rune::Phase::Down => {}
        rune::Phase::Move => {
            if s.carried.is_none() && drag.dy.abs() < CARRY_SLOP {
                return;
            }
            tx.animated();
            s.carried = Some(Carried { list, from: at, to: drop_place(at, drag.dy, &heights, gap), dy: drag.dy });
        }
        rune::Phase::Up => s.drop_carried(drag.cancelled()),
    })
}

/// A line the pointer drags to resize the column beside it (GESTURES1). It is 5 points wide
/// to be caught, draws a 1 point line, lights while hovered or dragged, puts its side back on a
/// double-click, and moves by 16 points with the arrow keys when focused. `per_point` turns
/// points of travel into the divider's own unit (1 for a width, 1 / room for a share).
pub fn splitter(k: &Kit, which: crate::state::Divider, label: &'static str, now: f32, per_point: f32, active: bool) -> El {
    let line = if active { crate::theme::accent() } else { crate::theme::surf().edge };
    el().key(format!("splitter-{which:?}").to_lowercase())
        .w(crate::theme::size::SPLITTER)
        .h_full()
        .role("separator")
        .label(label)
        .focusable(true)
        .cursor(rune::Cursor::ResizeColumn)
        .hover(k.c.hover)
        .child(el().w(1.0).h_full().mx(2.0).fill(line).a11y_hidden())
        .on_drag(move |s: &mut App, drag: &mut rune::Drag, tx: &mut rune::Tx| match drag.phase {
            rune::Phase::Down => s.resizing = Some((which, now)),
            rune::Phase::Move => {
                let start = s.resizing.map(|(_, start)| start).unwrap_or(now);
                s.resizing = Some((which, start));
                s.resize(which, start + drag.dx * per_point, false);
            }
            rune::Phase::Up => {
                let start = s.resizing.map(|(_, start)| start).unwrap_or(now);
                s.resize(which, if drag.cancelled() { start } else { start + drag.dx * per_point }, true);
                // The press gave the line the keyboard; the keys are the projector's again.
                tx.blur();
            }
        })
        .on_double_press(move |s: &mut App| s.reset_divider(which))
        .on_key(move |s: &mut App, key: &rune::KeyEvent, _: &mut rune::Tx| {
            let step = 16.0 * per_point;
            match key.key {
                rune::Key::Left => s.resize(which, now - step, true),
                rune::Key::Right => s.resize(which, now + step, true),
                _ => return false,
            }
            true
        })
}

pub fn divider(k: &Kit) -> El {
    el().h(1.0).w_full().fill(k.c.border_muted).a11y_hidden()
}

pub fn vertical_divider(k: &Kit) -> El {
    el().w(1.0).h_full().fill(k.c.border_muted).a11y_hidden()
}

#[cfg(test)]
mod key_tests {
    use super::printed_key;

    #[test]
    fn a_mac_prints_command_for_a_shortcut_and_control_only_with_tab() {
        let caps = |spec: &str, mac: bool| -> Vec<String> {
            let with_tab = spec.split(' ').any(|token| token == "Tab");
            spec.split(' ').map(|token| printed_key(token, with_tab, mac).to_string()).collect()
        };
        assert_eq!(caps("Ctrl K", true), ["⌘", "K"]);
        assert_eq!(caps("Ctrl Shift N", true), ["⌘", "⇧", "N"]);
        assert_eq!(caps("Ctrl Tab", true), ["⌃", "Tab"]);
        assert_eq!(caps("Shift Tab", true), ["⇧", "Tab"]);
        assert_eq!(caps("Ctrl Enter", true), ["⌘", "⏎"]);
        assert_eq!(caps("Alt Up Down", true), ["⌥", "Up", "Down"]);
        assert_eq!(caps("Backspace", true), ["⌫"]);
        assert_eq!(caps("Delete", true), ["Fn ⌫"]);
        // The four switches of the Live pane have Command keys on a Mac, and F keys elsewhere.
        assert_eq!(caps(super::switch_key("F2", true), true), ["⌘", "B"]);
        assert_eq!(caps(super::switch_key("F6", true), true), ["⌘", "O"]);
        assert_eq!(super::switch_key("F4", true), "F4");
        assert_eq!(super::switch_key("F2", false), "F2");
        // A Mac's function keys need Fn held, so the keys sheet says so.
        assert_eq!(super::on_this_keyboard("F4", true), "Fn F4");
        assert_eq!(super::on_this_keyboard("Ctrl O or F6", true), "Ctrl O or Fn F6");
        assert_eq!(super::on_this_keyboard("F4", false), "F4");
        assert_eq!(super::on_this_keyboard("Shift Tab", true), "Shift Tab");
        // Every other keyboard prints what the table says.
        assert_eq!(caps("Ctrl Shift N", false), ["Ctrl", "Shift", "N"]);
        assert_eq!(caps("Ctrl Tab", false), ["Ctrl", "Tab"]);
    }
}

#[cfg(test)]
mod list_tests {
    /// A virtual list keeps its rows under its path. With no key, an element drawn in its place
    /// (a "nothing found" line) takes that path, and Rune asks that element's children for row
    /// keys and stops the program (`runtime/commit/measure.rs` at the pinned rev). Typing
    /// "zzzz" into the first run's country filter did it (2026-11-13).
    #[test]
    fn every_virtual_list_has_its_own_key() {
        let needle = [".virtual", "_rows("].concat();
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("ui");
        let mut seen = 0;
        for entry in std::fs::read_dir(folder).expect("the ui folder") {
            let path = entry.expect("a file").path();
            let text = std::fs::read_to_string(&path).expect("its text");
            let lines: Vec<&str> = text.lines().collect();
            for (at, line) in lines.iter().enumerate() {
                if !line.contains(&needle) {
                    continue;
                }
                seen += 1;
                let from = at.saturating_sub(3);
                assert!(lines[from..=at].iter().any(|line| line.contains(".key(")), "{}:{} draws a virtual list with no key", path.display(), at + 1);
            }
        }
        assert!(seen >= 7, "found only {seen} virtual lists");
    }
}

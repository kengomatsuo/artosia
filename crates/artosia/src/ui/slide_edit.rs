//! The announcement editor's stage (NOTICEEDIT1, `editing-mocks` E1a to E1d): the slide large, a
//! box of it picked with its outline, handles and small bar, the line of tools above it and the card
//! that offers the second slide.

use artosia_core::deck::{Align as Face, Fill, Template};
use artosia_slides::warta::{Field, Fit, TextBox};
use rune::{Align, Color, Cursor, El, Key, KeyEvent, TextStyle, Tx, col, el, icon, row, text, text_input};
use rune_kit::Kit;

use super::announcements::{edit_of, escape_closes};
use crate::edit_slide::{Overflow, Stage};
use crate::state::{App, Notices, Tab};
use crate::strings as t;
use crate::theme::{self, icons, space, type_};
use crate::ui::widgets::{enter_breaks_line, enter_key};

/// The line of tools over the slide: its height, and its controls'.
const STRIP: f32 = 34.0;
const CTRL: f32 = 28.0;
/// The offer of a second slide under it.
const OFFER: f32 = 84.0;
/// The selection outline's width and a handle's radius.
const OUTLINE: f32 = 1.5;
/// The margin of the slide and of its tools from the edges of their part of the page.
const GUTTER: f32 = 20.0;
const HANDLE: f32 = 4.5;

/// The size the slide is drawn at, from what the stage leaves it.
fn slide_size(avail: [f32; 2], offer: bool) -> [f32; 2] {
    let [w, h] = avail;
    let high = (h - 2.0 * GUTTER - if offer { OFFER + space::S3 } else { 0.0 }).max(90.0);
    let wide = (w - 2.0 * GUTTER).max(160.0);
    let (sw, sh) = if wide * 9.0 / 16.0 <= high { (wide, wide * 9.0 / 16.0) } else { (high * 16.0 / 9.0, high) };
    [sw.round(), sh.round()]
}

/// A word of the box a strip control acts on.
fn role_name(field: Field) -> &'static str {
    match field {
        Field::Title => t::FIELD_TITLE(),
        Field::Body => t::EDIT_ROLE_BODY(),
        Field::Rows => t::EDIT_PART_ROWS(),
        Field::Names => t::EDIT_PART_NAMES(),
        Field::Funds => t::EDIT_PART_FUNDS(),
        Field::Account => t::EDIT_PART_ACCOUNT(),
        Field::Verse => t::EDIT_PART_VERSE(),
    }
}

/// The window a data part is read from, as the tab that holds it.
fn source_tab(field: Field) -> Tab {
    match field {
        Field::Rows => Tab::Calendar,
        Field::Names => Tab::People,
        Field::Funds | Field::Account => Tab::Giving,
        _ => Tab::Plan,
    }
}

/// The page a card of this kind is filled from, with the words of the button that goes there.
pub(super) fn source(fill: Fill) -> Option<(&'static str, Tab)> {
    let field = match fill {
        Fill::Schedule => Field::Rows,
        Fill::Birthdays => Field::Names,
        Fill::Offerings => Field::Funds,
        Fill::Transfer => Field::Account,
        Fill::Passage | Fill::Nothing => return None,
    };
    Some((open_label(field), source_tab(field)))
}

fn source_label(field: Field) -> &'static str {
    match field {
        Field::Rows => t::EDIT_READ_CAL(),
        Field::Names => t::EDIT_READ_MEMBERS(),
        Field::Funds => t::EDIT_READ_OFFERINGS(),
        Field::Account => t::NOTICE_READ_ACCOUNT(),
        _ => t::NOTICE_READ_BIBLE(),
    }
}

fn open_label(field: Field) -> &'static str {
    match field {
        Field::Rows => t::EDIT_OPEN_CALENDAR(),
        Field::Names => t::EDIT_OPEN_MEMBERS(),
        _ => t::EDIT_OPEN_OFFERINGS(),
    }
}

fn rgb_of(c: [u8; 3]) -> Color {
    artosia_slides::look::rgb(c)
}

/// A control of the strip: a label, an icon or both, in the mock's 26 high rounded box.
struct Tool<'a> {
    key: String,
    label: &'a str,
    glyph: Option<&'static rune::Icon>,
    shown: Option<&'a str>,
    lit: bool,
    warn: bool,
    ghost: bool,
    solid: bool,
    tall: bool,
}

fn tool<'a>(key: impl Into<String>, label: &'a str) -> Tool<'a> {
    Tool { key: key.into(), label, glyph: None, shown: None, lit: false, warn: false, ghost: false, solid: false, tall: false }
}

impl<'a> Tool<'a> {
    fn icon(mut self, glyph: &'static rune::Icon) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// A word on the control; without one it is an icon alone and `label` is its name.
    fn word(mut self, shown: &'a str) -> Self {
        self.shown = Some(shown);
        self
    }

    fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    /// The one answer a card asks for: ink on the page's own light, as the mock's Continue.
    fn solid(mut self) -> Self {
        self.solid = true;
        self
    }

    /// The mock's 32 high control of the card under the slide.
    fn tall(mut self) -> Self {
        self.tall = true;
        self
    }

    fn warn(mut self) -> Self {
        self.warn = true;
        self
    }

    fn quiet(mut self) -> Self {
        self.ghost = true;
        self
    }

    fn build(self, k: &Kit, enabled: bool, press: impl Fn(&mut App) + 'static) -> El {
        let (fill, ink, edge) = if self.warn {
            (theme::warn().alpha(0.18), theme::warn_ink(), Some(theme::warn()))
        } else if self.solid {
            (k.c.text_base, theme::surf().chrome, None)
        } else if self.lit {
            (theme::accent().alpha(0.18), theme::accent(), None)
        } else if self.ghost {
            (Color::TRANSPARENT, k.c.text_base, None)
        } else {
            (k.c.layer_01, k.c.text_base, Some(k.c.border_base))
        };
        let mut e = row()
            .key(self.key)
            .role("button")
            .label(self.label.to_string())
            .h(if self.tall { 32.0 } else { CTRL })
            .px(if self.shown.is_some() { 11.0 } else { 6.0 })
            .gap(space::S2)
            .center()
            .radius(6.0)
            .fill(fill)
            .cursor(Cursor::Pointer)
            .focusable(enabled)
            .on_key(enter_key);
        if let Some(edge) = edge.filter(|_| !self.lit) {
            e = e.border(1.0, edge);
        }
        if let Some(glyph) = self.glyph {
            e = e.child(icon(glyph, 15.0).color(ink).a11y_hidden());
        }
        if let Some(word) = self.shown {
            e = e.child(text(word.to_string()).font(type_::BODY_STRONG).color(ink).a11y_hidden());
        }
        if enabled { e.hover(k.c.hover).on_press(move |s: &mut App| press(s)) } else { e.layer_opacity(0.45).disabled(true) }
    }
}

fn thin_divider(k: &Kit) -> El {
    el().w(1.0).h(20.0).fill(k.c.border_base).a11y_hidden()
}

/// The line above the slide: history, the picked box's role and size, bold, italic and alignment. A data part leaves the text tools dim and offers its window instead.
fn strip(k: &Kit, form: &Notices, stage: &Stage, width: f32) -> El {
    let layout = stage.layout.as_ref();
    let picked = form.slide.selected;
    let field = picked.unwrap_or(Field::Title);
    let fit: Option<Fit> = layout.and_then(|layout| if field == Field::Body { layout.body } else { layout.title });
    // Size, bold, italic and alignment are set on a typed box of the styles that draw their own boxes.
    let tools = field.typed() && fit.is_some();
    let face = if field == Field::Body { form.body_face } else { form.title_face };
    let undoable = !form.slide.undo.is_empty() || form.slide.editing;
    let mut bar = row().key("notice-strip").w(width).h(STRIP).gap(space::S2).center_y();
    bar =
        bar.child(tool("strip-undo", t::BTN_UNDO()).icon(&icons::UNDO_STEP).quiet().build(k, undoable, |s| s.notice_undo()))
            .child(tool("strip-redo", t::EDIT_REDO()).icon(&icons::REDO).quiet().build(k, !form.slide.redo.is_empty(), |s| s.notice_redo()));
    if !tools {
        return bar;
    }
    bar = bar.child(thin_divider(k));
    let role = role_name(field);
    bar = bar.child(tool("strip-role", role).word(role).lit(true).build(k, layout.is_some_and(|layout| layout.of(Field::Body).is_some()), move |s| s.notice_select(Some(if field == Field::Title { Field::Body } else { Field::Title }))));
    bar = bar.child(thin_divider(k)).child(text(t::EDIT_SIZE()).font(type_::BODY).color(k.c.text_muted));
    let shown = fit.map(|fit| format!("{}", fit.size.round() as i32)).unwrap_or_else(|| "-".to_string());
    let stepper = row()
        .gap(2.0)
        .center_y()
        .child(tool("strip-smaller", t::EDIT_SIZE()).icon(&icons::MINUS).build(k, fit.is_some_and(|fit| fit.size > fit.floor), |s| s.notice_size(-1)))
        .child(row().key("strip-size").role("status").label(t::EDIT_SIZE()).w(48.0).h(CTRL).center().radius(k.radius.md).fill(k.c.layer_01).border(1.0, k.c.border_base).child(text(shown).font(type_::BODY).color(k.c.text_base)))
        .child(tool("strip-larger", t::EDIT_SIZE()).icon(&icons::PLUS).build(k, fit.is_some_and(|fit| fit.ceiling < fit.max), |s| s.notice_size(1)));
    bar = bar.child(stepper);
    bar = bar.child(if fit.is_some_and(|fit| fit.at_floor() && !fit.fits) {
        tool("strip-fit", t::EDIT_SMALLEST()).icon(&icons::ALERT).word(t::EDIT_SMALLEST()).warn().build(k, true, |s| s.notice_fit())
    } else {
        tool("strip-fit", t::EDIT_FIT()).icon(&icons::FIT).word(t::EDIT_FIT()).lit(true).build(k, true, |s| s.notice_fit())
    });
    bar = bar
        .child(thin_divider(k))
        .child(tool("strip-bold", t::EDIT_BOLD()).icon(&icons::BOLD).lit(face.bold).build(k, true, |s| s.notice_toggle_bold()))
        .child(tool("strip-italic", t::EDIT_ITALIC()).icon(&icons::ITALIC).lit(face.italic).build(k, true, |s| s.notice_toggle_italic()))
        .child(thin_divider(k));
    let aligns = row().key("strip-align").role("radiogroup").label(t::EDIT_ALIGN_LEFT()).h(CTRL).gap(0.0).padding(2.0).radius(k.radius.md).fill(k.c.layer_01).border(1.0, k.c.border_base).center_y();
    let place = |key: &str, label: &str, glyph: &'static rune::Icon, align: Face| {
        let on = face.align == align;
        let e = row()
            .key(key.to_string())
            .role("radio")
            .label(label.to_string())
            .checked(on)
            .w(28.0)
            .h(22.0)
            .center()
            .radius(k.radius.sm)
            .cursor(Cursor::Pointer)
            .focusable(true)
            .on_key(enter_key)
            .child(icon(glyph, 14.0).color(if on { k.c.text_base } else { k.c.text_muted }).a11y_hidden());
        e.fill(if on { theme::accent().alpha(0.2) } else { Color::TRANSPARENT }).hover(k.c.hover).on_press(move |s: &mut App| s.notice_align(align))
    };
    bar = bar.child(aligns.child(place("strip-left", t::EDIT_ALIGN_LEFT(), &icons::ALIGN_L, Face::Start)).child(place("strip-centre", t::EDIT_ALIGN_CENTRE(), &icons::ALIGN_C, Face::Centre)).child(place(
        "strip-right",
        t::EDIT_ALIGN_RIGHT(),
        &icons::ALIGN_R,
        Face::End,
    )));
    bar
}

/// A line of the slide's text, drawn faint under the box where the next slide would start.
fn ghost_text(line: &artosia_slides::warta::Line, like: &TextBox, u: f32) -> El {
    let style = TextStyle::new((line.size * u).max(4.0), line.weight).family(line.family).lh((line.size * u * 1.3).ceil());
    let style = if line.italic { style.italic() } else { style };
    text(line.text.clone()).font(style).color(rgb_of(like.ink).alpha(0.35)).absolute(line.x * u, line.top * u).inert()
}

/// The yellow diagonal hatch the mock draws behind the lines that do not fit.
fn hatch(w: f32, h: f32) -> El {
    let mut field = el().size(w, h).clip_rounded(0.0).a11y_hidden();
    let tall = (w + h) * 1.5;
    for at in 0..((w + h) / 14.0).ceil() as i32 {
        field = field.child(el().absolute(at as f32 * 14.0 - h / 2.0, h / 2.0 - tall / 2.0).size(3.0, tall).fill(theme::warn().alpha(0.35)).rotate(std::f32::consts::FRAC_PI_4));
    }
    field
}

fn handles(w: f32, h: f32) -> Vec<El> {
    let at = [(0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (0.0, 0.5), (1.0, 0.5), (0.0, 1.0), (0.5, 1.0), (1.0, 1.0)];
    at.iter()
        .enumerate()
        .map(|(n, (fx, fy))| el().key(format!("handle-{n}")).absolute(fx * w - HANDLE, fy * h - HANDLE).size(2.0 * HANDLE, 2.0 * HANDLE).radius(HANDLE).fill(Color::WHITE).border(OUTLINE, theme::pick()).a11y_hidden())
        .collect()
}

/// The small bar over a picked box: Edit, Fit and more, or for a data part Edit and its window.
fn float_bar(k: &Kit, field: Field, b: &TextBox, u: f32, fits_to: Option<Fit>) -> El {
    let part = |key: &str, glyph: &'static rune::Icon, word: &str, press: Box<dyn Fn(&mut App)>| {
        row()
            .key(key.to_string())
            .role("button")
            .label(word.to_string())
            .h(30.0)
            .px(space::S2)
            .gap(6.0)
            .center_y()
            .cursor(Cursor::Pointer)
            .focusable(true)
            .on_key(enter_key)
            .hover(k.c.hover)
            .radius(k.radius.md)
            .child(icon(glyph, 14.0).color(k.c.text_base).a11y_hidden())
            .child(text(word.to_string()).font(type_::SMALL_STRONG).color(k.c.text_base).a11y_hidden())
            .on_press(move |s: &mut App| press(s))
    };
    let sep = || el().w(1.0).h(16.0).fill(k.c.border_base).a11y_hidden();
    let mut bar = row().key("slide-bar").h(30.0).radius(k.radius.md).fill(theme::surf().raised).border(1.0, k.c.border_base).center_y().shadow(2.0, 8.0, Color::BLACK.alpha(0.3));
    bar = bar.child(part("bar-edit", &icons::PENCIL, t::BTN_EDIT(), Box::new(move |s| s.notice_begin_edit(field))));
    if field.typed() {
        if fits_to.is_some() {
            bar = bar.child(sep()).child(part("bar-fit", &icons::FIT, t::EDIT_FIT(), Box::new(|s| s.notice_fit())));
        }
    } else {
        let tab = source_tab(field);
        bar = bar.child(sep()).child(part(
            "bar-source",
            &icons::EXTERNAL,
            match tab {
                Tab::Calendar => t::TAB_CALENDAR(),
                Tab::People => t::TAB_PEOPLE(),
                _ => t::TAB_GIVING(),
            },
            Box::new(move |s| s.open_tab(tab)),
        ));
    }
    let (x, w) = (b.x * u, b.w * u);
    // Six points over the box, and under it when the box is at the slide's top edge.
    let above = b.y * u >= 36.0;
    let y = if above { b.y * u - 36.0 } else { (b.y + b.h) * u + 6.0 };
    row().key("slide-bar-row").absolute(x, y).w(w).justify_end().child(bar)
}

/// "Shrunk to fit" with its meter, under the box's lower right corner.
fn shrunk_pill(fit: Fit, b: &TextBox, u: f32) -> El {
    let share = if fit.ceiling > fit.floor { ((fit.size - fit.floor) / (fit.ceiling - fit.floor)).clamp(0.0, 1.0) } else { 1.0 };
    let accent = theme::pick();
    let meter = el()
        .key("shrunk-meter")
        .w(54.0)
        .h(6.0)
        .radius(3.0)
        .fill(accent.alpha(0.3))
        .child(el().w(54.0 * share).h(6.0).radius(3.0).fill(accent))
        .child(el().absolute(54.0 * share - 5.0, -2.0).size(10.0, 10.0).radius(5.0).fill(Color::WHITE).border(OUTLINE, accent))
        .a11y_hidden();
    let pill = row()
        .key("shrunk-pill")
        .role("status")
        .label(t::EDIT_SHRUNK())
        .h(24.0)
        .px(space::S3)
        .gap(space::S2)
        .center_y()
        .radius(12.0)
        .fill(accent.alpha(0.16))
        .border(1.0, accent)
        .child(icon(&icons::FIT, 15.0).color(accent).a11y_hidden())
        .child(text(t::EDIT_SHRUNK()).font(type_::SMALL_STRONG).color(accent).a11y_hidden())
        .child(meter);
    row().key("shrunk-row").absolute(b.x * u, (b.y + b.h) * u + 3.0).w(b.w * u).justify_end().child(pill)
}

/// The words that sit over a box while the caret is in it: the same face at the same size, on what
/// the slide's words stand on, so the slide's own words under it never show through.
fn edit_field(k: &Kit, field: Field, b: &TextBox, u: f32, form: &Notices) -> El {
    let pad = b.pad;
    let ink = rgb_of(b.ink);
    let ground = b.ground.map_or(theme::surf().chrome, rgb_of);
    let pitch = ((b.h - 2.0 * pad) / b.lines.max(1) as f32 * u).max(8.0);
    let style = TextStyle::new((b.size * u).max(4.0), b.weight).family(b.family).lh(pitch.round()).tracking(b.tracking * u);
    let style = if b.italic { style.italic() } else { style };
    let edit = if field == Field::Title { &form.title } else { &form.body };
    let accessor: fn(&mut App) -> &mut rune::TextEdit = if field == Field::Title { |s| edit_of(s, |form| &mut form.title) } else { |s| edit_of(s, |form| &mut form.body) };
    let face = if field == Field::Title { form.title_face } else { form.body_face };
    // The card's own alignment when it chose one, else the way the slide draws the box, so nothing moves when the caret goes in.
    let drawn = if face.align == Face::Start { b.align } else { face.align };
    let align = match drawn {
        Face::Start => Align::Start,
        Face::Centre => Align::Center,
        Face::End => Align::End,
    };
    let input = text_input(edit, style)
        .key(if field == Field::Title { "slide-title" } else { "slide-body" })
        .label(role_name(field))
        .w((b.w - 2.0 * pad) * u)
        .color(ink)
        .align(align)
        .caret(ink, k.selection())
        .on_edit(move |s: &mut App| accessor(s))
        .on_submit(move |s: &mut App, tx: &mut Tx| {
            if field == Field::Title {
                s.notice_end_edit();
                tx.blur();
            } else if let Some(form) = s.notices.as_mut() {
                form.body.insert("\n");
            }
        })
        .on_input_key(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape => {
                s.notice_end_edit();
                tx.blur();
                true
            }
            Key::Tab => {
                s.notice_end_edit();
                s.notice_walk(!ev.mods.shift);
                tx.blur();
                true
            }
            _ => false,
        });
    el().key("slide-field").absolute(b.x * u, b.y * u).size(b.w * u, b.h * u).fill(ground).padding(pad * u).child(input)
}

/// The slide with what is drawn over it: boxes, the picked one's outline, handles and bar, the pill,
/// and the lines that do not fit.
fn canvas(s: &App, k: &Kit, form: &Notices, stage: &Stage, overflow: Overflow, size: [f32; 2]) -> El {
    let [w, h] = size;
    let u = h / 1080.0;
    let picture = stage.shown.first().cloned();
    let base = el().key("slide-picture").size(w, h).child(super::thumb_shaped(s, &s.preview_state(picture), artosia_slides::voices::WIDESCREEN, w)).clip_rounded(0.0);
    let mut layer = el().key("slide-stage").role("img").label(t::ANNOUNCEMENT_PREVIEW()).size(w, h).child(base).child(el().key("slide-ground").absolute(0.0, 0.0).size(w, h).on_press(|s: &mut App| s.notice_select(None)).a11y_hidden());
    let Some(layout) = stage.layout.as_ref() else { return layer };
    let (picked, editing, hover) = (form.slide.selected, form.slide.editing, form.slide.hover);
    for b in &layout.boxes {
        let field = b.field;
        let (x, y, bw, bh) = (b.x * u, b.y * u, b.w * u, b.h * u);
        let on = picked == Some(field);
        let mut e = el()
            .key(format!("slide-box-{field:?}"))
            .role("button")
            .label(role_name(field))
            .absolute(x, y)
            .size(bw, bh)
            .cursor(if on && field.typed() { Cursor::Text } else { Cursor::Pointer })
            .on_press(move |s: &mut App| s.notice_press_box(field))
            .on_hover_change(move |s: &mut App, inside: bool, _: &mut Tx| s.notice_hover(field, inside));
        let warn = on && field == Field::Body && overflow == Overflow::Body || on && field == Field::Title && overflow == Overflow::Title;
        if warn {
            e = e.border(OUTLINE, theme::warn()).border_dash(5.0, 4.0);
        } else if on {
            e = e.border(OUTLINE, theme::pick());
        } else if hover == Some(field) {
            e = e.border(1.0, theme::pick().alpha(0.7));
        }
        if on && !editing {
            e = e.children(handles(bw, bh));
        }
        layer = layer.child(e);
        if !field.typed() && on {
            // The label that names what a data part reads, over its top edge.
            let label = row()
                .key("read-label")
                .h(22.0)
                .px(space::S3)
                .gap(6.0)
                .center_y()
                .radius(11.0)
                .fill(theme::pick())
                .child(icon(&icons::CALENDAR, 13.0).color(Color::WHITE).a11y_hidden())
                .child(text(source_label(field)).font(type_::SMALL_STRONG).color(Color::WHITE).a11y_hidden());
            layer = layer.child(row().key("read-label-row").absolute(x, y - 26.0).w(bw).child(label));
        }
    }
    // A data part wears its label even before it is picked, so a person sees which words are not typed.
    for b in layout.boxes.iter().filter(|b| !b.field.typed() && picked != Some(b.field)) {
        let label = row().key("read-label").h(22.0).px(space::S3).gap(6.0).center_y().radius(11.0).fill(theme::pick().alpha(0.85)).child(text(source_label(b.field)).font(type_::SMALL_STRONG).color(Color::WHITE).a11y_hidden());
        layer = layer.child(row().key(format!("read-label-{:?}", b.field)).absolute(b.x * u, b.y * u - 26.0).w(b.w * u).justify_end().child(label));
    }
    // The part that does not fit: its lines faint under the box, the hatch, and where the next slide starts.
    if let (Some(body), false) = (layout.of(Field::Body), layout.ghost.is_empty()) {
        let (top, last) = (layout.ghost[0].top, layout.ghost[layout.ghost.len() - 1].bottom);
        layer = layer.child(el().key("ghost-hatch").absolute(body.x * u, top * u).size(body.w * u, ((last - top) * u).max(4.0)).child(hatch(body.w * u, ((last - top) * u).max(4.0))));
        for line in &layout.ghost {
            layer = layer.child(ghost_text(line, body, u));
        }
        if let Some(y) = layout.split_y {
            let warn = theme::warn();
            layer = layer.child(el().key("split-line").absolute((body.x - 4.0) * u, y * u).size((body.w + 8.0) * u + 36.0, 1.5).fill(warn).a11y_hidden()).child(
                row()
                    .key("split-tag")
                    .absolute((body.x + body.w) * u + 36.0, y * u - 10.0)
                    .h(20.0)
                    .px(space::S2)
                    .center()
                    .radius(5.0)
                    .fill(warn)
                    .child(text(t::EDIT_NEXT_STARTS()).font(type_::SMALL_STRONG).color(Color::BLACK).a11y_hidden()),
            );
        }
    }
    // The shrink pill and the picked box's bar come last, over everything.
    if let Some(field) = picked.filter(|_| editing || true)
        && let Some(b) = layout.of(field)
    {
        let fit = if field == Field::Body {
            layout.body
        } else if field == Field::Title {
            layout.title
        } else {
            None
        };
        if editing && field.typed() {
            layer = layer.child(edit_field(k, field, b, u, form));
        }
        if let Some(fit) = fit.filter(|fit| editing && fit.shrunk() && fit.fits) {
            layer = layer.child(shrunk_pill(fit, b, u));
        }
        if !editing {
            layer = layer.child(float_bar(k, field, b, u, fit));
        }
    }
    layer
}

/// The fields of a card whose words have no box on the slide yet: its title, and its body when the card
/// holds typed words.
pub(super) fn words(k: &Kit, form: &Notices, missing: (bool, bool)) -> Vec<El> {
    let title = || {
        super::sheets::field(
            k,
            t::FIELD_TITLE(),
            rune_kit::TextInput::new(&form.title).width(None).label(t::FIELD_TITLE()).placeholder(t::ANNOUNCEMENT_TITLE_HINT()).on_edit(|s: &mut App| edit_of(s, |form| &mut form.title)).on_key(escape_closes).build(k),
        )
    };
    let body = || {
        super::sheets::field(
            k,
            t::ANNOUNCEMENT_BODY(),
            rune_kit::TextArea::new(&form.body)
                .width(None)
                .label(t::ANNOUNCEMENT_BODY())
                .placeholder(t::ANNOUNCEMENT_BODY_HINT())
                .auto_grow(3, 8)
                .on_edit(|s: &mut App| edit_of(s, |form| &mut form.body))
                .on_key(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| enter_breaks_line(ev, tx) || escape_closes(s, ev, tx))
                .build(k),
        )
    };
    missing.0.then(title).into_iter().chain(missing.1.then(body)).collect()
}

/// The card under the slide when a text does not fit at its smallest size: the offer of a second slide
/// for a body, and only Undo for a title, which never continues.
fn offer_card(k: &Kit, overflow: Overflow, width: f32) -> El {
    let warn = theme::warn();
    let mut actions = row().gap(space::S2).center_y();
    if overflow == Overflow::Body {
        actions = actions.child(tool("offer-continue", t::EDIT_CONTINUE()).icon(&icons::SPLIT).word(t::EDIT_CONTINUE()).solid().tall().build(k, true, |s| s.notice_continue()).focus_ring(2.0, 3.0, theme::accent()));
    }
    actions = actions.child(tool("offer-undo", t::BTN_UNDO()).icon(&icons::UNDO_STEP).word(t::BTN_UNDO()).tall().build(k, true, |s| s.notice_undo()));
    if overflow == Overflow::Body {
        actions = actions.child(text(t::EDIT_ADDS_SLIDE()).font(type_::SMALL).color(k.c.text_muted));
    }
    col()
        .key("offer-card")
        .role("alert")
        .w(width)
        .h(OFFER)
        .px(space::S3)
        .py(space::S3)
        .gap(space::S3)
        .radius(12.0)
        .fill(k.c.layer_02)
        .border(1.0, warn)
        .child(row().gap(space::S2).center_y().child(icon(&icons::ALERT, 17.0).color(warn).a11y_hidden()).child(text(t::EDIT_NO_FIT_LONG()).font(type_::TITLE).color(theme::warn_ink())))
        .child(actions)
}

/// The empty stage of a card with no words: what it is waiting for, and how to give it some.
fn empty(k: &Kit, form: &Notices, size: [f32; 2]) -> El {
    let note = match form.fill.template() {
        Template::Plain => t::ANNOUNCEMENT_BODY_HINT(),
        Template::Schedule => t::NOTICE_EMPTY_CALENDAR(),
        Template::Birthdays => t::NOTICE_EMPTY_MEMBERS(),
        Template::Offerings => t::GIVING_EMPTY(),
        Template::Transfer => t::GIVING_ACCOUNT_NONE(),
        Template::Passage => t::PASSAGE_NO_BIBLE(),
    };
    el().key("notice-empty").size(size[0], size[1]).fill(k.c.layer_03).px(space::S4).center().child(text(note).font(type_::BODY).color(k.c.text_muted).wrap().w(size[0] - 2.0 * space::S4))
}

/// The slide and what is over and under it: the tools of the box that is picked, and the offer of a
/// second slide while a text does not fit.
pub fn main(s: &App, k: &Kit, form: &Notices, stage: Option<&Stage>, size: [f32; 2]) -> El {
    let [width, height] = size;
    let overflow = stage.map_or(Overflow::None, Stage::overflow);
    let offer = overflow != Overflow::None;
    let inner = width - 2.0 * GUTTER;
    // The tools keep their line while nothing is picked, so the slide never moves under the pointer.
    let tools = row().w_full().h(STRIP).px(GUTTER).children(stage.map(|stage| strip(k, form, stage, inner)));
    let slide = slide_size([width, (height - STRIP).max(160.0)], offer);
    let picture = match stage {
        Some(stage) if !stage.shown.is_empty() => canvas(s, k, form, stage, overflow, slide),
        _ => empty(k, form, slide),
    };
    let mut area = col().key("notice-stage").w_full().grow(1.0).min_h(0.0).gap(space::S3).center().on_press(|s: &mut App| s.notice_select(None)).child(picture);
    if offer {
        area = area.child(offer_card(k, overflow, 540.0_f32.min(inner)));
    }
    col().key("notice-main").w(width).h(height).min_h(0.0).child(tools).child(area)
}

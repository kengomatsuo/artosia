//! What an announcement can be and how it can look, always as pictures of this church's own slides: the
//! gallery a new one is picked from, and the styles beside the one that is open.

use artosia_core::deck::{Announcement, NoticeStyle, Template, birthdays, source_count};
use rune::{Cursor, El, ScrollSpec, col, el, icon, row, spacer, text};
use rune_kit::{Dialog, Kit, ScrollBar};

use super::widgets::{btn, enter_key};
use crate::ui::motion::OverWindow;
use crate::state::App;
use crate::strings as t;
use crate::templates::{Target, name};
use crate::theme::{self, icons, space, type_};

pub fn glyph(template: Template) -> &'static rune::Icon {
    match template {
        Template::Schedule => &icons::CALENDAR,
        Template::Birthdays => &icons::BADGE,
        Template::Offerings => &icons::COIN,
        Template::Transfer => &icons::SEND,
        Template::Passage => &icons::BOOK,
        Template::Plain => &icons::ANNOUNCE,
    }
}

/// Which window a template reads, in a few words.
pub fn reads(template: Template) -> &'static str {
    match template {
        Template::Schedule => t::TPL_READS_CALENDAR(),
        Template::Birthdays => t::TPL_READS_MEMBERS(),
        Template::Offerings | Template::Transfer => t::TPL_READS_OFFERINGS(),
        Template::Passage => t::TPL_READS_BIBLE(),
        Template::Plain => t::TPL_READS_NOTHING(),
    }
}

pub fn style_name(style: NoticeStyle) -> &'static str {
    match style {
        NoticeStyle::Hairline => t::STYLE_HAIRLINE(),
        NoticeStyle::Ledger => t::STYLE_LEDGER(),
        NoticeStyle::Band => t::STYLE_BAND(),
        NoticeStyle::Greige => t::STYLE_GREIGE(),
        NoticeStyle::Pill => t::STYLE_PILL(),
        NoticeStyle::Neon => t::STYLE_NEON(),
        NoticeStyle::Split => t::STYLE_SPLIT(),
        NoticeStyle::Simple => t::STYLE_SIMPLE(),
        NoticeStyle::SimpleDark => t::STYLE_SIMPLE_DARK(),
        NoticeStyle::SwissNumerals => t::STYLE_SWISS_NUMERALS(),
        NoticeStyle::SerifItalic => t::STYLE_SERIF_ITALIC(),
        NoticeStyle::CivicBoard => t::STYLE_CIVIC_BOARD(),
        NoticeStyle::QuietTint => t::STYLE_QUIET_TINT(),
        NoticeStyle::Warm => t::STYLE_WARM(),
        NoticeStyle::Magazine => t::STYLE_MAGAZINE(),
        NoticeStyle::Liturgy => t::STYLE_LITURGY(),
        NoticeStyle::Block => t::STYLE_BLOCK(),
        NoticeStyle::Glass => t::STYLE_GLASS(),
        NoticeStyle::Figures => t::STYLE_FIGURES(),
        NoticeStyle::Diagonal => t::STYLE_DIAGONAL(),
        NoticeStyle::Glow => t::STYLE_GLOW(),
    }
}

/// What the card reads and how much it found, as one line; typed words read nothing.
pub fn read_line(s: &App, card: &Announcement) -> String {
    let count = source_count(card, &s.people, &s.events, &s.giving_data(), &s.today(), s.bible().map(|bible| &**bible)).unwrap_or(0);
    match card.fill.template() {
        Template::Schedule => t::read_calendar(count),
        Template::Birthdays => {
            let marked = birthdays(&s.people, &card.window, &s.today()).iter().filter(|found| found.marked).count();
            if marked == 0 { t::read_members(count) } else { t::read_members_marked(count, marked) }
        }
        Template::Offerings => t::read_gifts(count),
        Template::Transfer => t::NOTICE_READ_ACCOUNT().to_string(),
        Template::Passage => t::NOTICE_READ_BIBLE().to_string(),
        Template::Plain => t::TPL_READS_NOTHING().to_string(),
    }
}

/// Why a card has no slide today, said in the slide's place; None while it has one.
pub fn empty_note(s: &App, card: &Announcement, slides: usize) -> Option<&'static str> {
    if slides > 0 {
        return None;
    }
    Some(match card.fill.template() {
        Template::Schedule => t::NOTICE_EMPTY_CALENDAR(),
        Template::Birthdays => t::NOTICE_EMPTY_MEMBERS(),
        Template::Offerings => t::GIVING_EMPTY(),
        Template::Transfer => t::GIVING_ACCOUNT_NONE(),
        Template::Passage if s.bible().is_none() => t::PASSAGE_NO_BIBLE(),
        Template::Passage => t::PASSAGE_UNREADABLE(),
        Template::Plain => t::ANNOUNCEMENT_BODY_HINT(),
    })
}

/// A slide in 16 by 9 for `card`: its first slide drawn small, or the empty note on a plain field.
pub fn slide_or_note(s: &App, k: &Kit, card: &Announcement, width: f32) -> El {
    let slides = s.card_slides(card);
    let height = s.slide_height(width);
    match empty_note(s, card, slides.len()) {
        Some(note) => el()
            .size(width, height)
            .fill(k.c.layer_03)
            .px(space::S3)
            .center()
            .child(text(note).font(type_::SMALL).color(k.c.text_muted).wrap().w(width - 2.0 * space::S3)),
        None => el().size(width, height).clip_rounded(0.0).child(super::thumb(s, &s.preview_state(slides.first().cloned()), width)),
    }
}

/// The lines of a picked picture, laid over it.
fn ring() -> El {
    el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).border(3.0, theme::accent()).a11y_hidden()
}

/// The width of the gallery and of one of its pictures, three to a row.
const WIDTH: f32 = 960.0;
const TILE: f32 = ((WIDTH - 2.0 * space::S4 - 2.0 * space::S4) / 3.0).floor();

/// What Add opens: each kind of announcement as the slide it would be today, filled from the church's own
/// calendar, members and offerings. One press adds it and opens it. The first is ringed by the lesson.
pub fn view(s: &App, k: &Kit, layer: &mut Vec<El>, tall: f32) {
    if !s.gallery {
        return;
    }
    let mut grid = row().key("gallery").role("group").label(t::ANNOUNCEMENT_NEW()).w_full().gap(space::S4).flex_wrap();
    for (at, template) in Template::ALL.into_iter().enumerate() {
        let tile = col()
            .key(if at == 0 { "tpl-use".to_string() } else { format!("gallery-{template:?}") })
            .role("button")
            .label(name(template))
            .w(TILE)
            .gap(space::S2)
            .cursor(Cursor::Pointer)
            .focusable(true)
            .on_key(enter_key)
            .child(slide_or_note(s, k, &s.new_card(template), TILE).hover(rune::Color::WHITE.alpha(0.08)))
            .child(
                row()
                    .w_full()
                    .gap(space::S2)
                    .items_start()
                    .child(icon(glyph(template), 18.0).color(k.c.text_base).a11y_hidden())
                    .child(col().min_w(0.0).child(text(name(template)).font(type_::TITLE).color(k.c.text_base).truncate().a11y_hidden()).child(text(reads(template)).font(type_::SMALL).color(k.c.text_muted).truncate().a11y_hidden())),
            )
            .on_press(move |s: &mut App| s.add_card(template));
        grid = grid.child(if at == 0 { tile.autofocus() } else { tile });
    }
    // The gallery stays under the file dialog, so a dialog that is cancelled leaves it as it was.
    let bring = row()
        .w_full()
        .gap(space::S2)
        .center_y()
        .child(text(t::ANNOUNCEMENT_BRING_IN()).font(type_::BODY).color(k.c.text_muted))
        .child(btn(t::CMD_IMPORT_PPTX()).icon(&icons::IMPORT).focusable().anchor(crate::palette::Command::ImportPptx, crate::guide::Place::Panel).build(k, |s, _| s.want_pptx = true))
        .child(btn(t::CMD_IMPORT_BIRTHDAYS()).icon(&icons::IMPORT).focusable().build(k, |s, _| s.want_birthdays = true))
        .child(spacer())
        .child(text(t::birthdays_on_file(s.people.len())).font(type_::SMALL).color(k.c.text_muted));
    let body = col().w_full().max_h((tall - 84.0).max(240.0)).scroll(ScrollSpec { stick_bottom: false }).scroll_edge_fade(theme::size::FADE).child(col().w_full().px(space::S4).pb(space::S4).gap(space::S4).child(grid).child(bring)).scroll_bar(k);
    Dialog::new("gallery-dialog", t::ANNOUNCEMENT_NEW()).open(true).width(WIDTH).fit().on_close(|s: &mut App| s.gallery = false).child(body).show(k, layer);
}

/// A colourway's diameter among the colours of a style.
const SWATCH: f32 = 28.0;

/// The colours of the style in use; none for a style with a single look.
fn colours(k: &Kit, style: NoticeStyle, colourway: &str) -> Option<El> {
    let all = artosia_slides::warta::colourways(style);
    if !style.is_poster() || all.len() < 2 {
        return None;
    }
    let now = artosia_slides::warta::colourway_at(style, colourway);
    let swatch = |at: usize, colours: &artosia_slides::warta::Swatch| {
        let (id, on) = (colours.id.to_string(), at == now);
        el().key(format!("notice-colours-{at}"))
            .role("radio")
            .label(t::tpl_colourway(at + 1))
            .checked(on)
            .size(SWATCH, SWATCH)
            .radius(SWATCH / 2.0)
            .fill(colours.ground)
            .border(if on { 3.0 } else { 1.0 }, if on { theme::accent() } else { k.c.border_strong })
            .center()
            .cursor(Cursor::Pointer)
            .focusable(true)
            .focus_selected(on)
            .on_key(enter_key)
            .child(el().size(SWATCH / 2.0 - 2.0, SWATCH / 2.0 - 2.0).radius(SWATCH / 4.0).fill(colours.accent).a11y_hidden())
            .on_press(move |s: &mut App| s.set_notice_colourway(&id))
    };
    Some(row().key("notice-colours").role("radiogroup").label(t::LOOK_MOVING_COLOURS()).w_full().gap(space::S2).flex_wrap().focus_group().children(all.iter().enumerate().map(|(at, colours)| swatch(at, colours))))
}

/// The styles of the card that is open, each as that very card drawn in it, `width` points wide in all:
/// the style in use with its colours first in reach, and one press that gives them all the same.
pub fn styles(s: &App, k: &Kit, card: &Announcement, width: f32) -> El {
    let style = card.style.unwrap_or(s.look().notice_style);
    let tile = ((width - space::S3) / 2.0).floor();
    let everywhere = |label: &'static str, target: Target| btn(label).focusable().build(k, move |s, _| s.notice_apply(target));
    let apply = super::sheets::field(k, t::TPL_APPLY(), row().w_full().gap(space::S2).child(everywhere(t::TPL_APPLY_ALL(), Target::Every).key("notice-apply-all")).child(everywhere(t::TPL_APPLY_PLAN(), Target::Plan).key("notice-apply-plan")));
    let mut grid = row().key("notice-styles").role("radiogroup").label(t::TPL_STYLE()).w_full().gap(space::S3).flex_wrap().focus_group();
    for &own in NoticeStyle::ALL {
        let on = own == style;
        let drawn = Announcement { style: Some(own), colourway: if on { card.colourway.clone() } else { String::new() }, ..card.clone() };
        let picture = slide_or_note(s, k, &drawn, tile);
        grid = grid.child(
            col()
                .key(format!("notice-style-{}", own.code()))
                .role("radio")
                .label(style_name(own))
                .checked(on)
                .w(tile)
                .gap(space::S1)
                .cursor(Cursor::Pointer)
                .focusable(true)
                .focus_selected(on)
                .on_key(enter_key)
                .child(el().size(tile, s.slide_height(tile)).child(picture).children(on.then(ring)).hover(rune::Color::WHITE.alpha(0.08)))
                .child(text(style_name(own)).font(if on { type_::SMALL_STRONG } else { type_::SMALL }).color(if on { k.c.text_base } else { k.c.text_muted }).truncate().a11y_hidden())
                .on_press(move |s: &mut App| s.set_notice_style(own)),
        );
    }
    col().w_full().gap(space::S4).children(colours(k, style, &card.colourway).map(|colours| super::sheets::field(k, t::LOOK_MOVING_COLOURS(), colours))).child(apply).child(grid)
}

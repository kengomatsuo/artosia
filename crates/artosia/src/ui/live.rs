//! What the room sees, and the keys that act on it: Prev and Next, then the four states. The service's
//! page draws them under the Live picture; every other page has them in a bar at its foot.
//!
//! Keys of one kind are one size, and the size comes from the strip, never from a word, so every
//! language draws the same strip. Next is the wide one: it is pressed a hundred times for each press of
//! another. A lit key is a state that is on, named by what is then true (Black, Live), never by a verb.

use rune::{Color, Cursor, El, Tx, col, el, row, spacer, text};
use rune_kit::Kit;

use crate::state::{App, Tab};
use crate::strings as t;
use crate::theme::{self, icons, space, type_};
use crate::ui::widgets::{Tile, switch_key, tile};

/// The height of the bar under every page but the service's own.
pub const BAR: f32 = 84.0;
/// How many of another key's widths Next takes.
const NEXT: f32 = 2.0;

/// The width the keys have in the bar.
const KEYS: f32 = 520.0;

/// The six keys in one line, `high` points high in a strip `wide` points wide. `can_step` is false
/// where a step would start the service from a page that does not show it.
pub(crate) fn transport(s: &App, k: &Kit, wide: f32, high: f32, can_step: bool) -> El {
    // Prev, the four states, and Next at its own share, with a gap between each two.
    let each = (wide - 5.0 * space::S1) / (5.0 + NEXT);
    let has_logo = !s.settings.logo.is_empty();
    let mac = cfg!(target_os = "macos");
    let state = |label: &'static str, glyph: &'static rune::Icon, on: bool, key: &'static str| tile(label).icon(glyph).on(on, theme::warn(), Color::BLACK).keys(switch_key(key, mac)).height(high).fits(each);
    let step = |tile: Tile| tile.height(high).fits(each).disabled(!can_step);
    // On the last slide Next goes to another song, so it carries that song's name, as the keys beside Show do.
    let leaves = s.next_leaves_for();
    let help = if leaves.is_some() { t::BTN_NEXT_ITEM() } else { t::TIP_NEXT() };
    row()
        .key("transport")
        .w_full()
        .gap(space::S1)
        // Each arrow is the key that does the same, drawn as that key.
        .child(step(tile(t::BTN_PREV()).arrow_key(&icons::ARROW_UP).help(t::TIP_PREV())).build(k, |s, tx| {
            s.previous();
            crate::follow(s, tx);
            tx.blur();
        }))
        .child(
            step(tile(leaves.unwrap_or_else(|| t::BTN_NEXT().to_string())).arrow_key(&icons::ARROW_DOWN).primary().share(NEXT).keys("Space").help(help))
                .build(k, |s, tx| {
                    s.next();
                    crate::follow(s, tx);
                    tx.blur();
                })
                .key("next-key"),
        )
        .child(state(t::BTN_NO_TEXT(), &icons::NO_TEXT, s.text_hidden, "F1").help(t::BTN_CLEAR_TEXT()).build(k, |s, tx| {
            s.toggle_text();
            tx.blur();
        }))
        .child(
            state(t::BTN_BLACK(), &icons::BLACK_SCREEN, s.black, "F2")
                .help(t::STATE_BLACK())
                .build(k, |s, tx| {
                    s.toggle_black();
                    tx.blur();
                })
                .key("black-key"),
        )
        .child(state(t::BTN_LOGO(), &icons::BADGE, s.logo_on, "F3").disabled(!has_logo).help(if has_logo { t::STATE_LOGO() } else { t::LOGO_MISSING() }).build(k, |s, tx| {
            s.toggle_logo();
            tx.blur();
        }))
        // Lit red while the room sees the Live list; off, the projector shows none of it.
        .child(tile(t::LIVE()).icon(if s.on_air() { &icons::ON_AIR } else { &icons::OFF_AIR }).on(s.on_air(), theme::live(), theme::on_live()).keys(switch_key("F6", mac)).height(high).fits(each).help(t::TIP_LIVE()).build(k, |s, tx| {
            s.toggle_live();
            tx.blur();
        }))
}

/// The colour that says what the room sees of the Live list, and the ink on it: red while it is
/// seen, yellow while something hides it, none while nothing is live or the switch is off.
pub(crate) fn tally(s: &App) -> Option<(Color, Color)> {
    if s.live.is_none() || !s.on_air() {
        None
    } else if s.black || s.logo_on || s.text_hidden || s.join.is_some() {
        Some((theme::warn(), Color::BLACK))
    } else {
        Some((theme::live(), theme::on_live()))
    }
}

/// What the room sees, under a page that is not the service's: its picture, its name in the colour of
/// the moment, the slide after it, and the keys. A press on the name goes back to the service.
pub(crate) fn bar(s: &App, k: &Kit) -> El {
    let live = s.live.as_ref();
    let high = BAR - 2.0 * space::S2;
    let (fill, ink) = tally(s).unwrap_or((theme::surf().header, k.c.text_base));
    let title = live.map_or(t::LIVE_NOTHING(), |live| live.deck.title.as_str());
    let place = live.and_then(|live| live.deck.slides.get(live.index).map(|slide| slide.label.clone())).unwrap_or_default();
    let words = col()
        .key("live-bar-title")
        .role("button")
        .label(t::TAB_PLAN())
        .grow(1.0)
        .min_w(0.0)
        .h(high)
        .px(space::S3)
        .justify_center()
        .fill(fill)
        .cursor(Cursor::Pointer)
        .hover(k.c.hover)
        .on_press_tx(|s: &mut App, tx: &mut Tx| {
            s.open_tab(Tab::Plan);
            crate::follow(s, tx);
            tx.blur();
        })
        .child(row().w_full().gap(space::S2).center_y().child(text(t::LIVE()).font(type_::SMALL_STRONG).color(ink)).child(text(place).font(type_::SMALL).color(ink).truncate().min_w(0.0)).child(spacer()))
        .child(text(title.to_string()).font(type_::HEADING).color(ink).truncate());
    row()
        .key("live-bar")
        .w_full()
        .h(BAR)
        .px(space::S2)
        .gap(space::S2)
        .center_y()
        .fill(theme::surf().chrome)
        .child(super::shell::picture(s, &s.output_state(), (high * s.slide_shape().0 / s.slide_shape().1).round(), !s.on_air()))
        .child(words)
        .child(el().w(KEYS).child(transport(s, k, KEYS, high, live.is_some())))
}

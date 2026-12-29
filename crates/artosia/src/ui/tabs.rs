//! The rail down the window's left side, one plate per page of the program: the service, what the church
//! writes for it, how it looks on the wall, the church's own data, and the program's settings at the foot.
//! Ctrl Page Down and Ctrl Page Up walk the pages, as Excel walks its sheets.

use rune::{Cursor, El, Icon, Tx, col, icon, spacer, text};
use rune_kit::Kit;

use crate::guide::{Place, anchors};
use crate::palette::Command;
use crate::state::{App, Tab};
use crate::strings as t;
use crate::theme::{self, icons, size, space, type_};

pub fn name(tab: Tab) -> &'static str {
    match tab {
        Tab::Plan => t::TAB_PLAN(),
        Tab::Notices => t::CMD_ANNOUNCEMENTS(),
        Tab::Calendar => t::TAB_CALENDAR(),
        Tab::People => t::TAB_PEOPLE(),
        Tab::Giving => t::TAB_GIVING(),
        Tab::Look => t::BTN_LOOK(),
    }
}

pub fn glyph(tab: Tab) -> &'static Icon {
    match tab {
        Tab::Plan => &icons::PLAN,
        Tab::Notices => &icons::ANNOUNCE,
        Tab::Calendar => &icons::CALENDAR,
        Tab::People => &icons::PERSON,
        Tab::Giving => &icons::COIN,
        Tab::Look => &icons::PALETTE,
    }
}

/// The element key of a page's plate, for scripts and the tour.
pub fn key(tab: Tab) -> &'static str {
    match tab {
        Tab::Plan => "tab-plan",
        Tab::Notices => "tab-notices",
        Tab::Calendar => "tab-calendar",
        Tab::People => "tab-people",
        Tab::Giving => "tab-giving",
        Tab::Look => "tab-look",
    }
}

fn plate(k: &Kit, key: String, name: &str, glyph: &'static Icon, on: bool, press: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    let ink = if on { theme::on_accent() } else { k.c.text_muted };
    let plate = col().key(key).role("tab").label(name.to_string()).checked(on).w_full().h(58.0).px(2.0).gap(5.0).center().radius(k.radius.md).cursor(Cursor::Pointer).on_press_tx(press);
    let plate = if on { plate.fill(theme::accent()) } else { plate.hover(k.c.hover).press(k.c.pressed) };
    plate.child(icon(glyph, 20.0).color(ink).a11y_hidden()).child(text(name.to_string()).font(type_::TINY).color(if on { ink } else { k.c.text_base }).truncate().max_w(size::RAIL - 12.0).a11y_hidden())
}

pub fn rail(s: &App, k: &Kit) -> El {
    let settings = s.settings_page();
    let mut rail = col().key("tabs").role("tablist").w(size::RAIL).h_full().min_h(0.0).px(5.0).py(5.0).gap(space::S1).fill(theme::surf().chrome);
    for tab in Tab::ALL {
        rail = rail.child(plate(k, key(tab).to_string(), name(tab), glyph(tab), !settings && s.tab == tab, move |s, _| s.open_tab(tab)));
    }
    rail.child(spacer()).child(plate(k, anchors::mark(Command::Settings, Place::Bar, true, 1), t::BTN_SETTINGS(), &icons::SLIDERS, settings, |s, tx| s.open_settings(tx)))
}

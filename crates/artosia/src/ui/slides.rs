//! The start screen: what to do first, in words, with the ways in. It fills the Preview pane
//! while nothing is open.

use rune::{Cursor, El, Tx, col, icon, row, text};
use rune_kit::Kit;

use crate::palette::{Command, Scope};
use crate::state::App;
use crate::strings as t;
use crate::theme::{self, icons, space, type_};

/// One way in: a row across the pane, as the slides it will hold are.
fn way(k: &Kit, label: &'static str, detail: &'static str, glyph: &'static rune::Icon, press: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    row()
        .role("button")
        .label(label)
        .w_full()
        .h(46.0)
        .px(space::S3)
        .gap(space::S3)
        .center_y()
        .fill(theme::surf().raised)
        .hover(k.c.hover)
        .cursor(Cursor::Pointer)
        .child(icon(glyph, 18.0).color(k.c.text_base).a11y_hidden())
        .child(text(label).font(type_::TITLE).color(k.c.text_base).truncate().w(168.0))
        .child(text(detail).font(type_::BODY).color(k.c.text_muted).truncate().grow(1.0).min_w(0.0))
        .on_press_tx(press)
}

/// The ways in, under the pane's title ("What do you want to show?").
pub(crate) fn start(s: &App, k: &Kit) -> El {
    let marked = |way: El, command: Command| way.key(crate::guide::anchors::mark(command, crate::guide::Place::Panel, true, 1));
    let mut ways = col()
        .key("start")
        .w_full()
        .gap(2.0)
        .child(way(k, t::START_SONGS(), t::START_SONGS_DETAIL(), &icons::SONG, |s, _| s.open_palette(Scope::Songs, "")))
        .child(marked(way(k, t::START_BIBLE(), t::START_BIBLE_DETAIL(), &icons::BOOK, |s, _| s.run(Command::Bible)), Command::Bible))
        .child(marked(way(k, t::CMD_NEW_SONG(), t::START_NEW_DETAIL(), &icons::PLUS, |s, _| s.run(Command::NewSong)), Command::NewSong))
        .child(marked(way(k, t::CMD_WEB_SONGS(), t::START_WEB_DETAIL(), &icons::GLOBE, |s, _| s.run(Command::WebSongs)), Command::WebSongs))
        .child(way(k, t::CMD_ANNOUNCEMENTS(), t::START_ANNOUNCEMENTS_DETAIL(), &icons::ANNOUNCE, |s, _| {
            // With announcements written, the row opens them to show; with none, to write.
            if s.announcements.is_empty() { s.run(Command::Announcements) } else { s.open_announcements() }
        }));
    // The tour is offered last, while there is nothing else to do.
    // The tour is taken once; after it, this is the way to every lesson.
    ways = ways.child(if s.settings.toured { way(k, t::CMD_LESSONS(), t::CMD_LESSONS_DETAIL(), &icons::PLAY, |s, _| s.open_lessons()) } else { way(k, t::CMD_TOUR(), t::CMD_TOUR_DETAIL(), &icons::PLAY, |s, _| s.start_tour()) });
    // EasiSlides is brought over from the search ("import"), never offered here: the first
    // screen is for a church that starts with Artosia (owner, 2026-11-11).
    if s.songs.is_empty() {
        ways = ways.child(text(t::START_NO_SONGS()).font(type_::SMALL).color(k.c.text_muted).padding(space::S3));
    }
    ways
}

//! The Songs from the internet dialog (WEBDLG1): results on the left with their source, the
//! parsed words on the right as Artosia's own preview of sections, the credit and licence lines
//! under it, and Import on a button with its key. The page itself is never drawn.

use rune::{Cursor, El, Key, KeyEvent, Mods, ScrollSpec, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Dialog, Kit, ScrollBar, TextInput};

use super::widgets::{btn, divider, enter_key, section_chip, wrapped};
use crate::state::App;
use crate::strings as t;
use crate::theme::{self, icons, size, space, type_};
use crate::ui::motion::OverWindow;
use crate::web_songs::{Ready, Words};

const WIDTH: f32 = 920.0;
/// The results column; the preview takes the rest.
const LEFT: f32 = 340.0;
/// The height of the results and of the preview, which never change with what is in them.
const LIST: f32 = 340.0;
/// Two lines of small text under each column.
const NOTE: f32 = 36.0;
/// The chip column of the preview.
const CHIPS: f32 = 88.0;

/// Arrows walk the results, Enter asks at once, and Ctrl Enter imports, wherever the focus is in the dialog.
fn keys(s: &mut App, ev: &KeyEvent, _: &mut Tx) -> bool {
    match ev.key {
        Key::Enter if ev.mods.ctrl || ev.mods.cmd => s.web_import(),
        Key::Enter if ev.mods == Mods::default() => s.web_ask_now(),
        Key::Down => s.web_step(1),
        Key::Up => s.web_step(-1),
        _ => return false,
    }
    true
}

/// A result row takes the arrows too, and Enter presses it as it does anywhere.
fn row_keys(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match ev.key {
        Key::Down => s.web_step(1),
        Key::Up => s.web_step(-1),
        Key::Enter if ev.mods.ctrl || ev.mods.cmd => s.web_import(),
        _ => return enter_key(s, ev, tx),
    }
    true
}

/// Where a result is from, and its language when the source names it.
pub(super) fn from(found: &artosia_lyrics::Found) -> String {
    let source = t::suggest_web("", &found.source);
    if found.lang.is_empty() { source } else { format!("{source}, {}", artosia_core::languages::name(&found.lang, t::language_code())) }
}

fn result(k: &Kit, at: usize, found: &artosia_lyrics::Found, picked: bool) -> El {
    let detail = if found.source == artosia_lyrics::PASTED { t::WEB_PASTED().to_string() } else { from(found) };
    row()
        .key(format!("web-result-{at}"))
        .role("option")
        .label(found.title.clone())
        .w_full()
        .h(size::RESULT)
        .px(space::S3)
        .gap(space::S3)
        .center_y()
        .radius(k.radius.md)
        .fill(if picked { k.c.layer_04 } else { rune::Color::TRANSPARENT })
        .hover(k.c.hover)
        .focusable(true)
        .on_key(row_keys)
        .cursor(Cursor::Pointer)
        .child(icon(&icons::SONG, 16.0).color(k.c.text_muted).a11y_hidden())
        .child(col().min_w(0.0).grow(1.0).child(text(found.title.clone()).font(if picked { type_::BODY_STRONG } else { type_::BODY }).color(k.c.text_base).truncate()).child(text(detail).font(type_::SMALL).color(k.c.text_muted).truncate()))
        .on_press(move |s: &mut App| s.web_choose(at))
}

fn centred(k: &Kit, key: &'static str, words: String, warn: bool) -> El {
    col().key(key).w_full().h_full().center().padding(space::S4).child(wrapped(words).font(type_::BODY).color(if warn { theme::warn_ink() } else { k.c.text_muted }).wrap())
}

/// The results, or the one sentence that says why there are none.
fn results(s: &App, k: &Kit) -> El {
    let Some(web) = s.web.as_ref() else { return el() };
    let inside = if !web.found.is_empty() {
        let mut rows = col().key("web-results").role("listbox").label(t::SEARCH_RESULTS()).w_full().padding(space::S1).gap(2.0).scroll(ScrollSpec { stick_bottom: false }).scroll_edge_fade(size::FADE);
        for (at, found) in web.found.iter().enumerate() {
            rows = rows.child(result(k, at, found, web.picked == Some(at)));
        }
        col().w_full().h_full().min_h(0.0).child(rows.scroll_bar(k))
    } else if web.typed().is_empty() {
        centred(k, "web-hint", t::WEB_TYPE_HINT().to_string(), false)
    } else if web.searching {
        centred(k, "web-searching", t::WEB_SEARCHING().to_string(), false)
    } else if s.titles.index.is_some() {
        centred(k, "web-nothing", t::WEB_NOTHING().to_string(), false)
    } else if let Some(problem) = s.titles.problem.clone().filter(|_| !s.titles.reading) {
        centred(k, "web-problem", problem, true)
    } else {
        centred(k, "web-first", t::WEB_LIST_LOADING().to_string(), false)
    };
    col().key("web-list").w_full().h(LIST).radius(k.radius.lg).fill(k.c.layer_02).clip_rounded(k.radius.lg).child(inside)
}

/// Under the results, while the first reading still brings titles: a song that is missing may come.
fn status(s: &App, k: &Kit) -> El {
    let note = col().key("web-status").w_full().h(NOTE).min_h(0.0);
    if s.titles.reading && s.titles.index.as_ref().is_some_and(|index| !index.whole()) {
        return note.child(wrapped(t::WEB_LIST_LOADING()).font(type_::SMALL).color(k.c.text_muted).wrap());
    }
    note
}

/// A part no page names: outlined, as the editor draws a mark it only proposes, and a press turns it.
fn guessed_chip(k: &Kit, at: usize, tag: artosia_core::song::Tag) -> El {
    let ink = theme::ink_of(artosia_slides::stage::group_color(artosia_core::deck::tag_group(tag)));
    let turn = if tag.kind == artosia_core::song::SectionKind::Chorus { t::WEB_MAKE_VERSE() } else { t::WEB_MAKE_CHORUS() };
    let name = t::section_label(tag);
    el().key(format!("web-part-{at}"))
        .role("button")
        .label(format!("{name}, {turn}"))
        .px(7.0)
        .h(20.0)
        .center()
        .radius(2.0)
        .border(1.0, ink.alpha(0.6))
        .hover(k.c.hover)
        .cursor(Cursor::Pointer)
        .help(turn)
        .focusable(true)
        .on_key(enter_key)
        .on_press(move |s: &mut App| s.web_part(at))
        .child(text(name).font(type_::TINY).color(ink).a11y_hidden())
}

/// One section: its chip and its lines, as the slides will carry them.
fn section(k: &Kit, at: usize, section: &artosia_core::song::Section, guessed: bool) -> El {
    let mut lines = col().min_w(0.0).grow(1.0);
    for line in &section.lines {
        lines = lines.child(wrapped(line.clone()).font(type_::BODY).color(k.c.text_base).wrap());
    }
    row().key(format!("web-section-{at}")).w_full().gap(space::S3).child(el().w(CHIPS).child(if guessed { guessed_chip(k, at, section.tag) } else { section_chip(section.tag) })).child(lines)
}

/// What was spelt anew, on one line, and the way back to the page's own spelling.
fn spelling(k: &Kit, ready: &Ready) -> El {
    let told = ready.fixes.iter().map(|fix| format!("{} \u{2192} {}", fix.was, fix.now)).collect::<Vec<_>>().join(", ");
    let turn = if ready.as_written { t::WEB_MEND_SPELLING() } else { t::WEB_AS_WRITTEN() };
    row()
        .key("web-spelling")
        .w_full()
        .gap(space::S2)
        .center_y()
        .child(text(told).font(type_::SMALL).color(if ready.as_written { k.c.text_faint } else { k.c.text_muted }).truncate().min_w(0.0).grow(1.0))
        .child(btn(turn).small().ghost().focusable().build(k, |s, _| s.web_spelling()).key("web-spelling-turn"))
}

/// Other copies offered under a song at most: one line of buttons.
const MOST_COPIES: usize = 3;

fn preview_of(k: &Kit, ready: &Ready, copies: &[artosia_lyrics::Found]) -> El {
    let fetched = &ready.fetched;
    let mut head = col().w_full().px(space::S3).pt(space::S3).pb(space::S2).child(text(ready.song.title.clone()).font(type_::BODY_STRONG).color(k.c.text_base).truncate());
    if !ready.song.author.is_empty() {
        head = head.child(text(ready.song.author.clone()).font(type_::SMALL).color(k.c.text_muted).truncate());
    }
    if !ready.fixes.is_empty() {
        head = head.child(spelling(k, ready));
    }
    let mut sections = col().key("web-sections").role("list").w_full().px(space::S3).py(space::S2).gap(space::S3);
    for (at, one) in ready.sections.iter().enumerate() {
        sections = sections.child(section(k, at, one, ready.guessed));
    }
    // The same title at other sources: a name twice is two pages of one source.
    let mut others = row().key("web-others").w_full().gap(space::S2).center_y().child(text(t::WEB_OTHERS()).font(type_::SMALL).color(k.c.text_muted));
    for (at, copy) in copies.iter().take(MOST_COPIES).enumerate() {
        let before = copies[..at].iter().filter(|other| other.source == copy.source).count();
        let name = if before == 0 { copy.source.clone() } else { format!("{} {}", copy.source, before + 1) };
        others = others.child(btn(name).small().ghost().focusable().build(k, move |s, _| s.web_turn(at)).key(format!("web-other-{at}")));
    }
    let scrolling = col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).scroll_edge_fade(size::FADE).child(sections).scroll_bar(k);
    let mut credit = col()
        .key("web-credit")
        .w_full()
        .px(space::S3)
        .py(space::S2)
        .gap(2.0)
        .child(wrapped(t::words_from(&fetched.source)).font(type_::SMALL).color(k.c.text_muted).wrap())
        .child(text(fetched.url.clone()).font(type_::SMALL).color(k.c.text_faint).truncate());
    if !copies.is_empty() {
        credit = credit.child(others);
    }
    col().w_full().h_full().min_h(0.0).child(head).child(scrolling).child(divider(k)).child(credit)
}

/// Artosia's own preview of the picked song, never the page.
fn preview(s: &App, k: &Kit) -> El {
    let Some(web) = s.web.as_ref() else { return el() };
    let inside = match &web.words {
        Words::Nothing => centred(k, "web-pick", t::WEB_PICK_HINT().to_string(), false),
        Words::Loading => centred(k, "web-getting", t::SUGGEST_FETCHING().to_string(), false),
        Words::Failed(why) => centred(k, "web-failed", why.clone(), true),
        Words::Ready(ready) => preview_of(k, ready, web.pick().map_or(&[][..], |found| &found.others[..])),
    };
    col().key("web-preview").w_full().h(LIST).radius(k.radius.lg).fill(k.c.layer_02).clip_rounded(k.radius.lg).child(inside)
}

pub fn view(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(web) = s.web.as_ref() else { return };
    let field = TextInput::new(&web.query)
        .width(None)
        .label(t::CMD_WEB_SONGS())
        .placeholder(t::WEB_FIELD())
        .leading_icon(&rune_kit::glyphs::SEARCH)
        .on_edit(|s: &mut App| match s.web.as_mut() {
            Some(web) => &mut web.query,
            None => &mut s.spare_edit,
        })
        .on_change(|s: &mut App, _: &mut Tx| s.web_typed())
        .on_key(keys)
        .build(k)
        .key("web-field")
        .autofocus();
    let left = col().key("web-left").w(LEFT).gap(space::S2).child(field).child(results(s, k)).child(status(s, k));
    let right = col().key("web-right").grow(1.0).min_w(0.0).gap(space::S2).child(preview(s, k)).child(wrapped(t::WEB_LICENCE()).key("web-licence").font(type_::SMALL).color(k.c.text_faint).wrap().h(NOTE));
    let body = row().key("web-form").w_full().px(space::S4).pb(space::S3).gap(space::S4).child(left).child(right);
    let typed = web.typed();
    let can_search = !typed.is_empty() && !typed.to_ascii_lowercase().starts_with("http");
    let words = typed.to_string();
    let browser = btn(t::WEB_BROWSER()).icon(&icons::GLOBE).help(t::WEB_BROWSER_HELP()).disabled(!can_search).focusable().build(k, move |_, tx| {
        // The address is built here from a fixed https host, so it always passes the check.
        let _ = tx.open_url(&crate::web_songs::browser_search(&words));
    });
    let go = btn(t::WEB_IMPORT()).icon(&icons::IMPORT).primary().hint(t::KEY_IMPORT()).disabled(!web.ready()).focusable().build(k, |s, _| s.web_import()).key("web-go");
    let foot = row()
        .w_full()
        .px(space::S4)
        .py(space::S3)
        .gap(space::S2)
        .center_y()
        .child(browser.key("web-browser"))
        .child(spacer())
        .child(btn(t::BTN_CANCEL()).hint("Esc").focusable().build(k, |s, _| s.close_web_songs()).key("web-cancel"))
        .child(go);
    Dialog::new("web-songs-dialog", t::CMD_WEB_SONGS())
        .open(true)
        .width(WIDTH)
        .fit()
        .on_close(|s: &mut App| s.close_web_songs())
        .child(col().w_full().child(el().w_full().px(space::S4).pb(space::S3).child(crate::ui::tour::help_row(k, crate::guide::lessons::Feature::WebSongs))).child(body).child(divider(k)).child(foot))
        .show(k, layer);
}

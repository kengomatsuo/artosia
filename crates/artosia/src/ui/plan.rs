//! The rows of today's plan, in the order it will be shown. The shell draws the column.

use std::rc::Rc;

use artosia_core::plan::{Clears, PlanEntry, PlanItem, RunEnd};
use rune::{Anim, Color, Cursor, Drag, El, Key, Phase, ScrollSpec, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Dialog, Kit, Menu, MenuItem, ScrollBar, TextInput};

use crate::palette::Scope;
use crate::run::Pick;
use crate::state::{App, DropPane, PlanDrag};
use crate::strings as t;
use crate::theme::{self, icons, size, space, type_};
use crate::ui::motion::OverWindow;
use crate::ui::widgets::{btn, keycaps, state_pill};

pub(crate) fn entry_icon(entry: &PlanEntry) -> &'static rune::Icon {
    match entry {
        PlanEntry::Song { .. } => &icons::SONG,
        PlanEntry::Passage { .. } => &icons::BOOK,
        PlanEntry::Announcements => &icons::ANNOUNCE,
        PlanEntry::Heading { .. } => &icons::HEADING,
        PlanEntry::Video { .. } => &icons::CAMERA,
        PlanEntry::Audio { .. } => &icons::SPEAKER,
        PlanEntry::Scene { .. } => &icons::LAYERS,
        PlanEntry::Slides { .. } => &icons::SCREEN,
    }
}

/// A colour per kind of rundown item, so a video, a sound and a scene read apart at a glance.
fn kind_ink(entry: &PlanEntry) -> Option<Color> {
    let group = match entry {
        PlanEntry::Video { .. } => 2,
        PlanEntry::Audio { .. } => 3,
        PlanEntry::Scene { .. } => 5,
        PlanEntry::Slides { .. } => 1,
        _ => return None,
    };
    Some(theme::ink_of(artosia_slides::stage::group_color(group)))
}

/// The file's own name, for the line under a video's or sound's title.
fn file_name(path: &str) -> String {
    std::path::Path::new(path).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

/// A divider of the plan: the name of a part of the service, with a rule drawn on to the
/// column's edge and room above it, so the items under it read as its own (owner, 2026-11-11:
/// "I can't differentiate well enough the categories like firman and pujian, with the contents
/// of them"). It was a row like any other: the same grip, the same dots, grey words. Its grip
/// and its menu now come under the pointer only, and the items it holds are set in from it.
pub(crate) fn heading_row(s: &App, k: &Kit, item: &PlanItem, menu: El) -> El {
    row()
        .key(format!("plan-{}", item.id))
        .w_full()
        .h(HEADING)
        .pl(space::S2)
        .pr(space::S3)
        .pt(10.0)
        .gap(space::S2)
        .center_y()
        .hover_group()
        .child(text(s.entry_title(&item.entry)).font(type_::SMALL_STRONG).color(k.c.text_base).truncate())
        .child(el().h(1.0).grow(1.0).min_w(space::S3).fill(k.c.border_base).a11y_hidden())
        // Out of the row's flow, over the end of the rule, so the rule runs to the edge at rest.
        .child(row().pin(None, Some(8.0), Some(0.0), None).h(26.0).pl(space::S2).gap(space::S1).center_y().fill(theme::surf().side).group_opacity(0.0, 1.0).child(grip(k)).child(menu))
}

/// The dots that say a row can be carried (owner, 2026-11-11: "Where's the drag handler?"). The whole
/// row drags; they come under the pointer, over the row's number.
fn grip(k: &Kit) -> El {
    icon(&icons::GRIP, 14.0).color(k.c.text_faint).help(t::PLAN_DRAG())
}

/// The item's place in the service, large as on a hymn board, so "we are at four of seven" is read across
/// the room; the grip takes its place under the pointer.
fn board(s: &App, k: &Kit, id: u64, ink: Color) -> El {
    let place = s.plan.items.iter().filter(|item| !item.entry.is_heading()).position(|item| item.id == id).map_or(String::new(), |at| (at + 1).to_string());
    let over = || el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center();
    el().size(26.0, 26.0).a11y_hidden().child(over().child(text(place).font(type_::BOARD).color(ink)).group_opacity(1.0, 0.0)).child(over().child(grip(k)).group_opacity(0.0, 1.0))
}

/// Whether Tab would bring this plan item into Preview now. An editor uses Tab for its fields.
fn tab_opens(s: &App, id: u64) -> bool {
    s.editor.is_none() && s.notices.is_none() && s.walk_target(true) == Some(id)
}

pub(crate) fn item_row(s: &App, k: &Kit, item: &PlanItem, menu: El, inside: bool) -> El {
    let id = item.id;
    let open = s.open.as_ref().is_some_and(|open| open.item == Some(id));
    let live = s.live.as_ref().is_some_and(|live| live.item == Some(id));
    let missing = s.entry_is_missing(&item.entry);
    // The row of what is live wears the head of Live: red while the room sees it, yellow while hidden.
    let tally = crate::ui::live::tally(s).filter(|_| live);
    let ink = tally.map_or(if missing { k.c.text_muted } else { k.c.text_base }, |(_, ink)| ink);
    let faint = tally.map_or(k.c.text_muted, |(_, ink)| ink);
    let body = row()
        .key(format!("plan-{id}"))
        .role("listitem")
        .label(s.entry_title(&item.entry))
        .w_full()
        .h(size::ROW)
        // An item under a divider is set in from it, as a line under its heading.
        .pl(if inside { space::S2 + INSET } else { space::S2 })
        .pr(space::S3)
        .gap(space::S2)
        .center_y()
        .radius(k.radius.md)
        .fill(tally.map_or(if open { k.c.layer_03 } else { rune::Color::TRANSPARENT }, |(fill, _)| fill))
        .hover_group()
        .child(board(s, k, id, if open { ink } else { faint }))
        .child(icon(entry_icon(&item.entry), 16.0).color(if tally.is_some() { ink } else { kind_ink(&item.entry).unwrap_or(k.c.text_muted) }).a11y_hidden())
        .children(progress_line(s, k, id))
        .child({
            // The title has the row's whole width. Where the song begins is a small line under
            // it, in the section's colour: beside the title it took the room the name needs.
            let title = text(s.entry_title(&item.entry)).font(if open { type_::BODY_STRONG } else { type_::BODY }).color(ink).truncate();
            match s.entry_start(&item.entry).filter(|_| !missing) {
                _ if item.entry.media_key().is_some() || matches!(item.entry, PlanEntry::Slides { .. }) => rune::col().grow(1.0).min_w(0.0).child(title).child(run_line(k, &item.entry)),
                Some(tag) => {
                    let color = if tally.is_some() { ink } else { theme::ink_of(artosia_slides::stage::group_color(artosia_core::deck::tag_group(tag))) };
                    let begins = row().gap(3.0).center_y().child(icon(&icons::PLAY, 9.0).color(color).a11y_hidden()).child(text(t::section_label(tag)).font(type_::TINY).color(color).truncate());
                    rune::col().grow(1.0).min_w(0.0).child(title).child(begins)
                }
                None => rune::col().grow(1.0).min_w(0.0).child(title),
            }
        });
    if missing {
        // An entry that cannot be shown says so in words across the row, not by a cursor.
        let word = if item.entry.media_key().is_some() || matches!(item.entry, PlanEntry::Slides { .. }) { t::RUN_MISSING() } else { t::PLAN_MISSING() };
        return body.child(state_pill(word, theme::warn(), rune::Color::BLACK)).child(menu);
    }
    // A song marked to begin at one of its parts shows that part's chip, as the lists draw it.
    let mut body = body;
    if let Some(tag) = s.entry_start(&item.entry) {
        body = body.label(format!("{}, {}", s.entry_title(&item.entry), t::starts_chip(&t::section_label(tag))));
    }
    // The live row says so with its whole width; the lamp at its end breathes on the beat, and the menu's
    // button takes its place under the pointer (owner, 2026-11-11).
    let slot = if live {
        let open_menu = s.plan_menu == Some(id);
        let lamp = if s.on_air() { &icons::ON_AIR } else { &icons::OFF_AIR };
        el().size(26.0, 26.0)
            .child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().child(icon(lamp, 14.0).color(ink).layer_opacity(s.beat_glow(s.clock))).group_opacity(if open_menu { 0.0 } else { 1.0 }, 0.0).help(t::LIVE()))
            .child(menu)
    } else if tab_opens(s, id) {
        // The row Tab opens says so itself, where its menu button is; the button takes the
        // key's place under the pointer (owner, 2026-11-11: a key on the row helps, a list of
        // keys at the bottom does not).
        let open_menu = s.plan_menu == Some(id);
        el().size(30.0, 26.0).child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().child(keycaps(k, "Tab", None)).group_opacity(if open_menu { 0.0 } else { 1.0 }, 0.0)).child(menu)
    } else {
        menu
    };
    body.child(slot)
        .hover(k.c.hover)
        .cursor(Cursor::Pointer)
        .on_press_tx(move |s: &mut App, tx: &mut Tx| {
            // The press that ends a drag put the row down; it opens nothing.
            if std::mem::take(&mut s.plan_dropped) {
                return;
            }
            // A click brings the item into Preview and never onto the projector.
            s.open_plan_item(id);
            tx.blur();
        })
        // A double-click shows it, as in EasiSlides; the Live switch still decides whether the
        // projector draws it (GESTURES1).
        .on_double_press(move |s: &mut App| {
            if s.settings.double_click_shows {
                s.show_plan_item(id);
            }
        })
}

/// The line under a rundown item's title: a video's or sound's file, and the layers a scene holds.
fn run_line(k: &Kit, entry: &PlanEntry) -> El {
    match entry {
        PlanEntry::Scene { background, video, music, logo, .. } => {
            let mut layers = row().gap(space::S2).center_y().h(14.0);
            for (held, glyph) in [(!background.is_empty(), &icons::IMAGE), (video.is_some(), &icons::CAMERA), (music.is_some(), &icons::SPEAKER), (*logo, &icons::BADGE)] {
                layers = layers.children(held.then(|| icon(glyph, 11.0).color(k.c.text_muted).a11y_hidden()));
            }
            layers
        }
        PlanEntry::Slides { slides, .. } => text(t::slides(slides.len())).font(type_::TINY).color(k.c.text_muted).truncate().min_w(0.0),
        other => text(other.files().first().map(|path| file_name(path)).unwrap_or_default()).font(type_::TINY).color(k.c.text_muted).truncate().min_w(0.0),
    }
}

/// How far the live item has played, a thin line on the foot of its row.
fn progress_line(s: &App, k: &Kit, id: u64) -> Option<El> {
    let live = s.live.as_ref().is_some_and(|live| live.item == Some(id));
    let fraction = s.media_progress(id).filter(|_| live)?;
    // The line runs the plan column's width less the list's and the row's padding.
    let length = s.plan_width() - 4.0 * space::S2;
    let fill = el().w((length * fraction).round()).h(2.0).radius(1.0).fill(theme::accent());
    Some(el().key(format!("plan-progress-{id}")).pin(Some(space::S2), None, Some(space::S2), Some(1.0)).h(2.0).radius(1.0).fill(k.c.layer_03).a11y_hidden().child(fill))
}

/// A rundown item's row: the item's own line, and under it what it does at its end and how loud
/// it is, or for a scene opened here its layers and what it clears.
pub(crate) fn run_item(s: &App, k: &Kit, item: &PlanItem, menu: El, inside: bool) -> El {
    let id = item.id;
    let open = s.open.as_ref().is_some_and(|open| open.item == Some(id));
    let live = s.live.as_ref().is_some_and(|live| live.item == Some(id));
    let left = space::S2 + 34.0 + if inside { INSET } else { 0.0 };
    let mut stack = col().w_full().radius(k.radius.md).fill(if open { k.c.layer_03 } else { Color::TRANSPARENT }).child(item_row(s, k, item, menu, inside));
    match &item.entry {
        PlanEntry::Video { end, volume, .. } | PlanEntry::Audio { end, volume, .. } => {
            let mut line = row().key(format!("plan-run-{id}")).w_full().h(CONTROLS).pl(left).pr(space::S3).gap(2.0).center_y();
            for (to, glyph, words) in [(RunEnd::Stop, &icons::STOP, t::RUN_END_STOP()), (RunEnd::Loop, &icons::LOOP, t::RUN_END_LOOP()), (RunEnd::Next, &icons::ARROW_DOWN, t::RUN_END_NEXT())] {
                line = line.child(end_toggle(k, id, to, glyph, words, *end == to));
            }
            // The slider gives way in a narrow column, so the number after it is never cut.
            let taken = 2.0 * space::S2 + left + space::S3 + 3.0 * 22.0 + 6.0 * 2.0 + space::S2 + space::S1 + 30.0;
            let slider = (s.plan_width() - taken).clamp(40.0, SLIDER);
            stack = stack.child(
                line.child(el().w(space::S2))
                    .child(volume_slider(k, format!("plan-volume-{id}"), *volume, slider, move |s, to| s.set_run_volume(id, to)))
                    .child(el().w(space::S1))
                    .child(text(format!("{volume}%")).font(type_::TINY.features("'tnum' 1")).color(k.c.text_muted).w(30.0).a11y_hidden()),
            );
        }
        PlanEntry::Slides { play, .. } if cfg!(windows) => stack = stack.child(play_switch(k, id, left, *play)),
        PlanEntry::Scene { background, video, music, logo, clears, .. } if open || live => {
            let layer = |glyph: &'static rune::Icon, name: &'static str, value: String| {
                row()
                    .w_full()
                    .h(LAYER)
                    .pl(left)
                    .pr(space::S3)
                    .gap(space::S2)
                    .center_y()
                    .child(icon(glyph, 12.0).color(k.c.text_muted).a11y_hidden())
                    .child(text(name).font(type_::SMALL).color(k.c.text_base))
                    .child(rune::spacer())
                    .child(text(value).font(type_::TINY).color(k.c.text_muted).truncate().min_w(0.0))
            };
            let mut layers = col().key(format!("plan-layers-{id}")).w_full();
            if !background.is_empty() {
                layers = layers.child(layer(&icons::IMAGE, t::RUN_LAYER_BACKGROUND(), file_name(background)));
            }
            if let Some(clip) = video {
                layers = layers.child(layer(&icons::CAMERA, t::RUN_LAYER_VIDEO(), file_name(&clip.path)));
            }
            if let Some(clip) = music {
                layers = layers.child(layer(&icons::SPEAKER, t::RUN_LAYER_MUSIC(), file_name(&clip.path)));
            }
            if *logo {
                layers = layers.child(layer(&icons::BADGE, t::RUN_LAYER_LOGO(), String::new()));
            }
            stack = stack.child(layers).child(clears_line(k, left, clears)).child(el().h(PAD));
        }
        _ => {}
    }
    stack
}

/// What a scene takes away when its video ends, as small chips under a line that says so.
fn clears_line(k: &Kit, left: f32, clears: &Clears) -> El {
    let chip = |name: &str| row().h(20.0).px(6.0).center_y().radius(6.0).fill(k.c.layer_03).child(text(name.to_string()).font(type_::TINY).color(k.c.text_base));
    let mut chips = row().key("plan-clears").w_full().h(CLEARS_CHIPS).pl(left).pr(space::S3).gap(space::S1).center_y();
    for (on, name) in [(clears.video, t::RUN_LAYER_VIDEO()), (clears.music, t::RUN_LAYER_MUSIC()), (clears.logo, t::RUN_LAYER_LOGO())] {
        chips = chips.children(on.then(|| chip(name)));
    }
    if clears.none() {
        chips = chips.child(text(t::RUN_CLEARS_NONE()).font(type_::TINY).color(k.c.text_muted));
    }
    col().w_full().child(row().w_full().h(CLEARS_LABEL).pl(left).pr(space::S3).center_y().child(text(t::RUN_CLEARS()).font(type_::TINY).color(k.c.text_muted).truncate().min_w(0.0))).child(chips)
}

/// Whether the installed PowerPoint plays the slides, with their animations and films.
fn play_switch(k: &Kit, id: u64, left: f32, on: bool) -> El {
    let ink = if on { theme::on_accent() } else { k.c.text_muted };
    let chip = row()
        .key(format!("plan-play-{id}"))
        .role("checkbox")
        .label(t::DECK_PLAY())
        .checked(on)
        .h(22.0)
        .px(6.0)
        .gap(space::S1)
        .center_y()
        .radius(k.radius.sm)
        .fill(if on { theme::accent() } else { k.c.layer_03 })
        .hover(k.c.hover)
        .cursor(Cursor::Pointer)
        .help(t::DECK_PLAY_HELP())
        .child(icon(&icons::PLAY, 11.0).color(ink).a11y_hidden())
        .child(text(t::DECK_PLAY()).font(type_::SMALL).color(ink).truncate().min_w(0.0).a11y_hidden())
        .on_press(move |s: &mut App| s.set_deck_play(id, !on));
    row().w_full().h(CONTROLS).pl(left).pr(space::S3).center_y().child(chip)
}

/// One of the three things an item can do at its end, lit when it is the one set.
fn end_toggle(k: &Kit, id: u64, to: RunEnd, glyph: &'static rune::Icon, words: &'static str, on: bool) -> El {
    el().key(format!("plan-end-{id}-{}", to as u8))
        .role("radio")
        .label(words)
        .checked(on)
        .size(22.0, 22.0)
        .radius(k.radius.sm)
        .center()
        .fill(if on { theme::accent() } else { Color::TRANSPARENT })
        .hover(k.c.hover)
        .cursor(Cursor::Pointer)
        .help(words)
        .child(icon(glyph, 14.0).color(if on { theme::on_accent() } else { k.c.text_muted }).a11y_hidden())
        .on_press(move |s: &mut App| s.set_run_end(id, to))
}

/// The level of a video or sound, dragged or moved with the arrows, 0 to 100.
pub(crate) fn volume_slider(k: &Kit, key: String, volume: u8, width: f32, set: impl Fn(&mut App, u8) + Clone + 'static) -> El {
    let fraction = f32::from(volume.min(100)) / 100.0;
    let thumb = 14.0;
    let on_key = set.clone();
    el().key(key)
        .role("slider")
        .label(t::RUN_VOLUME())
        .range_value(f64::from(volume), 0.0, 100.0)
        .size(width, 18.0)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .child(el().absolute(0.0, 7.0).size(width, 4.0).radius(2.0).fill(k.c.layer_03).border(1.0, k.c.border_base).a11y_hidden())
        .child(el().absolute(0.0, 7.0).size((width * fraction).max(2.0), 4.0).radius(2.0).fill(theme::accent()).a11y_hidden())
        .child(el().absolute(((width - thumb) * fraction).round(), 2.0).size(thumb, thumb).radius(thumb / 2.0).fill(Color::WHITE).shadow(1.0, 3.0, Color::BLACK.alpha(0.4)).a11y_hidden())
        .on_drag(move |s: &mut App, drag: &mut Drag, tx: &mut Tx| {
            if drag.phase != Phase::Up && drag.w > 0.0 {
                set(s, (drag.x / drag.w * 100.0).round().clamp(0.0, 100.0) as u8);
            }
            // The keys are the projector's again once the slider is let go.
            if drag.phase == Phase::Up {
                tx.blur();
            }
        })
        .on_key(move |s: &mut App, ev: &rune::KeyEvent, _: &mut Tx| {
            let step: i16 = match ev.key {
                Key::Left | Key::Down => -5,
                Key::Right | Key::Up => 5,
                _ => return false,
            };
            on_key(s, (i16::from(volume) + step).clamp(0, 100) as u8);
            true
        })
}

const HEADING: f32 = 38.0;
/// A video's or sound's second line, a scene's layer, and the lines under a scene's layers.
const CONTROLS: f32 = 30.0;
const LAYER: f32 = 24.0;
const CLEARS_LABEL: f32 = 18.0;
const CLEARS_CHIPS: f32 = 26.0;
const PAD: f32 = 4.0;
/// The volume slider's longest, under a title.
const SLIDER: f32 = 84.0;
/// Points an item under a divider is set in from it.
const INSET: f32 = 10.0;
/// Points between two rows of the plan.
const GAP: f32 = 2.0;
/// Points the pointer travels before a press on a row becomes a drag, as in the kit's lists.
const SLOP: f32 = 4.0;
/// Points sideways past which a carried row leaves the list and follows the pointer.
const OUT: f32 = 40.0;

fn out_of_list(drag: &PlanDrag) -> bool {
    drag.over.is_some() || drag.dx.abs() > OUT
}

/// The card that follows the pointer while a plan item is carried out of the list: its title,
/// over everything, a little below and right of the pointer.
fn ghost(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(drag) = s.plan_drag.filter(out_of_list) else { return };
    let Some((px, py)) = drag.pointer else { return };
    let Some(item) = s.plan.items.iter().find(|item| item.id == drag.id) else { return };
    let title = s.entry_title(&item.entry);
    layer.push(el().key("plan-ghost").absolute(px + 12.0, py + 10.0).a11y_hidden().child(
        row().gap(space::S2).center_y().px(space::S3).py(space::S2).radius(k.radius.md).fill(theme::surf().raised).border(1.0, theme::accent()).child(text(title).font(type_::BODY_STRONG).color(k.c.text_base).max_w(260.0).truncate()),
    ));
}

/// Where a plan row carried `dy` points from place `from` would land.
pub(crate) fn drop_place(from: usize, dy: f32, heights: &[f32]) -> usize {
    crate::ui::widgets::drop_place(from, dy, heights, GAP)
}

/// How far a plan row sits from its place during a carry.
fn drag_shift(drag: &PlanDrag, at: usize, heights: &[f32]) -> f32 {
    crate::ui::widgets::carried_shift(drag.from, drag.to, drag.dy, at, heights, GAP)
}

/// Makes a plan row something the pointer can carry to another place (owner, 2026-11-10:
/// "the plan items why can't be dragged for reordering?"). After the kit's `Reorder`, whose
/// own methods are private to the kit and take every row to be one height.
fn draggable(s: &App, body: El, id: u64, at: usize, heights: &Rc<[f32]>) -> El {
    let mut body = body;
    if let Some(drag) = s.plan_drag.filter(|drag| drag.from < heights.len()) {
        // Carried out of the list, the row stays faint in its place and a card follows the
        // pointer (`ghost`), since the list clips what leaves it.
        if drag.id == id && out_of_list(&drag) {
            body = body.opacity(0.4);
        } else {
            body = body.offset(0.0, drag_shift(&drag, at, heights)).offset_motion(crate::ui::motion::ASIDE);
        }
        if drag.id == id {
            // The carried row follows the pointer exactly, opaque, over the rows it passes.
            body = body.raise().offset_motion(Anim::INSTANT).fill(theme::surf().raised).border(1.0, theme::surf().edge);
        }
    }
    let heights = heights.clone();
    // Where the row and the two panes were last drawn, in window points, to tell which pane the
    // pointer is over while the row is carried.
    let row_at = rune::memo::window_layout(&format!("plan-{id}"));
    let panes = [(DropPane::Preview, rune::memo::window_layout("slide")), (DropPane::Live, rune::memo::window_layout("live-slide"))];
    body.on_drag(move |s: &mut App, drag: &mut Drag, tx: &mut Tx| match drag.phase {
        Phase::Down => s.plan_dropped = false,
        Phase::Move => {
            if s.plan_drag.is_none() && drag.dy.abs() < SLOP && drag.dx.abs() < SLOP {
                return;
            }
            // The rows it passes spring aside.
            tx.animated();
            s.plan_menu = None;
            // The press point in the row plus the travel: the row itself moves while carried.
            let pointer = row_at.map(|[x, y, _, _]| (x + drag.start_x + drag.dx, y + drag.start_y + drag.dy));
            // The press's own place is kept from the first move, before the row is offset.
            let pointer = s.plan_drag.and_then(|held| held.pointer.map(|(px, py)| (px - held.dx + drag.dx, py - held.dy + drag.dy))).or(pointer);
            let over = pointer.and_then(|(px, py)| panes.iter().find(|(_, rect)| rect.is_some_and(|[x, y, w, h]| px >= x && px < x + w && py >= y && py < y + h)).map(|(pane, _)| *pane));
            s.plan_drag = Some(PlanDrag { id, from: at, to: if over.is_some() { at } else { drop_place(at, drag.dy, &heights) }, dy: drag.dy, dx: drag.dx, pointer, over });
        }
        Phase::Up => s.drop_plan_row(drag.cancelled()),
    })
}

pub(crate) fn row_menu(s: &App, k: &Kit, item: &PlanItem, at: usize, layer: &mut Vec<El>) -> El {
    let id = item.id;
    let open = s.plan_menu == Some(id);
    // The live item's button waits under its dot, and the next item's under its key.
    // A divider's button comes under the pointer only, so a divider never looks like an item.
    let rest = if s.live.as_ref().is_some_and(|live| live.item == Some(id)) || tab_opens(s, id) || item.entry.is_heading() { 0.0 } else { 0.55 };
    let trigger = btn(t::PLAN_ITEM_MENU())
        .icon(&icons::DOTS)
        .icon_only()
        .ghost()
        .small()
        .build(k, move |s, tx| {
            s.plan_menu = if s.plan_menu == Some(id) { None } else { Some(id) };
            tx.blur();
        })
        .key(format!("plan-menu-{id}"))
        .group_opacity(if open { 1.0 } else { rest }, 1.0);
    let mut menu = Menu::new(format!("plan-menu-list-{id}")).trigger(trigger).open(open).min_width(236.0).on_close(|s: &mut App| s.plan_menu = None);
    if at > 0 {
        menu = menu.item(MenuItem::new(t::PLAN_MOVE_UP()).icon(&icons::ARROW_UP).on_select(move |s: &mut App| {
            s.shift_plan_item(id, -1);
            s.plan_menu = None;
        }));
    }
    if at + 1 < s.plan.items.len() {
        menu = menu.item(MenuItem::new(t::PLAN_MOVE_DOWN()).icon(&icons::ARROW_DOWN).on_select(move |s: &mut App| {
            s.shift_plan_item(id, 1);
            s.plan_menu = None;
        }));
    }
    // Where a song begins: its parts, with the one in force checked. Built only while the menu
    // is open, since reading a song's parts costs a little.
    if open
        && let PlanEntry::Song { song_id, .. } = &item.entry
        && let Some(place) = s.song_position(*song_id)
    {
        let current = s.entry_start(&item.entry);
        // What the search learned is offered here, never applied: one press, and the volunteer's.
        let usual = s.start_suggestion(&item.entry);
        menu = menu.separator().group_label(t::PLAN_STARTS_AT());
        menu = menu.item(MenuItem::new(t::PLAN_START_BEGINNING()).checked(current.is_none()).on_select(move |s: &mut App| {
            s.set_start(id, None);
            s.plan_menu = None;
        }));
        let mut seen = Vec::new();
        for section in s.songs[place].sections() {
            if seen.contains(&section.tag) {
                continue;
            }
            seen.push(section.tag);
            let (tag, label) = (section.tag, t::section_label(section.tag));
            let mut choice = MenuItem::new(label.clone()).checked(current == Some(tag));
            if let Some((usual_tag, times, of)) = usual
                && usual_tag == tag
            {
                choice = choice.description(t::starts_line(&label, times, of));
            }
            menu = menu.item(choice.on_select(move |s: &mut App| {
                s.set_start(id, Some(tag));
                s.plan_menu = None;
            }));
        }
        menu = menu.separator();
    }
    if item.entry.is_heading() {
        menu = menu.item(MenuItem::new(t::PLAN_HEADING_RENAME()).icon(&icons::PENCIL).on_select(move |s: &mut App| s.name_heading(id)));
    }
    menu.item(MenuItem::new(t::PLAN_REMOVE()).icon(&icons::TRASH).danger(true).on_select(move |s: &mut App| s.remove_plan_item(id))).show(k, layer)
}

impl App {
    /// Opens the box that names a heading, with its name picked so typing replaces it.
    pub fn name_heading(&mut self, id: u64) {
        let Some(PlanEntry::Heading { title }) = self.plan.items.iter().find(|item| item.id == id).map(|item| &item.entry) else { return };
        let mut edit = TextEdit::new(title.clone());
        edit.focused = true;
        edit.set_selection(0, title.len());
        self.plan_menu = None;
        self.heading_edit = Some((id, edit));
    }

    /// Keeps the name in the box; an empty one leaves the heading as it was.
    pub fn save_heading(&mut self) {
        let Some((id, edit)) = self.heading_edit.take() else { return };
        let name = edit.text.trim();
        if let Some(PlanEntry::Heading { title }) = self.plan.items.iter_mut().find(|item| item.id == id).map(|item| &mut item.entry)
            && !name.is_empty()
            && title != name
        {
            *title = name.to_string();
            self.touch_plan();
        }
    }
}

/// The box a heading of the plan is named in.
pub(crate) fn heading_box(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some((_, edit)) = s.heading_edit.as_ref() else { return };
    let save = |s: &mut App, tx: &mut Tx| {
        s.save_heading();
        tx.blur();
    };
    let name = TextInput::new(edit)
        .width(None)
        .label(t::RUN_SCENE_NAME())
        .on_edit(|s: &mut App| match s.heading_edit.as_mut() {
            Some((_, edit)) => edit,
            None => &mut s.spare_edit,
        })
        .on_submit(save)
        .build(k)
        .key("heading-name");
    let foot = row().w_full().gap(space::S2).center_y().child(spacer()).child(btn(t::BTN_CANCEL()).focusable().build(k, |s, _| s.heading_edit = None)).child(btn(t::BTN_SAVE()).primary().focusable().build(k, save).key("heading-save"));
    let body = col().w_full().px(space::S4).pb(space::S4).gap(space::S4).child(super::calendar::field(k, t::RUN_SCENE_NAME(), name)).child(foot);
    Dialog::new("heading", t::PLAN_ADD_HEADING()).open(true).width(400.0).fit().on_close(|s: &mut App| s.heading_edit = None).child(body).show(k, layer);
}

pub(crate) fn empty(k: &Kit) -> El {
    col().key("plan-empty").w_full().grow(1.0).center().gap(space::S3).padding(space::S4).child(text(t::PLAN_EMPTY()).font(type_::BODY).color(k.c.text_muted))
}

/// The button under the plan that adds to it, and its menu of what can be added (owner,
/// 2026-11-11: "I don't even know how to add the announcement or verses to the plan").
pub(crate) fn add_bar(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let trigger = btn(t::PLAN_ADD()).icon(&icons::PLUS).grow().build(k, |s, tx| {
        s.add_menu = !s.add_menu;
        tx.blur();
    });
    let menu = Menu::new("plan-add-menu")
        .trigger(trigger.key("plan-add-button"))
        .open(s.add_menu)
        .on_close(|s: &mut App| s.add_menu = false)
        .item(MenuItem::new(t::PLAN_ADD_SONG()).icon(&icons::SONG).on_select(|s: &mut App| s.open_palette_adding(Scope::Songs)))
        .item(MenuItem::new(t::CMD_NEW_SONG()).icon(&icons::PLUS).on_select(|s: &mut App| {
            // A tester who wanted to write a song looked here first and found only songs that exist.
            s.add_menu = false;
            s.edit_new_song(artosia_core::song::Song::default());
            s.plan_new_song = true;
        }))
        .item(MenuItem::new(t::CMD_WEB_SONGS()).icon(&icons::GLOBE).on_select(|s: &mut App| {
            s.add_menu = false;
            s.open_web_songs();
        }))
        .item(MenuItem::new(t::PLAN_ADD_PASSAGE()).icon(&icons::BOOK).on_select(|s: &mut App| s.open_palette_adding(Scope::Bible)))
        .item(MenuItem::new(t::CMD_ANNOUNCEMENTS()).icon(&icons::ANNOUNCE).on_select(|s: &mut App| {
            s.add_announcements_to_plan();
            s.add_menu = false;
        }))
        .item(MenuItem::new("PowerPoint").icon(&icons::SCREEN).on_select(|s: &mut App| {
            s.add_menu = false;
            s.want_pptx = true;
        }))
        .item(MenuItem::new(t::PLAN_ADD_VIDEO()).icon(&icons::CAMERA).on_select(|s: &mut App| {
            s.add_menu = false;
            s.run.pick = Some(Pick::Video);
        }))
        .item(MenuItem::new(t::PLAN_ADD_AUDIO()).icon(&icons::SPEAKER).on_select(|s: &mut App| {
            s.add_menu = false;
            s.run.pick = Some(Pick::Audio);
        }))
        .item(MenuItem::new(t::PLAN_ADD_SCENE()).icon(&icons::LAYERS).on_select(|s: &mut App| s.open_scene_form()))
        .item(MenuItem::new(t::PLAN_ADD_HEADING()).icon(&icons::HEADING).on_select(|s: &mut App| {
            s.add_heading();
            s.add_menu = false;
        }))
        .show(k, layer);
    row().key("plan-add").w_full().padding(space::S2).gap(space::S1).center_y().child(menu.grow(1.0)).child(crate::ui::tour::help_mark(s, k, crate::guide::lessons::Feature::Plan))
}

/// How tall a plan row is drawn, which a drag needs to know to find the place it lands in.
fn height_of(s: &App, item: &PlanItem) -> f32 {
    let shown = s.open.as_ref().is_some_and(|open| open.item == Some(item.id)) || s.live.as_ref().is_some_and(|live| live.item == Some(item.id));
    match &item.entry {
        PlanEntry::Heading { .. } => HEADING,
        PlanEntry::Video { .. } | PlanEntry::Audio { .. } => size::ROW + CONTROLS,
        PlanEntry::Slides { .. } if cfg!(windows) => size::ROW + CONTROLS,
        PlanEntry::Scene { background, video, music, logo, .. } if shown => {
            let layers = [!background.is_empty(), video.is_some(), music.is_some(), *logo].into_iter().filter(|held| *held).count();
            size::ROW + layers as f32 * LAYER + CLEARS_LABEL + CLEARS_CHIPS + PAD
        }
        _ => size::ROW,
    }
}

/// The plan's rows, scrolling; the column and its title belong to the shell.
pub(crate) fn list(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    ghost(s, k, layer);
    if s.plan.items.is_empty() {
        return empty(k);
    }
    let mut list = col().key("plan-list").role("list").label(s.plan_title()).w_full().grow(1.0).min_h(0.0).px(space::S2).py(space::S2).gap(GAP).scroll(ScrollSpec { stick_bottom: false }).scroll_edge_fade(crate::theme::size::FADE);
    let heights: Rc<[f32]> = s.plan.items.iter().map(|item| height_of(s, item)).collect();
    let mut inside = false;
    for (at, item) in s.plan.items.iter().enumerate() {
        let menu = row_menu(s, k, item, at, layer);
        // Everything after a divider is inside it, until the next one.
        inside |= item.entry.is_heading();
        let body = match &item.entry {
            PlanEntry::Heading { .. } => heading_row(s, k, item, menu),
            PlanEntry::Video { .. } | PlanEntry::Audio { .. } | PlanEntry::Scene { .. } | PlanEntry::Slides { .. } => run_item(s, k, item, menu, inside),
            _ => item_row(s, k, item, menu, inside),
        };
        list = list.child(draggable(s, body, item.id, at, &heights));
    }
    list.scroll_bar(k)
}

/// Preview's tool for a song of the plan: lit while the ring's slide is where the song starts,
/// pressed to make it so, pressed again to clear it. Its key is printed on it.
pub(crate) fn start_tool(s: &App, k: &Kit) -> Option<El> {
    use crate::starts::StartState;
    let (_, _, state) = s.start_control().filter(|(_, _, state)| *state != StartState::Beginning)?;
    Some(btn(t::BTN_START_HERE()).icon(&icons::PLAY).small().hint(t::KEY_START_HERE()).help(t::TIP_START_HERE()).active(state == StartState::Marked).build(k, |s, tx| {
        s.toggle_start_here();
        tx.blur();
    }))
}

#[cfg(test)]
mod tests {
    use super::drop_place;
    use crate::state::App;
    use artosia_core::plan::PlanEntry;

    fn heading_name(app: &App) -> Option<&str> {
        app.plan.items.last().and_then(|item| match &item.entry {
            PlanEntry::Heading { title } => Some(title.as_str()),
            _ => None,
        })
    }

    #[test]
    fn a_heading_is_named_as_it_is_added_and_renamed_later() {
        let mut app = App::practice();
        app.add_heading();
        app.heading_edit.as_mut().expect("the box opens with the heading").1.replace_text("Prayer".to_string());
        app.save_heading();
        assert_eq!(heading_name(&app), Some("Prayer"));
        assert!(app.heading_edit.is_none());
        let id = app.plan.items.last().expect("a heading").id;
        app.name_heading(id);
        app.heading_edit.as_mut().expect("the box").1.replace_text("  ".to_string());
        app.save_heading();
        assert_eq!(heading_name(&app), Some("Prayer"), "an empty box changes nothing");
    }

    #[test]
    fn a_carried_row_lands_past_the_rows_whose_middle_it_crossed() {
        // An item, a divider, two items, 2 points apart.
        let heights = [40.0, 30.0, 40.0, 40.0];
        assert_eq!(drop_place(0, 0.0, &heights), 0);
        assert_eq!(drop_place(0, 30.0, &heights), 0, "short of the divider's middle");
        assert_eq!(drop_place(0, 40.0, &heights), 1);
        assert_eq!(drop_place(0, 400.0, &heights), 3);
        assert_eq!(drop_place(3, -400.0, &heights), 0);
        assert_eq!(drop_place(2, -20.0, &heights), 2);
        assert_eq!(drop_place(2, -40.0, &heights), 1);
    }
}

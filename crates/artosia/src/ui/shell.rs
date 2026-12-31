//! The service's page: the plan on the left, then Preview and Live side by side, each a
//! numbered list of what it holds over its own picture. Read left to right: what is planned,
//! what is next, what is now.
//!
//! The owner picked this on 2026-11-10 from four trial arrangements, after OpenLP and
//! EasiSlides (`real-products-2/01-openlp-main-window.png` and
//! `easislides/01-easislides-main-window.jpg` in the research folder): it is the shape the
//! volunteers already know, and the words are readable in a list where a thumbnail is not.
//!
//! Preview is the safe side. A click there moves the ring and nothing else; only Show, Enter
//! and the Live pane put something on the projector (owner, 2026-11-11).

use artosia_core::deck::{Deck, DeckSource, Slide, SlideKind};
use artosia_slides::audience::clock_text;
use rune::{Color, Cursor, Cx, El, ScrollSpec, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, Menu, MenuItem, ScrollBar};

use crate::state::{App, section_starts};
use crate::strings as t;
use crate::theme::{self, icons, space, type_};
use crate::ui::live;
use crate::ui::motion::OverWindow;
use crate::ui::widgets::{btn, chord, keycaps, state_pill, tile};

/// The height of the keys under a picture.
const KEYS: f32 = 60.0;

/// What stands under each list: the picture of its slide across the whole pane, and one line of keys
/// under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Foot {
    pub picture: f32,
    pub height: f32,
}

impl Foot {
    /// For a pane `pane` points wide in a work area `tall` points high. The list keeps more than
    /// half of the height, so on a wide window the picture stops growing and stands in the middle.
    pub(crate) fn fit(shape: (f32, f32), pane: f32, tall: f32) -> Self {
        let highest = (tall * 0.36).clamp(128.0, 420.0);
        let picture = (pane - 2.0 * space::S2).min(highest * shape.0 / shape.1).max(220.0).round();
        Foot { picture, height: (picture / shape.0 * shape.1).round() }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Rest,
    /// The selector: the slide Enter shows.
    Cursor,
    Live,
    /// The Live list's slide while the Live switch is off: it is in place and the room does
    /// not see it.
    Staged,
    /// The live slide while black, the logo or Clear text keeps it off the projector.
    Hidden,
}

/// The black seam between two parts of a panel.
fn hline() -> El {
    el().h(1.0).w_full().fill(theme::surf().edge).a11y_hidden()
}

/// The head of a panel: its name and what acts on it, then what it holds on a line of its own, because
/// beside the buttons a title is cut short. `tally` fills the head of Live: red is seen, yellow is hidden.
fn title_bar(k: &Kit, name: &str, keys: Option<El>, detail: String, tally: Option<(Color, Color)>, trailing: Vec<El>) -> El {
    let (fill, ink) = tally.unwrap_or((theme::surf().header, k.c.text_base));
    let faint = if tally.is_some() { ink } else { k.c.text_muted };
    let bar = row().w_full().h(30.0).gap(space::S2).center_y().child(text(name.to_string()).font(type_::SMALL_STRONG).color(faint)).children(keys).child(spacer()).children(trailing);
    // The line is kept while a pane is empty, so the two lists always start level.
    col().w_full().px(space::S3).pt(3.0).pb(7.0).fill(fill).child(bar).child(row().w_full().h(26.0).center_y().child(text(detail).font(type_::HEADING).color(ink).truncate().min_w(0.0)))
}

/// What a row carries at its right end: the key or the button that acts on it, or the sign
/// of its state. A sign, never a word: the fill already says it, and the sign is the second
/// cue for an eye that does not tell red from grey.
#[derive(Clone, Copy, PartialEq)]
enum Hint {
    None,
    /// The slide Next and Space will show.
    Next,
    /// The ringed slide of Preview: its button sends it to Live.
    Show,
    /// The same while the live item is on its last slide: Space and Next show it too.
    ShowNext,
    /// In the Live list and seen by the room.
    Live,
    /// In the Live list and not seen: hidden, or the Live switch is off.
    Unseen,
}

/// One row of a list: the number key that jumps to it, its section, its words, and the key
/// that acts on it (owner, 2026-11-11: keys listed at the bottom did not help; a key on the
/// row does).
#[allow(clippy::too_many_arguments)]
fn list_row(k: &Kit, key: &str, index: usize, number: Option<usize>, slide: &Slide, title: &str, mark: Mark, go_live: bool, hint: Hint, starts: bool, letters: bool) -> El {
    let live = matches!(mark, Mark::Live | Mark::Hidden);
    let on_fill = if mark == Mark::Hidden { Color::BLACK } else { theme::on_live() };
    let ink = if live { on_fill } else { k.c.text_base };
    let faint = if live { on_fill } else { k.c.text_muted };
    let mut words = col().grow(1.0).min_w(0.0);
    match slide.kind {
        // A video or a sound has no words of its own: its row was an empty red box.
        _ if slide.text.trim().is_empty() && slide.heading.trim().is_empty() => words = words.child(text(if slide.label.is_empty() { title } else { &slide.label }.to_string()).font(type_::BODY_STRONG).color(ink).truncate()),
        SlideKind::Lyrics => {
            for line in slide.text.lines().filter(|line| !line.trim().is_empty()).take(4) {
                words = words.child(text(line.to_string()).font(type_::BODY).color(ink).truncate());
            }
        }
        // A verse is one long sentence: it wraps where a lyric line is cut.
        SlideKind::Scripture => words = words.child(crate::ui::widgets::wrapped(slide.text.clone()).font(type_::BODY).color(ink).wrap().max_lines(4)),
        SlideKind::Announcement => {
            words = words.child(text(slide.heading.clone()).font(type_::BODY_STRONG).color(ink).truncate());
            for line in slide.text.lines().filter(|line| !line.trim().is_empty()).take(3) {
                // A table row reads with a gap where its tab was.
                words = words.child(text(line.replace('\t', "   ")).font(type_::BODY).color(ink).truncate());
            }
        }
    }
    let chip = match (slide.tag, slide.kind) {
        (Some(tag), _) if live => state_pill(&t::section_label(tag), Color::WHITE, Color::BLACK),
        (Some(tag), _) => crate::ui::widgets::section_chip(tag),
        (None, SlideKind::Scripture) => text(slide.short.clone()).font(type_::SMALL_STRONG).color(faint),
        _ => el(),
    };
    // The number shown is the key that jumps here; a section's later slides carry none.
    let shown = number.filter(|n| *n < 10).map(|n| ((n + 1) % 10).to_string());
    // Drawn as a key, because it is one.
    let cap = |sign: String| match live {
        true => el().w(18.0).h(18.0).center().radius(4.0).fill(on_fill.alpha(0.16)).child(text(sign).font(type_::TINY).color(on_fill)),
        false => el().w(18.0).h(18.0).center().radius(4.0).fill(k.c.layer_03).child(text(sign).font(type_::TINY).color(k.c.text_muted)),
    };
    // Beside the digit, the letter that jumps to the next section of this kind: C beside a
    // chorus teaches the key where the eye already is (owner, 2026-11-11: a key shown "at
    // the rows" helps, a list of keys at the bottom does not).
    let letter = slide.tag.filter(|_| letters && number.is_some()).and_then(crate::state::shown_letter).map(|letter| letter.to_string());
    let mut digit = row().w(40.0).gap(2.0).a11y_hidden();
    if let Some(sign) = shown {
        digit = digit.child(cap(sign));
    }
    if let Some(sign) = letter {
        digit = digit.child(cap(sign));
    }
    // Read out: the place, the section and the first words, as the eye takes the row.
    let first = [slide.heading.as_str(), slide.text.lines().next().unwrap_or_default(), title].into_iter().map(str::trim).find(|words| !words.is_empty()).unwrap_or_default();
    let spoken = [(index + 1).to_string(), slide.label.clone(), first.to_string()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ");
    let trailing = match hint {
        Hint::None => el(),
        Hint::Next => keycaps(k, "Space", None),
        Hint::Live => icon(&icons::ON_AIR, 16.0).color(on_fill).help(t::LIVE()),
        Hint::Unseen => icon(&icons::OFF_AIR, 16.0).color(faint).help(t::STATE_OFF()),
        // One fixed-size button with its key beside it: the arrow points at the Live list.
        Hint::Show | Hint::ShowNext => {
            row().gap(6.0).center_y().child(keycaps(k, if hint == Hint::ShowNext { "Enter or Space" } else { "Enter" }, None)).child(btn(t::TIP_SHOW()).icon(&icons::SEND).icon_only().primary().small().build(k, move |s, tx| {
                s.show(index);
                crate::follow(s, tx);
                tx.blur();
            }))
        }
    };
    let mut body = row()
        .w_full()
        .min_h(44.0)
        .px(space::S3)
        .py(space::S2)
        .gap(space::S2)
        .items_start()
        .fill(match mark {
            Mark::Live => theme::live(),
            Mark::Hidden => theme::warn(),
            Mark::Staged => k.c.layer_04,
            Mark::Cursor => k.c.layer_03,
            Mark::Rest => Color::TRANSPARENT,
        })
        .child(digit)
        // A section's name gets a column of its own; a Bible verse's number a narrow one; an
        // announcement has neither, and its words start beside its number.
        .child(match (slide.tag, slide.kind) {
            (Some(_), _) => col().w(84.0).gap(2.0).items_start().child(chip).child(if starts { icon(&icons::PLAY, 12.0).color(faint).a11y_hidden() } else { el() }),
            (None, SlideKind::Scripture) => col().w(46.0).items_start().child(chip),
            _ => col().w(0.0),
        })
        .child(words)
        .child(trailing);
    if mark == Mark::Cursor {
        body = body.border(2.0, theme::accent());
    }
    let line = body.hover(k.c.hover).cursor(Cursor::Pointer).on_press_tx(move |s: &mut App, tx: &mut Tx| {
        // In the Live list a click moves the projector. In Preview it only moves the ring.
        if go_live {
            s.go_to(index)
        } else {
            s.select_at(index)
        }
        tx.blur();
    });
    col().key(format!("{key}-{index}")).role("button").label(spoken).w_full().child(line).child(hline())
}

struct Pane<'a> {
    name: &'a str,
    key: &'a str,
    /// The keys that move in this pane while Ctrl or Shift is held, as key caps beside its name.
    keys: Option<El>,
    detail: String,
    trailing: Vec<El>,
    deck: Option<&'a Deck>,
    live_at: Option<usize>,
    /// The live slide is kept off the projector.
    hidden: bool,
    /// The Live switch is off.
    staged: bool,
    width: f32,
    cursor: Option<usize>,
    go_live: bool,
    /// The letter keys act on this list, so its rows show them.
    letters: bool,
    /// The slide Next will show, marked with its key.
    next_at: Option<usize>,
    /// Next will show this pane's ringed slide: the live item is on its last one.
    next_shows: bool,
    /// What Artosia offers to bring here next, over the list.
    strip: Option<El>,
    /// The slide the plan item was marked to begin at.
    start: Option<usize>,
    /// Shown in place of the list when there is no deck.
    empty: El,
    footer: El,
    /// What the head says of the room's screen, by its colour.
    tally: Option<(Color, Color)>,
    ring: Option<Color>,
    /// A plan item is carried over this pane: what letting go does (GESTURES1).
    drop: Option<&'static str>,
}

fn pane(k: &Kit, p: Pane<'_>) -> El {
    let mut list = col().key(format!("{}-list", p.key)).w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).scroll_edge_fade(crate::theme::size::FADE);
    match p.deck {
        Some(deck) if !deck.slides.is_empty() => {
            let starts = section_starts(deck);
            for (index, slide) in deck.slides.iter().enumerate() {
                let mark = if p.live_at == Some(index) {
                    if p.staged {
                        Mark::Staged
                    } else if p.hidden {
                        Mark::Hidden
                    } else {
                        Mark::Live
                    }
                } else if p.cursor == Some(index) {
                    Mark::Cursor
                } else {
                    Mark::Rest
                };
                let number = starts.iter().position(|start| *start == index);
                let hint = match mark {
                    Mark::Live => Hint::Live,
                    Mark::Hidden | Mark::Staged => Hint::Unseen,
                    // In a thin pane the words need the room; Next says the same with its key.
                    Mark::Cursor if !p.go_live && p.next_shows && p.width >= 440.0 => Hint::ShowNext,
                    Mark::Cursor if !p.go_live => Hint::Show,
                    _ if p.next_at == Some(index) => Hint::Next,
                    _ => Hint::None,
                };
                list = list.child(list_row(k, p.key, index, number, slide, &deck.title, mark, p.go_live, hint, p.start == Some(index), p.letters));
            }
        }
        _ => list = list.child(p.empty),
    }
    let mut frame =
        col().key(p.key.to_string()).w(p.width).h_full().min_h(0.0).fill(theme::surf().raised).child(title_bar(k, p.name, p.keys, p.detail, p.tally, p.trailing)).children(p.strip).child(list.scroll_bar(k)).child(hline()).child(p.footer);
    if let Some(ring) = p.ring {
        // A ring on every side marks the pane the keys act on. It is its own element, laid
        // over the rest: the pane's own border is drawn under its children.
        frame = frame.child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).border(3.0, ring).a11y_hidden());
    }
    if let Some(label) = p.drop {
        frame = frame.child(
            el().key(format!("{}-drop", p.key))
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(theme::accent().alpha(0.12))
                .border(3.0, theme::accent())
                .border_dash(14.0, 8.0)
                .center()
                .child(row().gap(space::S2).center_y().px(space::S4).py(space::S2).radius(k.radius.md).fill(k.c.layer_01).child(text(label).font(type_::BODY_STRONG).color(k.c.text_base))),
        );
    }
    frame
}

/// The picture the projector would draw for a slide, with the slide's section as a chip in
/// its corner: a sign where a line of plain words used to sit under it.
pub(crate) fn picture(s: &App, state: &artosia_slides::frame::OutputState, width: f32, off: bool) -> El {
    let mut frame = el().size(width, s.slide_height(width)).clip_rounded(0.0).child(crate::ui::thumb(s, state, width));
    if let Some(slide) = &state.slide {
        let chip = match (slide.tag, slide.kind) {
            (Some(tag), _) => Some(crate::ui::widgets::section_chip(tag)),
            (None, SlideKind::Scripture) => Some(state_pill(&slide.short, Color::BLACK.alpha(0.55), Color::WHITE)),
            _ => None,
        };
        if let Some(chip) = chip {
            frame = frame.child(el().pin(Some(6.0), Some(6.0), None, None).radius(6.0).fill(Color::BLACK.alpha(0.55)).child(chip));
        }
    }
    if off {
        // The Live switch is off: the slide is in place, dimmed, under what the room sees of it. The small
        // picture at the foot of the other pages has room for the one word.
        let words = if width >= 300.0 { t::LIVE_NOTHING() } else { t::STATE_OFF() };
        frame = frame.child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(Color::BLACK.alpha(0.62))).child(
            row()
                .pin(None, Some(6.0), Some(6.0), None)
                .h(20.0)
                .px(6.0)
                .gap(4.0)
                .center_y()
                .radius(6.0)
                .fill(Color::BLACK.alpha(0.7))
                .child(icon(&icons::OFF_AIR, 12.0).color(Color::WHITE))
                .child(text(words).font(type_::TINY).color(Color::WHITE)),
        );
    }
    frame
}

/// The strip under a list: its picture, and the keys that act on it in one line below.
fn foot(size: Foot, picture: El, keys: El) -> El {
    col().w_full().px(space::S2).py(space::S2).gap(space::S2).items_center().fill(theme::surf().chrome).child(el().h(size.height).child(picture)).child(keys)
}

/// What acts on the open item, as icons of one size: back to the live song, add to the
/// plan, edit, read on. Each says its name on hover and prints its key where it has one.
fn open_tools(s: &App, k: &Kit) -> Vec<El> {
    let Some(open) = s.open.as_ref() else { return Vec::new() };
    let mut tools = Vec::new();
    tools.extend(crate::ui::plan::start_tool(s, k));
    if !s.open_in_plan() {
        tools.push(btn(t::BTN_ADD_TO_PLAN()).icon(&icons::PLUS).small().hint(t::KEY_ADD()).build(k, |s, tx| {
            s.add_open_to_plan();
            tx.blur();
        }));
    }
    match open.deck.source {
        DeckSource::Song(_) => tools.push(btn(t::BTN_EDIT()).icon(&icons::PENCIL).small().hint("Ctrl E").build(k, |s, _| s.edit_open_song())),
        // A rundown item is edited on its own row.
        DeckSource::Media(_) | DeckSource::Slides(_) => {}
        DeckSource::Announcements | DeckSource::Announcement(_) => tools.push(btn(t::BTN_EDIT()).icon(&icons::PENCIL).small().hint("Ctrl E").build(k, |s, _| s.edit_announcements())),
        DeckSource::Passage { .. } => tools.push(btn(t::BTN_NEXT_VERSE()).icon(&icons::PLUS).icon_only().small().build(k, |s, tx| {
            s.extend_passage();
            tx.blur();
        })),
    }
    tools
}

/// Under the Preview picture: the key that sends the ringed slide to the Live list between the two that
/// bring the plan item before or after into Preview. Each of those two carries the title of the item it
/// brings, so what comes next is read off the button that fetches it.
fn preview_controls(s: &App, k: &Kit) -> El {
    let show = tile(t::BTN_SHOW())
        .icon(&icons::SEND)
        .primary()
        .share(1.4)
        .keys("Enter")
        .height(KEYS)
        .help(t::TIP_SHOW())
        .disabled(!s.preview_waits())
        .build(k, |s, tx| {
            s.enter();
            crate::follow(s, tx);
            tx.blur();
        })
        .key("show-key");
    let walk = |forward: bool| {
        let (name, glyph, keys) = if forward { (t::BTN_NEXT_ITEM(), &icons::ITEM_AFTER, "Tab") } else { (t::BTN_PREVIOUS_ITEM(), &icons::ITEM_BEFORE, "Shift Tab") };
        let title = s.walk_title(forward);
        tile(title.clone().unwrap_or_default()).icon(glyph).keys(keys).height(KEYS).help(name).disabled(title.is_none()).build(k, move |s, tx| {
            s.walk_plan(forward);
            crate::follow(s, tx);
            tx.blur();
        })
    };
    row().key("preview-controls").w_full().gap(space::S1).child(walk(false)).child(show).child(walk(true))
}

fn preview_pane(s: &App, k: &Kit, size: Foot, width: f32) -> El {
    let open = s.open.as_ref();
    // Preview holds the live deck when nothing follows it; its live slide is marked there too.
    let live_index = s.live.as_ref().map(|live| live.index).filter(|_| s.open_is_live());
    let hidden = s.black || s.logo_on || s.text_hidden || s.join.is_some();
    let cursor_slide = open.and_then(|o| o.deck.slides.get(o.cursor).cloned());
    let state = s.with_scene_look(s.preview_state(cursor_slide));
    // Ctrl moves the ring here while something is live; with nothing live the arrows do.
    let ctrl = s.held_ctrl && !s.held_shift;
    pane(
        k,
        Pane {
            name: t::PANE_PREVIEW(),
            key: "slide",
            keys: open.and_then(|_| chord(k, "Ctrl Up Down")),
            detail: open.map(|o| o.deck.title.clone()).unwrap_or_else(|| t::START_TITLE().to_string()),
            trailing: if open.is_some() { open_tools(s, k) } else { vec![crate::ui::widgets::key_hint(k, t::KEY_SEARCH(), t::START_HINT())] },
            deck: open.map(|o| &o.deck),
            live_at: live_index,
            hidden,
            staged: !s.on_air(),
            width,
            cursor: open.map(|o| o.cursor).filter(|cursor| Some(*cursor) != live_index),
            go_live: false,
            letters: s.settings.letter_keys && s.live.is_none(),
            next_at: None,
            // Past the live item's last slide Space goes on with what waits here (`App::next`).
            next_shows: s.live.as_ref().is_some_and(|live| live.index + 1 >= live.deck.slides.len()) && s.preview_waits(),
            // What was heard, or what usually follows: it comes into Preview, the safe side.
            strip: crate::ui::suggest::strip(s, k),
            start: s.marked_start(),
            // With nothing open the pane says what to do first.
            empty: if open.is_some() { empty_words(k, t::DECK_EMPTY()) } else { crate::ui::slides::start(s, k) },
            footer: foot(size, picture(s, &state, size.picture, false), preview_controls(s, k)),
            tally: None,
            ring: (ctrl && s.live.is_some() && open.is_some()).then(theme::accent),
            drop: s.plan_drag.filter(|drag| drag.over == Some(crate::state::DropPane::Preview)).map(|_| t::DROP_TO_PREVIEW()),
        },
    )
}

fn empty_words(k: &Kit, words: &str) -> El {
    col().w_full().h(120.0).center().child(text(words.to_string()).font(type_::BODY).color(k.c.text_muted))
}

/// What keeps the Live list off the projector, in a word: the head's colour says that something does,
/// and a warning must be read. Seen, it is the lamp alone.
fn live_state(s: &App, k: &Kit) -> El {
    let says = |glyph: &'static rune::Icon, words: &str, ink: Color| row().h(20.0).gap(5.0).center_y().child(icon(glyph, 14.0).color(ink)).child(text(words.to_string()).font(type_::SMALL_STRONG).color(ink));
    // The head has no colour while nothing is live, and black words on it could not be read.
    let ink = live::tally(s).map_or_else(theme::warn_ink, |(_, ink)| ink);
    if !s.on_air() {
        says(&icons::OFF_AIR, t::STATE_OFF(), k.c.text_base)
    } else if s.black {
        says(&icons::BLACK_SCREEN, t::BTN_BLACK(), ink)
    } else if s.join.is_some() {
        says(&icons::PHONE, t::STATE_CODE(), ink)
    } else if s.logo_on {
        says(&icons::BADGE, t::BTN_LOGO(), ink)
    } else if s.text_hidden {
        says(&icons::NO_TEXT, t::BTN_NO_TEXT(), ink)
    } else if s.live.is_some() {
        // With the switch in Listen on, the sign breathes on the beat the room is playing.
        icon(&icons::ON_AIR, 16.0).color(theme::on_live()).layer_opacity(s.beat_glow(s.clock)).help(t::LIVE())
    } else {
        el()
    }
}

/// A yellow pill for something extra on a screen, with a cross: pressing it takes that off.
pub(super) fn off_pill(k: &Kit, key: &'static str, words: String, does: &'static str, off: fn(&mut App)) -> El {
    row()
        .key(key)
        .role("button")
        .label(does)
        .h(20.0)
        .pl(7.0)
        .pr(5.0)
        .gap(4.0)
        .center_y()
        .radius(k.radius.sm)
        .fill(theme::warn())
        .hover(k.c.hover)
        .cursor(Cursor::Pointer)
        .child(text(words).font(type_::TINY).color(Color::BLACK))
        .child(icon(&icons::CLOSE, 10.0).color(Color::BLACK).a11y_hidden())
        .on_press_tx(move |s: &mut App, tx: &mut Tx| {
            off(s);
            tx.blur();
        })
}

/// What was on the projector before this, newest first. Choosing one brings it into Preview
/// with the ring where it was left; Show then returns to it in one step, with nothing between
/// passing over the room's screen (owner, 2026-11-11: a volunteer who pressed Next too often
/// did not know how to get back).
fn earlier(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let trigger = btn(t::BTN_EARLIER()).icon(&icons::HISTORY).small().hint("Backspace").build(k, |s, tx| {
        s.history_menu = !s.history_menu;
        tx.blur();
    });
    let mut menu = Menu::new("earlier-menu").trigger(trigger.key("earlier-button")).open(s.history_menu).min_width(260.0).on_close(|s: &mut App| s.history_menu = false).group_label(t::EARLIER_HINT());
    for (at, shown) in s.history.iter().enumerate().rev() {
        let place = shown.deck.slides.get(shown.index).map(|slide| slide.label.clone()).unwrap_or_default();
        menu = menu.item(MenuItem::new(shown.deck.title.clone()).badge(place).on_select(move |s: &mut App| s.open_shown(at)));
    }
    menu.show(k, layer)
}

fn live_pane(s: &App, k: &Kit, size: Foot, width: f32, layer: &mut Vec<El>) -> El {
    let live = s.live.as_ref();
    let state = s.output_state();
    let off = !s.on_air();
    let hidden = s.black || s.logo_on || s.text_hidden || s.join.is_some();
    // A countdown and the two messages are started from the search or the phone; while one
    // shows, its pill says so here and takes it off.
    let mut trailing = Vec::new();
    if let Some(timer) = &s.countdown {
        trailing.push(off_pill(k, "countdown-pill", t::state_countdown(&clock_text(timer.ends_at - s.now)), t::CMD_STOP_COUNTDOWN(), |s| s.countdown = None));
    }
    if s.message_on {
        trailing.push(off_pill(k, "message-pill", t::STATE_MESSAGE().to_string(), t::CMD_HIDE_MESSAGE(), |s| s.message_on = false));
    }
    if s.stage_message_on {
        trailing.push(off_pill(k, "stage-message-pill", t::STATE_STAGE_MESSAGE().to_string(), t::CMD_HIDE_MESSAGE(), |s| s.stage_message_on = false));
    }
    if live.is_some_and(|live| live.deck.source == DeckSource::Announcements) {
        // Lit while the announcements turn by themselves; its name is in the tooltip.
        let label = if s.looping { t::BTN_LOOP_STOP() } else { t::BTN_LOOP_START() };
        trailing.push(btn(label).icon(&icons::LOOP).icon_only().small().toggle(s.looping).build(k, |s, tx| {
            s.toggle_loop();
            tx.blur();
        }));
    }
    if !s.history.is_empty() {
        trailing.push(earlier(s, k, layer));
    }
    // One chip for each language the live song shows; pressing one shows that language alone.
    trailing.extend(crate::ui::languages::live_chips(s, k));
    trailing.push(live_state(s, k));
    trailing.push(crate::ui::tour::help_mark(s, k, crate::guide::lessons::Feature::Service));
    pane(
        k,
        Pane {
            name: t::LIVE(),
            key: "live-slide",
            keys: live.filter(|_| !s.held_ctrl).and_then(|_| chord(k, "Shift Up Down")),
            detail: live.map(|l| l.deck.title.clone()).unwrap_or_default(),
            trailing,
            deck: live.map(|l| &l.deck),
            live_at: live.map(|l| l.index),
            hidden,
            staged: off,
            width,
            // The slide picked with Shift held, until Shift is let go.
            cursor: s.live_pick.filter(|pick| Some(*pick) != live.map(|l| l.index)),
            go_live: true,
            letters: s.settings.letter_keys,
            strip: None,
            start: None,
            next_at: live.map(|l| l.index + 1).filter(|next| live.is_some_and(|l| *next < l.deck.slides.len())),
            next_shows: false,
            empty: empty_words(k, t::LIVE_NOTHING()),
            footer: foot(size, picture(s, &state, size.picture, off), live::transport(s, k, width - 2.0 * space::S2, KEYS, true)),
            tally: live::tally(s),
            ring: None,
            drop: s.plan_drag.filter(|drag| drag.over == Some(crate::state::DropPane::Live)).map(|_| t::DROP_TO_LIVE()),
        },
    )
}

fn plan_column(s: &App, k: &Kit, layer: &mut Vec<El>, tall: f32) -> El {
    // The title is the plan's name and switches between the plans of the day's services.
    let bar = crate::ui::plans::title_bar(s, k, layer, el(), tall);
    // The button that adds to the plan stays right under the plan's items; the list of plans
    // is the foot of the column.
    col()
        .key("plan")
        .w(s.plan_width())
        .h_full()
        .min_h(0.0)
        .fill(theme::surf().side)
        .child(bar)
        .child(crate::ui::plan::list(s, k, layer))
        .child(hline())
        .child(crate::ui::plan::add_bar(s, k, layer))
        .child(hline())
        .child(crate::ui::plans::strip(s, k, layer, tall))
}

/// The service's page: the plan, Preview and Live. An editor takes the place of both panes, with the
/// bar of what the room sees under it.
pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> El {
    let area = cx.layout_size("centre");
    let width = area.map(|size| size[0]).unwrap_or(1366.0 - theme::size::RAIL - s.plan_width() - theme::size::SPLITTER);
    let tall = area.map(|size| size[1]).unwrap_or(690.0);
    let centre = row().key("centre").grow(1.0).min_w(0.0).h_full().min_h(0.0);
    let centre = if s.editor.is_some() {
        let editor = crate::ui::editor::view(s, k, width, layer);
        centre.child(col().grow(1.0).min_w(0.0).h_full().min_h(0.0).fill(theme::surf().work).child(editor))
    } else {
        // Preview takes its share of the room and Live the rest, split by a line the pointer
        // drags (GESTURES1).
        let room = width - theme::size::SPLITTER;
        let share = s.preview_share(room);
        let preview_w = (room * share).round();
        let resizing = |which| s.resizing.is_some_and(|(held, _)| held == which);
        let line = crate::ui::widgets::splitter(k, crate::state::Divider::Panes, t::SPLIT_PANES(), share, 1.0 / room.max(1.0), resizing(crate::state::Divider::Panes));
        let live_w = room - preview_w;
        centre.child(preview_pane(s, k, Foot::fit(s.slide_shape(), preview_w, tall), preview_w)).child(line).child(live_pane(s, k, Foot::fit(s.slide_shape(), live_w, tall), live_w, layer))
    };
    let edge = crate::ui::widgets::splitter(k, crate::state::Divider::Plan, t::SPLIT_PLAN(), s.plan_width(), 1.0, s.resizing.is_some_and(|(held, _)| held == crate::state::Divider::Plan));
    row().key("columns").w_full().grow(1.0).min_h(0.0).child(plan_column(s, k, layer, tall)).child(edge).child(centre)
}

#[cfg(test)]
mod tests {
    use super::Foot;

    const WIDE: (f32, f32) = artosia_slides::voices::WIDESCREEN;

    #[test]
    fn the_picture_fills_its_pane_and_leaves_the_list_the_most_of_the_height() {
        // A 1366 by 768 laptop: each pane is 506 points wide in 690 points of height.
        let laptop = Foot::fit(WIDE, 506.0, 690.0);
        assert_eq!((laptop.picture, laptop.height), (442.0, 249.0));
        // A wide screen: the picture stops at about a third of the height.
        let wide = Foot::fit(WIDE, 780.0, 1002.0);
        assert_eq!(wide.height, 361.0);
        // An older projector's 4 by 3 is drawn in its own shape, no higher than a wide one.
        assert_eq!(Foot::fit((1024.0, 768.0), 506.0, 690.0), Foot { picture: 331.0, height: 248.0 });
        // A pane too thin still gets a picture.
        assert_eq!(Foot::fit(WIDE, 200.0, 400.0).picture, 220.0);
    }
}

//! The operator window. Left to right is the order of work: the plan, the slides of the
//! open item, and what is live.

mod announcements;
mod backdrops;
mod bibles;
mod calendar;
pub(crate) mod colour;
mod editor;
mod languages;
// UIOVER1: three directions of the overhaul, drawn only by the `mock-*` scenes.
mod mock_a;
mod mock_b;
mod mock_c;
// LYRICSEDIT1: three directions of the song editor, drawn only by the `lyrics-*` scenes.
mod mock_lyrics;
mod moving;
pub(crate) mod onboard;
pub(crate) mod live;
pub(crate) mod look;
mod palette;
mod people;
mod giving;
pub(crate) mod plan;
mod plans;
mod pptx_import;
mod web_songs;
mod scene;
mod sheets;
mod templates;
pub use sheets::SETTINGS_FIRST;
mod shell;
mod slide_edit;
pub(crate) mod slides;
pub(crate) mod suggest;
pub(crate) mod tabs;
pub(crate) mod tour;
pub mod widgets;

use artosia_slides::audience::Media;
use rune::{Align, Cursor, Cx, El, Side, Transition, Tx, col, el, icon, row, spacer, text};
use rune_kit::Kit;

use crate::palette::Scope;
use crate::state::{App, Sheet, Tab};
use crate::strings as t;
use crate::theme::{self, icons, size, space, type_};
use widgets::{btn, key_hint, keycap};

/// The slide the look and its previews are shown on.
pub fn sample_slide() -> artosia_core::deck::Slide {
    artosia_core::deck::Slide {
        kind: artosia_core::deck::SlideKind::Lyrics,
        label: String::new(),
        short: String::new(),
        tag: None,
        heading: String::new(),
        text: t::LOOK_SAMPLE().to_string(),
        second: String::new(),
        caption: String::new(),
        image: String::new(),
        ..Default::default()
    }
}

/// The pictures the previews draw.
pub fn media(s: &App) -> Media<'_> {
    Media {
        picture: s.picture.as_ref().map(|(_, image)| image.pixels()),
        video: false,
        logo: s.logo.as_ref().map(|(_, image)| image.pixels()),
        slide: None,
        qris: None,
        photo2: None,
        item: None,
    }
}

/// A screen state drawn small, with the slide's own picture when it has one.
pub fn thumb(s: &App, state: &artosia_slides::frame::OutputState, width: f32) -> El {
    let picture = state.slide.as_ref().filter(|slide| !slide.image.is_empty()).and_then(|slide| s.slide_pictures.get(&slide.image));
    let base = media(s);
    // A video or camera shows its newest frame from the projector; a still picture is the fallback.
    // What the projector plays is the look it was last sent: a scene's own background differs from the plan's.
    let own;
    let playing = match &s.sent {
        Some(sent) => &sent.look,
        None => {
            own = s.look();
            &own
        }
    };
    let moving = s.link.live_picture(&state.look, playing);
    // A scene's own picture, and the video item's newest frame while it covers the frame.
    let scene = match &state.look.background {
        artosia_slides::look::Background::Image(path) => s.run.pictures.get(path).map(|image| image.pixels()),
        _ => None,
    };
    let item = state.media.as_ref().filter(|item| item.kind == artosia_slides::frame::MediaKind::Video).and_then(|_| s.link.item_picture());
    let qris = state.slide.as_ref().filter(|slide| !slide.qris.is_empty()).and_then(|slide| s.slide_pictures.get(&slide.qris));
    let photo2 = state.slide.as_ref().filter(|slide| !slide.image2.is_empty()).and_then(|slide| s.slide_pictures.get(&slide.image2));
    let media = Media { slide: picture.map(|image| image.pixels()), qris: qris.map(|image| image.pixels()), photo2: photo2.map(|image| image.pixels()), picture: moving.or(scene).or(base.picture), item, ..base };
    artosia_slides::audience::thumbnail(state, width, media, s.now)
}

pub(crate) fn topbar(s: &App, k: &Kit, insets: rune::ChromeInsets, wide: bool) -> El {
    let search = row()
        .key("search-button")
        .role("button")
        .label(t::SEARCH_PLACEHOLDER())
        // A laptop's width leaves the search less room, so the buttons keep their words.
        // The search box is the part that gives: a language with longer names for the six
        // buttons narrows it, and never pushes Settings under the window's own buttons.
        .w(if wide { 340.0 } else { 260.0 })
        .shrink()
        .min_w(150.0)
        .h(34.0)
        .px(space::S3)
        .gap(space::S2)
        .center_y()
        .radius(k.radius.lg)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_base)
        .hover(k.c.hover)
        .press(k.c.pressed)
        .cursor(Cursor::Text)
        .child(icon(&rune_kit::glyphs::SEARCH, 16.0).color(k.c.text_muted).a11y_hidden())
        .child(text(t::SEARCH_PLACEHOLDER()).font(type_::BODY).color(k.c.text_muted).truncate().min_w(0.0).a11y_hidden())
        .child(spacer())
        .child(keycap(k, t::KEY_SEARCH(), false))
        .on_press(|s: &mut App| s.open_palette(Scope::All, ""));
    let clock = text(artosia_slides::stage::wall_clock(s.now)).key("clock").font(type_::CLOCK).color(k.c.text_base);
    row()
        .key("topbar")
        .w_full()
        .h(size::TOPBAR)
        // The band is the window's title bar: it drags the window, and leaves room for the
        // system's own buttons at either end.
        .window_drag()
        .pl(space::S4 + insets.leading)
        .pr(space::S4 + insets.trailing)
        .gap(if wide { space::S3 } else { space::S2 })
        .center_y()
        .fill(k.c.bg_base)
        .child(
            row()
                .w(size::TOP_LEAD - space::S4 - space::S3)
                .gap(space::S2)
                .center_y()
                .child(icon(&icons::LOGO, 18.0).color(k.c.text_base).a11y_hidden())
                .child(text(t::APP_NAME()).font(type_::TITLE).color(k.c.text_base)),
        )
        .child(search)
        .child(spacer())
        // A downloaded update stays findable here until it is installed (UPDATEASK1).
        .children(s.update_waiting.as_ref().map(|_| btn(t::UPDATE_BUTTON()).icon(&icons::IMPORT).primary().build(k, |s, _| s.update_card = true).key("update-button")))
        // Two groups: what Artosia is connected to, and the program's own settings, last, where
        // a person looks for them. What the projector draws is the Design tab.
        .child(btn(t::BTN_SCREENS()).icon(&icons::SCREEN).ghost().anchor(crate::palette::Command::Screens, crate::guide::Place::Bar).build(k, |s, _| s.sheet = Sheet::Screens))
        .child(btn(t::BTN_PHONE()).icon(&icons::PHONE).ghost().anchor(crate::palette::Command::Remote, crate::guide::Place::Bar).build(k, |s, _| s.sheet = Sheet::Remote))
        .child(btn(t::BTN_STREAM()).icon(&icons::STREAM).ghost().active(s.stream.is_some()).anchor(crate::palette::Command::Stream, crate::guide::Place::Bar).build(k, |s, _| s.open_stream()))
        .child(btn(t::BTN_LISTEN()).icon(&icons::MIC).ghost().anchor(crate::palette::Command::Listen, crate::guide::Place::Bar).build(k, |s, _| s.open_listen()))
        .child(el().w(1.0).h(20.0).fill(k.c.border_base).a11y_hidden())
        .child(btn(t::BTN_SETTINGS()).icon(&icons::SLIDERS).ghost().anchor(crate::palette::Command::Settings, crate::guide::Place::Bar).build(k, |s, tx| {
            s.sheet = Sheet::Settings;
            tx.focus(SETTINGS_FIRST, false);
        }))
        // The clock gives way first: the taskbar has one.
        .children(wide.then(|| el().w(space::S2)))
        .children(wide.then_some(clock))
}

pub(crate) fn statusbar(s: &App, k: &Kit) -> El {
    let status = s.link.status();
    let (dot, words): (rune::Color, String) = if let Some(problem) = &s.store_problem {
        (theme::warn_ink(), t::library_in_memory(problem))
    } else if !s.link.is_started() {
        (k.c.text_faint, if s.folder.is_none() { t::OUTPUT_PRACTICE() } else { t::OUTPUT_OFF() }.to_string())
    } else if s.settings.projector_off {
        (k.c.text_faint, t::OUTPUT_OFF().to_string())
    } else if let Some(problem) = &status.problem {
        (theme::warn_ink(), problem.clone())
    } else if !status.connected {
        (theme::warn_ink(), t::OUTPUT_STARTING().to_string())
    } else {
        match status.audience {
            Some(screen) => (rune::oklch(0.62, 0.17, 150.0), t::output_on_screen(screen + 1)),
            None if s.settings.projector_here => (rune::oklch(0.62, 0.17, 150.0), t::OUTPUT_HERE().to_string()),
            None => (k.c.text_faint, t::OUTPUT_NO_SCREEN().to_string()),
        }
    };
    let mut bar = row()
        .key("statusbar")
        .w_full()
        .h(size::STATUS)
        .px(space::S4)
        .gap(space::S4)
        .center_y()
        .fill(k.c.bg_base)
        .child(
            row()
                .key("output-status")
                .role("button")
                .label(t::BTN_SCREENS())
                .h(24.0)
                .px(space::S1)
                .radius(k.radius.sm)
                .hover(k.c.hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut App| s.sheet = Sheet::Screens)
                .gap(space::S2)
                .center_y()
                .child(el().size(8.0, 8.0).radius(4.0).fill(dot).a11y_hidden())
                .child(text(words).font(type_::SMALL).color(k.c.text_muted).truncate()),
        );
    if let Some(error) = &status.media_error {
        bar = bar.child(text(crate::why::media_problem(error)).font(type_::SMALL).color(theme::warn_ink()).truncate());
    }
    // One language alone is held back from the room's others: the whole line turns yellow, as for anything hidden.
    if let Some(only) = &s.only_language {
        bar = bar.child(text(t::only_language_showing(&crate::ui::languages::name_in_sentence(only))).font(type_::SMALL_STRONG).color(theme::warn_ink()).truncate().key("only-language-status"));
    }
    if s.remote.is_some() {
        bar = bar.child(text(t::REMOTE_ON()).font(type_::SMALL).color(k.c.text_muted));
    }
    // Lit for as long as what is heard is being kept, and a press opens where that is switched.
    if s.recording() {
        bar = bar.child(
            crate::ui::widgets::state_pill(t::REC_ON(), theme::accent(), rune::Color::WHITE)
                .key("recording")
                .role("button")
                .label(t::REC_ON())
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut App| {
                    s.open_listen();
                    s.listen_part = 1;
                }),
        );
    }
    bar.child(spacer())
        .children(key_hints(s, k))
        .child(
            row()
                .key("keys-button")
                .role("button")
                .label(t::CMD_KEYS())
                .h(24.0)
                .px(space::S1)
                .center_y()
                .radius(k.radius.sm)
                .hover(k.c.hover)
                .cursor(Cursor::Pointer)
                .gap(6.0)
                .child(icon(&icons::KEYBOARD, 16.0).color(k.c.text_muted).a11y_hidden())
                .child(key_hint(k, "?", t::HINT_KEYS()))
                .on_press(|s: &mut App| s.sheet = Sheet::Keys),
        )
}

/// What the keys do while Ctrl or Shift is held. A held key changes what the arrows mean, so
/// the bar says so for as long as it is held and no longer; at rest every key is printed on
/// the control it presses (owner, 2026-11-11: a list of keys at the bottom "doesn't really
/// help").
fn key_hints(s: &App, k: &Kit) -> Vec<El> {
    let held = |words: &str| crate::ui::widgets::state_pill(&crate::ui::widgets::held_key_words(words), theme::accent(), rune::Color::WHITE);
    let live = s.live.is_some();
    if s.held_shift && !s.held_ctrl && live {
        return vec![held(t::HELD_SHIFT()), key_hint(k, "Up Down", t::HINT_PICK()), key_hint(k, "Shift", t::HINT_LET_GO()), key_hint(k, "Esc", t::HINT_CANCEL())];
    }
    if s.held_ctrl && !s.held_shift && live {
        return vec![held(t::HELD_CTRL()), key_hint(k, "Up Down", t::HINT_RING()), key_hint(k, "Enter", t::BTN_SHOW())];
    }
    Vec::new()
}

pub(crate) fn toast(s: &App, k: &Kit) -> Option<El> {
    let toast = s.toast.as_ref()?;
    let mut body = row()
        .key("toast")
        .h(44.0)
        .px(space::S4)
        .gap(space::S3)
        .center_y()
        .radius(k.radius.lg)
        .fill(k.c.layer_04)
        .border(1.0, k.c.border_strong)
        .shadow(8.0, 24.0, rune::Color::BLACK.alpha(0.4))
        .live_region(rune::LiveRegion::Polite)
        .transition(Transition::opacity())
        .child(text(toast.text.clone()).font(type_::BODY).color(k.c.text_base).truncate());
    if toast.undo.is_some() {
        // A date of a repeating event that was just dropped elsewhere can take the whole series along.
        if matches!(toast.undo, Some(crate::state::Undo::Moved { .. })) {
            body = body.child(btn(t::CAL_ALL_DATES()).small().build(k, |s, _| s.move_all_dates()).key("toast-all-dates"));
        }
        // The key is printed on the button: a tester guessed it.
        body = body.child(btn(t::BTN_UNDO()).small().hint("Ctrl Z").build(k, |s, _| s.undo()));
    }
    Some(body.anchored("statusbar", Side::Top, Align::Center, space::S3))
}

/// The window of the open tab, between the tabs and the status bar.
fn window(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> El {
    match s.tab {
        Tab::Plan => shell::view(s, cx, k, layer),
        Tab::Notices => shell::beside_live(s, cx, k, layer, announcements::view),
        Tab::Look => sheets::design(s, cx, k, layer),
        Tab::Calendar => calendar::view(s, cx, k, layer),
        Tab::People => people::view(s, cx, k, layer),
        Tab::Giving => giving::view(s, cx, k, layer),
        Tab::Templates => templates::view(s, k),
    }
}

/// While files hover over the window: a ring round it and what a drop does, in its middle.
fn drop_veil(k: &Kit) -> El {
    el().key("drop-veil")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .px(space::S3).py(space::S3)
        .fill(rune::Color::BLACK.alpha(0.45))
        .a11y_hidden()
        .child(
            el().w_full()
                .h_full()
                .radius(k.radius.lg)
                .border(3.0, theme::accent())
                .border_dash(14.0, 8.0)
                .center()
                .child(
                    col().gap(space::S2).center().px(space::S6).py(space::S4).radius(k.radius.lg).fill(k.c.layer_01)
                        .child(icon(&icons::IMPORT, 28.0).color(theme::accent()))
                        .child(text(t::DROP_HINT()).font(type_::BODY_STRONG).color(k.c.text_base)),
                ),
        )
}

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    theme::set_dark(match s.settings.appearance {
        crate::state::Appearance::Auto => cx.system_dark(),
        crate::state::Appearance::Light => false,
        crate::state::Appearance::Dark => true,
    });
    t::set_language(&s.settings.language);
    s.motion_reduced.store(cx.system_reduced_motion(), std::sync::atomic::Ordering::Relaxed);
    let k = theme::kit();
    crate::guide::anchors::begin_frame();
    cx.caption_color(k.c.text_base);
    let insets = cx.chrome_insets();
    let mut layer: Vec<El> = Vec::new();
    if let Some((direction, page)) = s.mock {
        let mut layer: Vec<El> = Vec::new();
        let body = match direction {
            'a' => mock_a::page(s, cx, k, page, &mut layer),
            'b' => mock_b::page(s, cx, k, page, &mut layer),
            'x' | 'y' | 'z' => mock_lyrics::page(s, cx, k, direction, page, &mut layer),
            _ => mock_c::page(s, cx, k, page, &mut layer),
        };
        return rune_kit::root(body, layer);
    }
    let sf = theme::surf();
    let hline = || el().h(1.0).w_full().fill(sf.edge).a11y_hidden();
    let body = col()
        .key("window")
        .w_full()
        .h_full()
        .fill(sf.chrome)
        .child(topbar(s, k, insets, cx.layout_size("window").map(|size| size[0]).unwrap_or(1366.0) >= 1560.0).fill(sf.chrome))
        .child(hline())
        .child(tabs::bar(s, k))
        .child(hline())
        .child(window(s, cx, k, &mut layer))
        .child(hline())
        .child(statusbar(s, k).fill(if s.only_language.is_some() { theme::warn().alpha(0.22) } else { sf.chrome }))
        .on_paste(|s: &mut App, text: &str, _: &mut Tx| s.song_from_clipboard(text))
        // A drop anywhere is imported by what each file holds (GESTURES1).
        .on_drop_files(|s: &mut App, paths: &[std::path::PathBuf], _: &mut Tx| {
            s.drop_hover = false;
            s.import_dropped(paths);
        })
        .on_drop_hover(|s: &mut App, over: bool, _: &mut Tx| s.drop_hover = over);
    if s.drop_hover {
        layer.push(drop_veil(k));
    }
    if s.palette.open {
        palette::view(s, k, &mut layer);
    }
    sheets::view(s, k, &mut layer, cx.layout_size("window").map(|size| size[1]).unwrap_or(768.0));
    languages::picker(s, k, &mut layer);
    pptx_import::view(s, k, &mut layer, cx.layout_size("window").map(|size| size[1]).unwrap_or(768.0));
    web_songs::view(s, k, &mut layer);
    plans::view(s, k, &mut layer);
    scene::dialog(s, k, &mut layer, cx.layout_size("window").map(|size| size[1]).unwrap_or(768.0));
    layer.extend(toast(s, k));
    tour::view(s, cx, k, &mut layer);
    onboard::view(s, cx, k, &mut layer);
    rune_kit::root(body, layer)
}

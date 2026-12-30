//! The operator window. Left to right is the order of work: the plan, the slides of the
//! open item, and what is live.

mod announcements;
mod backdrops;
mod bibles;
mod calendar;
pub(crate) mod colour;
mod editor;
mod languages;
mod moving;
pub(crate) mod motion;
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
mod gallery;
pub use sheets::SETTINGS_FIRST;
mod shell;
mod slide_edit;
pub(crate) mod slides;
pub(crate) mod suggest;
pub(crate) mod tabs;
pub(crate) mod tour;
pub mod widgets;

use artosia_slides::audience::Media;
use rune::{Cursor, Cx, El, Tx, col, el, icon, row, spacer, text};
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

/// A screen state drawn small as the projector shows it, in the projector's own shape.
pub fn thumb(s: &App, state: &artosia_slides::frame::OutputState, width: f32) -> El {
    thumb_shaped(s, state, s.slide_shape(), width)
}

/// [`thumb`] in a shape of its own: a sheet being edited keeps the 16 by 9 its boxes are worked out in.
pub fn thumb_shaped(s: &App, state: &artosia_slides::frame::OutputState, shape: (f32, f32), width: f32) -> El {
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
    artosia_slides::audience::thumbnail(state, shape, width, media, s.now)
}

/// The window's title band: the mark, the search in its middle as Spotify and Slack have it, and the
/// clock. Everything else that stood here has its own place: the pages are in the rail, and what
/// Artosia is connected to is in the bar at the foot, where its state is said too.
pub(crate) fn topbar(s: &App, k: &Kit, insets: rune::ChromeInsets) -> El {
    let search = row()
        .key("search-button")
        .role("button")
        .label(t::SEARCH_PLACEHOLDER())
        .w(420.0)
        .shrink()
        .min_w(150.0)
        .h(30.0)
        .px(space::S3)
        .gap(space::S2)
        .center_y()
        .radius(k.radius.md)
        .fill(k.c.layer_02)
        .hover(k.c.hover)
        .cursor(Cursor::Text)
        .child(icon(&rune_kit::glyphs::SEARCH, 16.0).color(k.c.text_muted).a11y_hidden())
        .child(text(t::SEARCH_PLACEHOLDER()).font(type_::BODY).color(k.c.text_muted).truncate().min_w(0.0).a11y_hidden())
        .child(spacer())
        .child(keycap(k, t::KEY_SEARCH(), false))
        .on_press(|s: &mut App| s.open_palette(Scope::All, ""));
    row()
        .key("topbar")
        .w_full()
        .h(size::TOPBAR)
        // The band is the window's title bar: it drags the window, and leaves room for the
        // system's own buttons at either end.
        .window_drag()
        .pl(space::S4 + insets.leading)
        .pr(space::S4 + insets.trailing)
        .gap(space::S3)
        .center_y()
        .child(
            row()
                .grow(1.0)
                .gap(space::S2)
                .center_y()
                .child(icon(&icons::LOGO, 18.0).color(k.c.text_base).a11y_hidden())
                .child(text(t::APP_NAME()).font(type_::TITLE).color(k.c.text_base)),
        )
        .child(search)
        .child(
            row()
                .grow(1.0)
                .gap(space::S3)
                .center_y()
                .child(spacer())
                // A downloaded update stays findable here until it is installed (UPDATEASK1).
                .children(s.update_waiting.as_ref().map(|_| btn(t::UPDATE_BUTTON()).icon(&icons::IMPORT).primary().build(k, |s, _| s.update_card = true).key("update-button")))
                .child(text(artosia_slides::stage::wall_clock(s.now)).key("clock").font(type_::CLOCK).color(k.c.text_base)),
        )
}

/// Whether the room's screen is being drawn: the colour of its lamp, and the words beside it.
fn projector_says(s: &App, k: &Kit) -> (rune::Color, String) {
    let status = s.link.status();
    let on = || k.c.text_base;
    if let Some(problem) = &s.store_problem {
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
            Some(screen) => (on(), t::output_on_screen(screen + 1)),
            None if s.settings.projector_here => (on(), t::OUTPUT_HERE().to_string()),
            None => (k.c.text_faint, t::OUTPUT_NO_SCREEN().to_string()),
        }
    }
}

/// The foot of the window: each thing Artosia is connected to, with what it is doing now. One press
/// opens its page in Settings.
pub(crate) fn statusbar(s: &App, k: &Kit) -> El {
    use crate::guide::Place;
    use crate::palette::Command;
    let status = s.link.status();
    let (lamp, words) = projector_says(s, k);
    let mut bar = row()
        .key("statusbar")
        .w_full()
        .h(size::STATUS)
        .px(space::S2)
        .gap(space::S2)
        .center_y()
        .child(btn(t::BTN_SCREENS()).icon(&icons::SCREEN).small().ghost().anchor(Command::Screens, Place::Bar).build(k, |s, _| s.sheet = Sheet::Screens))
        .child(
            row()
                .key("output-status")
                .gap(space::S2)
                .center_y()
                .min_w(0.0)
                .pr(space::S3)
                .child(el().size(8.0, 8.0).fill(lamp).a11y_hidden())
                .child(text(words).font(type_::SMALL).color(k.c.text_muted).truncate()),
        )
        .child(btn(t::BTN_PHONE()).icon(&icons::PHONE).small().ghost().active(s.remote.is_some()).help(if s.remote.is_some() { t::REMOTE_ON() } else { t::BTN_PHONE() }).anchor(Command::Remote, Place::Bar).build(k, |s, _| s.sheet = Sheet::Remote))
        .child(btn(t::BTN_STREAM()).icon(&icons::STREAM).small().ghost().active(s.stream.is_some()).anchor(Command::Stream, Place::Bar).build(k, |s, _| s.open_stream()))
        .child(btn(t::BTN_LISTEN()).icon(&icons::MIC).small().ghost().active(s.listener.is_some()).anchor(Command::Listen, Place::Bar).build(k, |s, _| s.open_listen()));
    // The stream dialog is closed during a service: how the stream stands is read here.
    if let Some(problem) = s.stream.as_ref().and_then(|stream| stream.status().problem()).or_else(|| s.stream_problem.clone()) {
        bar = bar.child(text(problem).key("stream-status").font(type_::SMALL).color(theme::warn_ink()).truncate());
    } else if let Some(stream) = &s.stream {
        bar = bar.child(text(stream.words()).key("stream-status").font(type_::SMALL).color(k.c.text_muted).truncate());
    }
    if let Some(error) = &status.media_error {
        bar = bar.child(text(crate::why::media_problem(error)).font(type_::SMALL).color(theme::warn_ink()).truncate());
    }
    // One language alone is held back from the room's others: the whole line turns yellow, as for anything hidden.
    // A press ends it, on every page and with any song live: the Live pane has no chip for it when the song lacks it.
    if let Some((only, shows)) = s.alone() {
        let name = crate::ui::languages::name_in_sentence(only);
        let words = if shows { t::only_language_showing(&name) } else { t::only_language_missing(&name) };
        bar = bar.child(shell::off_pill(k, "only-language-status", words, t::CMD_ALL_LANGUAGES(), App::show_all_languages));
    }
    // Lit for as long as what is heard is being kept, and a press opens where that is switched.
    if s.recording() {
        bar = bar.child(
            crate::ui::widgets::state_pill(t::REC_ON(), theme::accent(), theme::on_accent())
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
    bar.child(spacer()).children(key_hints(s, k)).child(
        row()
            .key("keys-button")
            .role("button")
            .label(t::CMD_KEYS())
            .h(26.0)
            .px(space::S2)
            .center_y()
            .radius(k.radius.md)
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
    let held = |words: &str| crate::ui::widgets::state_pill(&crate::ui::widgets::held_key_words(words), theme::accent(), theme::on_accent());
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
        .h(size::STATUS)
        .max_w(720.0)
        .pl(space::S3)
        .pr(space::S1)
        .gap(space::S3)
        .center_y()
        .fill(k.c.text_base)
        .live_region(rune::LiveRegion::Polite)
        .child(text(toast.text.clone()).font(type_::BODY_STRONG).color(k.c.page).truncate().min_w(0.0).pr(space::S2));
    if toast.undo.is_some() {
        // A date of a repeating event that was just dropped elsewhere can take the whole series along.
        if matches!(toast.undo, Some(crate::state::Undo::Moved { .. })) {
            body = body.child(btn(t::CAL_ALL_DATES()).small().build(k, |s, _| s.move_all_dates()).key("toast-all-dates"));
        }
        // The key is printed on the button: a tester guessed it.
        body = body.child(btn(t::BTN_UNDO()).small().hint("Ctrl Z").build(k, |s, _| s.undo()));
    }
    let keys = rune::memo::window_layout("statusbar").zip(rune::memo::window_layout("keys-button")).map_or(104.0, |(bar, keys)| bar[0] + bar[2] - keys[0] + space::S2);
    // In the foot's own line, left of the keys' button: over it, it covered Show and Next.
    Some(motion::message(row().key("toast-place").pin(None, None, Some(keys), Some(0.0)).child(body)))
}

/// The open page, and under it what the room sees. The service's own page has Preview and Live, so
/// there the bar would say it twice; everywhere else Next, Black and the projector's switch stay one
/// press away.
fn page(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> El {
    // The first frame of a window is drawn before it has a size: a laptop's 1366 by 768.
    let room = cx.layout_size("page").unwrap_or([1366.0 - size::RAIL, 768.0 - size::TOPBAR - size::STATUS]);
    let body = if s.settings_page() {
        sheets::settings_page(s, k, layer)
    } else {
        match s.tab {
            Tab::Plan => shell::view(s, cx, k, layer),
            Tab::Notices => announcements::view(s, k, [room[0], room[1] - live::BAR]),
            Tab::Look => sheets::design(s, cx, k, layer),
            Tab::Calendar => calendar::view(s, cx, k, layer),
            Tab::People => people::view(s, cx, k, layer),
            Tab::Giving => giving::view(s, cx, k, layer),
        }
    };
    let body = col().w_full().grow(1.0).min_h(0.0).fill(theme::surf().work).child(body);
    col().key("page").grow(1.0).min_w(0.0).h_full().min_h(0.0).child(body).children(s.has_live_bar().then(|| live::bar(s, k)))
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
    widgets::hold_keys(s.held_ctrl, s.held_shift);
    s.motion_reduced.store(cx.system_reduced_motion(), std::sync::atomic::Ordering::Relaxed);
    let k = theme::kit();
    crate::guide::anchors::begin_frame();
    cx.caption_color(k.c.text_base);
    let insets = cx.chrome_insets();
    let mut layer: Vec<El> = Vec::new();
    motion::begin_frame(cx.layout_size("window"));
    let sf = theme::surf();
    let body = col()
        .key("window")
        .w_full()
        .h_full()
        .fill(sf.chrome)
        .child(topbar(s, k, insets))
        .child(row().w_full().grow(1.0).min_h(0.0).child(tabs::rail(s, k)).child(page(s, cx, k, &mut layer)))
        .child(statusbar(s, k).fill(if s.alone().is_some_and(|(_, shows)| shows) { theme::warn().alpha(0.22) } else { sf.chrome }))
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
    gallery::view(s, k, &mut layer, cx.layout_size("window").map(|size| size[1]).unwrap_or(768.0));
    languages::picker(s, k, &mut layer);
    pptx_import::view(s, k, &mut layer, cx.layout_size("window").map(|size| size[1]).unwrap_or(768.0));
    web_songs::view(s, k, &mut layer);
    plans::view(s, k, &mut layer);
    plan::heading_box(s, k, &mut layer);
    scene::dialog(s, k, &mut layer, cx.layout_size("window").map(|size| size[1]).unwrap_or(768.0));
    layer.extend(toast(s, k));
    tour::view(s, cx, k, &mut layer);
    onboard::view(s, cx, k, &mut layer);
    rune_kit::root(motion::body(body, s.plan_drag.is_some() || s.carried.is_some()), layer).motion(rune::Spring::NONE)
}

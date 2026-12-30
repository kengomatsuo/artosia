//! The audience screen: text over a background, drawn the same in a preview and on the projector.
//!
//! Every size is a fraction of the height, with 1080 as the reference, so a 1920x1080 canvas
//! scaled down wraps its lines exactly where the projector does.

use std::hash::{Hash, Hasher};

use artosia_core::deck::{Slide, SlideKind};
use rune::{Align, Color, El, Pixels, Spring, SpringPair, SurfaceFit, TextStyle, Transition, col, el, row, text};

use crate::frame::{Countdown, JoinCode, OutputState};
use crate::feed::{self, Which};
use crate::fonts;
use crate::look::{Background, Look, Outline, Place, rgb};
use crate::notice;
use crate::voices;
use crate::warta::{Field, TextBox};

/// Pictures and video a screen draws; the caller loads them.
#[derive(Clone, Copy, Default)]
pub struct Media<'a> {
    /// The decoded background picture, or a video's first frame in a preview.
    pub picture: Option<&'a Pixels>,
    /// The background is a video or camera with frames, on the output only.
    pub video: bool,
    pub logo: Option<&'a Pixels>,
    /// The picture of the slide being drawn, when it has one and it has loaded.
    pub slide: Option<&'a Pixels>,
    /// The QRIS picture of the transfer slide being drawn, when it has one and it has loaded.
    pub qris: Option<&'a Pixels>,
    /// The second picture of the slide being drawn, when it has one and it has loaded.
    pub photo2: Option<&'a Pixels>,
    /// The newest picture of the video item in front, in a preview; the output draws the item's
    /// own surface instead.
    pub item: Option<&'a Pixels>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    /// The real screen: soft text shadow, cross-fades.
    Output,
    /// A preview in the operator window: nothing that costs a blur pass, and a thinner ring of
    /// copies for the outline.
    Preview,
    /// A tile a few hundred points wide, such as a look's sample: no shadow and no outline.
    Tile,
}

/// Seconds left as "4:59", or "1:04:59" past an hour.
pub fn clock_text(seconds: f64) -> String {
    let total = seconds.max(0.0).ceil() as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

fn key_of(slide: &Slide) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (&slide.label, &slide.heading, &slide.text, &slide.second, &slide.image).hash(&mut hasher);
    slide.notice.hash(&mut hasher);
    // Another language, or the other half of a split slide, is another slide to fade to.
    if !slide.more.is_empty() || slide.part.is_some() {
        (&slide.more, slide.part).hash(&mut hasher);
    }
    format!("slide-{:x}", hasher.finish())
}

fn background(look: &Look, w: f32, h: f32, media: Media, detail: Detail) -> El {
    let layer = el().key("background").absolute(0.0, 0.0).size(w, h).transition(whole()).instant_changes().a11y_hidden();
    match &look.background {
        Background::Solid(color) => layer.fill(rgb(*color)),
        Background::Gradient(top, bottom) => layer.gradient(rgb(*top), rgb(*bottom)),
        // The compositor paints the slot; where none does, the gradient under it shows. Only
        // the projector moves: the operator's previews and tiles hold one still pose, so the
        // console does not redraw every frame through a whole service.
        Background::Live(live) => {
            let (mark, data) = crate::live::slot(live, detail == Detail::Output);
            layer.gradient(rgb(live.colours[0]), rgb(live.colours[1])).child(rune::effect(mark).effect_data(data).absolute(0.0, 0.0).size(w, h))
        }
        Background::Image(_) | Background::Video(_) | Background::Camera(_) => {
            let layer = layer.fill(Color::BLACK);
            match media.picture {
                _ if media.video => layer.child(video(Which::Background, true, w, h)),
                Some(picture) => layer.pixels_fit(picture, SurfaceFit::Fill),
                None => layer,
            }
        }
    }
}

/// The slot the projector's painter draws a feed's frames in.
fn video(which: Which, fill: bool, w: f32, h: f32) -> El {
    let (mark, data) = feed::slot(which, fill);
    rune::effect(mark).effect_data(data).absolute(0.0, 0.0).size(w, h)
}

// How the projector goes from one thing to the next. The old picture is drawn over the new one while it
// leaves, which is what each pair of times counts on. The operator's previews show every change at once:
// they sit inside an element that lands its changes (`El::instant_changes`).

/// Words over the background: the old ones are nearly gone before the new ones can be read, so the room
/// never sees two verses on top of each other.
fn words() -> Transition {
    fading(0.16, 0.08)
}

/// A sheet or a picture that covers the background: the new one is whole at once and the old one clears
/// off it, so the background never shows through between two of them. It clears as fast as words do: two
/// announcements read through each other as badly as two verses.
fn sheet() -> Transition {
    fading(0.05, 0.08)
}

/// What goes with Black, and the logo.
fn whole() -> Transition {
    fading(0.2, 0.12)
}

fn fading(come: f32, leave: f32) -> Transition {
    Transition::opacity().springs(SpringPair::new(Spring::new(come, 0.0), Spring::new(leave, 0.0)))
}

struct Sizes {
    main: TextStyle,
    second: TextStyle,
    heading: TextStyle,
    gap: f32,
}

fn sizes(size: f32, look: &Look, slide: &Slide) -> Sizes {
    let second = TextStyle::new((size * 0.7).round(), (look.weight - 200.0).max(400.0)).family(fonts::family_for(&look.font, "", &slide.second)).lh((size * 0.7 * 1.26).round());
    Sizes {
        main: TextStyle::new(size, look.weight).family(fonts::family_for(&look.font, &slide.lang, &slide.text)).lh((size * 1.24).round()),
        second: if fonts::cjk(&slide.second) { second } else { second.italic() },
        heading: TextStyle::new((size * 1.3).round(), 800.0).family(fonts::family_for(&look.font, &slide.lang, &slide.heading)).lh((size * 1.3 * 1.15).round()),
        gap: (size * 0.42).round(),
    }
}

/// A line of text with what sits under it: the outline, as copies of the text offset round a
/// circle in the outline's colour (Rune has no text stroke), then the shadow. `paint` makes the
/// text in a colour; `h` is the screen's height, which the outline's width is a fraction of.
fn dressed(look: &Look, detail: Detail, h: f32, width: f32, ink: Color, paint: impl Fn(Color) -> El) -> El {
    let u = h / 1080.0;
    let body = paint(ink);
    let shaded = look.shaded() && detail == Detail::Output;
    // A thumbnail is too small to show a line round the letters, and a plan can hold many.
    let outline = if detail == Detail::Tile { Outline::Off } else { look.outline };
    if !shaded && outline == Outline::Off {
        return body;
    }
    let mut stack = el().w(width);
    if shaded {
        // A blurred copy under the text keeps it readable over a video frame as bright as the words.
        stack = stack.child(paint(look.shade()).absolute(0.0, (3.0 * u).max(1.0)).blur((7.0 * u).max(1.0)).opacity(0.9).a11y_hidden());
    }
    if outline != Outline::Off {
        let reach = outline.reach(h);
        // The projector draws the full ring; a preview, drawn small, needs only eight.
        let copies = if detail == Detail::Output { outline.copies() } else { 8 };
        let line = rgb(look.outline_ink);
        for step in 0..copies {
            let angle = std::f32::consts::TAU * step as f32 / copies as f32;
            stack = stack.child(paint(line).absolute(reach * angle.cos(), reach * angle.sin()).a11y_hidden());
        }
    }
    stack.child(body)
}

/// A slide's words as a table: a line holding a tab is a row and the tabs part its cells.
/// None when no line holds one. A bulletin's schedule or a birthday list arrives this way.
fn table_of(text: &str) -> Option<Vec<Vec<&str>>> {
    text.contains('\t').then(|| text.lines().map(|line| line.split('\t').map(str::trim).collect()).collect())
}

/// The width each column needs at a text style, and the gap between columns.
fn column_widths(rows: &[Vec<&str>], style: TextStyle) -> (Vec<f32>, f32) {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut widths = vec![0f32; columns];
    for cells in rows {
        // A line with no tab in a table is a heading across it, and claims no column.
        if cells.len() < 2 {
            continue;
        }
        for (at, cell) in cells.iter().enumerate() {
            widths[at] = widths[at].max(rune::text::measure(cell, &[], style, None).0.ceil());
        }
    }
    (widths, (style.size * 1.1).round())
}

/// The largest text size at which a slide fits its box.
fn fit(slide: &Slide, look: &Look, width: f32, height: f32, base: f32, floor: f32) -> f32 {
    let mut size = base;
    if let Some(rows) = table_of(&slide.text) {
        // A table never wraps a cell: it shrinks until its widest row and all its rows fit.
        for _ in 0..40 {
            let s = sizes(size, look, slide);
            let (widths, gap) = column_widths(&rows, s.main);
            let wide = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
            let mut tall = rows.len() as f32 * (size * 1.24).round();
            if !slide.heading.is_empty() {
                tall += rune::text::measure(&slide.heading, &[], s.heading, Some(width)).1 + s.gap;
            }
            if (wide <= width && tall <= height) || size <= floor {
                break;
            }
            size = (size * 0.94).floor();
        }
        return size.max(floor);
    }
    if slide.kind == SlideKind::Lyrics {
        // A sung line reads best unbroken: shrink until the widest line fits before wrapping any.
        let style = sizes(size, look, slide).main;
        let widest = slide.text.lines().map(|line| rune::text::measure(line, &[], style, None).0).fold(0.0, f32::max);
        if widest > width {
            size = (size * width / widest).floor().max((base * 0.6).floor());
        }
    }
    // Measured as `slide_text` draws them: Korean wraps between words and may take a line more.
    let [words, heading, second] = [&slide.text, &slide.heading, &slide.second].map(|words| artosia_core::text::keep_words(words));
    for _ in 0..28 {
        let s = sizes(size, look, slide);
        let mut total = rune::text::measure(&words, &[], s.main, Some(width)).1;
        if !heading.is_empty() {
            total += rune::text::measure(&heading, &[], s.heading, Some(width)).1 + s.gap;
        }
        if !second.is_empty() {
            total += rune::text::measure(&second, &[], s.second, Some(width)).1 + s.gap;
        }
        if total <= height || size <= floor {
            break;
        }
        size = (size * 0.94).floor();
    }
    size.max(floor)
}

/// A slide's picture: the whole screen, to its edges, when the slide has no words, the upper part when it has.
fn slide_picture(slide: &Slide, picture: &Pixels, w: f32, h: f32) -> El {
    let (mx, my) = if notice::is_picture(slide) { (0.0, 0.0) } else { ((w * 0.04).round(), (h * 0.05).round()) };
    let tall = if notice::is_picture(slide) { h } else { (h * PICTURE_SHARE).round() - my };
    el().key(format!("{}-picture", key_of(slide))).absolute(mx, my).size(w - 2.0 * mx, tall).pixels_fit(picture, SurfaceFit::Fit).transition(sheet()).a11y_hidden()
}

/// How much of the screen's height a picture takes when words sit under it.
const PICTURE_SHARE: f32 = 0.56;

/// The boxes of an announcement that the look's own slide draws, in a `w` by `h` space: its heading over its words,
/// where `slide_text` puts them (same margins, same fit, same size and gap, the block set by the look's place).
pub fn plain_boxes(slide: &Slide, look: &Look, w: f32, h: f32, under_picture: bool) -> Vec<TextBox> {
    let u = h / 1080.0;
    let (mx, mut my) = ((w * 0.07).round(), (h * 0.085).round());
    let caption_room = if slide.caption.is_empty() && slide.part.is_none() { 0.0 } else { (64.0 * u).round() };
    let (box_w, mut box_h) = (w - 2.0 * mx, h - 2.0 * my - caption_room);
    if under_picture {
        let top = (h * PICTURE_SHARE).round();
        box_h = (h - top - my * 0.6).max(1.0);
        my = top;
    }
    let (base_size, floor) = ((66.0 * u * look.size).round(), (26.0 * u).round().max(4.0));
    let s = sizes(fit(slide, look, box_w, box_h, base_size, floor), look, slide);
    let tall = |content: &str, style: TextStyle| rune::text::measure(&artosia_core::text::keep_words(content), &[], style, Some(box_w)).1;
    let head_h = if slide.heading.is_empty() { 0.0 } else { tall(&slide.heading, s.heading) };
    let words_h = match (slide.text.is_empty(), table_of(&slide.text)) {
        (true, _) => 0.0,
        (false, Some(rows)) => rows.len() as f32 * s.main.line_height,
        (false, None) => tall(&slide.text, s.main),
    };
    let gap = if head_h > 0.0 && words_h > 0.0 { s.gap } else { 0.0 };
    let total = head_h + gap + words_h;
    let top = match look.place {
        Place::Top => my,
        Place::Middle => my + (box_h - total) / 2.0,
        Place::Bottom => my + box_h - total,
    };
    // Light words stand on dark, dark words on light, whatever picture is behind them.
    let light = look.ink.iter().map(|c| f32::from(*c)).sum::<f32>() > 3.0 * 128.0;
    let ground = if light { [12, 14, 22] } else { [246, 246, 246] };
    let mut boxes = Vec::new();
    let mut put = |field: Field, y: f32, height: f32, style: TextStyle| {
        let lines = (height / style.line_height.max(1.0)).round().max(1.0) as usize;
        boxes.push(TextBox { field, x: mx, y, w: box_w, h: height, size: style.size, lines, ground: Some(ground), ink: look.ink, family: style.family, weight: style.weight, italic: false, tracking: style.tracking, align: if look.centered { artosia_core::deck::Align::Centre } else { artosia_core::deck::Align::Start }, pad: 0.0 });
    };
    if head_h > 0.0 {
        put(Field::Title, top, head_h, s.heading);
    }
    if words_h > 0.0 {
        put(Field::Body, top + head_h + gap, words_h, s.main);
    }
    boxes
}

fn slide_text(slide: &Slide, look: &Look, w: f32, h: f32, detail: Detail, under_picture: bool) -> El {
    let u = h / 1080.0;
    let ink = look.ink_color();
    let (mx, mut my) = ((w * 0.07).round(), (h * 0.085).round());
    // The foot holds the credit and, on a split slide, its place (1/2).
    let caption_room = if slide.caption.is_empty() && slide.part.is_none() { 0.0 } else { (64.0 * u).round() };
    let (box_w, mut box_h) = (w - 2.0 * mx, h - 2.0 * my - caption_room);
    if under_picture {
        // The words take what the picture leaves.
        let top = (h * PICTURE_SHARE).round();
        box_h = (h - top - my * 0.6).max(1.0);
        my = top;
    }
    let base = match slide.kind {
        SlideKind::Lyrics => 96.0,
        SlideKind::Scripture => 78.0,
        SlideKind::Announcement => 66.0,
    };
    let (base_size, floor) = ((base * u * look.size).round(), (26.0 * u).round().max(4.0));
    // Several languages are blocks of one size; one language keeps the fit it always had.
    let items = voices::of(slide);
    let multi = !slide.more.is_empty();
    let size = if multi { voices::fit(&items, voices::face(look), box_w, box_h, voices::gap(h), base_size, floor) } else { fit(slide, look, box_w, box_h, base_size, floor) };
    let s = sizes(size, look, slide);
    let align = if look.centered { Align::Center } else { Align::Start };
    let line = |content: &str, style: TextStyle, color: Color| -> El {
        // A Korean word is never cut in two where a line of a song wraps.
        dressed(look, detail, h, box_w, color, |paint| text(artosia_core::text::keep_words(content).into_owned()).font(style).color(paint).align(align).w(box_w).wrap())
    };
    let mut block = col().key(key_of(slide)).absolute(mx, my).size(box_w, box_h).gap(s.gap).transition(words()).instant_changes();
    block = match look.place {
        Place::Top => block.justify_start(),
        Place::Middle => block.justify_center(),
        Place::Bottom => block.justify_end(),
    };
    if !slide.heading.is_empty() {
        block = block.child(line(&slide.heading, s.heading, ink).key("heading"));
    }
    if multi {
        let face = voices::face(look);
        block = block.child(voices::column(&items, box_w, box_h, voices::gap(h), &|place| look.voice_ink(place), &|voice, color| line(voice.words, face.of(voice).at(size), color)));
    } else if let Some(rows) = table_of(&slide.text) {
        let (widths, gap) = column_widths(&rows, s.main);
        let wide = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
        let cell = |content: &str, width: f32| -> El { dressed(look, detail, h, width, ink, |paint| text(content).font(s.main).color(paint).w(width).truncate()) };
        let mut table = col().key("table").w(wide.min(box_w));
        for (at, cells) in rows.iter().enumerate() {
            let mut line = row().key(format!("row-{at}")).w(wide.min(box_w)).h(s.main.line_height).gap(gap);
            if cells.len() < 2 {
                line = line.child(cell(cells.first().copied().unwrap_or(""), wide.min(box_w)));
            } else {
                for (column, content) in cells.iter().enumerate() {
                    line = line.child(cell(content, widths.get(column).copied().unwrap_or(0.0)));
                }
            }
            table = table.child(line);
        }
        // The table sits in the middle of the slide with its own columns flush left.
        block = block.child(row().w(box_w).justify_center().child(table));
    } else {
        block = block.child(line(&slide.text, s.main, ink).key("text"));
    }
    if !slide.second.is_empty() {
        block = block.child(line(&slide.second, s.second, ink.alpha(0.86)).key("second"));
    }
    let mut layer = el().key("text-layer").absolute(0.0, 0.0).size(w, h).transition(words()).child(block);
    if !slide.caption.is_empty() {
        let style = TextStyle::new((30.0 * u).round().max(3.0), 500.0).family(fonts::family_for(&look.font, &slide.lang, &slide.caption));
        layer = layer.child(
            text(slide.caption.clone())
                .key(format!("{}-caption", key_of(slide)))
                .font(style)
                .color(ink.alpha(0.7))
                .align(Align::Center)
                .w(box_w)
                .truncate()
                .absolute(mx, h - my - (38.0 * u).round())
                .transition(words()),
        );
    }
    if let Some((at, of)) = slide.part {
        let style = TextStyle::new((30.0 * u).round().max(3.0), 500.0).family(fonts::family(&look.font));
        layer = layer.child(
            text(format!("{at}/{of}"))
                .key(format!("{}-part", key_of(slide)))
                .font(style)
                .color(ink.alpha(0.7))
                .align(Align::End)
                .w(box_w)
                .truncate()
                .absolute(mx, h - my - (38.0 * u).round())
                .transition(words()),
        );
    }
    layer
}

fn countdown(countdown: &Countdown, look: &Look, w: f32, h: f32, now: f64) -> El {
    let u = h / 1080.0;
    let ink = look.ink_color();
    let family = fonts::family(&look.font);
    let digits = TextStyle::new((260.0 * u).round(), 700.0).family(family).features("'tnum' 1");
    let label = TextStyle::new((54.0 * u).round(), 500.0).family(family);
    let mut stack = col().key("countdown").absolute(0.0, 0.0).size(w, h).transition(words()).center().gap((12.0 * u).round());
    if !countdown.label.is_empty() {
        stack = stack.child(text(countdown.label.clone()).font(label).color(ink.alpha(0.8)));
    }
    stack.child(text(clock_text(countdown.ends_at - now)).key("digits").font(digits).color(ink))
}

fn message(message: &str, w: f32, h: f32) -> El {
    let u = h / 1080.0;
    let style = TextStyle::new((40.0 * u).round().max(4.0), 600.0);
    let pill = el()
        .key("message")
        .px((40.0 * u).round())
        .py((18.0 * u).round())
        .radius((20.0 * u).round())
        .max_w(w * 0.86)
        .fill(Color::BLACK.alpha(0.82))
        .border((2.0 * u).max(1.0), Color::WHITE.alpha(0.22))
        // It hangs from the top of the screen, so it comes down from there.
        .transition(whole().combined(Transition::offset(0.0, -h * 0.04)))
        .child(text(message).font(style).color(Color::WHITE).align(Align::Center).wrap());
    col().key("message-layer").absolute(0.0, (h * 0.045).round()).w(w).transition(whole()).center().child(pill.instant_changes())
}

/// The code the room scans, as large as the last row needs: a phone reads one from about ten times
/// its width away, so it takes more than half the height.
fn join(code: &JoinCode, w: f32, h: f32) -> El {
    let u = h / 1080.0;
    let count = code.rows.len().max(1) as f32;
    // Whole points to a module, so no hairline shows between two dark ones.
    let module = (530.0 * u / count).floor().max(1.0);
    let quiet = module * 4.0;
    let side = module * count + 2.0 * quiet;
    let mut plate = el().key("join-code").size(side, side).fill(Color::WHITE);
    for (y, line) in code.rows.iter().enumerate() {
        let mut x = 0;
        while x < line.len() {
            let run = line[x..].iter().take_while(|dark| **dark == line[x]).count();
            if line[x] {
                plate = plate.child(el().absolute(quiet + x as f32 * module, quiet + y as f32 * module).size(run as f32 * module, module).fill(Color::BLACK));
            }
            x += run;
        }
    }
    let line = |words: &str, size: f32, weight: f32, ink: Color| text(words.to_string()).font(TextStyle::new((size * u).round().max(4.0), weight)).color(ink).align(Align::Center).wrap().max_w(w * 0.9);
    col()
        .key("join")
        .absolute(0.0, 0.0)
        .size(w, h)
        .fill(Color::BLACK)
        .center()
        .gap((34.0 * u).round())
        .transition(whole())
        .child(line(&code.title, 76.0, 700.0, Color::WHITE))
        .child(plate)
        .child(line(&code.how, 44.0, 500.0, Color::WHITE))
        .child(line(&code.address, 38.0, 500.0, Color::WHITE.alpha(0.72)))
}

/// The whole audience screen at `w` by `h` points. `now` is seconds since the Unix epoch.
pub fn audience(state: &OutputState, w: f32, h: f32, media: Media, detail: Detail, now: f64) -> El {
    audience_over(state, w, h, media, false, detail, now)
}

/// The same screen with a rundown item's video between the background and the words. The item
/// layer is black, so an item that has ended shows black and never the background behind it.
pub fn audience_over(state: &OutputState, w: f32, h: f32, media: Media, item: bool, detail: Detail, now: f64) -> El {
    let look = &state.look;
    let mut root = el().key("audience").size(w, h).fill(Color::BLACK).role("img");
    if state.black {
        return root;
    }
    root = root.child(background(look, w, h, media, detail));
    if look.is_media() && look.darken > 0.0 {
        root = root.child(el().key("darken").absolute(0.0, 0.0).size(w, h).fill(Color::BLACK.alpha(look.darken.clamp(0.0, 1.0))).transition(whole()).a11y_hidden());
    }
    if item {
        root = root.child(el().key("item").absolute(0.0, 0.0).size(w, h).fill(Color::BLACK).child(video(Which::Item, false, w, h)).transition(whole()).a11y_hidden());
    } else if let Some(picture) = media.item.filter(|_| state.media.as_ref().is_some_and(|item| item.kind == crate::frame::MediaKind::Video)) {
        root = root.child(el().key("item").absolute(0.0, 0.0).size(w, h).fill(Color::BLACK).pixels_fit(picture, SurfaceFit::Fit).a11y_hidden());
    }
    let logo = media.logo.filter(|_| state.logo_on);
    if let Some(code) = &state.join {
        root = root.child(join(code, w, h));
    } else if let Some(logo) = logo {
        let (lw, lh) = ((w * 0.5).round(), (h * 0.5).round());
        root = root.child(
            el().key("logo")
                .absolute(((w - lw) / 2.0).round(), ((h - lh) / 2.0).round())
                .size(lw, lh)
                .pixels_fit(logo, SurfaceFit::Fit)
                .transition(whole()),
        );
    } else {
        match state.slide.as_ref().filter(|_| !state.text_hidden && !state.logo_on) {
            Some(slide) if notice::draws_notice(slide, look) => {
                root = root.child(notice::notice(slide, look, w, h, &crate::warta::Pics { photo: media.slide, photo2: media.photo2, qris: media.qris }).key(format!("{}-notice", key_of(slide))).transition(sheet()).instant_changes());
            }
            Some(slide) => {
                let picture = media.slide.filter(|_| !slide.image.is_empty());
                if let Some(picture) = picture {
                    root = root.child(slide_picture(slide, picture, w, h));
                }
                root = root.child(slide_text(slide, look, w, h, detail, picture.is_some()));
            }
            None => {
                if let Some(timer) = &state.countdown {
                    root = root.child(countdown(timer, look, w, h, now));
                }
            }
        }
    }
    if !state.message.trim().is_empty() {
        root = root.child(message(state.message.trim(), w, h));
    }
    root
}

/// A thumbnail narrower than this draws no outline: the line would be under a point wide.
const TILE_WIDTH: f32 = 300.0;

/// The audience screen drawn on a canvas 1080 high in the projector's own `shape` and scaled into a `width` wide tile, so a
/// preview breaks its lines where the projector does.
pub fn thumbnail(state: &OutputState, shape: (f32, f32), width: f32, media: Media, now: f64) -> El {
    let (w, h) = (1080.0 * shape.0 / shape.1, 1080.0);
    let scale = width / w;
    let height = (width / shape.0 * shape.1).round();
    el().key("thumbnail")
        .size(width, height)
        .child(audience(state, w, h, media, if width < TILE_WIDTH { Detail::Tile } else { Detail::Preview }, now).absolute(0.0, 0.0).origin(0.0, 0.0).scale(scale).inert())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdown_text_rounds_up_and_shows_hours() {
        assert_eq!(clock_text(299.2), "5:00");
        assert_eq!(clock_text(59.0), "0:59");
        assert_eq!(clock_text(3900.0), "1:05:00");
        assert_eq!(clock_text(-4.0), "0:00");
    }
}

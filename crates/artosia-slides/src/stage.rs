//! The stage screen: what the band and the speaker read. The live lines large, the next
//! lines under them, the clock and the place in the song at the side, the arrangement along
//! the bottom. The layout follows Lerret's band view.

use rune::{Align, Color, El, LocalTime, TextStyle, col, el, oklch, row, spacer, text};

use artosia_core::deck::{Slide, SlideKind};
use artosia_core::text::keep_words;

use crate::audience::clock_text;
use crate::fonts;
use crate::frame::OutputState;
use crate::look::voice_ink;
use crate::voices::{self, Face};

/// The colour of a section group: verse, chorus, bridge, pre-chorus, intro or ending, other.
/// Red is left for "live" and yellow for messages.
pub fn group_color(group: usize) -> Color {
    match group {
        0 => oklch(0.72, 0.13, 250.0),
        1 => oklch(0.78, 0.15, 62.0),
        2 => oklch(0.72, 0.15, 305.0),
        3 => oklch(0.76, 0.11, 195.0),
        4 => oklch(0.74, 0.012, 265.0),
        _ => oklch(0.76, 0.14, 152.0),
    }
}

/// The words the band reads: a bulletin's rows with their cells apart and its total without its mark.
fn plain_words(slide: &Slide) -> String {
    // A slide of a PowerPoint is a picture: what its author wrote for the speaker stands here.
    if slide.text.is_empty() {
        return keep_words(&slide.note).into_owned();
    }
    if slide.kind != SlideKind::Announcement {
        return keep_words(&slide.text).into_owned();
    }
    let lines: Vec<String> = slide.text.lines().map(|line| line.strip_prefix("== ").unwrap_or(line).trim().replace('\t', "   ")).collect();
    keep_words(&lines.join("\n")).into_owned()
}

/// Which chips the strip shows when not all fit `room`: the widest run that holds the `active` one,
/// as far ahead of it as behind. A song sung long has more slides than a screen has room for.
fn chips_shown(widths: &[f32], gap: f32, room: f32, active: usize) -> std::ops::Range<usize> {
    let wide = |from: usize, to: usize| widths[from..to].iter().sum::<f32>() + gap * (to - from).saturating_sub(1) as f32;
    let at = active.min(widths.len().saturating_sub(1));
    let (mut from, mut to) = (at, (at + 1).min(widths.len()));
    loop {
        let ahead = to < widths.len() && wide(from, to + 1) <= room;
        to += usize::from(ahead);
        let behind = from > 0 && wide(from - 1, to) <= room;
        from -= usize::from(behind);
        if !ahead && !behind {
            return from..to;
        }
    }
}

/// The wall clock as "10:42".
pub fn wall_clock(now: f64) -> String {
    let time = LocalTime::at((now * 1000.0) as i64);
    format!("{}:{:02}", time.hour, time.minute)
}

/// The whole stage screen at `w` by `h` points. `now` is seconds since the Unix epoch.
pub fn stage(state: &OutputState, w: f32, h: f32, now: f64) -> El {
    let u = h / 1080.0;
    let px = |v: f32| (v * u).round();
    let ink = Color::WHITE;
    let muted = oklch(0.72, 0.008, 265.0);
    let label = TextStyle::new(px(30.0).max(3.0), 700.0);
    let info = &state.stage;
    let side_w = px(460.0);
    let pad = px(56.0);

    let mut root = col().key("stage").size(w, h).fill(Color::BLACK);
    if !info.message.trim().is_empty() {
        root = root.child(
            row()
                .key("stage-message")
                .w_full()
                .px(pad)
                .py(px(22.0))
                .center_y()
                .fill(oklch(0.87, 0.17, 95.0))
                .child(text(info.message.trim()).font(TextStyle::new(px(52.0).max(4.0), 700.0)).color(Color::BLACK).truncate()),
        );
    }

    let live = state.slide.as_ref().filter(|_| !state.black);
    let hidden = state.text_hidden || state.logo_on;
    let main_w = w - side_w - pad * 2.0;
    let mut main = col().key("stage-main").grow(1.0).min_h(0.0).padding(pad).gap(px(20.0));
    match live {
        Some(slide) => {
            let accent = slide.tag.map(|tag| group_color(artosia_core::deck::tag_group(tag))).unwrap_or(muted);
            let status = if hidden { info.words.hidden.replace("{label}", &slide.label) } else { slide.label.clone() };
            main = main.child(text(status).key("stage-label").font(label).color(accent).truncate());
            // The largest size at which the live lines fit the room the next lines leave.
            let strips = if info.message.trim().is_empty() { 0.0 } else { px(100.0) } + if info.chips.is_empty() { 0.0 } else { px(104.0) };
            let next_room = if info.next.is_some() { px(250.0) } else if info.next_title.is_empty() { 0.0 } else { px(90.0) };
            let room = (h - strips - 2.0 * pad - px(70.0) - next_room).max(px(120.0));
            if !slide.more.is_empty() {
                // Several languages: the blocks of the projector, in its order and colours, on
                // the stage's white (muted while the room does not see the words).
                let (items, face) = (voices::of(slide), Face { family: rune::Family::Sans, weight: 700.0, height: 1.2 });
                let size = voices::fit(&items, face, main_w, room, voices::gap(h), px(104.0), px(voices::HARD_FLOOR));
                let ink_of = |place: usize| if hidden { muted } else { voice_ink([255, 255, 255], place) };
                main = main.child(voices::column(&items, main_w, room, voices::gap(h), &ink_of, &|voice, color| text(keep_words(voice.words).into_owned()).font(face.of(voice).at(size)).color(color).w(main_w).wrap()));
            } else {
                // The second Bible stands under the first, smaller, as the room has it.
                let (words, second) = (plain_words(slide), keep_words(&slide.second));
                let styles = |size: f32| {
                    let small = (size * 0.7).round();
                    (
                        TextStyle::new(size, 700.0).family(fonts::family_for("", &slide.lang, &words)).lh((size * 1.2).round()),
                        TextStyle::new(small, 600.0).family(fonts::family_for("", "", &second)).lh((small * 1.2).round()),
                    )
                };
                let tall = |size: f32| {
                    let (first, small) = styles(size);
                    let under = if second.is_empty() { 0.0 } else { px(20.0) + rune::text::measure(&second, &[], small, Some(main_w)).1 };
                    rune::text::measure(&words, &[], first, Some(main_w)).1 + under
                };
                let mut size = px(104.0);
                while size > px(34.0) && tall(size) > room {
                    size = (size * 0.94).floor();
                }
                let (first, small) = styles(size);
                main = main.child(text(words.clone()).key("stage-text").font(first).color(if hidden { muted } else { ink }).w(main_w).wrap());
                if !second.is_empty() {
                    main = main.child(text(second.into_owned()).key("stage-second").font(small).color(muted).w(main_w).wrap());
                }
            }
        }
        None => {
            let words = if state.black { info.words.black.clone() } else { info.words.nothing.clone() };
            main = main.child(text(words).key("stage-label").font(label).color(muted));
        }
    }
    main = main.child(spacer());
    let next_text = info.next.as_ref().map(|slide| (plain_words(slide), fonts::family_for("", &slide.lang, &slide.text)));
    let next_label = match (&info.next, info.next_title.is_empty()) {
        (Some(slide), _) => info.words.next.replace("{label}", &slide.label),
        (None, false) => info.words.next.replace("{label}", &info.next_title),
        (None, true) => String::new(),
    };
    if !next_label.is_empty() {
        main = main.child(el().h(px(2.0).max(1.0)).w_full().fill(Color::WHITE.alpha(0.16)).a11y_hidden());
        main = main.child(text(next_label).key("stage-next-label").font(label).color(muted).truncate());
    }
    if let Some((next, family)) = next_text {
        let size = px(58.0).max(4.0);
        main = main.child(
            text(next).key("stage-next").font(TextStyle::new(size, 600.0).family(family).lh((size * 1.2).round())).color(muted).w(main_w).wrap().max_lines(2),
        );
    }

    let digits = TextStyle::new(px(118.0).max(8.0), 700.0).features("'tnum' 1");
    let mut side = col().key("stage-side").w(side_w).h_full().padding(pad).gap(px(10.0));
    side = side.child(text(info.words.clock.clone()).font(label).color(muted));
    side = side.child(text(wall_clock(now)).key("stage-clock").font(digits).color(ink));
    if let Some(timer) = &state.countdown {
        let heading = if timer.label.is_empty() { info.words.timer.clone() } else { timer.label.clone() };
        let left = timer.ends_at - now;
        side = side.child(el().h(px(18.0)));
        side = side.child(text(heading).font(label).color(muted).truncate());
        side = side.child(
            text(clock_text(left))
                .key("stage-timer")
                .font(TextStyle::new(px(88.0).max(6.0), 700.0).features("'tnum' 1"))
                .color(if left <= 60.0 { oklch(0.87, 0.17, 95.0) } else { ink }),
        );
    }
    if !info.title.is_empty() {
        side = side.child(el().h(px(18.0)));
        side = side.child(text(info.title.clone()).font(label).color(muted).wrap().max_lines(2));
        if info.count > 0 {
            let place = info.words.place.replace("{index}", &(info.index + 1).min(info.count).to_string()).replace("{count}", &info.count.to_string());
            side = side.child(text(place).font(TextStyle::new(px(36.0).max(3.0), 500.0)).color(ink));
        }
    }

    let body = row()
        .key("stage-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(main)
        .child(el().w(px(2.0).max(1.0)).h_full().fill(Color::WHITE.alpha(0.16)).a11y_hidden())
        .child(side);
    root = root.child(body);

    if !info.chips.is_empty() {
        let mut strip = row().key("stage-chips").w_full().px(pad).py(px(22.0)).gap(px(12.0)).center_y().fill(Color::WHITE.alpha(0.06));
        let style = TextStyle::new(px(34.0).max(3.0), 700.0);
        let widths: Vec<f32> = info.chips.iter().map(|chip| rune::text::measure(&chip.text, &[], style, None).0 + 2.0 * px(22.0)).collect();
        let shown = chips_shown(&widths, px(12.0), w - 2.0 * pad, info.chips.iter().position(|chip| chip.active).unwrap_or(0));
        for (i, chip) in info.chips.iter().enumerate().skip(shown.start).take(shown.len()) {
            let color = group_color(chip.group);
            strip = strip.child(
                el().key(format!("chip-{i}"))
                    .px(px(22.0))
                    .py(px(10.0))
                    .radius(px(12.0))
                    .fill(if chip.active { color } else { Color::WHITE.alpha(0.08) })
                    .child(
                        text(chip.text.clone())
                            .font(style)
                            .color(if chip.active { Color::BLACK } else { muted })
                            .align(Align::Center),
                    ),
            );
        }
        root = root.child(strip);
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_always_holds_the_live_chip() {
        let widths = [100.0; 22];
        for active in 0..22 {
            let shown = chips_shown(&widths, 10.0, 545.0, active);
            assert!(shown.contains(&active) && shown.len() == 5, "{active}: {shown:?}");
        }
        assert_eq!(chips_shown(&widths, 10.0, 545.0, 10), 8..13, "the live one in the middle");
        assert_eq!(chips_shown(&widths[..3], 10.0, 545.0, 1), 0..3, "all of them when they fit");
        assert_eq!(chips_shown(&widths, 10.0, 20.0, 7), 7..8, "the live one alone on a screen too narrow for two");
        assert_eq!(chips_shown(&[], 10.0, 545.0, 0), 0..0);
    }

    #[test]
    fn a_bulletin_is_read_without_its_marks() {
        let slide = |kind: SlideKind| Slide { kind, text: "Fund\tRp 1.000\n== Total\tRp 1.000".into(), ..Slide::default() };
        assert_eq!(plain_words(&slide(SlideKind::Announcement)), "Fund   Rp 1.000\nTotal   Rp 1.000");
        assert_eq!(plain_words(&slide(SlideKind::Lyrics)), slide(SlideKind::Lyrics).text);
    }
}

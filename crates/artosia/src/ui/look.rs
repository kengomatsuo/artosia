//! The look page's words: their colour, font and the line round them, and the slides that show the
//! result while a control changes.

use artosia_core::deck::{Deck, Slide};
use artosia_core::plan::PlanEntry;
use artosia_slides::fonts;
use artosia_slides::look::{Look, Outline};
use rune::{Cursor, El, Tx, col, el, row, text};
use rune_kit::{Combobox, ComboboxOption, ComboboxState, Kit, SegmentedControl};

use super::colour::ColourFor;

use super::sheets::field;
use super::widgets::btn;
use crate::ui::motion::OverWindow;
use crate::state::App;
use crate::strings as t;
use crate::theme::{self, icons, space, type_};

/// What the font list holds between frames.
pub struct LookEdit {
    pub font: ComboboxState,
}

impl LookEdit {
    pub fn new(_look: &Look) -> LookEdit {
        LookEdit { font: ComboboxState::default() }
    }
}

/// The text colours offered as squares: the label, then the colour.
pub(super) fn text_colours() -> [(&'static str, [u8; 3]); 4] {
    [(t::LOOK_COLOUR_WHITE(), [255, 255, 255]), (t::LOOK_COLOUR_WARM(), [255, 244, 222]), (t::LOOK_COLOUR_YELLOW(), [255, 214, 0]), (t::LOOK_COLOUR_BLACK(), [0, 0, 0])]
}

fn outline_colours() -> [(&'static str, [u8; 3]); 2] {
    [(t::LOOK_COLOUR_BLACK(), [0, 0, 0]), (t::LOOK_COLOUR_WHITE(), [255, 255, 255])]
}

/// The font picker. The list of installed families is asked for only once it is opened, because
/// reading the system's fonts takes a moment and some memory.
fn font_row(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let current = s.look().font.clone();
    let default = ComboboxOption::new("", t::LOOK_FONT_DEFAULT());
    let mut options = vec![default];
    if s.look_edit.font.is_open() {
        options.extend(fonts::installed().iter().map(|name| ComboboxOption::new(name.clone(), name.clone())));
    } else if !current.is_empty() {
        options.push(ComboboxOption::new(current.clone(), current.clone()));
    }
    let picker = Combobox::new("look-font", &s.look_edit.font, &options, |s: &mut App| &mut s.look_edit.font)
        .label(t::LOOK_FONT())
        .current(Some(current.as_str()))
        .search_placeholder(t::LOOK_FONT_SEARCH())
        .empty_message(t::LOOK_FONT_NONE())
        .width(280.0)
        .max_height(240.0)
        .on_choose(|s: &mut App, name: &str, _: &mut Tx| {
            let mut look = s.look();
            look.font = name.to_string();
            s.set_look(look);
        })
        .show(k, layer);
    field(k, t::LOOK_FONT(), el().w_full().child(picker))
}

/// The rows that style the words: colour, font, outline and the outline's colour.
pub fn rows(s: &App, k: &Kit, layer: &mut Vec<El>) -> Vec<El> {
    let look = s.look();
    let at = Outline::ALL.iter().position(|outline| *outline == look.outline);
    let mut out = vec![chooser(s, k)];
    out.extend(super::colour::rows(s, k, ColourFor::Ink, t::LOOK_TEXT_COLOUR(), &text_colours()));
    out.push(font_row(s, k, layer));
    out.push(field(
        k,
        t::LOOK_OUTLINE(),
        SegmentedControl::new(&[t::LOOK_OUTLINE_OFF(), t::LOOK_OUTLINE_THIN(), t::LOOK_OUTLINE_MEDIUM(), t::LOOK_OUTLINE_THICK()], at)
            .label(t::LOOK_OUTLINE())
            .fit()
            .on_pick(|s: &mut App, picked, _: &mut Tx| {
                let mut look = s.look();
                look.outline = Outline::ALL[picked.min(Outline::ALL.len() - 1)];
                s.set_look(look);
            })
            .build(k),
    ));
    out.extend(super::colour::rows(s, k, ColourFor::Outline, t::LOOK_OUTLINE_COLOUR(), &outline_colours()));
    out
}

/// The slides the page shows the look on, each with its name: words this church will really project, so a
/// theme is judged on them and not on a sentence of ours. The plan's first song and its first passage,
/// else the first song of the library, else the sample.
pub fn samples(s: &App) -> Vec<(String, Slide)> {
    let shown = |deck: Option<Deck>| deck.and_then(|deck| deck.slides.first().cloned().map(|slide| (deck.title, slide)));
    let planned = |wanted: fn(&PlanEntry) -> bool| s.plan.items.iter().filter(|item| wanted(&item.entry)).find_map(|item| shown(s.deck_for(&item.entry)));
    let song = planned(|entry| matches!(entry, PlanEntry::Song { .. })).or_else(|| s.songs.first().and_then(|song| shown(Some(s.deck_of_song(song)))));
    let verse = planned(|entry| matches!(entry, PlanEntry::Passage { .. }));
    let found: Vec<(String, Slide)> = song.into_iter().chain(verse).collect();
    if found.is_empty() { vec![(String::new(), super::sample_slide())] } else { found }
}

/// One of them in the look as it is, `width` points wide.
pub fn stage(s: &App, slide: Slide, width: f32) -> El {
    let height = s.slide_height(width);
    el().key("look-preview").size(width, height).clip_rounded(0.0).child(super::thumb(s, &s.preview_state(Some(slide)), width))
}

/// The samples as pictures under the large one; a press shows another. One sample needs no choice.
pub fn strip(s: &App, k: &Kit, samples: &[(String, Slide)], shown: usize) -> El {
    const WIDE: f32 = 150.0;
    let mut strip = row().key("look-samples").w_full().px(space::S5).pb(space::S4).gap(space::S3).justify_center();
    for (at, (name, slide)) in samples.iter().enumerate().filter(|_| samples.len() > 1) {
        let on = at == shown;
        let mut frame = el().size(WIDE, s.slide_height(WIDE)).clip_rounded(0.0).child(super::thumb(s, &s.preview_state(Some(slide.clone())), WIDE));
        if on {
            frame = frame.child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).border(3.0, theme::accent()).a11y_hidden());
        }
        strip = strip.child(
            col()
                .key(format!("look-sample-{at}"))
                .role("button")
                .label(name.clone())
                .checked(on)
                .w(WIDE)
                .gap(space::S1)
                .cursor(Cursor::Pointer)
                .focusable(true)
                .on_key(super::widgets::enter_key)
                .child(frame)
                .child(text(name.clone()).font(if on { type_::SMALL_STRONG } else { type_::SMALL }).color(if on { k.c.text_base } else { k.c.text_muted }).truncate().a11y_hidden())
                .on_press(move |s: &mut App| s.design_sample = at),
        );
    }
    strip
}

/// What the dialog edits: the usual look, or the open plan's own. Two buttons of equal width
/// whatever the language, the chosen one filled; the plan's own carries the plan's name and the
/// same mark the plan list uses. Choosing it copies the usual look as a start; going back to the
/// usual look drops it, with Undo in a toast.
fn chooser(s: &App, k: &Kit) -> El {
    let own = s.has_own_look();
    // Design opens with the focus on the look being changed, never on its close button, which
    // Rune would pick as the first Tab stop (house rule: a dialog opens on what the person
    // came for). Back from the gallery the focus is the gallery's button instead.
    let lead = !s.backdrops.returned;
    let first = move |button: El, chosen: bool| if lead && chosen { button.autofocus() } else { button };
    // The chosen one carries a tick as well as its fill: a tester could not tell which was on.
    let usual = btn(t::LOOK_FOR_USUAL()).icon(if own { &icons::SCREEN } else { &icons::CHECK }).focusable();
    let usual = if own { usual } else { usual.primary() };
    let plan = btn(t::LOOK_FOR_PLAN()).icon(if own { &icons::CHECK } else { &icons::LOOK }).help(s.plan_title()).focusable();
    let plan = if own { plan.primary() } else { plan };
    row()
        .key("look-for")
        .gap(space::S1)
        .center_y()
        .child(el().child(first(usual.build(k, |s: &mut App, _: &mut Tx| s.use_usual_look()).key("look-for-usual"), !own)))
        .child(el().child(first(plan.build(k, |s: &mut App, _: &mut Tx| s.use_own_look()).key("look-for-plan"), own)))
        .child(crate::ui::tour::help_mark(s, k, crate::guide::lessons::Feature::Look))
}

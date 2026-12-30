//! How the window moves, in one place (`docs/operator.md`, How things move). What is done all through a
//! service lands on the next frame; what does move comes from where it belongs.
use std::cell::Cell;

use rune::{Anim, Effect, El, Spring, SpringPair, Transition, Vec2, el};
use rune_kit::{Combobox, Dialog, Kit, Menu, Popover, Select};

/// A dialog or a message coming, and leaving: a leave is short, since the work goes on behind it.
const COME: Spring = Spring::new(0.15, 0.0);
const LEAVE: Spring = Spring::new(0.07, 0.0);
/// The tour's ring on its way to the next control, and a row stepping aside for a carried one.
pub const TRAVEL: Spring = Spring::new(0.22, 0.0);
pub const ASIDE: Spring = Spring::new(0.16, 0.0);
/// How small a dialog is as it starts to grow.
const GROWS_FROM: f32 = 0.96;

thread_local! {
    /// Where the pointer is in the window, and none once a key was used: a dialog a key opened has no
    /// place to grow from but the middle.
    static POINTER: Cell<Option<(f32, f32)>> = const { Cell::new(None) };
    static WINDOW: Cell<[f32; 2]> = const { Cell::new([1366.0, 768.0]) };
}

pub fn begin_frame(window: Option<[f32; 2]>) {
    WINDOW.set(window.unwrap_or([1366.0, 768.0]));
}

/// The window's own body: every change in it lands at once, but for the moments a row is carried, when
/// those it passes step aside.
pub fn body(body: El, carrying: bool) -> El {
    let body = body.on_pointer_move_any(|at, tx| {
        POINTER.set(Some((at.window_x, at.window_y)));
        tx.live_only();
    });
    let body = body.hover_motion_within(Anim::INSTANT, Anim::INSTANT);
    if carrying { body } else { body.instant_changes() }
}

/// A key was pressed: what opens next was not opened from under the pointer.
pub fn by_keys() {
    POINTER.set(None);
}

/// Where a dialog grows from, in fractions of the window.
fn origin() -> Vec2 {
    let [w, h] = WINDOW.get();
    POINTER.get().map_or(Vec2::new(0.5, 0.5), |(x, y)| Vec2::new((x / w).clamp(0.0, 1.0), (y / h).clamp(0.0, 1.0)))
}

fn leaves_by_fading(come: Transition, enter: Spring) -> Transition {
    Transition { removal: Transition::opacity().removal, ..come }.springs(SpringPair::new(enter, LEAVE))
}

/// A message: up from the foot of the window, and gone.
pub fn message(line: El) -> El {
    line.instant_changes().transition(leaves_by_fading(Transition::offset(0.0, 14.0).combined(Transition::opacity()), COME))
}

/// A kit part that lays its own surface over the window, drawn with the window's motion.
pub trait OverWindow {
    type Built;
    fn show(self, k: &Kit, layer: &mut Vec<El>) -> Self::Built;
}

impl OverWindow for Dialog {
    type Built = ();
    fn show(self, k: &Kit, layer: &mut Vec<El>) {
        let mut built = Vec::new();
        self.build(k, &mut built);
        // The kit lays the dimmed window first, then the sheet over it.
        for (at, part) in built.into_iter().enumerate() {
            // The sheet is solid from its first frame: seen through, its words would cross the page's.
            let come = if at == 0 { Transition::opacity() } else { Transition { insertion: Effect { scale: GROWS_FROM, anchor: origin(), ..Effect::IDENTITY }, ..Transition::opacity() } };
            layer.push(part.instant_changes().transition(leaves_by_fading(come, COME)));
        }
    }
}

/// A list under the control that opened it: there at once, and gone as quickly as a dialog.
fn list(built: Vec<El>, layer: &mut Vec<El>) {
    layer.extend(built.into_iter().map(|part| part.transition(leaves_by_fading(Transition::identity(), Spring::NONE))));
}

macro_rules! shows_a_list {
    ($($part:ty $(, $state:ident)?);+) => {$(
        impl$(<$state: 'static>)? OverWindow for $part {
            type Built = El;
            fn show(self, k: &Kit, layer: &mut Vec<El>) -> El {
                let mut built = Vec::new();
                let trigger = self.build(k, &mut built);
                list(built, layer);
                trigger
            }
        }
    )+};
}

shows_a_list!(Menu; Select; Popover; Combobox<S>, S);

/// A part of the tour that goes from one control to the next: it is there at once, travels, and is gone.
pub fn travels(part: El) -> El {
    part.motion(TRAVEL).transition(Transition::none())
}

/// The card a travelling place carries: its words change at once while the place moves.
pub fn placed(card: El, key: &str) -> El {
    el().key(key).child(card.instant_changes())
}

/// Something that is there on the next frame and gone on the next: the search, the first run's pages.
pub fn at_once(part: El) -> El {
    part.instant_changes().transition(Transition::none())
}

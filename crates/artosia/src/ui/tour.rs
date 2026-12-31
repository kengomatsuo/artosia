//! The tour: five stops through the main window, shown the first time Artosia starts and
//! whenever someone asks for it again. Each stop dims the window around one part of it, rings
//! that part in the accent colour and puts a small card beside it. It teaches the model (plan,
//! Preview, Show, Live, search), never a list of keys, and Skip is on every stop.
//!
//! While it is open it owns the keyboard (`App::tour_key`) and the card is a modal, so nothing
//! behind it can be pressed and nothing in it can reach the projector.

use rune::{Align, Cx, El, Key, Side, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, ScrollBar};

use crate::guide::clip::Clip;
use crate::guide::lessons::Feature;
use crate::guide::window::{Action, Window};
use crate::guide::{Goal, Lesson, Runner, Show, Step};
use crate::state::{App, Sheet};
use crate::strings as t;
use crate::theme::{self, icons, space, type_};
use crate::ui::motion::{OverWindow, placed, travels};
use crate::ui::widgets::btn;

/// How wide a clip is shown, everywhere: 0.8 of the window's own size (`tools/record-guide.py`).
const CLIP: f32 = 480.0;
/// The card is wide enough for its clip and for three buttons of one size in every language.
const CARD: f32 = CLIP + 2.0 * space::S3;
/// Every button of the card has this width, so a longer word never changes the card. It holds
/// an icon and the nine letters a button's brief allows ("Siguiente" was cut at 100).
const BUTTON: f32 = 124.0;
/// Room between a ring and the part it surrounds.
const PAD: f32 = 4.0;

/// The words of a stop's card.
struct Stop {
    main: fn() -> &'static str,
    more: fn() -> &'static str,
}

/// The five stops and their words, in one table so they can be rewritten without touching the drawing.
const STOPS: [Stop; 5] = [
    Stop { main: t::TOUR_PLAN, more: t::TOUR_PLAN_MORE },
    Stop { main: t::TOUR_PREVIEW, more: t::TOUR_PREVIEW_MORE },
    Stop { main: t::TOUR_SHOW, more: t::TOUR_SHOW_MORE },
    Stop { main: t::TOUR_LIVE, more: t::TOUR_LIVE_MORE },
    Stop { main: t::TOUR_SEARCH, more: t::TOUR_SEARCH_MORE },
];

/// The whole tour after its five stops: each feature's lesson, in the order a volunteer meets
/// them, from the plan and its songs to the church's windows and the dialogs.
pub(crate) const COURSE: [Feature; 15] = [
    Feature::Service,
    Feature::Plan,
    Feature::Songs,
    Feature::Bible,
    Feature::WebSongs,
    Feature::Notices,
    Feature::Pptx,
    Feature::Calendar,
    Feature::People,
    Feature::Giving,
    Feature::Look,
    Feature::Screens,
    Feature::Phone,
    Feature::Listen,
    Feature::Stream,
];

/// How many stops there are.
pub const STOP_COUNT: usize = STOPS.len();

/// The tour as the guide's first lesson: each stop explains the part its key names. The guide's
/// runner decides where the ring goes, so a later lesson of goal steps draws through this view.
const BASICS_STEPS: [Step<Action>; STOP_COUNT] = [
    // A ring goes round a container the shell keys, never one button: the buttons are rearranged often.
    Step { id: "plan", goal: Goal::Point("plan"), needs: None, done: None, restore: None },
    Step { id: "preview", goal: Goal::Point("slide-list"), needs: None, done: None, restore: None },
    Step { id: "show", goal: Goal::Point("preview-controls"), needs: None, done: None, restore: None },
    Step { id: "live", goal: Goal::Point("transport"), needs: None, done: None, restore: None },
    Step { id: "search", goal: Goal::Point("search-button"), needs: None, done: None, restore: None },
];
pub(crate) const BASICS: Lesson<Action> = Lesson { id: "basics", steps: &BASICS_STEPS };

impl App {
    /// Opens the tour at its first stop. On a church's library the tour shows the practice
    /// library instead, so every stop has songs, a plan and the church's windows filled in: the
    /// church's app waits in `church`, untouched, and comes back when the tour ends. Nothing the
    /// tour shows is saved, and the practice app never starts the projector, so the room keeps
    /// its last picture (TOURROOM1, `docs/plans/artosia/tour-room.md`).
    pub fn start_tour(&mut self) {
        self.enter_practice();
        // The five stops open the whole tour; every feature's lesson follows them.
        self.course = Some(0);
        self.lesson = None;
        self.sheet = Sheet::None;
        self.close_palette();
        self.tour = Some(0);
        self.tour_focus = true;
    }

    /// Puts the practice library in the window, with the church's own app waiting in `church`.
    fn enter_practice(&mut self) {
        if self.folder.is_some() && self.church.is_none() {
            // Nothing of the church's waits unsaved while its app is set aside.
            self.save_pending();
            let mut practice = App::load_in(None);
            // What the runtime gave the church's app, and the window's own choices.
            practice.waker = self.waker.clone();
            practice.images = self.images.take();
            practice.settings.language = self.settings.language.clone();
            practice.settings.appearance = self.settings.appearance;
            t::set_language(&practice.settings.language);
            let church = std::mem::replace(self, practice);
            self.church = Some(Box::new(church));
        }
    }

    /// The church's own library comes back as it was left, with the lessons done in practice ticked.
    fn leave_practice(&mut self) {
        let Some(church) = self.church.take() else { return };
        let mut church = *church;
        church.images = self.images.take();
        t::set_language(&church.settings.language);
        *self = church;
    }

    /// Next, or Done on the last stop.
    pub fn tour_next(&mut self) {
        match self.tour {
            Some(at) if at + 1 < STOP_COUNT => self.tour = Some(at + 1),
            Some(_) => self.finish_stops(),
            None => {}
        }
    }

    /// The Next button's own press. Dropped when the Enter that caused it already moved on.
    pub fn tour_press_next(&mut self) {
        if self.clock != self.tour_entered_at {
            self.tour_next();
        }
    }

    pub fn tour_back(&mut self) {
        if let Some(at) = self.tour {
            self.tour = Some(at.saturating_sub(1));
        }
    }

    /// Done on the last stop: the whole tour goes on with the features' lessons.
    fn finish_stops(&mut self) {
        if self.course.is_some() {
            self.tour = None;
            self.tour_focus = false;
            // The stops seen count as the tour seen, on the church's library while it waits aside.
            let owner = match self.church.as_mut() {
                Some(church) => church.as_mut(),
                None => self,
            };
            if !owner.settings.toured {
                owner.settings.toured = true;
                owner.touch_settings();
            }
            self.next_course_lesson();
        } else {
            self.end_tour();
        }
    }

    /// The next feature's lesson of the whole tour, or the end of the tour after the last.
    pub fn next_course_lesson(&mut self) {
        let Some(started) = self.course else { return };
        match COURSE.get(started) {
            Some(feature) => {
                self.start_lesson(feature.lesson());
                self.course = Some(started + 1);
            }
            None => self.end_tour(),
        }
    }

    /// Closes the tour from any stop or lesson of it, gives the church's library back, and
    /// remembers it was seen so it does not start by itself again.
    pub fn end_tour(&mut self) {
        let stops = self.tour.take().is_some();
        let course = self.course.take().is_some();
        if stops || course {
            self.tour_focus = false;
            if course {
                self.lesson = None;
            }
            self.leave_practice();
            if !self.settings.toured {
                self.settings.toured = true;
                self.touch_settings();
            }
        }
    }

    /// A key while the tour is open. Enter or Right goes on, Left goes back, Escape skips; every
    /// other key is taken and does nothing, so no key can change what is on the projector.
    /// Enter always goes on: a headless run showed Enter doing nothing while the Next button
    /// held focus, so the tour does not wait for Rune to press it.
    pub fn tour_key(&mut self, key: &Key) {
        match key {
            Key::Right => self.tour_next(),
            Key::Enter => {
                self.tour_entered_at = self.clock;
                self.tour_next();
            }
            Key::Left => self.tour_back(),
            Key::Escape => self.end_tour(),
            _ => {}
        }
    }
}

/// What an open lesson does with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LessonKey {
    /// The key goes on to the window.
    Pass,
    Taken,
    /// The keyboard goes to this button of the card.
    Focus(&'static str),
}

/// Whether a step waits for the very thing this key does.
fn asks_for(goal: Option<Goal<Action>>, key: &Key) -> bool {
    match goal {
        Some(Goal::Run(Action::Press("show-key"))) => *key == Key::Enter,
        Some(Goal::Run(Action::Press("next-key"))) => matches!(key, Key::Down | Key::PageDown) || *key == Key::Text(" ".into()),
        Some(Goal::Run(Action::Press("black-key"))) => *key == Key::Function(2),
        _ => false,
    }
}

impl App {
    /// A key while a help card or a lesson is open, before the window hears it.
    pub fn guide_key(&mut self, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
        if ev.key == Key::Escape && self.help.is_some() {
            self.help = None;
            return true;
        }
        let taken = self.lesson_key(&ev.key, tx.focused().is_some());
        if let LessonKey::Focus(button) = taken {
            tx.focus(button, true);
        }
        taken != LessonKey::Pass
    }

    /// Escape skips the lesson, Enter and Right pass an explanation, and Tab reaches the card's
    /// buttons. The room's screen hears no key but the one a step asks for: the dim keeps the
    /// pointer from it in the same way.
    pub fn lesson_key(&mut self, key: &Key, focused: bool) -> LessonKey {
        let Some((lesson, kept)) = self.lesson else { return LessonKey::Pass };
        let at = SETTLED.get().filter(|(id, _)| *id == lesson.id).and_then(|(_, reached)| reached).unwrap_or(kept);
        let goal = lesson.steps.get(at).map(|step| step.goal);
        let explains = matches!(goal, Some(Goal::Point(_)));
        // The service's page with nothing over it: every key there is the projector's.
        let bare = self.tab == crate::state::Tab::Plan && self.sheet == Sheet::None && !self.palette.open && !self.wants_focus() && !focused;
        match key {
            Key::Escape => {
                self.end_lesson();
                LessonKey::Taken
            }
            Key::Enter | Key::Right if explains && !focused && !self.palette.open => {
                self.lesson_next();
                LessonKey::Taken
            }
            Key::Tab if bare => LessonKey::Focus(if explains { "lesson-next" } else { "lesson-skip" }),
            key if asks_for(goal, key) => LessonKey::Pass,
            Key::Function(1 | 2 | 3 | 6) | Key::PageUp | Key::PageDown => LessonKey::Taken,
            Key::Text(typed) if typed == " " && !focused && !self.palette.open => LessonKey::Taken,
            Key::Command('t' | 'b' | 'l' | 'o') if cfg!(target_os = "macos") => LessonKey::Taken,
            Key::Modifier { .. } | Key::Command(_) => LessonKey::Pass,
            _ if bare => LessonKey::Taken,
            _ => LessonKey::Pass,
        }
    }

    /// Starts a lesson at its first step, over whatever the window shows.
    pub fn start_lesson(&mut self, lesson: Lesson<Action>) {
        SETTLED.with(|settled| settled.set(None));
        self.close_palette();
        self.lesson = Some((lesson, 0));
    }

    /// Skip on a lesson: within the whole tour the next feature's lesson starts.
    pub fn end_lesson(&mut self) {
        if self.course.is_some() {
            self.next_course_lesson();
        } else {
            self.lesson = None;
            // The service's lesson runs on the practice library by itself.
            self.leave_practice();
        }
    }

    /// A lesson gone through to its end: the church's list of lessons ticks it.
    fn finish_lesson(&mut self, id: &str) {
        let owner = match self.church.as_mut() {
            Some(church) => church.as_mut(),
            None => self,
        };
        if !owner.settings.lessons_done.iter().any(|done| done == id) {
            owner.settings.lessons_done.push(id.to_string());
            owner.touch_settings();
        }
        self.end_lesson();
    }

    /// The list of every lesson, on the first one not done yet.
    pub fn open_lessons(&mut self) {
        self.close_sheet();
        self.close_palette();
        self.help = None;
        self.lessons = Some(COURSE.iter().position(|feature| !self.lesson_done(*feature)).unwrap_or(0));
    }

    fn lesson_done(&self, feature: Feature) -> bool {
        self.settings.lessons_done.iter().any(|done| done == feature.lesson().id)
    }

    /// Next on a lesson's explanation step: the step counts as read.
    pub fn lesson_next(&mut self) {
        settle_lesson(self);
        if let Some((_, at)) = self.lesson.as_mut() {
            *at += 1;
        }
    }

    /// The centred bubble's button: the search, with the step's command already typed, or the
    /// tab itself when the step asks for a tab.
    fn lesson_search(&mut self, action: Action) {
        settle_lesson(self);
        match action {
            Action::Run(command) => self.open_palette(crate::palette::Scope::All, command.label()),
            Action::Tab(tab) => self.open_tab(tab),
            Action::Press(_) => {}
        }
    }

    /// Whether this version brought features the church has not been shown.
    pub fn has_news(&self) -> bool {
        !crate::guide::news::unseen(&self.settings.news_seen, env!("CARGO_PKG_VERSION")).is_empty()
    }

    /// What's new closes and its version counts as seen.
    pub fn close_news(&mut self) {
        self.news = None;
        if let Some(version) = crate::guide::news::newest(env!("CARGO_PKG_VERSION")).filter(|version| self.settings.news_seen != *version) {
            self.settings.news_seen = version.to_string();
            self.touch_settings();
        }
    }

    /// An entry's Try: What's new closes and the feature's lesson starts.
    pub fn try_news(&mut self, feature: Feature) {
        self.close_news();
        self.show_me(feature);
    }

    /// A help mark's press: its card opens, or closes when it was open.
    pub fn toggle_help(&mut self, feature: Feature) {
        self.help = if self.help == Some(feature) { None } else { Some(feature) };
    }

    /// The help card's Show me: the feature's lesson starts and the card closes.
    pub fn show_me(&mut self, feature: Feature) {
        self.help = None;
        self.lessons = None;
        if feature == Feature::Service {
            // Its steps press Show and Black for real, so the room must not see them.
            self.enter_practice();
            self.open_tab(crate::state::Tab::Plan);
        }
        self.start_lesson(feature.lesson());
    }
}

/// A running lesson: the ring round the control the guide picked, a dim that swallows presses
/// everywhere but there, and a bubble that waits for the person's own press. With no control on
/// screen the bubble sits in the middle and opens the search with the command typed.
fn lesson_view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) {
    let Some((lesson, at)) = s.lesson else { return };
    let shown = {
        // Where the window shows each part now: a control in a scrolled list moves with it.
        let layout = |key: &str| cx.window_layout(key);
        Runner::starting_at(lesson, at).advance(&Window { app: s, layout: &layout })
    };
    let reached = match &shown {
        Show::At { step, .. } | Show::Search { step } => Some(*step),
        Show::Finished => None,
    };
    SETTLED.with(|settled| settled.set(Some((lesson.id, reached))));
    let dim = rune::Color::BLACK.alpha(0.38);
    let total = lesson.steps.len();
    match shown {
        Show::Finished => {}
        Show::At { step, key } => {
            REVEAL.with(|reveal| reveal.borrow_mut().0 = Some(key.clone()));
            let Some([x, y, w, h]) = cx.window_layout(&key) else { return };
            let (x0, y0) = ((x - PAD).max(0.0), (y - PAD).max(0.0));
            let window = cx.layout_size("window").unwrap_or([1366.0, 768.0]);
            // A part longer than the window, in a scrolled dialog, is ringed as far as it is seen.
            let (x1, y1) = ((x + w + PAD).min(window[0]), (y + h + PAD).min(window[1]));
            // The dim takes presses so only the ringed control can be pressed (Driver's overlay).
            let strip = || el().fill(dim).a11y_hidden().on_press_tx(|_: &mut App, _: &mut Tx| {});
            layer.push(travels(strip().key("lesson-dim-top").pin(Some(0.0), Some(0.0), Some(0.0), None).h(y0)));
            layer.push(travels(strip().key("lesson-dim-bottom").pin(Some(0.0), Some(y1), Some(0.0), Some(0.0))));
            layer.push(travels(strip().key("lesson-dim-left").pin(Some(0.0), Some(y0), None, None).w(x0).h(y1 - y0)));
            layer.push(travels(strip().key("lesson-dim-right").pin(Some(x1), Some(y0), Some(0.0), None).h(y1 - y0)));
            layer.push(travels(el().key("lesson-ring").absolute(x0, y0).size(x1 - x0, y1 - y0).radius(k.radius.lg).border(3.0, theme::accent()).a11y_hidden()));
            let card = bubble(s, k, lesson.steps[step].id, step, total, None);
            // A kit dialog's box is keyed by its sheet's name; the part may sit inside it.
            let dialog = (s.sheet != Sheet::None).then(|| format!("{:?}-dialog", s.sheet).to_lowercase()).and_then(|key| cx.layout(&key));
            let tall = cx.layout("lesson-card").map_or(CARD_TALL, |rect| rect[3]);
            match dialog.filter(|[dx, dy, dw, dh]| x >= *dx && y >= *dy && x + w <= dx + dw && y + h <= dy + dh).and_then(|box_| beside(box_, y0, window, tall)) {
                Some((bx, by)) => layer.push(travels(placed(card, "lesson-place").absolute(bx, by))),
                None => layer.push(travels(clear_of(placed(card, "lesson-place"), &key, [x0, y0, x1, y1], tall, window))),
            }
        }
        Show::Search { step } => {
            let command = match lesson.steps[step].goal {
                crate::guide::Goal::Run(Action::Press(_)) => None,
                crate::guide::Goal::Run(action) => Some(action),
                _ => None,
            };
            layer.push(travels(el().key("lesson-dim").absolute(0.0, 0.0).w_full().h_full().fill(dim).a11y_hidden().on_press_tx(|_: &mut App, _: &mut Tx| {})));
            layer.push(travels(col().key("lesson-centre").absolute(0.0, 0.0).w_full().h_full().center().child(bubble(s, k, lesson.steps[step].id, step, total, command))));
        }
    }
}

/// The card's height before it was ever drawn: its clip, three lines and the buttons.
const CARD_TALL: f32 = 430.0;

/// The side of a ringed part that has room for the whole card, so it never lies over what it talks about:
/// under it, over it, then beside it. A part that fills the window has none.
fn side_for([x0, y0, x1, y1]: [f32; 4], tall: f32, window: [f32; 2]) -> Option<Side> {
    let (wide, tall) = (CARD + 2.0 * space::S3, tall + 2.0 * space::S3);
    if window[1] - y1 >= tall {
        Some(Side::Bottom)
    } else if y0 >= tall {
        Some(Side::Top)
    } else if window[0] - x1 >= wide {
        Some(Side::Right)
    } else if x0 >= wide {
        Some(Side::Left)
    } else {
        None
    }
}

/// The corner of the window where the whole card covers the least of a ringed part that leaves no side free.
fn corner_for([x0, y0, x1, y1]: [f32; 4], tall: f32, window: [f32; 2]) -> (f32, f32) {
    let gap = space::S3;
    let (right, foot) = ((window[0] - CARD - gap).max(gap), (window[1] - tall - gap).max(gap));
    let covers = |(x, y): (f32, f32)| ((x + CARD).min(x1) - x.max(x0)).max(0.0) * ((y + tall).min(y1) - y.max(y0)).max(0.0);
    [(right, foot), (gap, foot), (right, gap), (gap, gap)].into_iter().min_by(|a, b| covers(*a).total_cmp(&covers(*b))).unwrap_or((right, foot))
}

/// Puts a card of the tour or of a lesson where it is whole inside the window and off the part it rings.
fn clear_of(place: El, key: &str, ring: [f32; 4], tall: f32, window: [f32; 2]) -> El {
    match side_for(ring, tall, window) {
        Some(side) => place.anchored(key, side, Align::Start, space::S3),
        None => {
            let (x, y) = corner_for(ring, tall, window);
            place.absolute(x, y)
        }
    }
}

/// Where a lesson card goes when the part it explains is inside a dialog: beside the dialog at the
/// part's height, right first, so the card never covers the dialog it explains. None when the
/// window has no room on either side.
fn beside(dialog: [f32; 4], top: f32, window: [f32; 2], tall: f32) -> Option<(f32, f32)> {
    let [dx, _, dw, _] = dialog;
    let gap = space::S3;
    let y = top.min(window[1] - tall - gap).max(gap);
    if window[0] - (dx + dw) >= CARD + 2.0 * gap {
        Some((dx + dw + gap, y))
    } else if dx >= CARD + 2.0 * gap {
        Some((dx - gap - CARD, y))
    } else {
        None
    }
}

thread_local! {
    /// Where the last frame found the lesson: its id and the step on screen, or None when done.
    static SETTLED: std::cell::Cell<Option<(&'static str, Option<usize>)>> = const { std::cell::Cell::new(None) };
}

/// Keeps where the last frame found the lesson, so a step that was done stays passed when the
/// window moves on (a template's Use leaves the Templates tab), Next counts from the step on
/// screen, and a finished lesson ends. Called by the lesson's own buttons and by the poll.
pub(crate) fn settle_lesson(app: &mut App) -> bool {
    let Some((id, reached)) = SETTLED.with(|settled| settled.take()) else { return false };
    match (reached, app.lesson.as_mut()) {
        (Some(step), Some((lesson, at))) if lesson.id == id && *at != step => {
            *at = step;
            true
        }
        (None, Some((lesson, _))) if lesson.id == id => {
            app.finish_lesson(id);
            true
        }
        _ => false,
    }
}

thread_local! {
    /// The part the lesson rings now, and the last one scrolled into view.
    static REVEAL: std::cell::RefCell<(Option<String>, Option<String>)> = const { std::cell::RefCell::new((None, None)) };
}

/// Scrolls the part a lesson rings into view the first time it is rung, so a control at the
/// foot of a list is never ringed off screen. Called from the poll, which has a `Tx`.
pub(crate) fn reveal_ring(lesson_on: bool, tx: &mut Tx) -> bool {
    REVEAL.with(|reveal| {
        let mut reveal = reveal.borrow_mut();
        if !lesson_on {
            *reveal = (None, None);
            return false;
        }
        let (want, done) = &mut *reveal;
        match want.clone() {
            Some(key) if done.as_ref() != Some(&key) => {
                tx.scroll_into_view(key.clone());
                *done = Some(key);
                true
            }
            _ => false,
        }
    })
}

thread_local! {
    /// The clip of the step on screen. Only that one plays: letting go of it ends its thread.
    static PLAYING: std::cell::RefCell<Option<(String, Clip)>> = const { std::cell::RefCell::new(None) };
}

/// The step's recorded clip, playing, when it has one and the window can draw pictures.
fn clip_of(s: &App, id: &str) -> Option<rune::Pixels> {
    s.images.as_ref()?;
    let (pictures, path) = crate::guide::lessons::clip(id)?;
    PLAYING.with(|playing| {
        let mut playing = playing.borrow_mut();
        let name = format!("{} {id}", t::language_code());
        if playing.as_ref().is_none_or(|(kept, _)| *kept != name) {
            *playing = Clip::play(pictures, path).map(|clip| (name, clip));
        }
        playing.as_ref().map(|(_, clip)| clip.pixels().clone())
    })
}

/// Lets go of the clip once no card is open.
fn stop_clip(s: &App) {
    if s.tour.is_none() && s.lesson.is_none() && s.news.is_none() && s.lessons.is_none() {
        PLAYING.with(|playing| playing.borrow_mut().take());
    }
}

/// The step's bubble: where it is in the lesson, its words, its clip of the move, Skip, and the
/// search when the control is not on screen. No Next: the step ends on the person's own press.
fn bubble(s: &App, k: &Kit, id: &str, step: usize, total: usize, search: Option<Action>) -> El {
    let (main, more) = crate::guide::lessons::words(id);
    // With no control on screen the card points at the search and names what to find there.
    let main = match search {
        Some(Action::Run(command)) => t::guide_find(command.label()),
        _ => main,
    };
    let main = main.as_str();
    let mut buttons = row().w_full().gap(space::S2).center_y().child(row().w(BUTTON).child(btn(t::TOUR_SKIP()).icon(&icons::CLOSE).ghost().grow().focusable().build(k, |s, _| s.end_lesson()).key("lesson-skip"))).child(spacer());
    if s.course.is_some() {
        buttons = buttons.child(row().w(BUTTON).child(btn(t::TOUR_END()).ghost().grow().focusable().build(k, |s, _| s.end_tour()).key("tour-end")));
    }
    if let Some(command) = search {
        buttons = buttons.child(btn(t::GUIDE_OPEN_SEARCH()).icon(&rune_kit::glyphs::SEARCH).primary().focusable().build(k, move |s, _| s.lesson_search(command)).key("lesson-search"));
    }
    let explains = s.lesson.is_some_and(|(lesson, _)| matches!(lesson.steps.get(step).map(|step| step.goal), Some(crate::guide::Goal::Point(_))));
    if explains {
        buttons = buttons.child(row().w(BUTTON).child(btn(t::TOUR_NEXT()).icon(&icons::ARROW_RIGHT).primary().grow().focusable().build(k, |s, _| s.lesson_next()).key("lesson-next")));
    }
    // Within the whole tour the card names the part, and the steps of the part are counted beside it.
    let part = s.course.filter(|started| *started > 0).and_then(|started| COURSE.get(started - 1).map(|feature| t::course_part(started, COURSE.len(), feature.name())));
    let place = row()
        .w_full()
        .gap(space::S2)
        .children(part.map(|part| text(part).key("course-part").font(type_::SMALL_STRONG).color(k.c.text_base)))
        .child(text(t::tour_place(step + 1, total)).key(format!("lesson-step-{id}")).font(type_::SMALL).color(k.c.text_muted));
    teaching(s, k, "lesson-card", id, place, (main, more), buttons)
}

/// A clip in a frame of its own, so the window it shows is not taken for the window behind the card.
fn framed(k: &Kit, key: &str, clip: &rune::Pixels) -> El {
    el().key(key).size(CLIP, (CLIP * 9.0 / 16.0).round()).radius(k.radius.md).clip_rounded(k.radius.md).border(1.0, k.c.border_strong).pixels_fit(clip, rune::SurfaceFit::Fill).a11y_hidden()
}

/// A card that teaches: the clip of what it talks about on top, playing, then what to do,
/// then what that does. Gamma, Trello and Reddit lay theirs out so; words alone are skipped.
fn teaching(s: &App, k: &Kit, key: &str, clip: &str, place: El, (main, more): (&str, &str), buttons: El) -> El {
    col()
        .key(key)
        .role("dialog")
        .w(CARD)
        .radius(k.radius.lg)
        .clip_rounded(k.radius.lg)
        .fill(k.c.layer_04)
        .border(1.0, k.c.border_strong)
        .shadow(8.0, 24.0, rune::Color::BLACK.alpha(0.4))
        .children(clip_of(s, clip).map(|clip| row().w_full().px(space::S3).pt(space::S3).child(framed(k, "lesson-clip", &clip))))
        .child(
            col()
                .w_full()
                .padding(space::S4)
                .gap(space::S3)
                .child(
                    col().w_full().gap(space::S1).child(place).child(crate::ui::widgets::wrapped(main).font(type_::TITLE).color(k.c.text_base).wrap()).child(crate::ui::widgets::wrapped(more).font(type_::BODY).color(k.c.text_muted).wrap()),
                )
                .child(buttons),
        )
}

/// A question mark in a ring, on the 16 point grid of the window's own icons.
static HELP_MARK: rune::Icon = rune::Icon {
    name: "g-help",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="6.5" stroke="currentColor"/><path d="M6.2 6.3C6.4 5.4 7.1 4.8 8 4.8C9 4.8 9.8 5.5 9.8 6.4C9.8 7.6 8 7.9 8 9.2" stroke="currentColor" stroke-linecap="round"/><circle cx="8" cy="11.3" r="0.7" fill="currentColor"/>"#,
};

/// A feature's help mark: a small round mark in or beside the feature, found again whenever it
/// is needed (AirOps' and Evernote's info marks in the research). It opens the feature's card.
pub(crate) fn help_mark(s: &App, k: &Kit, feature: Feature) -> El {
    let on = s.help == Some(feature);
    // Each says what it is about: a page has several.
    btn(format!("{}: {}", feature.name(), t::GUIDE_HELP()))
        .icon(&HELP_MARK)
        .icon_only()
        .ghost()
        .small()
        .active(on)
        .focusable()
        .build(k, move |s, tx| {
            s.toggle_help(feature);
            if s.palette.open {
                s.palette.query.focused = true;
            } else if s.tab == crate::state::Tab::Plan && s.editor.is_none() {
                // On the service's page Space is the next slide again at once.
                tx.blur();
            }
        })
        .key(feature.key())
}

/// A dialog's help, as the first row of its body (a dialog has no room for a mark in its title):
/// what the dialog is for and Show me, which starts its lesson where the dialog already is.
pub(crate) fn help_row(k: &Kit, feature: Feature) -> El {
    row()
        .key(feature.key())
        .w_full()
        .gap(space::S3)
        .padding(space::S3)
        .radius(k.radius.md)
        .fill(k.c.layer_03)
        .center_y()
        .child(icon(&HELP_MARK, 16.0).color(k.c.text_muted).a11y_hidden())
        .child(crate::ui::widgets::wrapped(feature.about()).font(type_::SMALL).color(k.c.text_muted).wrap().grow(1.0))
        .child(btn(t::GUIDE_SHOW_ME()).small().focusable().build(k, move |s, _| s.show_me(feature)))
}

/// The open help card under its mark: what the feature is for, Show me, and Close.
fn help_card(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(feature) = s.help else { return };
    let buttons = row()
        .w_full()
        .gap(space::S2)
        .center_y()
        .child(btn(t::GUIDE_ALL()).ghost().focusable().build(k, |s, _| s.open_lessons()).key("help-all"))
        .child(spacer())
        .child(btn(t::BTN_CLOSE()).icon(&icons::CLOSE).ghost().focusable().build(k, |s, _| s.help = None))
        .child(btn(t::GUIDE_SHOW_ME()).icon(&icons::ARROW_RIGHT).primary().focusable().build(k, move |s, _| s.show_me(feature)).key("help-show-me"));
    let card = col()
        .key("help-card")
        .role("dialog")
        .label(feature.name())
        .w(CARD)
        .padding(space::S4)
        .gap(space::S3)
        .radius(k.radius.lg)
        .fill(k.c.layer_04)
        .border(1.0, k.c.border_strong)
        .shadow(8.0, 24.0, rune::Color::BLACK.alpha(0.4))
        .child(text(feature.name()).font(type_::TITLE).color(k.c.text_base))
        .child(crate::ui::widgets::wrapped(feature.about()).font(type_::BODY).color(k.c.text_muted).wrap())
        .child(buttons);
    layer.push(crate::ui::motion::at_once(card.anchored(feature.key(), Side::Bottom, Align::End, space::S2)));
}

/// What's new: the release's features, each with its clip.
fn news_view(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(picked) = s.news else { return };
    let running = env!("CARGO_PKG_VERSION");
    // After an update: what came since the last one seen. Opened by hand with nothing unseen:
    // the newest release's entries, so the panel is never empty.
    let unseen = crate::guide::news::unseen(&s.settings.news_seen, running);
    let (version, shown) = match crate::guide::news::RELEASES.first() {
        Some((latest, features)) if unseen.is_empty() => (*latest, features.to_vec()),
        _ => (crate::guide::news::newest(running).unwrap_or(running), unseen),
    };
    features_card(
        s,
        k,
        layer,
        FeatureList { label: t::CMD_WHATSNEW(), title: t::whats_new_title(version), shown: &shown, picked, ticks: false, pick: |s, at| s.news = Some(at), go: t::WHATSNEW_TRY(), start: App::try_news, close: App::close_news },
    );
}

/// Every lesson, with the ones done ticked: the way back to any of them, for as long as Artosia is used.
fn lessons_view(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(picked) = s.lessons else { return };
    let done = COURSE.iter().filter(|feature| s.lesson_done(**feature)).count();
    features_card(
        s,
        k,
        layer,
        FeatureList { label: t::CMD_LESSONS(), title: t::lessons_title(done, COURSE.len()), shown: &COURSE, picked, ticks: true, pick: |s, at| s.lessons = Some(at), go: t::GUIDE_SHOW_ME(), start: App::show_me, close: |s| s.lessons = None },
    );
}

fn glyph_of(feature: Feature) -> &'static rune::Icon {
    match feature {
        Feature::Service => &icons::PLAY,
        Feature::Songs => &icons::SONG,
        Feature::Bible => &icons::BOOK,
        Feature::WebSongs => &icons::GLOBE,
        Feature::Pptx => &icons::IMPORT,
        Feature::Screens => &icons::SCREEN,
        Feature::Phone => &icons::PHONE,
        Feature::Listen => &icons::MIC,
        Feature::Stream => &icons::STREAM,
        tabbed => crate::ui::tabs::glyph(tabbed.tab()),
    }
}

/// A list of features, and what a press on each part of its card does.
struct FeatureList<'a> {
    label: &'static str,
    title: String,
    shown: &'a [Feature],
    picked: usize,
    /// Whether a feature whose lesson is done carries a tick.
    ticks: bool,
    pick: fn(&mut App, usize),
    go: &'static str,
    start: fn(&mut App, Feature),
    close: fn(&mut App),
}

/// The features as a list, and the picked one's clip playing beside it with what it is for and the
/// button that starts its lesson (VS Code's walkthrough layout in the research). One clip plays, so
/// one clip is decoded, and the list fits any window.
fn features_card(s: &App, k: &Kit, layer: &mut Vec<El>, of: FeatureList<'_>) {
    let Some(&current) = of.shown.get(of.picked.min(of.shown.len().saturating_sub(1))) else { return };
    let (pick, start, close) = (of.pick, of.start, of.close);
    let mut list = col().key("news-list").role("list").w(NEWS_LIST_W).gap(2.0).focus_group().focus_follows();
    for (at, feature) in of.shown.iter().copied().enumerate() {
        let on = feature == current;
        let ink = if on { k.c.page } else { k.c.text_base };
        let line = row()
            .key(format!("news-{}", feature.key()))
            .role("listitem")
            .label(feature.name())
            .w_full()
            .h(if of.ticks { 28.0 } else { 40.0 })
            .px(space::S3)
            .gap(space::S2)
            .center_y()
            .radius(k.radius.md)
            .cursor(rune::Cursor::Pointer)
            .focusable(true)
            .focus_selected(on)
            .on_key(crate::ui::widgets::enter_key)
            .on_press(move |s: &mut App| pick(s, at));
        let line = if on { line.fill(k.c.text_base) } else { line.hover(k.c.hover) };
        let glyph = glyph_of(feature);
        list = list.child(
            line.child(icon(glyph, 16.0).color(ink).a11y_hidden())
                .child(text(feature.name()).font(if on { type_::BODY_STRONG } else { type_::BODY }).color(ink).truncate().grow(1.0).min_w(0.0))
                .children((of.ticks && s.lesson_done(feature)).then(|| icon(&icons::CHECK, 14.0).color(ink).label(t::TOUR_DONE()))),
        );
    }
    let mut detail = col().key("news-detail").grow(1.0).min_w(0.0).gap(space::S3);
    detail = match clip_of(s, current.clip_step()) {
        Some(clip) => detail.child(framed(k, "news-clip", &clip)),
        None => detail,
    };
    detail = detail
        .child(text(current.name()).font(type_::TITLE).color(k.c.text_base))
        .child(crate::ui::widgets::wrapped(current.about()).font(type_::BODY).color(k.c.text_muted).wrap())
        .child(row().child(btn(of.go).icon(&icons::ARROW_RIGHT).primary().focusable().build(k, move |s, _| start(s, current)).key("news-try")));
    let card = col()
        .key("news-card")
        .role("dialog")
        .label(of.label)
        .w(NEWS_W)
        .padding(space::S5)
        .gap(space::S4)
        .radius(k.radius.lg)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_strong)
        .shadow(8.0, 24.0, rune::Color::BLACK.alpha(0.4))
        .child(
            row()
                .w_full()
                .center_y()
                .child(text(of.title).font(type_::HEADING).color(k.c.text_base))
                .child(spacer())
                .child(btn(t::BTN_CLOSE()).icon(&icons::CLOSE).small().ghost().focusable().build(k, move |s, _| close(s)).key("news-close")),
        )
        .child(row().w_full().gap(space::S5).child(list).child(detail))
        .modal(true, move |s: &mut App| close(s));
    layer.push(crate::ui::motion::at_once(el().key("news-dim").absolute(0.0, 0.0).w_full().h_full().fill(rune::Color::BLACK.alpha(0.45)).a11y_hidden()));
    layer.push(crate::ui::motion::at_once(col().key("news-centre").absolute(0.0, 0.0).w_full().h_full().center().child(card)));
}

/// A newer version offered as OBS Studio offers one (`OBSUpdate.cpp`): what is new in it, then
/// Skip, Later and Update now, or Cancel and Update now after Check for a new version.
fn update_card(s: &App, k: &Kit, layer: &mut Vec<El>) {
    use crate::update::Asking;
    let (Some(asking), Some(offer)) = (s.update_card, s.update_offer.as_ref()) else { return };
    let notes =
        col().key("update-notes").w_full().max_h(300.0).scroll(rune::ScrollSpec { stick_bottom: false }).scroll_edge_fade(crate::theme::size::FADE).child(rune_kit::Markdown::new(offer.notes.replace('\r', "")).build(k)).scroll_bar(k);
    let mut buttons = row().w_full().gap(space::S2);
    buttons = match asking {
        Asking::AtStart => {
            buttons.child(btn(t::UPDATE_SKIP()).ghost().focusable().build(k, |s, _| s.skip_update()).key("update-skip")).child(rune::spacer()).child(btn(t::UPDATE_LATER()).focusable().build(k, |s, _| s.update_later()).key("update-later"))
        }
        Asking::Checked => buttons.child(rune::spacer()).child(btn(t::BTN_CANCEL()).focusable().build(k, |s, _| s.update_card = None).key("update-cancel")),
    };
    let body = col()
        .w_full()
        .px(space::S4)
        .pb(space::S4)
        .gap(space::S4)
        .child(text(format!("{} {}", t::APP_NAME(), offer.version)).font(type_::BODY_STRONG).color(k.c.text_base))
        .children((!offer.notes.is_empty()).then_some(notes))
        .child(buttons.child(btn(t::UPDATE_NOW()).icon(&icons::IMPORT).primary().focusable().build(k, |s, tx| s.update_now(tx)).key("update-now").autofocus()));
    let closed = move |s: &mut App| match asking {
        Asking::AtStart => s.update_later(),
        Asking::Checked => s.update_card = None,
    };
    rune_kit::Dialog::new("update", t::UPDATE_TITLE()).open(true).width(560.0).fit().on_close(closed).child(body).show(k, layer);
}

/// What's new's width and its list's.
const NEWS_W: f32 = 760.0;
const NEWS_LIST_W: f32 = 220.0;

/// The dim around the part a stop points at, the ring, and the card.
pub(crate) fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) {
    stop_clip(s);
    update_card(s, k, layer);
    news_view(s, k, layer);
    lessons_view(s, k, layer);
    help_card(s, k, layer);
    lesson_view(s, cx, k, layer);
    let Some(at) = s.tour else { return };
    let stop = &STOPS[at.min(STOP_COUNT - 1)];
    let dim = rune::Color::BLACK.alpha(0.38);
    let card = card(s, k, at, stop);
    let shown = {
        let layout = |key: &str| cx.layout(key);
        Runner::starting_at(BASICS, at).advance(&Window { app: s, layout: &layout })
    };
    let target = match shown {
        Show::At { key, .. } => cx.layout(&key).map(|rect| (key, rect)),
        Show::Search { .. } | Show::Finished => None,
    };
    match target {
        Some((key, [x, y, w, h])) => {
            let (x0, y0) = ((x - PAD).max(0.0), (y - PAD).max(0.0));
            let (x1, y1) = (x + w + PAD, y + h + PAD);
            let strip = || el().fill(dim).a11y_hidden();
            // Four strips leave the part itself undimmed.
            layer.push(travels(strip().key("tour-dim-top").pin(Some(0.0), Some(0.0), Some(0.0), None).h(y0)));
            layer.push(travels(strip().key("tour-dim-bottom").pin(Some(0.0), Some(y1), Some(0.0), Some(0.0))));
            layer.push(travels(strip().key("tour-dim-left").pin(Some(0.0), Some(y0), None, None).w(x0).h(y1 - y0)));
            layer.push(travels(strip().key("tour-dim-right").pin(Some(x1), Some(y0), Some(0.0), None).h(y1 - y0)));
            layer.push(travels(el().key("tour-ring").absolute(x0, y0).size(x1 - x0, y1 - y0).radius(k.radius.lg).border(3.0, theme::accent()).a11y_hidden()));
            let window = cx.layout_size("window").unwrap_or([1366.0, 768.0]);
            let tall = cx.layout("tour-card").map_or(CARD_TALL, |rect| rect[3]);
            layer.push(travels(clear_of(placed(card, "tour-place"), &key, [x0, y0, x1, y1], tall, window)));
        }
        // The part is not on screen (an editor has the Preview pane): dim all of it and centre the card.
        None => {
            layer.push(travels(el().key("tour-dim").absolute(0.0, 0.0).w_full().h_full().fill(dim).a11y_hidden()));
            layer.push(travels(col().key("tour-centre").absolute(0.0, 0.0).w_full().h_full().center().child(card)));
        }
    }
}

/// The clip of a stop, by the stop's step.
pub(crate) fn clip_name(step: &str) -> String {
    format!("tour-{step}")
}

fn card(s: &App, k: &Kit, at: usize, stop: &Stop) -> El {
    let last = at + 1 == STOP_COUNT;
    // One size whatever the language, each with its icon; Back stays as an empty place on the first stop.
    let fixed = |button: El| row().w(BUTTON).child(button);
    let mut buttons = row().w_full().gap(space::S2).center_y().child(fixed(btn(t::TOUR_SKIP()).icon(&icons::CLOSE).ghost().grow().focusable().build(k, |s, _| s.end_tour()))).child(spacer());
    if at > 0 {
        buttons = buttons.child(fixed(btn(t::TOUR_BACK()).icon(&icons::ARROW_LEFT).grow().focusable().build(k, |s, _| s.tour_back())));
    }
    let (label, glyph) = if last { (t::TOUR_DONE(), &icons::CHECK) } else { (t::TOUR_NEXT(), &icons::ARROW_RIGHT) };
    buttons = buttons.child(fixed(btn(label).icon(glyph).primary().grow().focusable().build(k, |s, _| s.tour_press_next()).key("tour-next")));
    let place = text(t::tour_place(at + 1, STOP_COUNT)).font(type_::SMALL).color(k.c.text_muted);
    teaching(s, k, "tour-card", &clip_name(BASICS_STEPS[at.min(STOP_COUNT - 1)].id), place, ((stop.main)(), (stop.more)()), buttons).label(t::CMD_TOUR()).modal(false, |s: &mut App| s.end_tour())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_sits_beside_a_dialog_with_room_and_never_off_the_window() {
        let window = [1366.0, 768.0];
        let (x, y) = beside([258.0, 20.0, 483.0, 700.0], 100.0, window, 200.0).expect("room on the right");
        assert!(x > 258.0 + 483.0 && x + CARD <= window[0] && y == 100.0);
        let (_, low) = beside([258.0, 20.0, 483.0, 700.0], 700.0, window, 200.0).unwrap();
        assert!(low + 200.0 <= window[1], "a part low in the window pulls the card up");
        assert_eq!(beside([403.0, 80.0, 560.0, 600.0], 100.0, window, 200.0), None, "no room either side");
    }

    #[test]
    fn a_card_goes_where_it_covers_nothing_it_talks_about() {
        let window = [1366.0, 768.0];
        assert_eq!(side_for([500.0, 60.0, 700.0, 100.0], 420.0, window), Some(Side::Bottom), "a button at the top");
        assert_eq!(side_for([500.0, 660.0, 700.0, 730.0], 420.0, window), Some(Side::Top), "a button at the foot");
        assert_eq!(side_for([100.0, 84.0, 356.0, 598.0], 420.0, window), Some(Side::Right), "the plan's list");
        assert_eq!(side_for([1022.0, 44.0, 1366.0, 650.0], 420.0, window), Some(Side::Left), "the styles' panel");
        assert_eq!(side_for([255.0, 66.0, 1111.0, 768.0], 420.0, window), None, "a dialog as tall as the window");
    }

    /// The list of Preview's slides at the three sizes a church laptop has: under it there was no room
    /// for the card, whose buttons stood below the window's edge at the tour's second stop.
    #[test]
    fn a_card_with_no_side_free_is_whole_inside_the_window_and_covers_little() {
        for (window, ring) in [([1120.0, 640.0], [341.0, 106.0, 726.0, 322.0]), ([1366.0, 768.0], [357.0, 106.0, 865.0, 404.0]), ([1536.0, 864.0], [357.0, 106.0, 950.0, 466.0])] {
            // The tallest card a language makes, and more.
            let tall = 480.0;
            match side_for(ring, tall, window) {
                Some(side) => assert_eq!(side, Side::Right, "{window:?}"),
                None => {
                    let (x, y) = corner_for(ring, tall, window);
                    assert!(x >= 0.0 && y >= 0.0 && x + CARD <= window[0] && y + tall <= window[1], "{window:?}: {x} {y}");
                    let covered = (ring[2] - x).max(0.0) * (ring[3] - y).max(0.0);
                    assert!(covered < 0.35 * (ring[2] - ring[0]) * (ring[3] - ring[1]), "{window:?}: the part is still seen");
                }
            }
        }
        // A part on the right is left alone from the other side.
        assert_eq!(corner_for([600.0, 40.0, 1360.0, 760.0], 480.0, [1366.0, 768.0]).0, space::S3);
    }

    #[test]
    fn a_church_tour_shows_the_practice_library_and_gives_the_church_its_own_back() {
        let folder = std::env::temp_dir().join(format!("artosia-tour-room-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("a folder for the church's library");
        let mut app = App::load_in(Some(folder.clone()));
        assert!(app.songs.is_empty(), "a new church starts with no songs");
        app.start_tour();
        assert!(!app.songs.is_empty(), "the tour shows the practice songs");
        assert!(app.folder.is_none() && app.church.is_some(), "the church's app waits aside");
        app.end_tour();
        assert!(app.songs.is_empty(), "the church's own library comes back, with nothing of the tour in it");
        assert_eq!(app.folder.as_ref(), Some(&folder));
        assert!(app.settings.toured, "the tour counts as seen");
        assert!(app.store.songs().unwrap_or_default().is_empty(), "nothing the tour showed was saved");
        drop(app);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_whole_tour_runs_every_lesson_after_the_stops_and_ends_on_end_tour() {
        let mut app = App::practice();
        app.start_tour();
        assert_eq!((app.tour, app.course), (Some(0), Some(0)));
        for _ in 0..STOP_COUNT {
            app.tour_next();
        }
        assert!(app.tour.is_none(), "the stops are done");
        assert_eq!(app.lesson.map(|(lesson, _)| lesson.id), Some(COURSE[0].lesson().id), "the first feature's lesson follows");
        app.end_lesson();
        assert_eq!(app.lesson.map(|(lesson, _)| lesson.id), Some(COURSE[1].lesson().id), "Skip goes to the next lesson");
        app.end_tour();
        assert!(app.lesson.is_none() && app.course.is_none(), "End tour ends all of it");
    }

    #[test]
    fn moves_forward_and_back_and_ends() {
        let mut app = App::practice();
        app.start_tour();
        assert_eq!(app.tour, Some(0));
        app.tour_back();
        assert_eq!(app.tour, Some(0), "Back on the first stop stays");
        for want in 1..STOP_COUNT {
            app.tour_next();
            assert_eq!(app.tour, Some(want));
        }
        app.tour_back();
        assert_eq!(app.tour, Some(STOP_COUNT - 2));
        app.tour_next();
        app.tour_next();
        assert_eq!(app.tour, None, "Next on the last stop is Done");
        assert!(app.settings.toured);
    }

    #[test]
    fn a_lesson_keeps_every_key_from_the_projector_but_the_one_its_step_asks_for() {
        let mut app = App::practice();
        app.start_lesson(crate::guide::lessons::PLAN);
        for key in [Key::Text(" ".into()), Key::Enter, Key::Down, Key::PageDown, Key::Function(2), Key::Function(5), Key::Backspace] {
            assert_eq!(app.lesson_key(&key, false), LessonKey::Taken, "{key:?}");
        }
        assert_eq!(app.lesson_key(&Key::Command('k'), false), LessonKey::Pass, "the search still opens");
        assert_eq!(app.lesson_key(&Key::Tab, false), LessonKey::Focus("lesson-skip"));
        assert_eq!(app.lesson_key(&Key::Text("a".into()), true), LessonKey::Pass, "a field keeps its letters");
        app.open_tab(crate::state::Tab::Calendar);
        assert_eq!(app.lesson_key(&Key::Text(" ".into()), false), LessonKey::Taken, "Space is Next on the other pages too");
        // The service's lesson: its third step is Show, its fourth Next.
        let press = |at: usize, key: Key| {
            let mut app = App::practice();
            app.lesson = Some((crate::guide::lessons::SERVICE, at));
            app.lesson_key(&key, false)
        };
        assert_eq!(press(2, Key::Enter), LessonKey::Pass);
        assert_eq!(press(2, Key::Text(" ".into())), LessonKey::Taken);
        assert_eq!(press(3, Key::Text(" ".into())), LessonKey::Pass);
        assert_eq!(press(4, Key::Function(2)), LessonKey::Pass);
    }

    #[test]
    fn a_lesson_is_passed_and_left_with_the_keys() {
        let mut app = App::practice();
        app.lesson = Some((crate::guide::lessons::SERVICE, 1));
        assert_eq!(app.lesson_key(&Key::Right, false), LessonKey::Taken);
        assert_eq!(app.lesson.map(|(_, at)| at), Some(2), "an explanation is passed");
        assert_eq!(app.lesson_key(&Key::Escape, false), LessonKey::Taken);
        assert!(app.lesson.is_none());
        assert_eq!(app.lesson_key(&Key::Enter, false), LessonKey::Pass, "with no lesson the keys are the window's");
    }

    #[test]
    fn skip_saves_that_it_was_seen() {
        let mut app = App::practice();
        assert!(!app.settings.toured);
        app.start_tour();
        app.tour_next();
        app.end_tour();
        assert_eq!(app.tour, None);
        assert!(app.settings.toured);
        assert!(app.settings_dirty);
    }

    #[test]
    fn a_key_during_the_tour_never_changes_what_is_live() {
        let mut app = App::practice();
        app.open_song(0, None);
        app.show(1);
        let live = app.live.as_ref().map(|live| (live.deck.title.clone(), live.index));
        let keys = [Key::Down, Key::Up, Key::PageDown, Key::PageUp, Key::Home, Key::End, Key::Tab, Key::Delete, Key::Function(2), Key::Text(" ".into()), Key::Text("1".into()), Key::Command('z')];
        app.start_tour();
        for key in &keys {
            app.tour_key(key);
            assert_eq!(app.live.as_ref().map(|live| (live.deck.title.clone(), live.index)), live);
            assert!(!app.black);
            assert!(app.tour.is_some(), "only Enter, Left, Right and Escape move the tour");
        }
    }

    #[test]
    fn keys_move_the_tour() {
        let mut app = App::practice();
        app.start_tour();
        app.tour_key(&Key::Right);
        app.tour_key(&Key::Enter);
        assert_eq!(app.tour, Some(2));
        // If the focused button also presses itself for that Enter, the tour steps once.
        app.tour_press_next();
        assert_eq!(app.tour, Some(2));
        // A press of its own, later, steps.
        app.clock += 1.0;
        app.tour_press_next();
        assert_eq!(app.tour, Some(3));
        app.tour_key(&Key::Left);
        app.tour_key(&Key::Left);
        assert_eq!(app.tour, Some(1));
        app.tour_key(&Key::Escape);
        assert_eq!(app.tour, None);
    }
}

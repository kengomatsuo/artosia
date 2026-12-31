//! A PowerPoint in the plan. Its slides are pictures the projector draws like any other slide, so
//! they always show; with "Play in PowerPoint" on, the installed PowerPoint plays the file in front
//! of the projector's window, with its animations, films and sound, and the pictures go on under it.
//! When the show ends or PowerPoint is closed, the projector's window is simply there again.

use std::path::Path;
use std::sync::{Arc, Mutex};

use artosia_core::deck::{Deck, DeckSource, Slide};
use artosia_core::plan::PlanEntry;
use artosia_office::{Heard, Show, ShowOrder};

use crate::state::App;
use crate::strings as t;

/// The show PowerPoint is playing, or starting to.
pub struct Playing {
    /// The plan item it plays.
    item: u64,
    show: Show,
    heard: Arc<Mutex<Vec<Heard>>>,
    /// It takes orders: until then the pictures alone follow the keys.
    ready: bool,
    /// The slide it is on, or was last told to go to, by its number in the file.
    at: usize,
    black: bool,
    window: window::Front,
}

/// The deck of a PowerPoint of the plan: one picture a slide, with its notes for the stage view.
/// None when its pictures are gone.
pub fn deck_of(entry: &PlanEntry) -> Option<Deck> {
    let PlanEntry::Slides { title, folder, slides, .. } = entry else { return None };
    let picture = |name: &str| Path::new(folder).join(name);
    if !slides.first().is_some_and(|slide| picture(&slide.picture).is_file()) {
        return None;
    }
    let count = slides.len().to_string();
    let drawn = slides.iter().enumerate().map(|(at, slide)| Slide {
        label: if slide.title.is_empty() { t::stage_place(&(at + 1).to_string(), &count) } else { slide.title.clone() },
        image: picture(&slide.picture).to_string_lossy().into_owned(),
        image_words: [slide.title.as_str(), slide.text.as_str()].into_iter().filter(|words| !words.is_empty()).collect::<Vec<_>>().join("\n"),
        note: slide.note.clone(),
        ..Slide::default()
    });
    Some(Deck { title: title.clone(), subtitle: String::new(), source: DeckSource::Slides(folder.clone()), slides: drawn.collect() })
}

impl App {
    /// The number each slide of a plan item has in its file, in the order they are shown.
    fn slide_numbers(&self, item: u64) -> Option<(&str, bool, Vec<usize>)> {
        match &self.plan.items.iter().find(|own| own.id == item)?.entry {
            PlanEntry::Slides { file, play, slides, .. } => Some((file, *play, slides.iter().map(|slide| slide.number).collect())),
            _ => None,
        }
    }

    /// Turns "Play in PowerPoint" on or off for a PowerPoint of the plan.
    pub fn set_deck_play(&mut self, id: u64, to: bool) {
        if let Some(PlanEntry::Slides { play, .. }) = self.plan.items.iter_mut().find(|item| item.id == id).map(|item| &mut item.entry) {
            *play = to;
            self.show_over = None;
            self.touch_plan();
        }
    }

    /// Passes Next or Previous to the show in front; false when there is none, and the pictures turn.
    pub(crate) fn turn_show(&mut self, order: ShowOrder) -> bool {
        let live = self.live.as_ref().and_then(|live| live.item);
        let Some(playing) = self.slideshow.as_mut().filter(|playing| playing.ready && Some(playing.item) == live) else { return false };
        playing.show.tell(order);
        self.reveal();
        true
    }

    /// Starts the show the live item asks for, passes on what changed since the last look, and takes
    /// what PowerPoint said. True when something on this window changed.
    pub(crate) fn poll_show(&mut self) -> bool {
        let live = self.live.as_ref().and_then(|live| Some((live.item?, live.index)));
        let wanted = live.and_then(|(item, index)| {
            let (file, play, numbers) = self.slide_numbers(item)?;
            let number = *numbers.get(index)?;
            (play && self.on_air()).then(|| (item, file.to_string(), number))
        });
        if self.slideshow.as_ref().is_some_and(|playing| wanted.as_ref().map(|(item, ..)| *item) != Some(playing.item)) {
            // Letting go of it ends the show, and the projector's own window is behind it.
            self.slideshow = None;
        }
        if self.show_over.is_some_and(|over| live.map(|(item, _)| item) != Some(over)) {
            self.show_over = None;
        }
        let Some((item, file, number)) = wanted else { return false };
        if self.slideshow.is_none() {
            return self.show_over != Some(item) && self.start_show(item, &file, number);
        }
        let changed = self.hear_show(item);
        // What it heard may have ended the show or gone on to another item.
        let Some((live_item, index)) = self.live.as_ref().and_then(|live| Some((live.item?, live.index))) else { return changed };
        let number = self.slide_numbers(live_item).and_then(|(_, _, numbers)| numbers.get(index).copied());
        let (black, covered) = (self.black, self.logo_on || self.text_hidden || self.join.is_some());
        let Some(playing) = self.slideshow.as_mut().filter(|playing| playing.ready && playing.item == live_item) else { return changed };
        // A slide picked in a list, by a digit or on a phone moves the pictures; the show goes after them.
        if let Some(number) = number.filter(|number| *number != playing.at) {
            playing.at = number;
            playing.show.tell(ShowOrder::GoTo(number));
        }
        if black != playing.black {
            playing.black = black;
            playing.show.tell(ShowOrder::Black(black));
        }
        playing.window.keep(covered);
        changed
    }

    fn start_show(&mut self, item: u64, file: &str, number: usize) -> bool {
        // A headless run and the practice plan reach no screen.
        if rune::is_headless() || self.folder.is_none() || !Path::new(file).is_file() {
            return false;
        }
        let status = self.link.status();
        let screen = status.audience.and_then(|at| status.displays.get(at)).map(|display| display.name.clone());
        if screen.is_none() && !self.settings.projector_here {
            return false;
        }
        let heard: Arc<Mutex<Vec<Heard>>> = Arc::default();
        let (inbox, waker) = (heard.clone(), self.waker.clone());
        let full_screen = screen.is_some();
        let started = Show::start(Path::new(file), number, full_screen, move |news| {
            if let Ok(mut inbox) = inbox.lock() {
                inbox.push(news);
            }
            if let Some(wake) = &waker {
                wake();
            }
        });
        match started {
            Ok(show) => self.slideshow = Some(Playing { item, show, heard, ready: false, at: number, black: false, window: window::Front::new(screen) }),
            Err(_) => self.end_show(item, Some(t::DECK_PLAY_FAILED())),
        }
        true
    }

    /// The show of `item` is over: its pictures stay, and it does not start again by itself.
    fn end_show(&mut self, item: u64, why: Option<&'static str>) {
        self.slideshow = None;
        self.show_over = Some(item);
        if let Some(why) = why {
            self.say(why, None);
        }
    }

    fn hear_show(&mut self, item: u64) -> bool {
        let news = self.slideshow.as_ref().and_then(|playing| playing.heard.lock().ok().map(|mut heard| std::mem::take(&mut *heard))).unwrap_or_default();
        let changed = !news.is_empty();
        for one in news {
            let Some(playing) = self.slideshow.as_mut() else { break };
            match one {
                Heard::Starting(process) => playing.window.before(process),
                Heard::Ready => {
                    playing.ready = true;
                    playing.window.arrived();
                }
                Heard::At(number) => {
                    playing.at = number;
                    self.follow_show(item, number);
                }
                Heard::PastEnd => {
                    // With nothing after it the last slide stays, as it does for a song.
                    if self.next_item_title().is_some() {
                        self.slideshow = None;
                        self.next();
                    }
                }
                Heard::PastStart => {
                    if self.item_before() {
                        self.slideshow = None;
                        self.previous();
                    }
                }
                Heard::Missing => self.end_show(item, Some(t::DECK_PLAY_MISSING())),
                Heard::Failed => self.end_show(item, Some(t::DECK_PLAY_FAILED())),
                Heard::Ended => self.end_show(item, None),
            }
        }
        changed
    }

    /// The Live list goes to the slide PowerPoint is on.
    fn follow_show(&mut self, item: u64, number: usize) {
        let Some(at) = self.slide_numbers(item).and_then(|(_, _, numbers)| numbers.iter().position(|own| *own == number)) else { return };
        if let Some(live) = self.live.as_mut().filter(|live| live.item == Some(item)) {
            live.index = at;
            self.follow_live();
        }
    }
}

/// The show's window: put over the projector's screen and kept there, with the projector's own window
/// moved behind it, and in front again while that shows the logo or an empty background.
#[cfg(windows)]
mod window {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, FindWindowExW, GW_HWNDNEXT, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, HWND_TOP, HWND_TOPMOST, LSFW_LOCK, LSFW_UNLOCK, LockSetForegroundWindow,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowPos, WS_EX_TOPMOST,
    };
    use windows::core::{BOOL, HSTRING, PCWSTR, w};

    /// The class of a full-screen slide show's window.
    const SHOW: &str = "screenClass";

    /// The title of the projector's window (`artosia-output`).
    const PROJECTOR: PCWSTR = w!("Artosia projector");

    pub struct Front {
        /// The projector's screen by the system's name; None leaves the show in the window PowerPoint made.
        screen: Option<String>,
        process: u32,
        /// The shows that were up before this one, which are the person's own.
        others: Vec<isize>,
        show: Option<isize>,
        /// Artosia's window, when it had the keyboard as the show began.
        own: Option<isize>,
    }

    fn handle(window: isize) -> HWND {
        HWND(window as *mut core::ffi::c_void)
    }

    struct Search {
        process: u32,
        found: Vec<isize>,
    }

    unsafe extern "system" fn look(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: `shows_of` passes a pointer to a `Search` that outlives the call to EnumWindows.
        let search = unsafe { &mut *(search.0 as *mut Search) };
        let mut process = 0;
        let mut name = [0u16; 32];
        // SAFETY: both only write to the locals given to them.
        let length = unsafe {
            GetWindowThreadProcessId(window, Some(&mut process));
            GetClassNameW(window, &mut name)
        };
        if process == search.process && String::from_utf16_lossy(&name[..length.max(0) as usize]) == SHOW {
            search.found.push(window.0 as isize);
        }
        BOOL(1)
    }

    fn shows_of(process: u32) -> Vec<isize> {
        let mut search = Search { process, found: Vec::new() };
        // SAFETY: `search` lives until EnumWindows returns.
        let _ = unsafe { EnumWindows(Some(look), LPARAM(&mut search as *mut Search as isize)) };
        search.found
    }

    /// Where a screen is on the desktop, in pixels.
    fn place_of(screen: &str) -> Option<RECT> {
        let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        // SAFETY: `mode` says its own size; for a display the union holds its position.
        let (known, at) = unsafe { (EnumDisplaySettingsW(&HSTRING::from(screen), ENUM_CURRENT_SETTINGS, &mut mode), mode.Anonymous1.Anonymous2.dmPosition) };
        known.as_bool().then(|| RECT { left: at.x, top: at.y, right: at.x + mode.dmPelsWidth as i32, bottom: at.y + mode.dmPelsHeight as i32 })
    }

    impl Front {
        pub fn new(screen: Option<String>) -> Front {
            Front { screen, process: 0, others: Vec::new(), show: None, own: None }
        }

        /// PowerPoint is about to open the show, first of all on this computer's main screen: it is
        /// kept from coming in front of Artosia and from taking the keys.
        pub fn before(&mut self, process: u32) {
            self.process = process;
            self.others = shows_of(process);
            let mut owner = 0;
            // SAFETY: plain calls with a local to write to.
            unsafe {
                let window = GetForegroundWindow();
                GetWindowThreadProcessId(window, Some(&mut owner));
                self.own = (owner == GetCurrentProcessId()).then_some(window.0 as isize);
                let _ = LockSetForegroundWindow(LSFW_LOCK);
            }
        }

        pub fn arrived(&mut self) {
            self.show = shows_of(self.process).into_iter().find(|window| !self.others.contains(window));
            self.keep(false);
            // SAFETY: plain calls on windows that may be gone by now, which then do nothing.
            unsafe {
                let _ = LockSetForegroundWindow(LSFW_UNLOCK);
                if let Some(own) = self.own.filter(|_| self.show.is_some_and(|show| GetForegroundWindow() == handle(show))) {
                    let _ = SetForegroundWindow(handle(own));
                }
            }
        }

        /// Puts the show where it belongs when it is not there, since PowerPoint moves its own window
        /// when a screen comes or goes, and the right one of the two windows in front. PowerPoint
        /// takes "always on top" off its show at once, so the projector's window gives its own up.
        pub fn keep(&mut self, covered: bool) {
            let (Some(show), Some(place)) = (self.show.map(handle), self.screen.as_deref().and_then(place_of)) else { return };
            let mut now = RECT::default();
            // SAFETY: plain calls on windows that may be gone by now, which then do nothing.
            unsafe {
                if GetWindowRect(show, &mut now).is_err() {
                    return;
                }
                if now != place {
                    let _ = SetWindowPos(show, Some(HWND_TOP), place.left, place.top, place.right - place.left, place.bottom - place.top, SWP_NOACTIVATE);
                }
                if let Some(projector) = projector_at(&place).filter(|projector| lies_over(*projector, show) != covered) {
                    let _ = SetWindowPos(projector, Some(if covered { HWND_TOPMOST } else { show }), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
                }
            }
        }
    }

    /// The projector's window on that screen.
    fn projector_at(place: &RECT) -> Option<HWND> {
        let mut last = None;
        loop {
            // SAFETY: plain calls; a window that is gone ends the search.
            let window = unsafe { FindWindowExW(None, last, None, PROJECTOR) }.ok()?;
            let mut at = RECT::default();
            // SAFETY: only writes to the local.
            if unsafe { GetWindowRect(window, &mut at) }.is_ok() && at == *place {
                return Some(window);
            }
            last = Some(window);
        }
    }

    fn lies_over(window: HWND, other: HWND) -> bool {
        // SAFETY: plain calls that end at the lowest window.
        std::iter::successors(Some(window), |above| unsafe { GetWindow(*above, GW_HWNDNEXT) }.ok()).any(|below| below == other)
    }

    impl Drop for Front {
        fn drop(&mut self) {
            // SAFETY: plain calls. A show that never came must not leave the keyboard locked to one
            // window, and the projector's window is always on top again.
            unsafe {
                let _ = LockSetForegroundWindow(LSFW_UNLOCK);
                if let Some(projector) = self.screen.as_deref().and_then(place_of).and_then(|place| projector_at(&place))
                    && GetWindowLongW(projector, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0
                {
                    let _ = SetWindowPos(projector, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod window {
    /// PowerPoint is played on Windows only (`artosia_office::Show`).
    pub struct Front;

    impl Front {
        pub fn new(_screen: Option<String>) -> Front {
            Front
        }

        pub fn before(&mut self, _process: u32) {}

        pub fn arrived(&mut self) {}

        pub fn keep(&mut self, _covered: bool) {}
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use artosia_core::plan::DeckSlide;

    /// A plan item of three slides, the second of the file hidden, with a song after it.
    fn with_deck(app: &mut App, name: &str) -> u64 {
        let folder = std::env::temp_dir().join(format!("artosia-slideshow-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let slides: Vec<DeckSlide> = [1, 3, 4]
            .map(|number| DeckSlide {
                number,
                picture: format!("slide-{number:03}.png"),
                title: if number == 3 { "Seeds".into() } else { String::new() },
                text: if number == 3 { "Sown on good soil".into() } else { String::new() },
                note: format!("Say {number}"),
            })
            .into();
        for slide in &slides {
            std::fs::write(folder.join(&slide.picture), b"x").expect("picture");
        }
        app.plan.insert(0, PlanEntry::Slides { title: "Lesson".into(), folder: folder.to_string_lossy().into_owned(), slides, file: "Lesson.pptx".into(), play: true })
    }

    #[test]
    fn a_powerpoint_of_the_plan_is_walked_slide_by_slide_with_its_notes_on_the_stage() {
        let mut app = App::practice();
        let id = with_deck(&mut app, "walk");
        app.show_plan_item(id);
        let state = app.output_state();
        let slide = state.slide.expect("a slide is live");
        assert!(slide.image.ends_with("slide-001.png") && slide.text.is_empty(), "the room sees the picture alone");
        assert_eq!((slide.note.as_str(), state.stage.count), ("Say 1", 3));
        let words: Vec<&str> = app.live.as_ref().expect("live").deck.slides.iter().map(|slide| slide.image_words.as_str()).collect();
        assert_eq!(words, ["", "Seeds\nSown on good soil", ""]);
        app.next();
        assert_eq!(app.output_state().slide.map(|slide| slide.label), Some("Seeds".to_string()));
        app.next();
        app.next();
        assert_ne!(app.live.as_ref().and_then(|live| live.item), Some(id), "after the last slide the plan goes on");
        app.previous();
        assert_eq!(app.live.as_ref().map(|live| (live.item, live.index)), Some((Some(id), 2)));
    }

    #[test]
    fn the_live_list_follows_powerpoint_by_the_number_in_the_file() {
        let mut app = App::practice();
        let id = with_deck(&mut app, "follow");
        app.show_plan_item(id);
        app.follow_show(id, 4);
        assert_eq!(app.live.as_ref().map(|live| live.index), Some(2), "slide 2 of the file is hidden and counts there");
        app.follow_show(id, 2);
        assert_eq!(app.live.as_ref().map(|live| live.index), Some(2), "a slide that is not shown moves nothing");
    }

    #[test]
    fn a_practice_run_starts_no_powerpoint_and_a_missing_picture_is_said() {
        let mut app = App::practice();
        let id = with_deck(&mut app, "missing");
        app.show_plan_item(id);
        assert!(!app.poll_show() && app.slideshow.is_none());
        let entry = app.plan.items[0].entry.clone();
        if let PlanEntry::Slides { folder, .. } = &entry {
            std::fs::remove_dir_all(folder).expect("removed");
        }
        assert!(deck_of(&entry).is_none() && app.entry_is_missing(&entry));
        app.set_deck_play(id, false);
        assert!(matches!(app.plan.items[0].entry, PlanEntry::Slides { play: false, .. }));
    }
}

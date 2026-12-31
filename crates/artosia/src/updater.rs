//! The window that installs a newer version while the program is closed, as OBS Studio's updater
//! does (`frontend/updater/updater.cpp`). It is this same program started with `--update`: Windows
//! lets a running program's file be renamed aside, so a copy unzipped by hand has it too.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use artosia_update::{Applied, UpdateError};
use rune::{AppSpec, Cx, El, Tx, Waker, WindowOptions, col, row, spacer, text};

use crate::strings as t;
use crate::theme::{self, space, type_};
use crate::ui::widgets::{btn, press_on_enter, progress};
use crate::{data, update, why};

/// What the main window starts this one with.
pub const FLAG: &str = "--update";

const SIZE: (f32, f32) = (460.0, 148.0);
/// How long the program that pressed Update now may take to close.
const CLOSING: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, PartialEq)]
enum Stage {
    Waiting,
    Downloading {
        done: u64,
        total: u64,
    },
    Installing,
    /// The program to open.
    Done(PathBuf),
    /// Why, as a clause that follows a colon.
    Failed(String),
    /// Cancel was pressed: whatever the worker still fetches is not installed.
    Cancelled,
}

impl Stage {
    /// What a person can tell apart: a byte count that moves nothing on screen wakes nothing.
    fn seen(&self) -> (u8, u64, u64) {
        match self {
            Stage::Waiting => (0, 0, 0),
            Stage::Downloading { done, total } => (1, megabytes(*done), done * 100 / (*total).max(1)),
            Stage::Installing => (2, 0, 0),
            Stage::Done(_) => (3, 0, 0),
            Stage::Failed(_) => (4, 0, 0),
            Stage::Cancelled => (5, 0, 0),
        }
    }

    /// Nothing is in place yet, so stopping leaves the old version as it was.
    fn can_cancel(&self) -> bool {
        matches!(self, Stage::Waiting | Stage::Downloading { .. })
    }
}

fn megabytes(bytes: u64) -> u64 {
    bytes / 1_048_576
}

/// The stage, held by the window and the worker. Each change is made under the lock, so Cancel
/// and the start of the swap can never both win.
#[derive(Clone)]
struct Shared(Arc<Mutex<Stage>>);

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Stage> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Moves on, unless Cancel came first.
    fn advance(&self, next: Stage) -> bool {
        let mut stage = self.lock();
        if *stage == Stage::Cancelled {
            return false;
        }
        *stage = next;
        true
    }
}

/// The thread that installs, joined when the window closes under it.
static WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

struct Ui {
    shared: Shared,
    shown: (u8, u64, u64),
    show: Arc<dyn Fn() + Send + Sync>,
    waker: Option<Waker>,
}

/// Runs the window to its end. Closing it while the files are swapped in lets the swap finish.
pub fn run() {
    let language = data::flag_value("--language").unwrap_or_default();
    t::set_language(&language);
    let title: &'static str = Box::leak(t::UPDATING_TITLE().to_string().into_boxed_str());
    let _ = rune::set_app_icon(include_bytes!("../../../assets/brand/artosia-icon-256.png").to_vec());
    let shared = Shared(Arc::new(Mutex::new(Stage::Waiting)));
    let spec = AppSpec { min_size: Some(SIZE), scenes: SCENES, setup: Some(setup), poll: Some(poll), fonts: artosia_slides::fonts::bundled(), ..AppSpec::new(title, SIZE, unopened, view) };
    let options = WindowOptions { resizable: false, min_size: Some(SIZE), max_size: Some(SIZE), ..WindowOptions::default() };
    let held = shared.clone();
    let app = rune::App::new(spec).configured_options(options.into()).tab_visits_controls(true);
    let handle = app.handle();
    let app = app.init(move || Ui { shared: held, show: Arc::new(move || handle.open()), ..unopened() });
    app.run();
    // Leaving now would cut the swap short; the next start would only undo it.
    let worker = WORKER.lock().unwrap_or_else(PoisonError::into_inner).take();
    let swapping = *shared.lock() == Stage::Installing;
    if let Some(worker) = worker.filter(|_| swapping) {
        let _ = worker.join();
    }
}

fn unopened() -> Ui {
    Ui { shared: Shared(Arc::new(Mutex::new(Stage::Waiting))), shown: Stage::Waiting.seen(), show: Arc::new(|| {}), waker: None }
}

fn setup(s: &mut Ui, waker: Waker) {
    s.waker = Some(waker);
    if !rune::is_headless() {
        s.start(true);
    }
}

fn poll(s: &mut Ui, _: f64, _: &mut Tx) -> bool {
    let now = s.shared.lock().seen();
    std::mem::replace(&mut s.shown, now) != now
}

impl Ui {
    /// Starts the work on its own thread; `first` also waits for the main window to close.
    fn start(&mut self, first: bool) {
        *self.shared.lock() = Stage::Waiting;
        let (shared, show, waker) = (self.shared.clone(), self.show.clone(), self.waker.clone());
        let worker = std::thread::spawn(move || {
            let wake = || {
                if let Some(waker) = &waker {
                    waker();
                }
            };
            let end = match install(&shared, first.then_some(show), &wake) {
                Ok(Some(program)) => Stage::Done(program),
                Ok(None) => return,
                Err(problem) => Stage::Failed(problem),
            };
            shared.advance(end);
            wake();
        });
        *WORKER.lock().unwrap_or_else(PoisonError::into_inner) = Some(worker);
    }

    /// Opens Artosia, the new version or the one that was there, and closes this window.
    fn open(&self, program: &Path, tx: &mut Tx) {
        if std::process::Command::new(program).arg(update::AFTER_UPDATE).spawn().is_ok() {
            tx.quit();
        }
    }

    fn cancel(&self, tx: &mut Tx) {
        let mut stage = self.shared.lock();
        if stage.can_cancel() {
            *stage = Stage::Cancelled;
            drop(stage);
            self.open_old(tx);
        }
    }

    fn open_old(&self, tx: &mut Tx) {
        if let Ok(program) = std::env::current_exe() {
            self.open(&program, tx);
        }
    }
}

/// The work: the program to open once the newest version is in place, or None when Cancel won.
fn install(shared: &Shared, wait: Option<Arc<dyn Fn() + Send + Sync>>, wake: &dyn Fn()) -> Result<Option<PathBuf>, String> {
    // Asked before the swap: afterwards this process runs from a file under another name.
    let own = std::env::current_exe().map_err(|error| error.to_string())?;
    if let Some(show) = wait {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, crate::INSTANCE_PORT));
        let Some(listener) = crate::claim_port(address, CLOSING) else { return Err(t::WHY_FILE_IN_USE().to_string()) };
        // A start meanwhile finds this window, and no second program opens on half the files.
        std::thread::spawn(move || crate::answer_starts(&listener, &*show));
    }
    let failed = |error: UpdateError| why::download(&error);
    let (Some(folder), Some(feed)) = (update::install_dir(), update::feed()) else { return Err(failed(UpdateError::NotSetUp)) };
    artosia_update::settle_for_install(&folder).map_err(failed)?;
    let Some(release) = artosia_update::check(&feed, update::VERSION).map_err(failed)? else { return Ok(Some(own)) };
    let seen = std::cell::Cell::new((0, 0, 0));
    let staged = artosia_update::download(&release, &artosia_update::staging_dir(&folder), &|done, total| {
        let stage = Stage::Downloading { done, total };
        let now = stage.seen();
        if seen.replace(now) != now && shared.advance(stage) {
            wake();
        }
    });
    staged.map_err(failed)?;
    if !shared.advance(Stage::Installing) {
        return Ok(None);
    }
    wake();
    match artosia_update::apply_on_start(&folder).map_err(failed)? {
        Applied::Updated { relaunch, .. } => {
            update::mark_updated();
            Ok(Some(relaunch.unwrap_or(own)))
        }
        _ => Err(failed(UpdateError::NothingStaged)),
    }
}

type Scene = (&'static str, fn(&mut Ui));

const SCENES: &[Scene] = &[
    ("waiting", |s| set(s, Stage::Waiting)),
    ("downloading", |s| set(s, Stage::Downloading { done: 27 * 1_048_576, total: 61 * 1_048_576 })),
    ("installing", |s| set(s, Stage::Installing)),
    ("done", |s| set(s, Stage::Done(PathBuf::new()))),
    ("failed", |s| set(s, Stage::Failed(t::WHY_OFFLINE().to_string()))),
];

fn set(s: &mut Ui, stage: Stage) {
    *s.shared.lock() = stage;
}

fn enter(_: &mut Ui, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    press_on_enter(ev, tx)
}

fn view(s: &Ui, cx: &mut Cx<Ui>) -> El {
    theme::set_dark(if data::has_flag("--light") { false } else { data::has_flag("--dark") || cx.system_dark() });
    let k = theme::kit();
    cx.caption_color(k.c.text_base);
    let stage = s.shared.lock().clone();
    let (words, share) = match &stage {
        Stage::Waiting | Stage::Cancelled => (t::UPDATING_WAIT().to_string(), Some(0.0)),
        Stage::Downloading { done, total } => (t::UPDATING_DOWNLOAD().to_string(), Some(*done as f32 / (*total).max(1) as f32)),
        Stage::Installing => (t::UPDATING_INSTALL().to_string(), None),
        Stage::Done(_) => (t::UPDATE_DONE().to_string(), Some(1.0)),
        Stage::Failed(why) => (format!("{}: {why}", t::UPDATE_FAILED()), Some(0.0)),
    };
    let size = match &stage {
        Stage::Downloading { done, total } => format!("{} / {} MB", megabytes(*done), megabytes(*total)),
        _ => String::new(),
    };
    let cancel = |on: bool| btn(t::BTN_CANCEL()).focusable().disabled(!on).build_for(k, enter, |s: &mut Ui, tx| s.cancel(tx)).key("cancel");
    let mut buttons = row().w_full().gap(space::S2).child(spacer());
    buttons = match &stage {
        Stage::Done(program) => {
            let program = program.clone();
            buttons.child(btn(t::UPDATE_OPEN()).primary().focusable().build_for(k, enter, move |s: &mut Ui, tx| s.open(&program, tx)).key("open").autofocus())
        }
        Stage::Failed(_) => buttons
            .child(btn(t::UPDATE_OPEN()).focusable().build_for(k, enter, |s: &mut Ui, tx| s.open_old(tx)).key("open"))
            .child(btn(t::BIBLES_RETRY()).primary().focusable().build_for(k, enter, |s: &mut Ui, _| s.start(false)).key("again").autofocus()),
        stage => buttons.child(cancel(stage.can_cancel())),
    };
    col()
        .w_full()
        .h_full()
        .fill(k.c.layer_02)
        .padding(space::S5)
        .gap(space::S3)
        .child(row().w_full().gap(space::S3).child(text(words).font(type_::BODY_STRONG).color(k.c.text_base).truncate().grow(1.0).min_w(0.0)).child(text(size).font(type_::BODY).color(k.c.text_muted)))
        .child(progress(k, share, None))
        .child(spacer())
        .child(buttons)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_and_the_swap_never_both_win() {
        let shared = Shared(Arc::new(Mutex::new(Stage::Downloading { done: 5, total: 5 })));
        *shared.lock() = Stage::Cancelled;
        assert!(!shared.advance(Stage::Installing), "what was cancelled is not installed");
        let shared = Shared(Arc::new(Mutex::new(Stage::Waiting)));
        assert!(shared.advance(Stage::Installing));
        assert!(!shared.lock().can_cancel(), "a swap under way is finished");
    }
}

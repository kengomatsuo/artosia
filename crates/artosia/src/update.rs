//! Keeping Artosia up to date without a USB stick, the way OBS Studio does (its
//! `AutoUpdateThread.cpp`): a start reads only the newest release's signed list and offers it;
//! `updater.rs` installs it through `artosia-update`, which checks every file's signature.
//!
//! New versions come from the latest release on GitHub, and count only when signed by the
//! key built into `artosia-update`. The `ARTOSIA_UPDATE_FEED` variable, or one line in
//! `update-feed.txt` beside the program, points a copy at another folder of releases.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use artosia_update::{Applied, UpdateError};
use rune::Waker;

use crate::state::{Appearance, Arrived};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Left beside the program by a start that swapped new files in, for the start after it.
const MARKER: &str = "just-updated";

/// What the update window starts Artosia with, so the new copy waits for that window to close.
pub const AFTER_UPDATE: &str = "--after-update";

/// Seconds Remind me later lasts: four days, OBS Studio's own.
pub const REMIND_AFTER: f64 = 4.0 * 86_400.0;

/// A newer version that is out: its number, and what is new in it (Markdown).
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub version: String,
    pub notes: String,
}

/// Why the dialog is open, which decides its buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    /// By itself, or from the button in the top bar.
    AtStart,
    /// From Check for a new version, which always answers.
    Checked,
}

/// The offer the headless scenes draw.
pub fn sample() -> Offer {
    Offer { version: "0.1.36".to_string(), notes: include_str!("../../../docs/releases/0.1.36.md").to_string() }
}

/// The folder the program runs from. None in a development build or a headless run, which
/// must never rewrite themselves, and when packaged: the Store updates the program and its
/// folder is read-only. With no folder nothing below downloads, swaps or runs the setup.
pub fn install_dir() -> Option<PathBuf> {
    updatable_dir(cfg!(debug_assertions) || rune::is_headless(), crate::store::packaged(), std::env::current_exe().ok())
}

fn updatable_dir(development: bool, packaged: bool, exe: Option<PathBuf>) -> Option<PathBuf> {
    if development || packaged {
        return None;
    }
    let folder = exe?.parent()?.to_path_buf();
    // A Mac app keeps its programs in `Contents/MacOS`, and a release is every file of
    // `Contents`: the signature's own list and the bundled GStreamer are part of it.
    Some(match folder.parent() {
        Some(contents) if folder.ends_with("Contents/MacOS") => contents.to_path_buf(),
        _ => folder,
    })
}

/// Where the mark of a start that swapped new files in is left: beside the program, or, for a
/// Mac app, outside it, because a file added to a signed app breaks its seal.
fn marker() -> Option<PathBuf> {
    install_dir().map(|folder| artosia_update::own_files_dir(&folder).join(MARKER))
}

/// Where new versions are published.
pub fn feed() -> Option<String> {
    artosia_update::feed_address(install_dir().as_deref())
}

/// Before the window opens: finishes or undoes an interrupted update and counts a trial start.
/// The program to start in place of this one when that brought the old version back; `main` lets
/// go of its claim first.
pub fn apply_before_window() -> Option<PathBuf> {
    let program = match artosia_update::finish_on_start(&install_dir()?) {
        Ok(Applied::Updated { relaunch, .. }) | Ok(Applied::RolledBack { relaunch, .. }) => relaunch?,
        Ok(Applied::Nothing) | Err(_) => return None,
    };
    mark_updated();
    Some(program)
}

/// The files changed: the next start replaces what the old version left running.
pub fn mark_updated() {
    if let Some(marker) = marker() {
        let _ = std::fs::write(marker, VERSION);
    }
}

/// Update now: opens the window that installs the newest version. The caller then quits, and
/// that window waits for it to close.
pub fn start_updater(appearance: Appearance) -> bool {
    let Ok(program) = std::env::current_exe() else { return false };
    let mut command = std::process::Command::new(program);
    command.args([crate::updater::FLAG, "--language", crate::strings::language_code()]);
    match appearance {
        Appearance::Auto => {}
        Appearance::Light => _ = command.arg("--light"),
        Appearance::Dark => _ = command.arg("--dark"),
    }
    command.spawn().is_ok()
}

/// Set by `just_updated`, read once by `confirm`: this start is the first on a new version.
static FIRST_START_OF_NEW_VERSION: AtomicBool = AtomicBool::new(false);

/// Whether this start is the first one on new files. The projector left running by the old
/// version must then be replaced too.
pub fn just_updated() -> bool {
    let Some(marker) = marker() else { return false };
    let first = marker.is_file() && std::fs::remove_file(marker).is_ok();
    if first {
        FIRST_START_OF_NEW_VERSION.store(true, Ordering::SeqCst);
    }
    first
}

/// Tells the updater this version started well, so it is kept. The first time a new version
/// does, the setup that installed Artosia is asked to put the version in Windows' list of
/// installed apps.
pub fn confirm() {
    if let Some(folder) = install_dir() {
        let _ = artosia_update::confirm_started(&folder);
        let refreshing = if FIRST_START_OF_NEW_VERSION.swap(false, Ordering::SeqCst) { refresh_installed_apps(&folder) } else { None };
        // The shortcuts show this version's icon: Windows keeps drawing the one it first saw.
        crate::shortcut_icon::refresh(&folder, refreshing);
    }
}

/// Runs the kept setup copy's `--refresh`, one process that nothing here waits for. A copy
/// unzipped by hand has no kept setup, and then nothing happens.
fn refresh_installed_apps(folder: &std::path::Path) -> Option<std::process::Child> {
    let setup = folder.join(artosia_update::SETUP_FILE);
    if !setup.is_file() {
        return None;
    }
    let mut command = std::process::Command::new(setup);
    command.arg("--refresh").arg(VERSION).current_dir(folder);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    command.spawn().ok()
}

/// Looks for a newer version on a worker. `asked` is true when a person pressed the button, and
/// then every outcome is reported; a check at the start says only that there is one.
pub fn check(inbox: Arc<Mutex<Vec<Arrived>>>, waker: Option<Waker>, asked: bool) {
    if crate::store::packaged() {
        return;
    }
    std::thread::spawn(move || {
        let found = look();
        if asked || matches!(found, Ok(Some(_))) {
            let found = found.map_err(|error| crate::why::download(&error));
            if let Ok(mut inbox) = inbox.lock() {
                inbox.push(Arrived::Update { asked, found });
            }
            if let Some(wake) = waker {
                wake();
            }
        }
    });
}

/// The newest release, or None when this one is it. Nothing is downloaded but its signed list.
fn look() -> Result<Option<Offer>, UpdateError> {
    let (Some(folder), Some(feed)) = (install_dir(), feed()) else { return Err(UpdateError::NotSetUp) };
    let Some(release) = artosia_update::check(&feed, VERSION)? else { return Ok(None) };
    // A Mac app opened from its disk image, or from Downloads before it was moved, runs from
    // a place nothing can be written to. Such a copy cannot update itself, and says nothing.
    if cfg!(target_os = "macos") && std::fs::create_dir_all(artosia_update::staging_dir(&folder)).is_err() {
        return Err(UpdateError::NotSetUp);
    }
    Ok(Some(Offer { version: release.version, notes: release.notes }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packaged_program_has_nothing_to_update() {
        let exe = Some(PathBuf::from("apps/x/artosia.exe"));
        assert_eq!(updatable_dir(false, true, exe.clone()), None);
        assert_eq!(updatable_dir(true, false, exe.clone()), None);
        assert_eq!(updatable_dir(false, false, exe), Some(PathBuf::from("apps/x")));
    }

    #[test]
    fn a_mac_app_is_updated_as_its_whole_contents_folder() {
        let exe = Some(PathBuf::from("/Applications/Artosia.app/Contents/MacOS/artosia"));
        let contents = PathBuf::from("/Applications/Artosia.app/Contents");
        assert_eq!(updatable_dir(false, false, exe), Some(contents.clone()));
        // Its mark and its downloads wait beside the app, never inside it.
        assert_eq!(artosia_update::own_files_dir(&contents), PathBuf::from("/Applications/.Artosia-update"));
        assert_eq!(artosia_update::own_files_dir(&PathBuf::from("apps/x")), PathBuf::from("apps/x"));
        // A program that merely sits in a folder named MacOS is where it is.
        let loose = Some(PathBuf::from("tools/MacOS/artosia"));
        assert_eq!(updatable_dir(false, false, loose), Some(PathBuf::from("tools/MacOS")));
    }
}

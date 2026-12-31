//! Each slide of a deck as a PNG, drawn by the installed PowerPoint, else LibreOffice.
//!
//! PowerPoint runs through a PowerShell child that drives COM (`export.ps1`: an untitled copy, no
//! window, hidden slides left out). LibreOffice draws files of one slide each (`single.rs`), all in
//! one run of `soffice`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::error::Error;
use crate::pptx::Pptx;
use crate::single::Splitter;

/// The files `Pptx` reads: the same format under each of its names.
pub const DECK_FILES: &[&str] = &["pptx", "pptm", "ppsx", "ppsm", "potx", "potm"];
/// The files only the installed PowerPoint or LibreOffice opens.
pub const FOREIGN_FILES: &[&str] = &["ppt", "pps", "pot", "odp"];

/// Whether this crate reads the file itself, and not only as pictures.
pub fn is_readable(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| DECK_FILES.contains(&e.to_ascii_lowercase().as_str()))
}

/// Which program drew the slides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    PowerPoint,
    LibreOffice,
}

/// A slide that was drawn, and what its author wrote with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    /// Its place in the file from 1, hidden slides counted: the number PowerPoint knows it by.
    pub number: usize,
    pub picture: PathBuf,
    pub title: String,
    /// The words on it apart from its title, a paragraph a line; empty for a file this crate cannot read.
    pub text: String,
    pub notes: String,
}

/// The slides that were drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exported {
    pub tool: Tool,
    /// The visible slides, in order.
    pub slides: Vec<Drawn>,
}

/// A signal to stop an export that is running; clones share it.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn new() -> Cancel {
        Cancel::default()
    }

    /// Asks the export to stop: the program it started is ended, and the call returns `Error::Cancelled`.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// How long PowerPoint is given to close what it opened after a cancel, before the script is ended.
#[cfg(windows)]
const STOP_GRACE: Duration = Duration::from_secs(3);
/// How long a program may go without a new slide. An old computer takes most of this to start one.
const STALL: Duration = Duration::from_secs(120);
#[cfg(windows)]
const TIDY_LIMIT: Duration = Duration::from_secs(10);

/// What a route found.
#[cfg_attr(not(windows), allow(dead_code))]
enum Route {
    Done,
    /// The program is not on this PC.
    Missing,
}

/// Draws each visible slide of `deck` as a PNG `width` pixels wide into `out`, a folder of this
/// export alone. Tries PowerPoint first (Windows only), then LibreOffice. `Error::NoRenderer` when
/// neither is installed. `cancel` from another thread ends the export with `Error::Cancelled`; a
/// PowerPoint the person had open, or has opened since, is left running.
pub fn slides_as_pictures(deck: &Path, out: &Path, width: u32, cancel: &Cancel) -> Result<Exported, Error> {
    // A file that is no deck is said before any program starts.
    let read = if is_readable(deck) { Some(Pptx::open(deck)?) } else { None };
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    // PowerPoint resolves a relative path against its own folder, not this program's.
    let (deck, out) = (&std::path::absolute(deck)?, &std::path::absolute(out)?);
    let width = width.clamp(16, 8192);
    let _ = std::fs::remove_dir_all(out);
    std::fs::create_dir_all(out)?;

    let first_failure = match powerpoint(deck, out, width, cancel) {
        Ok(Route::Done) => return finish(Tool::PowerPoint, out, None),
        Ok(Route::Missing) => None,
        Err(Error::Cancelled) => return Err(Error::Cancelled),
        Err(e) => Some(e),
    };
    match libreoffice(deck, read, out, width, cancel) {
        Ok(Some(read)) => finish(Tool::LibreOffice, out, Some(&read)),
        Ok(None) => Err(first_failure.unwrap_or(Error::NoRenderer)),
        Err(e) => Err(e),
    }
}

/// The pictures in `out` with their numbers, in order.
fn pictures_in(out: &Path) -> Vec<(usize, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(out) else { return Vec::new() };
    let mut found: Vec<(usize, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let number = name.strip_prefix("slide-")?.strip_suffix(".png")?.parse().ok()?;
            Some((number, entry.path()))
        })
        .collect();
    found.sort();
    found
}

/// How many slides `out` holds so far, and how many there will be once the program has said.
pub fn progress(out: &Path) -> (usize, Option<usize>) {
    (pictures_in(out).len(), std::fs::read_to_string(out.join("total")).ok().and_then(|text| text.trim().parse().ok()))
}

/// Every slide must have a PNG, or the route did not really work. The words of a slide come from
/// the file when this crate read it, else from what PowerPoint wrote beside the picture.
fn finish(tool: Tool, out: &Path, read: Option<&Pptx>) -> Result<Exported, Error> {
    let drawn = pictures_in(out);
    let total = progress(out).1.unwrap_or(0);
    if drawn.is_empty() || drawn.len() != total {
        return Err(Error::Export(format!("{tool:?} drew {} of {total} slides", drawn.len())));
    }
    let slides = drawn
        .into_iter()
        .map(|(number, picture)| {
            let (title, text, notes) = match read.and_then(|deck| deck.slides.iter().find(|slide| slide.number == number)) {
                Some(slide) => (slide.title.clone().unwrap_or_default(), slide.paragraphs.iter().map(|paragraph| paragraph.text.as_str()).collect::<Vec<_>>().join("\n"), slide.notes.clone()),
                None => {
                    let words = std::fs::read_to_string(picture.with_extension("txt")).unwrap_or_default();
                    let (title, notes) = words.split_once('\n').unwrap_or_default();
                    (title.to_string(), String::new(), notes.to_string())
                }
            };
            Drawn { number, picture, title: title.trim().to_string(), text: text.trim().to_string(), notes: notes.trim().to_string() }
        })
        .collect();
    Ok(Exported { tool, slides })
}

struct Ran {
    status_ok: bool,
    #[cfg_attr(not(windows), allow(dead_code))]
    code: Option<i32>,
    stderr: String,
}

/// How a run ended.
enum Outcome {
    Ran(Ran),
    TimedOut,
    Cancelled,
}

/// Runs `cmd` until it ends, `cancel` ends it, or it has gone `stall` without moving `progress`;
/// then it is killed with its children. With `stop` (a file the program watches, and how long to
/// wait) a cancel first writes the file, so the program can close what it opened.
fn run_limited(mut cmd: Command, stall: Duration, progress: impl Fn() -> usize, cancel: &Cancel, stop: Option<(&Path, Duration)>) -> std::io::Result<Outcome> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn()?;
    let mut pipe = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(p) = pipe.as_mut() {
            let _ = p.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).trim().to_string()
    });
    let (mut moved, mut seen) = (Instant::now(), progress());
    let ended = loop {
        if let Some(status) = child.try_wait()? {
            break Ok(status);
        }
        if cancel.is_cancelled() {
            if let Some((file, grace)) = stop {
                let _ = std::fs::write(file, b"stop");
                let until = Instant::now() + grace;
                while Instant::now() < until && child.try_wait()?.is_none() {
                    std::thread::sleep(Duration::from_millis(40));
                }
            }
            break Err(Outcome::Cancelled);
        }
        let now = progress();
        if now != seen {
            (moved, seen) = (Instant::now(), now);
        } else if moved.elapsed() >= stall {
            break Err(Outcome::TimedOut);
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    if ended.is_err() {
        kill_tree(&mut child);
    }
    let stderr = reader.join().unwrap_or_default();
    Ok(match ended {
        Ok(status) => Outcome::Ran(Ran { status_ok: status.success(), code: status.code(), stderr }),
        Err(outcome) => outcome,
    })
}

fn kill_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        let mut kill = Command::new("taskkill");
        kill.args(["/PID", &child.id().to_string(), "/T", "/F"]);
        hide_console(&mut kill);
        let _ = kill.output();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Starts the program without a console window of its own.
#[cfg(windows)]
pub(crate) fn hide_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

/// A script in the PowerShell every Windows has.
#[cfg(windows)]
pub(crate) fn powershell(script: &str) -> Command {
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]);
    hide_console(&mut cmd);
    cmd
}

#[cfg(windows)]
fn powerpoint(deck: &Path, out: &Path, width: u32, cancel: &Cancel) -> Result<Route, Error> {
    // The folder is this export's alone, so its name marks the deck the export opened.
    let script = |text: &str| {
        let mut cmd = powershell(text);
        cmd.env("ARTOSIA_PPTX", deck).env("ARTOSIA_OUT", out).env("ARTOSIA_W", width.to_string());
        cmd
    };
    let stop = out.join("stop");
    let ran = match run_limited(script(include_str!("export.ps1")), STALL, || progress(out).0, cancel, Some((&stop, STOP_GRACE))) {
        Ok(ran) => ran,
        // No powershell.exe: no PowerPoint route.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Route::Missing),
        Err(e) => return Err(e.into()),
    };
    match ran {
        Outcome::Ran(r) if r.status_ok => return Ok(Route::Done),
        Outcome::Ran(r) if r.code == Some(3) => return Ok(Route::Missing),
        Outcome::Ran(r) => return Err(Error::Export(format!("PowerPoint failed: {}", r.stderr))),
        Outcome::TimedOut | Outcome::Cancelled => {}
    }
    let _ = run_limited(script(include_str!("tidy.ps1")), TIDY_LIMIT, || 0, &Cancel::new(), None);
    if cancel.is_cancelled() { Err(Error::Cancelled) } else { Err(Error::Export(format!("PowerPoint drew nothing for {} s", STALL.as_secs()))) }
}

#[cfg(not(windows))]
fn powerpoint(_deck: &Path, _out: &Path, _width: u32, _cancel: &Cancel) -> Result<Route, Error> {
    Ok(Route::Missing)
}

/// `soffice` on the PATH or where its installer puts it.
fn find_soffice() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            candidates.push(dir.join(if cfg!(windows) { "soffice.exe" } else { "soffice" }));
        }
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(base) = std::env::var_os(var) {
            candidates.push(Path::new(&base).join("LibreOffice").join("program").join("soffice.exe"));
        }
    }
    candidates.push(PathBuf::from("/Applications/LibreOffice.app/Contents/MacOS/soffice"));
    candidates.into_iter().find(|p| p.is_file())
}

/// A `file://` URL for LibreOffice's `-env:UserInstallation`.
fn file_url(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let mut url = String::from(if path.starts_with('/') { "file://" } else { "file:///" });
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/:-._~".contains(&byte) {
            url.push(char::from(byte));
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

/// Draws the deck with LibreOffice and gives back what was read of it; None when it is not
/// installed. It runs in a profile of its own, so one the person has open is not disturbed.
fn libreoffice(deck: &Path, read: Option<Pptx>, out: &Path, width: u32, cancel: &Cancel) -> Result<Option<Pptx>, Error> {
    let Some(soffice) = find_soffice() else { return Ok(None) };
    let work = out.join("work");
    std::fs::create_dir_all(&work)?;
    let convert = |to: &str, folder: &Path, files: &[PathBuf]| -> Result<(), Error> {
        let mut cmd = Command::new(&soffice);
        cmd.arg(format!("-env:UserInstallation={}", file_url(&work.join("profile")))).args(["--headless", "--convert-to", to, "--outdir"]).arg(folder).args(files).current_dir(&work);
        #[cfg(windows)]
        hide_console(&mut cmd);
        match run_limited(cmd, STALL, || progress(out).0, cancel, None)? {
            Outcome::Cancelled => Err(Error::Cancelled),
            Outcome::TimedOut => Err(Error::Export(format!("LibreOffice drew nothing for {} s", STALL.as_secs()))),
            Outcome::Ran(r) if !r.status_ok => Err(Error::Export(format!("LibreOffice failed: {}", r.stderr))),
            Outcome::Ran(_) => Ok(()),
        }
    };
    let (source, read) = match read {
        Some(read) => (deck.to_path_buf(), read),
        None => {
            convert("pptx", &work, &[deck.to_path_buf()])?;
            let source = work.join(format!("{}.pptx", deck.file_stem().unwrap_or_default().to_string_lossy()));
            let read = Pptx::open(&source)?;
            (source, read)
        }
    };
    let splitter = Splitter::open(&source)?;
    let mut singles = Vec::new();
    for number in read.slides.iter().filter(|slide| !slide.hidden).map(|slide| slide.number) {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let single = PathBuf::from(format!("slide-{number:03}.pptx"));
        splitter.write(&source, number, &work.join(&single))?;
        singles.push(single);
    }
    std::fs::write(out.join("total"), singles.len().to_string())?;
    if singles.is_empty() {
        return Ok(Some(read));
    }
    let (cx, cy) = read.size;
    let height = ((f64::from(width) * cy as f64 / cx as f64).round() as u32).max(1);
    let options = format!(r#"png:impress_png_Export:{{"PixelWidth":{{"type":"long","value":"{width}"}},"PixelHeight":{{"type":"long","value":"{height}"}}}}"#);
    let drawn = convert(&options, out, &singles);
    let _ = std::fs::remove_dir_all(&work);
    drawn.map(|()| Some(read))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_files::pptx_bytes;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("artosia-export-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn deck_in(dir: &Path) -> PathBuf {
        let deck = dir.join("deck.pptx");
        std::fs::write(&deck, pptx_bytes()).unwrap();
        deck
    }

    #[test]
    fn file_urls() {
        assert_eq!(file_url(Path::new("C:\\Temp\\a b")), "file:///C:/Temp/a%20b");
        assert_eq!(file_url(Path::new("/tmp/a#b")), "file:///tmp/a%23b");
    }

    fn sleeper() -> Command {
        if cfg!(windows) {
            let mut cmd = Command::new("powershell.exe");
            cmd.args(["-NoProfile", "-Command", "Start-Sleep 20"]);
            return cmd;
        }
        let mut cmd = Command::new("sleep");
        cmd.arg("20");
        cmd
    }

    #[test]
    fn a_run_that_stands_still_is_killed_and_one_that_moves_is_not() {
        let start = Instant::now();
        assert!(matches!(run_limited(sleeper(), Duration::from_millis(400), || 0, &Cancel::new(), None).unwrap(), Outcome::TimedOut));
        assert!(start.elapsed() < Duration::from_secs(10));
        // One that draws a slide now and then outlives the limit until it stops drawing.
        let start = Instant::now();
        let slides = || (start.elapsed().as_millis() / 200).min(5) as usize;
        assert!(matches!(run_limited(sleeper(), Duration::from_millis(400), slides, &Cancel::new(), None).unwrap(), Outcome::TimedOut));
        assert!(start.elapsed() >= Duration::from_millis(1300), "{:?}", start.elapsed());
    }

    #[test]
    fn a_cancel_writes_the_stop_file_and_ends_a_program_that_ignores_it_after_the_grace() {
        let dir = folder("stop");
        let stop = dir.join("stop");
        let cancel = Cancel::new();
        cancel.cancel();
        let start = Instant::now();
        let ran = run_limited(sleeper(), Duration::from_secs(60), || 0, &cancel, Some((&stop, Duration::from_millis(300)))).unwrap();
        assert!(matches!(ran, Outcome::Cancelled));
        assert!(stop.is_file(), "the program is told to stop first");
        assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_cancel_before_the_start_draws_nothing() {
        let dir = folder("cancel");
        let cancel = Cancel::new();
        cancel.cancel();
        assert!(matches!(slides_as_pictures(&deck_in(&dir), &dir.join("out"), 640, &cancel), Err(Error::Cancelled)));
        assert!(!dir.join("out").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_not_a_deck_is_an_error_before_any_program_starts() {
        let dir = folder("bad");
        let bad = dir.join("bad.pptx");
        std::fs::write(&bad, b"not a zip").unwrap();
        assert!(matches!(slides_as_pictures(&bad, &dir.join("out"), 800, &Cancel::new()), Err(Error::Zip(_))));
        std::fs::write(&bad, [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0]).unwrap();
        assert!(matches!(slides_as_pictures(&bad, &dir.join("out"), 800, &Cancel::new()), Err(Error::Locked)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_slide_missing_its_picture_is_a_failure_and_its_words_come_with_it() {
        let dir = folder("finish");
        std::fs::write(dir.join("total"), "2").unwrap();
        std::fs::write(dir.join("slide-010.png"), "x").unwrap();
        std::fs::write(dir.join("slide-010.txt"), "Tenth\nSay this\nand that").unwrap();
        assert!(matches!(finish(Tool::PowerPoint, &dir, None), Err(Error::Export(_))));
        std::fs::write(dir.join("slide-002.png"), "x").unwrap();
        let done = finish(Tool::PowerPoint, &dir, None).unwrap();
        let slides: Vec<(usize, &str, &str)> = done.slides.iter().map(|slide| (slide.number, slide.title.as_str(), slide.notes.as_str())).collect();
        assert_eq!(slides, [(2, "", ""), (10, "Tenth", "Say this\nand that")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Draws a made-up deck with the program this computer has and leaves the PNGs to look at.
    #[test]
    #[ignore = "starts PowerPoint or LibreOffice"]
    fn the_deck_named_by_artosia_deck_is_drawn_slide_by_slide() {
        let deck = std::env::var_os("ARTOSIA_DECK").expect("ARTOSIA_DECK names the deck");
        let dir = folder("real");
        let done = slides_as_pictures(Path::new(&deck), &dir.join("out"), 960, &Cancel::new()).unwrap();
        let bytes: std::collections::HashSet<Vec<u8>> = done.slides.iter().map(|slide| std::fs::read(&slide.picture).unwrap()).collect();
        println!("{:?} into {}", done.tool, dir.display());
        assert_eq!(bytes.len(), done.slides.len(), "every slide is a picture of its own");
    }
}

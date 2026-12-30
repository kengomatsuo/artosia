//! Streaming and recording: the operator starts `artosia-stream` beside itself, which sends
//! the projector's picture and the room's sound to a streaming service or a file. It is its
//! own program for the reason the projector is: a crash here must not end the stream. An
//! operator that comes back after one finds the stream by the status file it keeps.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::Waker;
use serde::Deserialize;

use crate::strings as t;

/// What the helper last said about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamStatus {
    /// "starting", "live", "reconnecting" or "stopped", of the service it sends to.
    pub state: String,
    /// The recording's own state, when one is kept.
    pub recording: Option<String>,
    pub seconds_live: u64,
    pub frames_dropped: u64,
    /// What is wrong now, as kinds (`why.rs` `stream_problem`). The helper takes one off the
    /// list when it is over.
    pub troubles: Vec<String>,
    /// The helper has ended.
    pub ended: bool,
}

/// One line of the helper's output. Fields it does not send stay at their defaults.
#[derive(Deserialize)]
struct Line {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    recording: Option<String>,
    #[serde(default)]
    seconds_live: u64,
    #[serde(default)]
    frames_dropped: u64,
    #[serde(default)]
    troubles: Vec<String>,
    /// Of a problem line.
    #[serde(default, rename = "kind")]
    trouble: String,
}

impl StreamStatus {
    fn take(&mut self, line: &str) {
        let Ok(line) = serde_json::from_str::<Line>(line) else { return };
        match line.kind.as_str() {
            "status" => {
                self.state = line.state;
                self.recording = line.recording;
                self.seconds_live = line.seconds_live;
                self.frames_dropped = line.frames_dropped;
                self.troubles = line.troubles;
            }
            // Before the first status line, and at the end, there is only this.
            "problem" if !line.trouble.is_empty() && !self.troubles.contains(&line.trouble) => self.troubles.push(line.trouble),
            _ => {}
        }
    }

    /// The first thing that is wrong, in the window's language.
    pub fn problem(&self) -> Option<String> {
        self.troubles.first().map(|kind| crate::why::stream_problem(kind))
    }
}

pub struct Stream {
    /// None for a helper that an operator before this one started.
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    status: Arc<Mutex<StreamStatus>>,
    /// Stop was pressed.
    pub stopping: bool,
    /// What the window was last drawn from (`changed`).
    drawn: StreamStatus,
}

pub struct StreamOptions {
    /// The service's address with the key at its end; empty when only recording.
    pub address: String,
    pub record: Option<PathBuf>,
    pub quality: Quality,
    /// The projector's height and refreshes a second: more than it shows cannot be sent.
    pub screen: (u32, u32),
}

/// How large and how fast the stream is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, Deserialize)]
pub enum Quality {
    /// The projector's own, as far as this computer encodes it in time; the bitrate follows the
    /// connection either way.
    #[default]
    Auto,
    Hd60,
    Hd30,
    Small,
}

impl Quality {
    pub const ALL: [Quality; 4] = [Quality::Auto, Quality::Hd60, Quality::Hd30, Quality::Small];

    fn arguments(self, (height, rate): (u32, u32)) -> Vec<String> {
        // The bitrates are YouTube's for H.264, as in `artosia-stream`'s `RUNGS`.
        let (width, height, fps, kbps) = match self {
            Quality::Auto => {
                let height = if height >= 1080 { 1080 } else { 720 };
                return ["--auto", "--width", &(height * 16 / 9).to_string(), "--height", &height.to_string(), "--fps", &(if rate >= 50 { 60 } else { 30 }).to_string()].map(str::to_string).to_vec();
            }
            Quality::Hd60 => (1920, 1080, 60, 12_000),
            Quality::Hd30 => (1920, 1080, 30, 10_000),
            Quality::Small => (1280, 720, 30, 4000),
        };
        [("--width", width), ("--height", height), ("--fps", fps), ("--video-kbps", kbps)].into_iter().flat_map(|(flag, value)| [flag.to_string(), value.to_string()]).collect()
    }
}

fn program() -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let name = if cfg!(windows) { "artosia-stream.exe" } else { "artosia-stream" };
    Some(folder.join(name)).filter(|path| path.is_file())
}

/// Whether this copy of Artosia came with the streaming program.
pub fn available() -> bool {
    // The streaming program is built on GStreamer and does not start without it. On Windows
    // that is GStreamer's folder. Elsewhere the program is asked once (`--probe`), as the
    // projector program is, and the answer kept: the Stream dialog asks on every frame.
    if cfg!(windows) {
        return program().is_some() && crate::link::gstreamer_bin().is_some();
    }
    static CAN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CAN.get_or_init(|| program().is_some_and(|program| crate::link::can_start(&program)))
}

/// A file in the church's own folder, so two libraries on one computer never share a stream.
fn beside_the_library(name: &str) -> PathBuf {
    crate::data::folder().unwrap_or_else(std::env::temp_dir).join(name)
}

/// The helper writes its newest status line here once a second.
fn status_file() -> PathBuf {
    beside_the_library("stream-status.json")
}

/// Creating this file stops the helper, whoever started it.
fn stop_file() -> PathBuf {
    beside_the_library("stream.stop")
}

/// A status file older than this was left by a helper that is no longer there.
const STALE: Duration = Duration::from_secs(10);

fn fresh(file: &Path) -> Option<String> {
    let written = std::fs::metadata(file).ok()?.modified().ok()?;
    // A time in the future is a clock that was set back, and the file is new.
    if written.elapsed().is_ok_and(|age| age > STALE) {
        return None;
    }
    std::fs::read_to_string(file).ok()
}

/// The arguments of the helper. The address is not among them: every program on the computer
/// can read a command line, and the address ends in the stream key.
fn arguments(options: &StreamOptions) -> Vec<std::ffi::OsString> {
    let mut all: Vec<std::ffi::OsString> = ["--window", "Artosia projector", "--stop-file"].map(Into::into).to_vec();
    all.push(stop_file().into());
    all.push("--status-file".into());
    all.push(status_file().into());
    all.extend(options.quality.arguments(options.screen).into_iter().map(Into::into));
    if !options.address.is_empty() {
        all.push("--address-on-stdin".into());
    }
    if let Some(file) = &options.record {
        all.push("--record".into());
        all.push(file.into());
    }
    all
}

/// The helper is gone: the window hears it like any other line.
fn ended(status: &Mutex<StreamStatus>, waker: Option<&Waker>) {
    if let Ok(mut status) = status.lock() {
        status.ended = true;
        status.state = "stopped".to_string();
    }
    if let Some(wake) = waker {
        wake();
    }
}

fn heard(status: &Mutex<StreamStatus>, line: &str, waker: Option<&Waker>) {
    if let Ok(mut status) = status.lock() {
        status.take(line);
    }
    if let Some(wake) = waker {
        wake();
    }
}

impl Stream {
    /// The stream an operator before this one left running, or none.
    pub fn adopt(waker: Option<Waker>) -> Option<Stream> {
        let file = status_file();
        let first = fresh(&file)?;
        let status = Arc::new(Mutex::new(StreamStatus::default()));
        heard(&status, &first, None);
        let told = status.clone();
        std::thread::spawn(move || {
            // One look may meet the file while a new one is put in its place.
            let mut missed = 0;
            while missed < 3 {
                match fresh(&file) {
                    Some(line) => {
                        missed = 0;
                        heard(&told, &line, waker.as_ref());
                    }
                    None => missed += 1,
                }
                std::thread::sleep(Duration::from_secs(1));
            }
            ended(&told, waker.as_ref());
        });
        Some(Stream { child: None, stdin: None, status, stopping: false, drawn: StreamStatus::default() })
    }

    pub fn start(options: StreamOptions, waker: Option<Waker>) -> Result<Stream, String> {
        // One that still runs is taken up: two on one key fight over it.
        if let Some(running) = Self::adopt(waker.clone()) {
            return Ok(running);
        }
        let program = program().ok_or_else(|| t::STREAM_MISSING().to_string())?;
        let _ = std::fs::remove_file(stop_file());
        let mut command = Command::new(program);
        command.args(arguments(&options));
        crate::link::with_gstreamer(&mut command);
        // The helper's error stream can carry an address at debug levels, so it is not kept.
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        // A console program started by one without a console gets a black window of its own.
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        let mut child = command.spawn().map_err(|error| t::stream_failed(&error.to_string()))?;
        let mut stdin = child.stdin.take();
        if let Some(stdin) = stdin.as_mut().filter(|_| !options.address.is_empty()) {
            let _ = writeln!(stdin, "{}", options.address).and_then(|()| stdin.flush());
        }
        let status = Arc::new(Mutex::new(StreamStatus { state: "starting".to_string(), ..StreamStatus::default() }));
        if let Some(out) = child.stdout.take() {
            let status = status.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    heard(&status, &line, waker.as_ref());
                }
                ended(&status, waker.as_ref());
            });
        }
        Ok(Stream { child: Some(child), stdin, status, stopping: false, drawn: StreamStatus::default() })
    }

    pub fn status(&self) -> StreamStatus {
        self.status.lock().map(|status| status.clone()).unwrap_or_default()
    }

    /// How the stream stands, in a few words.
    pub fn words(&self) -> String {
        let status = self.status();
        match status.state.as_str() {
            _ if self.stopping => t::STREAM_STOPPING().to_string(),
            "live" => t::stream_live(status.seconds_live, status.frames_dropped),
            "reconnecting" => t::STREAM_RECONNECTING().to_string(),
            // The service will never take it, and the file goes on.
            "stopped" if status.recording.as_deref() == Some("live") => t::STREAM_ONLY_RECORDING().to_string(),
            "stopped" => t::STREAM_STOPPING().to_string(),
            _ => t::STREAM_STARTING().to_string(),
        }
    }

    /// Whether the helper has said anything since this was last asked, so the window draws it,
    /// and what has gone wrong since then, to be said wherever the person is looking.
    pub fn changed(&mut self) -> (bool, Option<String>) {
        let status = self.status();
        let new = status.troubles.iter().find(|kind| !self.drawn.troubles.contains(kind)).map(|kind| crate::why::stream_problem(kind));
        let changed = status != self.drawn;
        self.drawn = status;
        (changed, new.filter(|_| !self.stopping))
    }

    /// Asks the helper to finish cleanly, so a recording is left playable.
    pub fn stop(&mut self) {
        self.stopping = true;
        if let Some(stdin) = self.stdin.as_mut() {
            let _ = stdin.write_all(b"quit\n");
            let _ = stdin.flush();
        }
        // The file is the second way in, for a helper that stopped reading or that an operator
        // before this one started.
        let _ = std::fs::write(stop_file(), b"stop");
    }

    /// Whether the helper process has gone.
    pub fn finished(&mut self) -> bool {
        let Some(child) = self.child.as_mut() else { return self.status().ended };
        let gone = matches!(child.try_wait(), Ok(Some(_)));
        if gone {
            // One that crashed leaves it, and the next start would take it for a running stream.
            let _ = std::fs::remove_file(status_file());
        }
        gone
    }

    /// What to say once the helper has gone: nothing when it was asked to stop.
    pub fn last_words(&self) -> Option<String> {
        let status = self.status();
        // A file that did not close well is said after Stop as well.
        if self.stopping {
            return status.troubles.iter().find(|kind| kind.starts_with("recording-")).map(|kind| crate::why::stream_problem(kind));
        }
        Some(status.problem().unwrap_or_else(|| t::STREAM_DIED().to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stream_key_is_on_no_command_line() {
        let options = StreamOptions { address: "rtmp://h/live2/KEY12345".into(), record: Some("a.mp4".into()), quality: Quality::Small, screen: (1080, 60) };
        let all: Vec<String> = arguments(&options).iter().map(|one| one.to_string_lossy().into_owned()).collect();
        assert!(all.iter().any(|one| one == "--address-on-stdin"));
        assert!(!all.iter().any(|one| one.contains("KEY12345")), "{all:?}");
        let only_file = StreamOptions { address: String::new(), ..options };
        assert!(!arguments(&only_file).iter().any(|one| one == "--address-on-stdin"));
    }

    #[test]
    fn a_dead_stream_beside_a_good_recording_is_not_told_as_live() {
        let mut status = StreamStatus::default();
        status.take(r#"{"type":"problem","kind":"no-sound","message":"No audio input was found."}"#);
        assert_eq!(status.troubles, ["no-sound"]);
        status.take(r#"{"type":"status","state":"reconnecting","recording":"live","seconds_live":7,"troubles":["stream-lost","no-sound"]}"#);
        assert_eq!((status.state.as_str(), status.recording.as_deref()), ("reconnecting", Some("live")));
        assert_eq!(status.problem(), Some(crate::why::stream_problem("stream-lost")));
        // The next line a second later still says what is wrong; it goes when the helper takes it off.
        status.take(r#"{"type":"status","state":"live","recording":"live","troubles":["no-sound"]}"#);
        assert_eq!(status.problem(), Some(crate::why::stream_problem("no-sound")));
    }

    #[test]
    fn a_status_file_nobody_writes_any_more_is_no_stream() {
        let file = std::env::temp_dir().join(format!("artosia-fresh-{}.json", std::process::id()));
        std::fs::write(&file, "{}").unwrap();
        assert!(fresh(&file).is_some());
        let old = std::time::SystemTime::now() - STALE * 2;
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
        assert!(fresh(&file).is_none());
        let _ = std::fs::remove_file(&file);
        assert!(fresh(&file).is_none());
    }
}

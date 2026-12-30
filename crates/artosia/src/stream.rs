//! Streaming and recording: the operator starts `artosia-stream` beside itself, which sends
//! the projector's picture and the room's sound to a streaming service or a file. It is its
//! own program for the reason the projector is: a crash here must not end the stream.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};

use rune::Waker;
use serde::Deserialize;

use crate::strings as t;

/// What the helper last said about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamStatus {
    /// "starting", "live", "reconnecting" or "stopped".
    pub state: String,
    pub seconds_live: u64,
    pub frames_dropped: u64,
    /// The last thing that went wrong, in the helper's own words for a volunteer.
    pub problem: Option<String>,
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
    seconds_live: u64,
    #[serde(default)]
    frames_dropped: u64,
    #[serde(default)]
    message: String,
}

pub struct Stream {
    child: Child,
    stdin: Option<ChildStdin>,
    status: Arc<Mutex<StreamStatus>>,
    /// Creating this file stops a helper whose operator died and came back.
    stop_file: PathBuf,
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

impl Stream {
    pub fn start(options: StreamOptions, waker: Option<Waker>) -> Result<Stream, String> {
        let program = program().ok_or_else(|| t::STREAM_MISSING().to_string())?;
        let stop_file = std::env::temp_dir().join(format!("artosia-stream-{}.stop", std::process::id()));
        let _ = std::fs::remove_file(&stop_file);
        let mut command = Command::new(program);
        command.arg("--window").arg("Artosia projector").arg("--stop-file").arg(&stop_file);
        command.args(options.quality.arguments(options.screen));
        if !options.address.is_empty() {
            let flag = if options.address.starts_with("srt://") { "--srt" } else { "--rtmp" };
            command.arg(flag).arg(&options.address);
        }
        if let Some(file) = &options.record {
            command.arg("--record").arg(file);
        }
        crate::link::with_gstreamer(&mut command);
        // The helper's error stream can carry an address at debug levels, so it is not kept.
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        // A console program started by one without a console gets a black window of its own.
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        let mut child = command.spawn().map_err(|error| t::stream_failed(&error.to_string()))?;
        let status = Arc::new(Mutex::new(StreamStatus { state: "starting".to_string(), ..StreamStatus::default() }));
        if let Some(out) = child.stdout.take() {
            let status = status.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    let Ok(line) = serde_json::from_str::<Line>(&line) else { continue };
                    if let Ok(mut status) = status.lock() {
                        match line.kind.as_str() {
                            "status" => {
                                status.state = line.state;
                                status.seconds_live = line.seconds_live;
                                status.frames_dropped = line.frames_dropped;
                                if status.state == "live" {
                                    status.problem = None;
                                }
                            }
                            "problem" => status.problem = Some(line.message),
                            _ => {}
                        }
                    }
                    if let Some(wake) = &waker {
                        wake();
                    }
                }
                if let Ok(mut status) = status.lock() {
                    status.ended = true;
                    status.state = "stopped".to_string();
                }
                if let Some(wake) = &waker {
                    wake();
                }
            });
        }
        let stdin = child.stdin.take();
        Ok(Stream { child, stdin, status, stop_file, drawn: StreamStatus::default() })
    }

    pub fn status(&self) -> StreamStatus {
        self.status.lock().map(|status| status.clone()).unwrap_or_default()
    }

    /// Whether the helper has said anything since this was last asked, so the window draws it.
    pub fn changed(&mut self) -> bool {
        let status = self.status();
        let changed = status != self.drawn;
        self.drawn = status;
        changed
    }

    /// Asks the helper to finish cleanly, so a recording is left playable.
    pub fn stop(&mut self) {
        if let Some(stdin) = self.stdin.as_mut() {
            let _ = stdin.write_all(b"quit\n");
            let _ = stdin.flush();
        }
        // The file is the second way in, for a helper that stopped reading.
        let _ = std::fs::write(&self.stop_file, b"stop");
    }

    /// Whether the helper process has gone.
    pub fn finished(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)))
    }
}

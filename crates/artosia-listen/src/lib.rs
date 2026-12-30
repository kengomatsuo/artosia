//! Listening to the room: naming the verse or the song from what is said and sung.
//!
//! This crate delivers the ears: it captures an audio input, reports a level, and (when a speech
//! model is installed) turns phrases into text. Matching that text to songs and verses is the
//! operator app's job. See `README.md` for the research and the numbers behind the choices.

mod audio;
mod capture;
mod recogniser;
mod segment;
mod tempo;
mod text;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

pub use audio::{LevelMeter, RECOGNISER_RATE, Resampler, level_from_rms, mix_to_mono, read_wav, rms, write_wav};
pub use segment::{Phrase, Segmenter, SegmenterConfig, audio_ctx_for, coalesce};
pub use tempo::{MAX_BPM, MIN_BPM, Tempo, TempoTracker};
#[doc(hidden)]
pub use tempo::Frame as TempoFrame;
pub use text::clean_text;

/// An audio input the system offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Stable text to pass back to [`Listener::start`].
    pub id: String,
    /// What to show a person.
    pub name: String,
}

/// Microphones and line inputs (a 3.5 mm jack appears as one on most PCs).
pub fn devices() -> Vec<Device> {
    capture::input_devices()
}

pub use capture::{SYSTEM_AUDIO, system_audio_available};

/// What opening a source delivered over a short time; see [`probe`].
#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    pub sample_rate: u32,
    pub channels: u16,
    pub sample_format: String,
    pub loopback: bool,
    /// Mono frames that arrived.
    pub frames: usize,
    pub peak: f32,
    pub rms: f32,
}

/// Opens a source through the code the listener uses (`None` is the default input,
/// [`SYSTEM_AUDIO`] the computer's own sound), reads it for `duration`, and reports what arrived.
/// Keeps no audio. `on_block` sees each mono block, for tools that feed a detector.
pub fn probe(device: Option<&str>, duration: Duration, mut on_block: impl FnMut(&[f32], u32)) -> Result<Probe, ListenError> {
    let (tx, rx) = mpsc::sync_channel(QUEUE_BLOCKS);
    let running = capture::open(device, tx)?;
    let began = std::time::Instant::now();
    let (mut frames, mut peak, mut sum_squares) = (0usize, 0.0f32, 0.0f64);
    while began.elapsed() < duration {
        if let Ok(capture::Capture::Audio(block)) = rx.recv_timeout(Duration::from_millis(50)) {
            frames += block.len();
            for &s in &block {
                peak = peak.max(s.abs());
                sum_squares += f64::from(s) * f64::from(s);
            }
            on_block(&block, running.sample_rate);
        }
    }
    Ok(Probe {
        sample_rate: running.sample_rate,
        channels: running.channels,
        sample_format: running.sample_format.to_string(),
        loopback: running.loopback,
        frames,
        peak,
        rms: if frames == 0 { 0.0 } else { (sum_squares / frames as f64).sqrt() as f32 },
    })
}

/// What the listener reports.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// Loudness 0..1 on a decibel scale, four times a second.
    Level(f32),
    /// The beat, twice a second: `None` while the room has no steady pulse.
    Tempo(Option<Tempo>),
    /// A progress read of a phrase still being said or sung. It may change or vanish.
    Partial(String),
    /// A phrase that ended. Search with this one.
    Final(String),
    /// Something a person should be told: no model installed, a device unplugged.
    Problem(Problem),
    /// The input that had stopped (`Problem::Input`) is heard again.
    Back,
    /// A phrase that ended was written as `phrase-<n>.wav` (five digits) in the folder given to
    /// [`Listener::start_keeping`]; `seconds` is its length.
    Kept { n: u32, seconds: f32 },
    /// What the recogniser made of kept phrase `n`: its words, or none when it read nothing.
    /// It comes just before the `Final` of the same phrase.
    Read { n: u32, text: Option<String> },
    /// A phrase that ended held `sound` seconds and took `took` seconds to read. A PC whose
    /// readings take a small share of the sound can run a larger model.
    Speed { sound: f32, took: f32 },
    /// Three phrases that ended are waiting to be read: this PC cannot keep up with the model.
    /// Said once. From then on only the two newest waiting phrases are read.
    Behind,
}

/// What went wrong while listening. The window words each kind in its own language; `Display`
/// is for logs and examples, and its text never reaches a volunteer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// No model file: the level and the tempo work, words do not.
    NoModel,
    /// This build has no recogniser.
    NoRecogniser,
    /// The model file would not load.
    Model(String),
    /// The input stopped while it ran; it is opened again as soon as it is there.
    Input(String),
    /// One phrase could not be read.
    Reading(String),
    /// A phrase could not be written to the folder; keeping stops.
    Keep(String),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoModel => f.write_str("no speech model installed; the level and the tempo work, words need the model"),
            Self::NoRecogniser => f.write_str("this build has no speech recogniser"),
            Self::Model(why) => write!(f, "the speech model would not load: {why}"),
            Self::Input(why) => write!(f, "the audio input reported: {why}"),
            Self::Reading(why) => write!(f, "a phrase could not be read: {why}"),
            Self::Keep(why) => write!(f, "a phrase could not be kept: {why}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListenError {
    /// The chosen device is missing or there is no default input.
    NoDevice(String),
    /// The device refused to open.
    Stream(String),
    /// The worker thread could not start.
    Thread(String),
}

impl fmt::Display for ListenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDevice(m) | Self::Stream(m) | Self::Thread(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for ListenError {}

/// Capture is running while this exists. Dropping it stops listening, frees the model and waits
/// for the worker threads (up to the length of one recognition in progress).
pub struct Listener {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

type Emit = Arc<dyn Fn(Heard) + Send + Sync>;

const LEVELS_PER_SECOND: u32 = 4;
/// Blocks of audio the capture callback may queue before it drops some (about 5 s at 10 ms blocks).
const QUEUE_BLOCKS: usize = 512;
/// Between two tries to open an input that stopped, such as a microphone whose cable came out.
const TRY_AGAIN: Duration = Duration::from_secs(2);

impl Listener {
    /// Opens `device` (`None` is the default input) and starts reporting.
    ///
    /// Levels work whatever `model` is. If the model file is missing or the build has no
    /// recogniser, one `Heard::Problem` says so and listening continues for levels only.
    /// `language` is `"id"`, `"en"`, or `"auto"`.
    pub fn start(
        device: Option<&str>,
        model: &Path,
        language: &str,
        on_heard: impl Fn(Heard) + Send + 'static,
    ) -> Result<Listener, ListenError> {
        Self::start_keeping(device, model, language, None, on_heard)
    }

    /// [`Listener::start`], and with `keep` every phrase that ends is also written to that
    /// folder as a 16 kHz wave file, whether or not there is a recogniser to read it:
    /// `Heard::Kept` says which, and `Heard::Read` what was read in it. The folder must exist.
    /// Nothing is kept without it.
    pub fn start_keeping(
        device: Option<&str>,
        model: &Path,
        language: &str,
        keep: Option<&Path>,
        on_heard: impl Fn(Heard) + Send + 'static,
    ) -> Result<Listener, ListenError> {
        let on_heard = Mutex::new(on_heard);
        let emit: Emit = Arc::new(move |h| {
            if let Ok(f) = on_heard.lock() {
                f(h);
            }
        });
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), ListenError>>(1);
        let job = Job {
            device: device.map(str::to_string),
            model: model.to_path_buf(),
            language: language.to_string(),
            keep: keep.map(Path::to_path_buf),
            emit,
            stop: stop.clone(),
        };
        let worker = std::thread::Builder::new()
            .name("artosia-listen".into())
            .spawn(move || job.run(ready_tx))
            .map_err(|e| ListenError::Thread(e.to_string()))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Listener { stop, worker: Some(worker) }),
            Ok(Err(e)) => {
                let _ = worker.join();
                Err(e)
            }
            Err(_) => {
                let _ = worker.join();
                Err(ListenError::Thread("the listening thread stopped before it began".into()))
            }
        }
    }
}

/// Reads one phrase and says what to report, if anything. The live listener and
/// [`hear_samples`] both go through here, so a test hears what the microphone path hears.
/// Ended phrases waiting to be read at which the listener says it is behind.
const WAITING_MOST: u32 = 3;
/// Of the ended phrases waiting, how many are still read: one read a minute late names
/// nothing a person can use.
const WAITING_READ: usize = 2;

/// The jobs with only the `keep` newest ended phrases left in, and how many were dropped.
fn newest(jobs: Vec<Phrase>, keep: usize) -> (Vec<Phrase>, u32) {
    let ended = jobs.iter().filter(|job| job.is_final).count();
    let mut drop = ended.saturating_sub(keep);
    let dropped = drop as u32;
    let kept = jobs
        .into_iter()
        .filter(|job| {
            let go = job.is_final && drop > 0;
            drop -= usize::from(go);
            !go
        })
        .collect();
    (kept, dropped)
}

fn read_phrase(recogniser: &mut dyn recogniser::Recogniser, phrase: &Phrase, last_partial: &mut String) -> Option<Heard> {
    let raw = match recogniser.transcribe(&phrase.samples, phrase.is_final) {
        Ok(raw) => raw,
        Err(message) => return Some(Heard::Problem(Problem::Reading(message))),
    };
    let cleaned = clean_text(&raw);
    if phrase.is_final {
        last_partial.clear();
        cleaned.map(Heard::Final)
    } else {
        let text = cleaned?;
        if text == *last_partial {
            return None;
        }
        last_partial.clone_from(&text);
        Some(Heard::Partial(text))
    }
}

/// Runs recorded audio through the same resampling, phrase cutting and recognising as the
/// microphone, in place of a microphone, and reports every phrase that ended as `Heard::Final`
/// (progress reads are skipped: nobody is watching them). Blocks until done, so call it from a
/// test or a tool, never from a window's thread. `samples` are mono at `sample_rate`.
pub fn hear_samples(
    samples: &[f32],
    sample_rate: u32,
    model: &Path,
    language: &str,
    mut on_heard: impl FnMut(Heard),
) -> Result<(), String> {
    let mut recogniser = recogniser::load(model, language)?;
    let mut resampler = Resampler::new(sample_rate, RECOGNISER_RATE);
    let mut segmenter = Segmenter::new(SegmenterConfig::default());
    let mut last_partial = String::new();
    let mut resampled = Vec::new();
    let mut phrases = Vec::new();
    // Blocks of 10 ms, as a capture callback delivers them.
    for block in samples.chunks((sample_rate / 100).max(1) as usize) {
        resampled.clear();
        resampler.push(block, &mut resampled);
        phrases.extend(segmenter.push(&resampled));
    }
    phrases.extend(segmenter.flush());
    for phrase in phrases.iter().filter(|p| p.is_final) {
        if let Some(heard) = read_phrase(recogniser.as_mut(), phrase, &mut last_partial) {
            on_heard(heard);
        }
    }
    Ok(())
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct Job {
    device: Option<String>,
    model: PathBuf,
    language: String,
    /// The folder each phrase that ends is written to, when a person asked for that.
    keep: Option<PathBuf>,
    emit: Emit,
    stop: Arc<AtomicBool>,
}

/// Writes the phrases that end as numbered wave files, until one cannot be written.
struct Keeper {
    folder: Option<PathBuf>,
    n: u32,
}

impl Keeper {
    fn keep(&mut self, phrase: &mut Phrase, emit: &Emit) {
        let Some(folder) = self.folder.as_ref().filter(|_| phrase.is_final) else { return };
        self.n += 1;
        match write_wav(&folder.join(format!("phrase-{:05}.wav", self.n)), &phrase.samples, RECOGNISER_RATE) {
            Ok(()) => {
                phrase.kept = Some(self.n);
                emit(Heard::Kept { n: self.n, seconds: phrase.samples.len() as f32 / RECOGNISER_RATE as f32 });
            }
            Err(error) => {
                // A full disk or a folder that went away: say so once and keep nothing more.
                emit(Heard::Problem(Problem::Keep(error.to_string())));
                self.folder = None;
            }
        }
    }
}

impl Job {
    /// Runs on the worker thread, which owns the (non-`Send`) capture stream.
    fn run(self, ready: mpsc::SyncSender<Result<(), ListenError>>) {
        let (tx, rx) = mpsc::sync_channel(QUEUE_BLOCKS);
        let (mut running, mut rate) = match capture::open(self.device.as_deref(), tx.clone()) {
            Ok(r) => {
                let _ = ready.send(Ok(()));
                let rate = r.sample_rate;
                (Some(r), rate)
            }
            Err(e) => {
                let _ = ready.send(Err(e));
                return;
            }
        };

        // The decoder runs on its own thread so a slow recognition never stalls capture or levels.
        let waiting = Arc::new(AtomicU32::new(0));
        let decoder = self.spawn_decoder(waiting.clone());
        let (phrase_tx, handle) = match decoder {
            Some((tx, handle)) => (Some(tx), Some(handle)),
            None => (None, None),
        };
        // Hands a phrase to the decoder, and says once when the ended ones pile up.
        let mut behind = false;
        let mut hand = |phrase: Phrase, phrase_tx: &Option<mpsc::Sender<Phrase>>| {
            let Some(phrase_tx) = phrase_tx else { return };
            if phrase.is_final && waiting.fetch_add(1, Ordering::Relaxed) + 1 >= WAITING_MOST && !behind {
                behind = true;
                (self.emit)(Heard::Behind);
            }
            let _ = phrase_tx.send(phrase);
        };

        let mut meter = LevelMeter::new(rate, LEVELS_PER_SECOND);
        let mut resampler = Resampler::new(rate, RECOGNISER_RATE);
        let mut tracker = TempoTracker::new(rate);
        let mut segmenter = Segmenter::new(SegmenterConfig::default());
        let mut resampled = Vec::new();
        let mut tried = std::time::Instant::now();
        let mut silence: Vec<f32> = Vec::new();
        let mut keeper = Keeper { folder: self.keep.clone(), n: 0 };
        // Phrases are cut for the recogniser, and for the folder when there is no recogniser.
        let cutting = phrase_tx.is_some() || keeper.folder.is_some();

        while !self.stop.load(Ordering::Relaxed) {
            if running.is_none() && tried.elapsed() >= TRY_AGAIN {
                tried = std::time::Instant::now();
                if let Ok(found) = capture::open(self.device.as_deref(), tx.clone()) {
                    // Another input may stand in its place, with a rate of its own.
                    rate = found.sample_rate;
                    meter = LevelMeter::new(rate, LEVELS_PER_SECOND);
                    resampler = Resampler::new(rate, RECOGNISER_RATE);
                    tracker = TempoTracker::new(rate);
                    running = Some(found);
                    (self.emit)(Heard::Back);
                }
            }
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(capture::Capture::Audio(block)) => {
                    meter.push(&block, |level| (self.emit)(Heard::Level(level)));
                    tracker.push(&block, |tempo| (self.emit)(Heard::Tempo(tempo)));
                    if cutting {
                        resampled.clear();
                        resampler.push(&block, &mut resampled);
                        for mut phrase in segmenter.push(&resampled) {
                            keeper.keep(&mut phrase, &self.emit);
                            hand(phrase, &phrase_tx);
                        }
                    }
                }
                Ok(capture::Capture::Error(message)) => {
                    if running.take().is_some() {
                        tried = std::time::Instant::now();
                        (self.emit)(Heard::Problem(Problem::Input(message)));
                        (self.emit)(Heard::Level(0.0));
                        (self.emit)(Heard::Tempo(None));
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    // The computer's own sound arrives only while something plays: the quiet in
                    // between is silence, or the meter would hold its last loud reading.
                    if running.as_ref().is_some_and(|input| input.loopback) {
                        silence.clear();
                        silence.resize((rate / 10) as usize, 0.0);
                        meter.push(&silence, |level| (self.emit)(Heard::Level(level)));
                        tracker.push(&silence, |tempo| (self.emit)(Heard::Tempo(tempo)));
                        if cutting {
                            resampled.clear();
                            resampler.push(&silence, &mut resampled);
                            for mut phrase in segmenter.push(&resampled) {
                                keeper.keep(&mut phrase, &self.emit);
                                hand(phrase, &phrase_tx);
                            }
                        }
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }

        drop(running);
        if let Some(phrase_tx) = phrase_tx {
            if let Some(last) = segmenter.flush() {
                let _ = phrase_tx.send(last);
            }
            drop(phrase_tx);
        }
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }

    /// Starts the recognition thread, or reports why there is none and returns `None`.
    fn spawn_decoder(&self, waiting: Arc<AtomicU32>) -> Option<(mpsc::Sender<Phrase>, JoinHandle<()>)> {
        if !self.model.is_file() {
            (self.emit)(Heard::Problem(Problem::NoModel));
            return None;
        }
        let (tx, rx) = mpsc::channel::<Phrase>();
        let emit = self.emit.clone();
        let model = self.model.clone();
        let language = self.language.clone();
        let spawned = std::thread::Builder::new().name("artosia-listen-decode".into()).spawn(move || {
            let mut recogniser = match recogniser::load(&model, &language) {
                Ok(r) => r,
                Err(message) => {
                    emit(Heard::Problem(if cfg!(feature = "whisper") { Problem::Model(message) } else { Problem::NoRecogniser }));
                    // Keep draining so the sender never blocks, then end when it closes.
                    while rx.recv().is_ok() {}
                    return;
                }
            };
            let mut last_partial = String::new();
            while let Ok(first) = rx.recv() {
                let mut jobs = vec![first];
                jobs.extend(rx.try_iter());
                let (jobs, dropped) = newest(coalesce(jobs), WAITING_READ);
                waiting.fetch_sub(dropped, Ordering::Relaxed);
                for phrase in jobs {
                    let began = std::time::Instant::now();
                    let heard = read_phrase(recogniser.as_mut(), &phrase, &mut last_partial);
                    if phrase.is_final {
                        waiting.fetch_sub(1, Ordering::Relaxed);
                        emit(Heard::Speed { sound: phrase.samples.len() as f32 / RECOGNISER_RATE as f32, took: began.elapsed().as_secs_f32() });
                    }
                    // A kept phrase says what was read in it, words or none, before its `Final`.
                    if let (true, Some(n)) = (phrase.is_final, phrase.kept) {
                        let text = match &heard {
                            Some(Heard::Final(text)) => Some(text.clone()),
                            _ => None,
                        };
                        emit(Heard::Read { n, text });
                    }
                    if let Some(heard) = heard {
                        emit(heard);
                    }
                }
            }
        });
        match spawned {
            Ok(handle) => Some((tx, handle)),
            Err(e) => {
                (self.emit)(Heard::Problem(Problem::Model(e.to_string())));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_that_is_not_there_is_named_in_the_error() {
        let error = probe(Some("no such microphone"), Duration::from_millis(10), |_, _| {}).err();
        assert!(matches!(error, Some(ListenError::NoDevice(m)) if m.contains("no such microphone")));
    }

    #[test]
    fn of_the_ended_phrases_waiting_only_the_newest_are_read() {
        let phrase = |is_final: bool, mark: f32| Phrase { samples: vec![mark], is_final, kept: None };
        let (left, dropped) = newest(vec![phrase(true, 1.0), phrase(true, 2.0), phrase(true, 3.0), phrase(false, 4.0)], 2);
        assert_eq!(dropped, 1);
        assert_eq!(left.iter().map(|job| job.samples[0]).collect::<Vec<_>>(), [2.0, 3.0, 4.0]);
        let (left, dropped) = newest(vec![phrase(true, 1.0), phrase(false, 2.0)], 2);
        assert_eq!((left.len(), dropped), (2, 0));
    }

    fn heard() -> (Emit, Arc<Mutex<Vec<Heard>>>) {
        let said: Arc<Mutex<Vec<Heard>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = said.clone();
        (Arc::new(move |h| sink.lock().unwrap_or_else(|e| e.into_inner()).push(h)), said)
    }

    #[test]
    fn a_phrase_that_ended_is_kept_as_a_wave_file_that_reads_back() {
        let folder = std::env::temp_dir().join(format!("artosia-keep-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a scratch folder");
        let (emit, said) = heard();
        let mut keeper = Keeper { folder: Some(folder.clone()), n: 0 };
        // A made-up tone, half a second at the recogniser's rate.
        let samples: Vec<f32> = (0..RECOGNISER_RATE / 2).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let mut going = Phrase { samples: samples.clone(), is_final: false, kept: None };
        keeper.keep(&mut going, &emit);
        assert_eq!(going.kept, None, "a phrase still going on is not kept");
        let mut ended = Phrase { samples: samples.clone(), is_final: true, kept: None };
        keeper.keep(&mut ended, &emit);
        assert_eq!(ended.kept, Some(1));
        let (back, rate) = read_wav(&std::fs::read(folder.join("phrase-00001.wav")).expect("the file is there")).expect("a wave file");
        assert_eq!((back.len(), rate), (samples.len(), RECOGNISER_RATE));
        assert!(back.iter().zip(&samples).all(|(a, b)| (a - b).abs() < 0.001));
        assert!(matches!(said.lock().unwrap_or_else(|e| e.into_inner()).as_slice(), [Heard::Kept { n: 1, seconds }] if (*seconds - 0.5).abs() < 0.01));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_folder_that_cannot_be_written_says_so_once_and_keeps_nothing_more() {
        let (emit, said) = heard();
        let mut keeper = Keeper { folder: Some(std::env::temp_dir().join("artosia-keep-no-such-folder").join("deeper")), n: 0 };
        for _ in 0..2 {
            let mut phrase = Phrase { samples: vec![0.1; 800], is_final: true, kept: None };
            keeper.keep(&mut phrase, &emit);
            assert_eq!(phrase.kept, None);
        }
        let said = said.lock().unwrap_or_else(|e| e.into_inner());
        assert!(matches!(said.as_slice(), [Heard::Problem(Problem::Keep(_))]), "{said:?}");
    }
}

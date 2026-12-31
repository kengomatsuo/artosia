//! What the operator tells the output process, as JSON lines over a local socket.

use artosia_core::deck::Slide;
use serde::{Deserialize, Serialize};

use crate::look::Look;

/// The local port the output process listens on.
pub const PORT: u16 = 47823;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Countdown {
    pub label: String,
    /// Seconds since the Unix epoch.
    pub ends_at: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StageChip {
    pub text: String,
    /// The section colour group, as `artosia_core::deck::tag_group` numbers them.
    pub group: usize,
    pub active: bool,
}

/// What the band and the speaker see beside the live slide.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StageInfo {
    pub title: String,
    pub next: Option<Slide>,
    /// The item after this one, shown when the live slide is the last.
    pub next_title: String,
    pub index: usize,
    pub count: usize,
    pub chips: Vec<StageChip>,
    pub message: String,
    #[serde(default)]
    pub words: StageWords,
}

/// The few words the stage monitor writes itself, in the operator's language.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StageWords {
    pub clock: String,
    pub timer: String,
    pub black: String,
    pub nothing: String,
    /// What comes next, with `{label}` where its name goes.
    pub next: String,
    /// Which slide of how many, with `{index}` and `{count}`.
    pub place: String,
    /// The live slide's name, `{label}`, while the room does not see its words.
    pub hidden: String,
}

impl Default for StageWords {
    fn default() -> Self {
        StageWords {
            clock: "Clock".into(),
            timer: "Timer".into(),
            black: "Screen is black".into(),
            nothing: "Nothing on screen".into(),
            next: "Next: {label}".into(),
            place: "Slide {index} of {count}".into(),
            hidden: "{label} (hidden from the room)".into(),
        }
    }
}

/// How the whole projector picture is bent and tinted to suit the wall it lands on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Warp {
    /// Where the picture's corners land, as fractions of the screen: top left, top right,
    /// bottom right, bottom left. Untouched is (0,0), (1,0), (1,1), (0,1).
    pub corners: [[f32; 2]; 4],
    /// Added to every colour, -1 to 1; 0 leaves it alone.
    pub brightness: f32,
    /// 1 leaves it alone.
    pub contrast: f32,
    /// 1 leaves it alone, 0 is grey.
    pub saturation: f32,
}

impl Default for Warp {
    fn default() -> Self {
        Warp { corners: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], brightness: 0.0, contrast: 1.0, saturation: 1.0 }
    }
}

impl Warp {
    pub fn is_identity(&self) -> bool {
        *self == Warp::default()
    }
}

/// What a rundown item plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKind {
    #[default]
    Video,
    Audio,
}

/// What happens when an item reaches its end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaEnd {
    /// The item goes black (a video) or silent and waits.
    #[default]
    Stop,
    /// It plays again from the start, for as long as it is on.
    Loop,
    /// The output says `MediaEnded` and the operator shows the next plan item.
    Next,
}

/// A video or sound the rundown plays. A new `id` is a new showing, so the same file shown again
/// starts over (OBS restarts a media source on show).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaItem {
    pub id: u64,
    pub path: String,
    pub kind: MediaKind,
    pub end: MediaEnd,
    /// 0 to 100; above 100 plays as 100.
    pub volume: u8,
}

/// The size and rate of video the person chose; 0 leaves it to the program, which uses the
/// projector's own and gives way when the computer cannot keep up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoLimit {
    /// Picture height in pixels.
    pub height: u32,
    /// Pictures a second.
    pub rate: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OutputState {
    /// The operator window's language, which draws the Han characters of a text that names none.
    #[serde(default)]
    pub language: String,
    pub slide: Option<Slide>,
    pub look: Look,
    pub black: bool,
    pub text_hidden: bool,
    /// A picture shown alone, such as the church logo; empty when none is set.
    pub logo: String,
    pub logo_on: bool,
    /// A message for the room, such as a call for a parent.
    pub message: String,
    pub countdown: Option<Countdown>,
    pub stage: StageInfo,
    #[serde(default)]
    pub warp: Warp,
    /// The item in front, over the background and under the words.
    #[serde(default)]
    pub media: Option<MediaItem>,
    /// A scene's music, under everything.
    #[serde(default)]
    pub music: Option<MediaItem>,
    #[serde(default)]
    pub video: VideoLimit,
    /// The code the room scans to read along on their phones, in place of the words.
    #[serde(default)]
    pub join: Option<JoinCode>,
}

/// A square code for the whole room, with what it is for and how to use it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct JoinCode {
    /// The code's rows, true where it is dark, with no quiet zone.
    pub rows: Vec<Vec<bool>>,
    pub title: String,
    pub how: String,
    /// The address, for a phone that cannot scan.
    pub address: String,
}

/// A screen a person chose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ScreenPick {
    /// The monitor's own name in the system (`DisplayInfo::id`): the same one whatever else is
    /// plugged in.
    Id(String),
    /// Its place in the list of screens, all that settings held before 2026-12-31. With another
    /// screen missing it is another monitor's place.
    Number(usize),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ToOutput {
    State(Box<OutputState>),
    /// Show each screen's number, so a volunteer can tell them apart.
    Identify(bool),
    /// Where the projector and the stage view go, changed without restarting the process. With
    /// no `audience` choice the projector takes the first screen that is not the primary one,
    /// and with only one screen it shows no window at all unless `here` is set. A pinned screen
    /// that is unplugged falls back to that rule until it returns.
    Place {
        /// None lets the output choose.
        #[serde(default)]
        audience: Option<ScreenPick>,
        /// The screen the stage view covers; None shows no stage view on a screen.
        #[serde(default)]
        stage: Option<ScreenPick>,
        /// Show the stage view in a window when it has no screen.
        #[serde(default)]
        stage_window: bool,
        /// Show the projector as a window on the primary screen when no screen is left for it.
        /// Escape or a click on that window hides it and the output says `ProjectorHidden`.
        #[serde(default)]
        here: bool,
        /// Show no projector at all, whatever screens there are.
        #[serde(default)]
        off: bool,
    },
    Quit,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub name: String,
    /// What the system calls this very monitor, wherever it comes in the list; the name where
    /// the system has nothing better. Empty from an older projector program.
    #[serde(default)]
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
    /// Physical pixels per point on this screen: 1.0 is 100%, 1.5 is 150%. 0 when unknown.
    #[serde(default)]
    pub scale: f32,
    /// Refreshes a second. 0 when unknown.
    #[serde(default)]
    pub rate: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FromOutput {
    Hello {
        displays: Vec<DisplayInfo>,
        /// Index into `displays` of the screen the audience window covers; None when it is an
        /// ordinary window.
        audience: Option<usize>,
        stage: Option<usize>,
        /// Whether this build can play video backgrounds.
        video: bool,
        /// The cameras this computer has, by device name, when the build can show one.
        #[serde(default)]
        cameras: Vec<String>,
    },
    /// A background that could not be shown, with the reason in words. An empty reason means
    /// the problem is over and the operator should clear its notice.
    MediaError(String),
    /// The person at the projector window hid it with Escape or a click. Sent only for the
    /// window shown by `Place { here: true }`; the operator should turn its switch off.
    ProjectorHidden,
    /// A small picture of the video or camera on the projector now, up to thirty a second. The
    /// `width * height * 3` bytes after this line are its RGB pixels ([`crate::preview`]).
    Picture { width: u32, height: u32 },
    /// The size and rate the projector's video plays at now, and whether that is less than it
    /// would be on a faster computer. All 0 when none plays.
    VideoNow { width: u32, height: u32, rate: u32, held: bool },
    /// The moving background stopped or changed; the operator drops the picture.
    PreviewEnd,
    /// A `Stop` or `Next` item reached its end.
    MediaEnded { id: u64 },
    /// Where the item in front is, at most twice a second while it plays, and how long the file
    /// is (0 while the player does not know yet).
    MediaPlaying {
        id: u64,
        position_ms: u64,
        #[serde(default)]
        length_ms: u64,
    },
}

/// Prints a line to stderr when `ARTOSIA_TRACE` is set, for following the two processes.
pub fn trace(line: impl FnOnce() -> String) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("ARTOSIA_TRACE").is_some()) {
        eprintln!("[artosia {}] {}", std::process::id(), line());
    }
}

/// One message as a line of JSON, newline included.
pub fn encode<T: Serialize>(message: &T) -> String {
    let mut line = serde_json::to_string(message).unwrap_or_default();
    line.push('\n');
    line
}

pub fn decode<'a, T: Deserialize<'a>>(line: &'a str) -> Option<T> {
    serde_json::from_str(line.trim()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::Outline;

    #[test]
    fn the_state_line_keeps_the_text_style() {
        let look = Look { ink: [255, 214, 0], font: "Georgia".into(), outline: Outline::Thick, outline_ink: [10, 20, 30], ..Look::default() };
        let state = OutputState { look: look.clone(), ..OutputState::default() };
        let line = encode(&ToOutput::State(Box::new(state)));
        let Some(ToOutput::State(back)) = decode::<ToOutput>(&line) else { panic!("the line decodes") };
        assert_eq!(back.look, look);
    }

    #[test]
    fn a_screen_is_told_by_its_name_or_by_an_old_number() {
        let place = |audience| ToOutput::Place { audience, stage: None, stage_window: false, here: false, off: false };
        for pick in [ScreenPick::Id("MONITOR#ACR1".into()), ScreenPick::Number(2)] {
            assert_eq!(decode::<ToOutput>(&encode(&place(Some(pick.clone())))), Some(place(Some(pick))));
        }
        assert_eq!(decode::<ToOutput>(r#"{"Place":{"audience":2}}"#), Some(place(Some(ScreenPick::Number(2)))));
    }

    #[test]
    fn a_state_from_before_media_decodes_with_none() {
        let mut value = serde_json::to_value(OutputState::default()).unwrap();
        let fields = value.as_object_mut().unwrap();
        fields.remove("media");
        fields.remove("music");
        let back: OutputState = serde_json::from_value(value).unwrap();
        assert_eq!((back.media, back.music), (None, None));
    }

    #[test]
    fn an_item_survives_the_line() {
        let item = MediaItem { id: 7, path: "a.mp4".into(), kind: MediaKind::Audio, end: MediaEnd::Next, volume: 40 };
        let state = OutputState { media: Some(item.clone()), music: Some(item.clone()), ..OutputState::default() };
        let line = encode(&ToOutput::State(Box::new(state)));
        let Some(ToOutput::State(back)) = decode::<ToOutput>(&line) else { panic!("the line decodes") };
        assert_eq!((back.media, back.music), (Some(item.clone()), Some(item)));
        let ended = encode(&FromOutput::MediaEnded { id: 7 });
        assert_eq!(decode::<FromOutput>(&ended), Some(FromOutput::MediaEnded { id: 7 }));
        // A projector that does not send the length yet still decodes.
        let old = r#"{"MediaPlaying":{"id":7,"position_ms":1500}}"#;
        assert_eq!(decode::<FromOutput>(old), Some(FromOutput::MediaPlaying { id: 7, position_ms: 1500, length_ms: 0 }));
    }
}

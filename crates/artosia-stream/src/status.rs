//! The JSON lines on stdout.

use crate::trouble::Trouble;
use serde_json::{Value, json};

/// The state of the stream, or of one destination, from best to worst.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Live,
    #[default]
    Starting,
    Reconnecting,
    Stopped,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Starting => "starting",
            State::Live => "live",
            State::Reconnecting => "reconnecting",
            State::Stopped => "stopped",
        }
    }
}

/// The worst of `dests`: the stream is live only when every place it goes to gets it. One that
/// starts again after the stream was live is a connection that was lost.
pub fn worst(dests: &[State], was_live: bool) -> State {
    match dests.iter().copied().max().unwrap_or_default() {
        State::Starting if was_live => State::Reconnecting,
        state => state,
    }
}

/// One destination in a status line.
#[derive(Debug, Clone)]
pub struct DestStatus {
    pub name: String,
    pub state: State,
}

/// What one status line says.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    /// Of the services the stream goes to; of the recording when there is nothing else.
    pub state: State,
    /// Of the recording, when one is kept. A file is always there to write to, so it is told
    /// apart: it once made a stream nobody received read as live.
    pub recording: Option<State>,
    pub seconds_live: u64,
    pub frames_encoded: u64,
    pub frames_dropped: u64,
    pub frames_repeated: u64,
    pub encoder: String,
    pub bitrate_kbps: u64,
    pub destinations: Vec<DestStatus>,
}

impl Snapshot {
    pub fn to_json(&self, troubles: &[Trouble]) -> Value {
        let dests: Vec<Value> = self
            .destinations
            .iter()
            .map(|d| json!({ "name": d.name, "state": d.state.as_str() }))
            .collect();
        json!({
            "type": "status",
            "state": self.state.as_str(),
            "recording": self.recording.map(State::as_str),
            "seconds_live": self.seconds_live,
            "frames_encoded": self.frames_encoded,
            "frames_dropped": self.frames_dropped,
            "frames_repeated": self.frames_repeated,
            "encoder": self.encoder,
            "bitrate_kbps": self.bitrate_kbps,
            "destinations": dests,
            "troubles": troubles.iter().map(|trouble| trouble.kind()).collect::<Vec<_>>(),
        })
    }
}

/// A trouble in one line: its kind, the English for a terminal, and `detail` for a log.
pub fn problem(kind: &str, message: &str, detail: Option<&str>) -> Value {
    match detail {
        Some(d) => json!({ "type": "problem", "kind": kind, "message": message, "detail": d }),
        None => json!({ "type": "problem", "kind": kind, "message": message }),
    }
}

/// A line that says what happened, such as the encoder chosen.
pub fn info(message: &str) -> Value {
    json!({ "type": "info", "message": message })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stream_is_as_good_as_its_worst_destination() {
        use State::*;
        assert_eq!(worst(&[Starting, Starting], false), Starting);
        assert_eq!(worst(&[Live, Reconnecting], true), Reconnecting);
        assert_eq!(worst(&[Live, Live], true), Live);
        assert_eq!(worst(&[Starting], true), Reconnecting);
        assert_eq!(worst(&[Stopped, Live], true), Stopped);
        assert_eq!(worst(&[], false), Starting);
    }

    #[test]
    fn a_status_line_tells_the_recording_apart_and_what_is_wrong() {
        let s = Snapshot { state: State::Reconnecting, recording: Some(State::Live), seconds_live: 12, encoder: "qsvh264enc".into(), ..Snapshot::default() };
        let v = s.to_json(&[Trouble::Lost, Trouble::NoSound]);
        assert_eq!((v["type"].as_str(), v["state"].as_str(), v["recording"].as_str()), (Some("status"), Some("reconnecting"), Some("live")));
        assert_eq!(v["troubles"], json!(["stream-lost", "no-sound"]));
        assert_eq!(v["seconds_live"], 12);
        assert_eq!(v["encoder"], "qsvh264enc");
        assert!(!v.to_string().contains('\n'));
        assert!(Snapshot::default().to_json(&[])["recording"].is_null());
    }

    #[test]
    fn problem_lines_are_one_line() {
        let v = problem("stream-lost", "The window is gone.", Some("x\ny"));
        assert!(!v.to_string().contains('\n'));
        assert_eq!((v["type"].as_str(), v["kind"].as_str()), (Some("problem"), Some("stream-lost")));
    }
}

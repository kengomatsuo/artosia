//! What can go wrong, as kinds. The operator words each in the window's language
//! (`crates/artosia/src/why.rs` `stream_problem`); the English sentence is for a terminal.
//!
//! A trouble stands until the thing it is about works again, so each status line carries what
//! is wrong now and nothing has to guess when a message is out of date.

/// What a trouble is about. Each holds one trouble at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Topic {
    Program,
    Stream,
    Recording,
    Picture,
    Sound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    NoGstreamer,
    NoEncoder,
    EncoderFailed,
    /// The address cannot be used at all.
    Address,
    /// Nothing answers there.
    Unreachable,
    /// It answered and then the connection went.
    Lost,
    /// The service turns the stream away, which is what a wrong key looks like.
    Refused,
    /// Connected, but the line does not take the stream as fast as it is made.
    Slow,
    RecordingStopped,
    RecordingUnclean,
    /// The projector's window is not there; viewers see its last picture.
    PictureGone,
    /// The desktop would not share a screen (Wayland).
    PictureRefused,
    /// macOS has not allowed the recording of the screen.
    PictureForbidden,
    /// This computer has no sound input.
    NoSound,
    /// There is an input and nothing is heard on it.
    Quiet,
}

impl Trouble {
    pub fn topic(self) -> Topic {
        use Trouble::*;
        match self {
            NoGstreamer | NoEncoder | EncoderFailed => Topic::Program,
            Address | Unreachable | Lost | Refused | Slow => Topic::Stream,
            RecordingStopped | RecordingUnclean => Topic::Recording,
            PictureGone | PictureRefused | PictureForbidden => Topic::Picture,
            NoSound | Quiet => Topic::Sound,
        }
    }

    /// The name the operator knows it by.
    pub fn kind(self) -> &'static str {
        use Trouble::*;
        match self {
            NoGstreamer => "no-gstreamer",
            NoEncoder => "no-encoder",
            EncoderFailed => "encoder-failed",
            Address => "stream-address",
            Unreachable => "stream-unreachable",
            Lost => "stream-lost",
            Refused => "stream-refused",
            Slow => "stream-slow",
            RecordingStopped => "recording-stopped",
            RecordingUnclean => "recording-unclean",
            PictureGone => "picture-gone",
            PictureRefused => "picture-refused",
            PictureForbidden => "picture-forbidden",
            NoSound => "no-sound",
            Quiet => "sound-quiet",
        }
    }

    pub fn sentence(self) -> &'static str {
        use Trouble::*;
        match self {
            NoGstreamer => "GStreamer would not start. Check that it is installed and on the PATH.",
            NoEncoder if cfg!(target_os = "linux") => "No video encoder works on this computer. Install GStreamer's x264 or OpenH264 plugin.",
            NoEncoder => "No video encoder works on this computer. Try --encoder x264.",
            EncoderFailed => "Every video encoder failed, so the stream cannot go on. Start it again.",
            Address => "The address cannot be used. Check it.",
            Unreachable => "Nothing answers at the address. Trying again.",
            Lost => "The connection dropped. Trying again.",
            Refused => "The service keeps closing the stream. Check the stream key.",
            Slow => "The connection is too slow for the stream, so parts of it are skipped.",
            RecordingStopped => "The recording stopped. Check the disk space and the folder.",
            RecordingUnclean => "The recording did not close cleanly. It may miss its last second.",
            PictureGone => "The projector picture is gone. The last picture stays on the stream until it is back.",
            PictureRefused => "The desktop did not share a screen. Stop the stream and start it again to choose one.",
            PictureForbidden => "macOS has not allowed Artosia to record the screen. Allow it in System Settings, Privacy & Security, Screen & System Audio Recording, then start Artosia again.",
            NoSound => "No audio input was found. The stream is silent.",
            Quiet => "Nothing is heard on the audio input.",
        }
    }
}

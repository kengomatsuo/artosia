//! Hands the encoded video and audio to every destination.
//!
//! The encoder pipeline lives for the whole run. Each destination has its own small pipeline
//! (mux and sink), so one lost connection never touches the others or the encoder. The hub is
//! the join: the encoder's output goes in, every destination reads its own queue.

use gstreamer as gst;
use gstreamer::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::rate::Rate;

/// How many packets one destination may fall behind before it skips ahead to a keyframe.
/// Thirty seconds of video and audio at 30 fps.
const QUEUE_PACKETS: usize = 2500;

/// One piece of encoded output.
pub enum Packet {
    Video(gst::Sample),
    Audio(gst::Sample),
    /// The encoder has finished; no more follow.
    End,
}

struct Subscriber {
    tx: SyncSender<Packet>,
    overflowed: Arc<AtomicBool>,
}

/// What a destination holds to read the stream.
pub struct Subscription {
    pub rx: Receiver<Packet>,
    /// Set by the hub when this reader fell too far behind and lost packets.
    pub overflowed: Arc<AtomicBool>,
}

/// Counters and the list of readers.
#[derive(Default)]
pub struct Hub {
    subscribers: Mutex<Vec<Subscriber>>,
    video_caps: Mutex<Option<gst::Caps>>,
    audio_caps: Mutex<Option<gst::Caps>>,
    encoder: Mutex<Option<gst::Element>>,
    /// The bitrate, once the encoder runs, and when it began.
    rate: Mutex<Option<(Rate, Instant)>>,
    /// Video frames the encoder produced.
    pub frames_encoded: AtomicU64,
    /// Frames lost before or after the encoder.
    pub frames_dropped: AtomicU64,
    /// Ticks that sent the previous picture again because no new one had arrived.
    pub frames_repeated: AtomicU64,
    /// Encoded bytes, video and audio together.
    pub bytes_out: AtomicU64,
    /// When something was last heard on the sound input; the start until then.
    heard: Mutex<Option<Instant>>,
    /// Set once the encoder has sent its last packet.
    pub finished: AtomicBool,
    eos_seen: AtomicU64,
}

impl Hub {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Sound came in.
    pub fn sound(&self) {
        if let Ok(mut heard) = self.heard.lock() {
            *heard = Some(Instant::now());
        }
    }

    /// How long nothing has been heard.
    pub fn quiet_for(&self) -> std::time::Duration {
        self.heard.lock().map(|mut heard| heard.get_or_insert_with(Instant::now).elapsed()).unwrap_or_default()
    }

    /// Remembers the encoder element, so a new destination can ask it for a keyframe.
    pub fn set_encoder(&self, encoder: gst::Element, kbps: u32) {
        if let Ok(mut rate) = self.rate.lock() {
            *rate = Some((Rate::new(kbps), Instant::now()));
        }
        if let Ok(mut e) = self.encoder.lock() {
            *e = Some(encoder);
        }
    }

    /// A connection has this many bytes of video it could not send yet: the bitrate follows.
    /// Returns the new one when it changed.
    pub fn unsent(&self, bytes: u64) -> Option<u32> {
        self.change_rate(|rate, second| rate.heard(rate.milliseconds(bytes), second))
    }

    /// A connection begins: what the last one could not carry says nothing about it.
    pub fn fresh_connection(&self) {
        self.change_rate(|rate, _| rate.reset());
    }

    /// Kept only when the encoder took it, so the sums stay those of the stream that is sent.
    fn change_rate(&self, change: impl FnOnce(&mut Rate, u64) -> Option<u32>) -> Option<u32> {
        let encoder = self.encoder.lock().ok()?.clone()?;
        let mut kept = self.rate.lock().ok()?;
        let (rate, began) = kept.as_mut()?;
        let mut next = *rate;
        let kbps = change(&mut next, began.elapsed().as_secs())?;
        crate::encoder::set_bitrate(&encoder, kbps).then(|| {
            *rate = next;
            kbps
        })
    }

    /// Asks the encoder for a keyframe with fresh headers. Safe to call at any time.
    pub fn request_keyframe(&self) {
        let encoder = self.encoder.lock().ok().and_then(|e| e.clone());
        if let Some(encoder) = encoder {
            let event = gstreamer_video::UpstreamForceKeyUnitEvent::builder()
                .all_headers(true)
                .build();
            let _ = encoder.send_event(event);
        }
    }

    /// The caps of the encoded video and audio, once both have produced a packet.
    pub fn caps(&self) -> Option<(gst::Caps, gst::Caps)> {
        let v = self.video_caps.lock().ok()?.clone()?;
        let a = self.audio_caps.lock().ok()?.clone()?;
        Some((v, a))
    }

    pub fn subscribe(&self) -> Subscription {
        let (tx, rx) = sync_channel(QUEUE_PACKETS);
        let overflowed = Arc::new(AtomicBool::new(false));
        if let Ok(mut subs) = self.subscribers.lock() {
            subs.push(Subscriber {
                tx,
                overflowed: Arc::clone(&overflowed),
            });
        }
        Subscription { rx, overflowed }
    }

    /// Called when one of the two encoder sinks reaches the end. The second call ends the stream.
    pub fn sink_eos(&self) {
        if self.eos_seen.fetch_add(1, Ordering::SeqCst) + 1 >= 2 {
            self.publish(Packet::End);
        }
    }

    /// Called from the encoder's appsink callbacks.
    pub fn publish(&self, packet: Packet) {
        match &packet {
            Packet::Video(sample) => {
                self.frames_encoded.fetch_add(1, Ordering::Relaxed);
                self.add_bytes(sample);
                if let (Some(caps), Ok(mut slot)) = (sample.caps_owned(), self.video_caps.lock())
                    && slot.is_none()
                {
                    *slot = Some(caps);
                }
            }
            Packet::Audio(sample) => {
                self.add_bytes(sample);
                if let (Some(caps), Ok(mut slot)) = (sample.caps_owned(), self.audio_caps.lock())
                    && slot.is_none()
                {
                    *slot = Some(caps);
                }
            }
            Packet::End => self.finished.store(true, Ordering::SeqCst),
        }
        let Ok(mut subs) = self.subscribers.lock() else {
            return;
        };
        subs.retain(|s| {
            let copy = match &packet {
                Packet::Video(x) => Packet::Video(x.clone()),
                Packet::Audio(x) => Packet::Audio(x.clone()),
                Packet::End => Packet::End,
            };
            match s.tx.try_send(copy) {
                Ok(()) => true,
                Err(TrySendError::Full(_)) => {
                    s.overflowed.store(true, Ordering::SeqCst);
                    true
                }
                Err(TrySendError::Disconnected(_)) => false,
            }
        });
    }

    fn add_bytes(&self, sample: &gst::Sample) {
        if let Some(buffer) = sample.buffer() {
            self.bytes_out
                .fetch_add(buffer.size() as u64, Ordering::Relaxed);
        }
    }
}

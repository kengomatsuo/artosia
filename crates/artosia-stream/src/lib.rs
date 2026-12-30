//! Sending the projector picture and the room's sound to a streaming service.
//!
//! `args`, `backoff`, `redact`, `status` and `trouble` are plain Rust and carry the unit tests. The rest
//! drives GStreamer: `capture` takes the picture, `encode` and `encoder` make H.264 and AAC,
//! `hub` shares the result, `dest` sends it to one destination, `run` ties them together.
//! `win` asks each system for its windows and monitors, and `portal` asks a Wayland desktop
//! to share a screen.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod args;
pub mod backoff;
pub mod capture;
pub mod dest;
pub mod encode;
pub mod encoder;
pub mod hub;
pub mod list;
#[cfg(target_os = "linux")]
pub mod portal;
pub mod rate;
pub mod redact;
pub mod report;
pub mod run;
pub mod status;
pub mod trouble;
pub mod win;

//! Turning a GStreamer sample into a frame for the projector.

use crate::VideoError;
use artosia_slides::feed::{Curve, Frame, Matrix};
use gst_video::VideoFrameExt;
use gstreamer as gst;
use gstreamer_video as gst_video;

/// The peak of an HDR10 video that does not say its own, in nits: what most are graded for.
const USUAL_PEAK: f32 = 1000.0;

/// Copies `rows` rows of `row_bytes` out of a plane that has `stride` bytes per row.
fn copy_plane(data: &[u8], stride: usize, row_bytes: usize, rows: usize) -> Result<Vec<u8>, VideoError> {
    let short = || VideoError::Frame("plane is smaller than its caps say".into());
    if rows == 0 || row_bytes == 0 {
        return Err(VideoError::Frame("empty plane".into()));
    }
    if stride == row_bytes {
        return data.get(..row_bytes * rows).map(<[u8]>::to_vec).ok_or_else(short);
    }
    let mut out = Vec::with_capacity(row_bytes * rows);
    for row in 0..rows {
        let start = row * stride;
        out.extend_from_slice(data.get(start..start + row_bytes).ok_or_else(short)?);
    }
    Ok(out)
}

/// The brightest light the caps of an HDR10 video name.
fn peak(caps: &gst::CapsRef) -> f32 {
    let named = |field: &str, at: usize, unit: f32| {
        let words = caps.structure(0)?.get::<&str>(field).ok()?;
        words.split(':').nth(at)?.parse::<f32>().ok().map(|v| v * unit).filter(|v| *v >= 200.0)
    };
    // `content-light-level` is brightest:average in nits; `mastering-display-info` ends with
    // brightest:darkest in ten-thousandths of a nit.
    named("content-light-level", 0, 1.0).or_else(|| named("mastering-display-info", 8, 0.0001)).unwrap_or(USUAL_PEAK).min(10_000.0)
}

fn looks(info: &gst_video::VideoInfo, caps: &gst::CapsRef) -> (Matrix, bool, Curve, [bool; 2]) {
    let c = info.colorimetry();
    let matrix = match c.matrix() {
        gst_video::VideoColorMatrix::Bt601 => Matrix::Bt601,
        gst_video::VideoColorMatrix::Bt2020 => Matrix::Bt2020,
        gst_video::VideoColorMatrix::Unknown if info.height() <= 576 => Matrix::Bt601,
        _ => Matrix::Bt709,
    };
    let curve = match c.transfer() {
        gst_video::VideoTransferFunction::AribStdB67 => Curve::Hlg,
        gst_video::VideoTransferFunction::Smpte2084 => Curve::Pq(peak(caps)),
        _ => Curve::Sdr,
    };
    let site = info.chroma_site();
    let on_first = if site.is_empty() {
        // What H.264 and its siblings mean when they say nothing (mpv takes the same default).
        [true, false]
    } else if site.contains(gst_video::VideoChromaSite::NONE) {
        [false, false]
    } else {
        [site.contains(gst_video::VideoChromaSite::H_COSITED), site.contains(gst_video::VideoChromaSite::V_COSITED)]
    };
    (matrix, c.range() == gst_video::VideoColorRange::Range0_255, curve, on_first)
}

/// An NV12 system-memory sample as a frame. `turns` is how it was filmed (`orientation`).
pub(crate) fn frame(sample: &gst::Sample, turns: u8) -> Result<Frame, VideoError> {
    let buffer = sample.buffer().ok_or_else(|| VideoError::Frame("sample has no buffer".into()))?;
    let caps = sample.caps().ok_or_else(|| VideoError::Frame("sample has no caps".into()))?;
    let info = gst_video::VideoInfo::from_caps(caps).map_err(|e| VideoError::Frame(e.to_string()))?;
    if info.format() != gst_video::VideoFormat::Nv12 {
        return Err(VideoError::Frame(format!("expected NV12, got {}", info.format())));
    }
    let mapped = gst_video::VideoFrameRef::from_buffer_ref_readable(buffer, &info).map_err(|e| VideoError::Frame(e.to_string()))?;
    let (w, h) = (info.width() as usize, info.height() as usize);
    let strides = mapped.plane_stride();
    let stride = |i: usize| strides.get(i).copied().and_then(|s| usize::try_from(s).ok()).unwrap_or(0);
    let y = mapped.plane_data(0).map_err(|e| VideoError::Frame(e.to_string()))?;
    let uv = mapped.plane_data(1).map_err(|e| VideoError::Frame(e.to_string()))?;
    let (matrix, full_range, curve, on_first) = looks(&info, caps);
    Ok(Frame { width: info.width(), height: info.height(), luma: copy_plane(y, stride(0), w, h)?, chroma: copy_plane(uv, stride(1), w, h / 2)?, matrix, full_range, curve, on_first, turns, ..Frame::default() })
}

/// How many quarter turns clockwise put a video upright, from the tag a phone writes.
pub(crate) fn orientation(sink: &gst::Pad) -> u8 {
    use gst::prelude::*;
    let mut turns = 0;
    for at in 0.. {
        let Some(event) = sink.sticky_event::<gst::event::Tag>(at) else { break };
        if let Some(tag) = event.tag().get::<gst::tags::ImageOrientation>() {
            turns = match tag.get() {
                "rotate-90" => 1,
                "rotate-180" => 2,
                "rotate-270" => 3,
                _ => 0,
            };
        }
    }
    turns
}

/// A tightly packed RGBA copy of a sample already converted to RGBA.
pub(crate) fn rgba_pixels(sample: &gst::Sample) -> Result<(u32, u32, Vec<u8>), VideoError> {
    let buffer = sample.buffer().ok_or_else(|| VideoError::Frame("sample has no buffer".into()))?;
    let caps = sample.caps().ok_or_else(|| VideoError::Frame("sample has no caps".into()))?;
    let info = gst_video::VideoInfo::from_caps(caps).map_err(|e| VideoError::Frame(e.to_string()))?;
    if info.format() != gst_video::VideoFormat::Rgba {
        return Err(VideoError::Frame(format!("expected RGBA, got {}", info.format())));
    }
    let frame = gst_video::VideoFrameRef::from_buffer_ref_readable(buffer, &info)
        .map_err(|e| VideoError::Frame(e.to_string()))?;
    let data = frame.plane_data(0).map_err(|e| VideoError::Frame(e.to_string()))?;
    let stride = frame.plane_stride().first().copied().and_then(|s| usize::try_from(s).ok()).unwrap_or(0);
    let pixels = copy_plane(data, stride, info.width() as usize * 4, info.height() as usize)?;
    Ok((info.width(), info.height(), pixels))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn looks_of(more: &str) -> (Matrix, bool, Curve, [bool; 2]) {
        gst::init().unwrap();
        let caps: gst::Caps = format!("video/x-raw,format=NV12,width=1920,height=1080,framerate=30/1{more}").parse().unwrap();
        looks(&gst_video::VideoInfo::from_caps(&caps).unwrap(), &caps)
    }

    #[test]
    fn a_phones_hdr_video_is_known_as_hdr() {
        let (matrix, full, curve, _) = looks_of(",colorimetry=bt2100-hlg");
        assert_eq!((matrix, full, curve), (Matrix::Bt2020, false, Curve::Hlg));
        assert_eq!(looks_of(",colorimetry=bt2100-pq,content-light-level=(string)4000:400").2, Curve::Pq(4000.0));
        assert_eq!(looks_of(",colorimetry=bt2100-pq").2, Curve::Pq(USUAL_PEAK));
    }

    #[test]
    fn colour_sits_where_the_video_says() {
        assert_eq!(looks_of(",colorimetry=bt709").3, [true, false]);
        assert_eq!(looks_of(",colorimetry=bt709,chroma-site=jpeg").3, [false, false]);
        assert_eq!(looks_of(",colorimetry=bt709,chroma-site=cosited").3, [true, true]);
    }
}

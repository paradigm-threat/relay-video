//! Decode a single video frame at a timestamp (libav in-process or ffmpeg CLI fallback).

use std::path::Path;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct DecodedFrame {
    pub width: u32,
    pub height: u32,
    /// Premultiplied RGBA bytes (egui `Color32` layout).
    pub rgba: Arc<Vec<u8>>,
}

/// Convert straight-alpha RGBA from ffmpeg into premultiplied bytes for egui.
pub fn premultiply_rgba_inplace(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3];
        if a == 255 {
            continue;
        }
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
            continue;
        }
        px[0] = (u16::from(px[0]) * u16::from(a) / 255) as u8;
        px[1] = (u16::from(px[1]) * u16::from(a) / 255) as u8;
        px[2] = (u16::from(px[2]) * u16::from(a) / 255) as u8;
    }
}

impl DecodedFrame {
    pub fn byte_len(&self) -> usize {
        (self.width as usize)
            .saturating_mul(self.height as usize)
            .saturating_mul(4)
    }

    pub fn validate(&self) -> Result<(), String> {
        let expected = self.byte_len();
        if expected == 0 {
            return Err("zero-sized frame".into());
        }
        if self.rgba.len() != expected {
            return Err(format!(
                "rgba len {} != expected {expected} ({}x{})",
                self.rgba.len(),
                self.width,
                self.height
            ));
        }
        Ok(())
    }
}
#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    #[error("no video stream")]
    NoVideo,
    #[error("no frame at {0}s")]
    NoFrame(f64),
    #[error("{0}")]
    Backend(String),
}

pub fn decode_backend_label() -> &'static str {
    #[cfg(feature = "libav")]
    {
        "libav (ffmpeg-next)"
    }
    #[cfg(not(feature = "libav"))]
    {
        "ffmpeg CLI"
    }
}

pub fn decode_video_frame_at(path: &Path, time_sec: f64) -> Result<DecodedFrame, DecodeError> {
    #[cfg(feature = "libav")]
    {
        if let Ok(frame) = decode_libav(path, time_sec) {
            return Ok(frame);
        }
    }
    decode_cli(path, time_sec)
}

fn decode_cli(path: &Path, time_sec: f64) -> Result<DecodedFrame, DecodeError> {
    relay_video_core::ffmpeg_cli::ffmpeg_frame_rgba(path, time_sec)
        .map(|(width, height, mut rgba)| {
            premultiply_rgba_inplace(&mut rgba);
            DecodedFrame {
                width,
                height,
                rgba: Arc::new(rgba),
            }
        })
        .map_err(|e| match e {
            relay_video_core::ffmpeg_cli::FfmpegCliError::Parse(m) if m.contains("no video") => {
                DecodeError::NoVideo
            }
            other => DecodeError::Backend(other.to_string()),
        })
}

#[cfg(feature = "libav")]
fn decode_libav(path: &Path, time_sec: f64) -> Result<DecodedFrame, DecodeError> {
    use ffmpeg_next as ffmpeg;
    use ffmpeg_next::util::frame::video;

    ffmpeg::init().map_err(|e| DecodeError::Backend(e.to_string()))?;
    let mut ictx = ffmpeg::format::input(path).map_err(|e| DecodeError::Backend(e.to_string()))?;
    let stream = ictx
        .streams()
        .best(ffmpeg::media::Type::Video)
        .ok_or(DecodeError::NoVideo)?;
    let stream_index = stream.index();
    let time_base = stream.time_base();

    let context = ffmpeg::codec::context::Context::from_parameters(stream.parameters())
        .map_err(|e| DecodeError::Backend(e.to_string()))?;
    let mut decoder = context
        .decoder()
        .video()
        .map_err(|e| DecodeError::Backend(e.to_string()))?;

    let seek_ts = (time_sec * f64::from(ffmpeg::ffi::AV_TIME_BASE)) as i64;
    ictx.seek(seek_ts, ..seek_ts)
        .map_err(|e| DecodeError::Backend(format!("seek: {e}")))?;
    decoder.flush();

    let mut scaler = ffmpeg::software::scaling::context::Context::get(
        decoder.format(),
        decoder.width(),
        decoder.height(),
        ffmpeg::format::Pixel::RGBA,
        decoder.width(),
        decoder.height(),
        ffmpeg::software::scaling::flag::Flags::BILINEAR,
    )
    .map_err(|e| DecodeError::Backend(e.to_string()))?;

    let target_pts = (time_sec / f64::from(time_base)) as i64;
    let mut best: Option<(i64, video::Video)> = None;

    for (packet_stream, packet) in ictx.packets() {
        if packet_stream.index() != stream_index {
            continue;
        }
        decoder
            .send_packet(&packet)
            .map_err(|e| DecodeError::Backend(e.to_string()))?;
        let mut frame = video::Video::empty();
        while decoder.receive_frame(&mut frame).is_ok() {
            let pts = frame.pts().unwrap_or(0);
            if pts >= target_pts {
                return frame_to_rgba(&mut scaler, &frame);
            }
            let dist = (pts - target_pts).abs();
            let replace = best
                .as_ref()
                .map(|(bpts, _)| dist < (*bpts - target_pts).abs())
                .unwrap_or(true);
            if replace {
                best = Some((pts, frame.clone()));
            }
        }
    }

    if let Some((_, f)) = best {
        return frame_to_rgba(&mut scaler, &f);
    }

    Err(DecodeError::NoFrame(time_sec))
}

#[cfg(feature = "libav")]
fn frame_to_rgba(
    scaler: &mut ffmpeg_next::software::scaling::context::Context,
    frame: &ffmpeg_next::util::frame::video::Video,
) -> Result<DecodedFrame, DecodeError> {
    use ffmpeg_next::util::frame::video;

    let mut rgb = video::Video::empty();
    scaler
        .run(frame, &mut rgb)
        .map_err(|e| DecodeError::Backend(e.to_string()))?;
    let width = rgb.width();
    let height = rgb.height();
    let stride = rgb.stride(0) as usize;
    let row_bytes = (width * 4) as usize;
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    let data = rgb.data(0);
    for y in 0..height as usize {
        let src_start = y * stride;
        let dst_start = y * row_bytes;
        rgba[dst_start..dst_start + row_bytes]
            .copy_from_slice(&data[src_start..src_start + row_bytes]);
    }
    Ok(DecodedFrame {
        width,
        height,
        rgba: {
            premultiply_rgba_inplace(&mut rgba);
            Arc::new(rgba)
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use relay_video_core::ffmpeg_cli;
    use tempfile::TempDir;

    #[test]
    fn decode_noise_fixture_frame() {
        if !ffmpeg_cli::ffmpeg_on_path() {
            return;
        }
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("t.mkv");
        ffmpeg_cli::generate_noise_source(&src, 2.0).unwrap();
        let frame = decode_video_frame_at(&src, 0.5).expect("decode frame");
        assert_eq!(frame.width, 320);
        assert_eq!(frame.height, 240);
        assert_eq!(frame.rgba.len(), 320 * 240 * 4);
        frame.validate().expect("valid frame");
    }

    #[test]
    fn premultiply_half_alpha() {
        let mut px = [200u8, 100, 50, 128];
        premultiply_rgba_inplace(&mut px);
        assert_eq!(px[0], 100);
        assert_eq!(px[1], 50);
        assert_eq!(px[2], 25);
        assert_eq!(px[3], 128);
    }

    #[test]
    fn frame_validate_rejects_bad_len() {
        let frame = DecodedFrame {
            width: 2,
            height: 2,
            rgba: Arc::new(vec![0; 8]),
        };
        assert!(frame.validate().is_err());
    }
}

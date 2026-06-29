use relay_video_core::ffmpeg_cli;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProbeError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("probe: {0}")]
    Probe(String),
}

#[derive(Debug, Clone)]
pub struct MediaProbe {
    pub duration_sec: f64,
    pub width: u32,
    pub height: u32,
    pub video_codec: String,
    pub audio_codec: Option<String>,
}

impl From<ffmpeg_cli::FfprobeResult> for MediaProbe {
    fn from(p: ffmpeg_cli::FfprobeResult) -> Self {
        Self {
            duration_sec: p.duration_sec,
            width: p.width,
            height: p.height,
            video_codec: p.video_codec,
            audio_codec: p.audio_codec,
        }
    }
}

pub fn probe_media(path: &Path) -> Result<MediaProbe, ProbeError> {
    if !path.exists() {
        return Err(ProbeError::NotFound(path.display().to_string()));
    }

    let t0 = std::time::Instant::now();

    #[cfg(feature = "libav")]
    {
        if let Ok(p) = probe_libav(path) {
            tracing::debug!(
                path = %path.display(),
                backend = "libav",
                duration_sec = p.duration_sec,
                elapsed_ms = t0.elapsed().as_millis(),
                "media probe"
            );
            return Ok(p);
        }
    }

    if ffmpeg_cli::ffprobe_on_path() {
        let result = ffmpeg_cli::ffprobe_media(path)
            .map(MediaProbe::from)
            .map_err(|e| ProbeError::Probe(e.to_string()));
        if let Ok(ref p) = result {
            tracing::debug!(
                path = %path.display(),
                backend = "ffprobe_cli",
                duration_sec = p.duration_sec,
                width = p.width,
                height = p.height,
                elapsed_ms = t0.elapsed().as_millis(),
                "media probe"
            );
        }
        return result;
    }

    Err(ProbeError::Probe(
        "no probe backend: install ffprobe or build with --features libav".into(),
    ))
}

#[cfg(feature = "libav")]
fn probe_libav(path: &Path) -> Result<MediaProbe, ProbeError> {
    use ffmpeg_next as ffmpeg;
    ffmpeg::init().map_err(|e| ProbeError::Probe(e.to_string()))?;
    let ctx = ffmpeg::format::input(path).map_err(|e| ProbeError::Probe(e.to_string()))?;
    let duration_sec = ctx.duration() as f64 / f64::from(ffmpeg::ffi::AV_TIME_BASE);
    let mut width = 0u32;
    let mut height = 0u32;
    let mut video_codec = "unknown".into();
    let mut audio_codec = None;
    for stream in ctx.streams() {
        let params = stream.parameters();
        unsafe {
            if params.medium() == ffmpeg::media::Type::Video && width == 0 {
                let ptr = params.as_ptr();
                width = (*ptr).width as u32;
                height = (*ptr).height as u32;
                if let Some(c) = ffmpeg::codec::decoder::find(params.id()) {
                    video_codec = c.name().to_string();
                }
            }
            if params.medium() == ffmpeg::media::Type::Audio && audio_codec.is_none() {
                if let Some(c) = ffmpeg::codec::decoder::find(params.id()) {
                    audio_codec = Some(c.name().to_string());
                }
            }
        }
    }
    Ok(MediaProbe {
        duration_sec,
        width,
        height,
        video_codec,
        audio_codec,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn probe_noise_fixture() {
        if !ffmpeg_cli::ffmpeg_on_path() {
            return;
        }
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("t.mkv");
        ffmpeg_cli::generate_noise_source(&src, 1.5).unwrap();
        let p = probe_media(&src).unwrap();
        assert!(p.duration_sec > 1.0);
        assert_eq!(p.width, 320);
    }
}

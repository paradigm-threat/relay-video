use std::path::Path;
use thiserror::Error;

#[derive(Debug, Clone)]
pub struct MediaProbe {
    pub duration_sec: f64,
    pub width: u32,
    pub height: u32,
    pub video_codec: String,
    pub audio_codec: Option<String>,
}

#[derive(Debug, Error)]
pub enum ProbeError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("libav not enabled")]
    NoLibav,
    #[error("probe: {0}")]
    Probe(String),
}

pub fn probe_media(path: &Path) -> Result<MediaProbe, ProbeError> {
    if !path.exists() {
        return Err(ProbeError::NotFound(path.display().to_string()));
    }

    #[cfg(feature = "libav")]
    {
        return probe_libav(path);
    }

    #[cfg(not(feature = "libav"))]
    {
        Ok(MediaProbe {
            duration_sec: 0.0,
            width: 0,
            height: 0,
            video_codec: "unknown".into(),
            audio_codec: None,
        })
    }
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

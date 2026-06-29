use relay_video_core::timeline::EditTimeline;
use std::path::PathBuf;

/// Open a single media file (plain playback).
pub struct MediaOpenRequest {
    pub path: PathBuf,
}

/// Duration and stream info after open.
#[derive(Debug, Clone)]
pub struct PlaybackMetadata {
    pub duration_sec: f64,
    pub width: u32,
    pub height: u32,
}

/// Cross-platform playback interface — implemented by `VirtualDemuxEngine` and optional fallbacks.
pub trait PlaybackEngine {
    fn open(&mut self, source: &MediaOpenRequest) -> Result<PlaybackMetadata, PlaybackError>;
    fn open_fanedit(
        &mut self,
        manifest_dir: &PathBuf,
        timeline: &EditTimeline,
    ) -> Result<PlaybackMetadata, PlaybackError>;
    fn play(&mut self);
    fn pause(&mut self);
    fn seek_output(&mut self, t_sec: f64) -> Result<(), PlaybackError>;
    fn output_position(&self) -> f64;
    fn output_duration(&self) -> f64;
    fn is_playing(&self) -> bool;
}

#[derive(Debug, thiserror::Error)]
pub enum PlaybackError {
    #[error("not implemented: {0}")]
    NotImplemented(&'static str),
    #[error("media error: {0}")]
    Media(String),
}

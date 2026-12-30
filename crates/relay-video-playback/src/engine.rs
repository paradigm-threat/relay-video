use relay_video_core::project::Project;
use std::path::PathBuf;

/// Open a single media file (plain playback).
pub struct MediaOpenRequest {
    pub path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct PlaybackMetadata {
    pub duration_sec: f64,
    pub width: u32,
    pub height: u32,
}

pub trait PlaybackEngine {
    fn open(&mut self, source: &MediaOpenRequest) -> Result<PlaybackMetadata, PlaybackError>;
    fn open_fanedit(
        &mut self,
        project: &Project,
        project_dir: &PathBuf,
    ) -> Result<PlaybackMetadata, PlaybackError>;
    fn play(&mut self) -> Result<(), PlaybackError>;
    fn pause(&mut self);
    /// Advance output playhead when playing (logical clock until decode lands).
    fn tick(&mut self, dt_sec: f64);
    fn seek_output(&mut self, t_sec: f64) -> Result<(), PlaybackError>;
    fn output_position(&self) -> f64;
    fn output_duration(&self) -> f64;
    fn is_playing(&self) -> bool;
}

#[derive(Debug, thiserror::Error)]
pub enum PlaybackError {
    #[error("transitions must be rendered before playback")]
    StalePatches,
    #[error("not implemented: {0}")]
    NotImplemented(&'static str),
    #[error("media error: {0}")]
    Media(String),
}

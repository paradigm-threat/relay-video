//! Subprocess `ffprobe` / `ffmpeg` helpers (no libav link required).

use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use thiserror::Error;

#[derive(Debug, Clone)]
pub struct FfprobeResult {
    pub duration_sec: f64,
    pub width: u32,
    pub height: u32,
    pub video_codec: String,
    pub audio_codec: Option<String>,
}

#[derive(Debug, Error)]
pub enum FfmpegCliError {
    #[error("ffmpeg CLI not found on PATH")]
    FfmpegNotFound,
    #[error("ffprobe CLI not found on PATH")]
    FfprobeNotFound,
    #[error("command failed: {0}")]
    CommandFailed(String),
    #[error("parse: {0}")]
    Parse(String),
}

pub fn ffmpeg_on_path() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn ffprobe_on_path() -> bool {
    Command::new("ffprobe")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn ffprobe_media(path: &Path) -> Result<FfprobeResult, FfmpegCliError> {
    if !ffprobe_on_path() {
        return Err(FfmpegCliError::FfprobeNotFound);
    }
    if !path.exists() {
        return Err(FfmpegCliError::CommandFailed(format!(
            "missing file {}",
            path.display()
        )));
    }
    let t0 = Instant::now();
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration:stream=codec_type,codec_name,width,height",
            "-of",
            "json",
            path.to_str()
                .ok_or_else(|| FfmpegCliError::Parse("non-utf8 path".into()))?,
        ])
        .output()
        .map_err(|e| FfmpegCliError::CommandFailed(e.to_string()))?;
    if !out.status.success() {
        return Err(FfmpegCliError::CommandFailed(
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ));
    }
    let result = parse_ffprobe_json(&out.stdout);
    if let Ok(ref pr) = result {
        tracing::debug!(
            path = %path.display(),
            duration_sec = pr.duration_sec,
            width = pr.width,
            height = pr.height,
            video_codec = %pr.video_codec,
            elapsed_ms = t0.elapsed().as_millis(),
            "ffprobe"
        );
    }
    result
}

#[derive(Deserialize)]
struct FfprobeJson {
    format: Option<FfFormat>,
    streams: Option<Vec<FfStream>>,
}

#[derive(Deserialize)]
struct FfFormat {
    duration: Option<String>,
}

#[derive(Deserialize)]
struct FfStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
}

fn parse_ffprobe_json(bytes: &[u8]) -> Result<FfprobeResult, FfmpegCliError> {
    let j: FfprobeJson =
        serde_json::from_slice(bytes).map_err(|e| FfmpegCliError::Parse(e.to_string()))?;
    let duration_sec = j
        .format
        .and_then(|f| f.duration)
        .and_then(|d| d.parse().ok())
        .unwrap_or(0.0);
    let mut width = 0u32;
    let mut height = 0u32;
    let mut video_codec = "unknown".to_string();
    let mut audio_codec = None;
    if let Some(streams) = j.streams {
        for s in streams {
            match s.codec_type.as_deref() {
                Some("video") if width == 0 => {
                    width = s.width.unwrap_or(0);
                    height = s.height.unwrap_or(0);
                    if let Some(c) = s.codec_name {
                        video_codec = c;
                    }
                }
                Some("audio") if audio_codec.is_none() => {
                    audio_codec = s.codec_name;
                }
                _ => {}
            }
        }
    }
    Ok(FfprobeResult {
        duration_sec,
        width,
        height,
        video_codec,
        audio_codec,
    })
}

/// Generate a short H.264/AAC test clip (lavfi testsrc + sine).
pub fn generate_noise_source(out: &Path, duration_sec: f64) -> Result<(), FfmpegCliError> {
    if !ffmpeg_on_path() {
        return Err(FfmpegCliError::FfmpegNotFound);
    }
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| FfmpegCliError::CommandFailed(e.to_string()))?;
    }
    let dur = format!("{duration_sec:.3}");
    let status = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            &format!("testsrc=duration={dur}:size=320x240:rate=24"),
            "-f",
            "lavfi",
            "-i",
            &format!("sine=frequency=440:duration={dur}"),
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
            out.to_str()
                .ok_or_else(|| FfmpegCliError::Parse("non-utf8 path".into()))?,
        ])
        .status()
        .map_err(|e| FfmpegCliError::CommandFailed(e.to_string()))?;
    if !status.success() {
        return Err(FfmpegCliError::CommandFailed(
            "ffmpeg noise source failed".into(),
        ));
    }
    Ok(())
}

pub fn run_ffmpeg(args: &[&str]) -> Result<(), FfmpegCliError> {
    if !ffmpeg_on_path() {
        return Err(FfmpegCliError::FfmpegNotFound);
    }
    let t0 = Instant::now();
    tracing::debug!(args = ?args, "ffmpeg command");
    let status = Command::new("ffmpeg")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-y")
        .args(args)
        .status()
        .map_err(|e| FfmpegCliError::CommandFailed(e.to_string()))?;
    let elapsed_ms = t0.elapsed().as_millis();
    if !status.success() {
        tracing::warn!(elapsed_ms, args = ?args, "ffmpeg failed");
        return Err(FfmpegCliError::CommandFailed(format!(
            "ffmpeg {:?}",
            args
        )));
    }
    tracing::debug!(elapsed_ms, "ffmpeg completed");
    Ok(())
}

/// Extract one RGBA video frame at `time_sec` via ffmpeg CLI (no libav link).
pub fn ffmpeg_frame_rgba(path: &Path, time_sec: f64) -> Result<(u32, u32, Vec<u8>), FfmpegCliError> {
    if !ffmpeg_on_path() {
        return Err(FfmpegCliError::FfmpegNotFound);
    }
    let probe = ffprobe_media(path)?;
    if probe.width == 0 || probe.height == 0 {
        return Err(FfmpegCliError::Parse("no video stream".into()));
    }
    let ts = format!("{time_sec:.6}");
    let t0 = Instant::now();
    let out = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-ss",
            &ts,
            "-i",
            path.to_str()
                .ok_or_else(|| FfmpegCliError::Parse("non-utf8 path".into()))?,
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "pipe:1",
        ])
        .output()
        .map_err(|e| FfmpegCliError::CommandFailed(e.to_string()))?;
    if !out.status.success() {
        return Err(FfmpegCliError::CommandFailed(
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ));
    }
    let expected = (probe.width as usize) * (probe.height as usize) * 4;
    if out.stdout.len() != expected {
        return Err(FfmpegCliError::Parse(format!(
            "expected {expected} rgba bytes, got {}",
            out.stdout.len()
        )));
    }
    tracing::debug!(
        path = %path.display(),
        time_sec,
        width = probe.width,
        height = probe.height,
        elapsed_ms = t0.elapsed().as_millis(),
        "ffmpeg frame extract"
    );
    Ok((probe.width, probe.height, out.stdout))
}

pub fn patch_is_media_file(path: &Path) -> bool {
    match ffprobe_media(path) {
        Ok(p) => p.duration_sec > 0.0,
        Err(e) => {
            tracing::debug!(path = %path.display(), error = %e, "patch media check failed");
            false
        }
    }
}

pub fn which_ffmpeg() -> Option<PathBuf> {
    which::which("ffmpeg").ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn ffprobe_cli_roundtrip() {
        if !ffmpeg_on_path() || !ffprobe_on_path() {
            eprintln!("skip ffprobe_cli_roundtrip: ffmpeg not on PATH");
            return;
        }
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("noise.mkv");
        generate_noise_source(&src, 2.0).unwrap();
        let pr = ffprobe_media(&src).unwrap();
        assert!(pr.duration_sec > 1.5 && pr.duration_sec < 2.5);
        assert_eq!(pr.width, 320);
        assert_eq!(pr.height, 240);
        assert_eq!(pr.video_codec, "h264");
        assert!(pr.audio_codec.is_some());
    }
}

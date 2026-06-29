//! Runtime hardware / toolchain readiness for playback and render.

use crate::ffmpeg_cli::{ffmpeg_on_path, ffprobe_on_path};
use serde::{Deserialize, Serialize};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HardwareReport {
    pub ffmpeg_cli: bool,
    pub ffprobe_cli: bool,
    pub libav_feature: bool,
    pub vainfo: Option<bool>,
    pub ffmpeg_hwaccels: Vec<String>,
    pub ready_for_cli_render: bool,
    pub ready_for_libav_render: bool,
}

impl HardwareReport {
    pub fn probe() -> Self {
        let ffmpeg_cli = ffmpeg_on_path();
        let ffprobe_cli = ffprobe_on_path();
        let vainfo = probe_vainfo();
        let ffmpeg_hwaccels = probe_hwaccels();
        let libav_feature = cfg!(feature = "libav");
        Self {
            ready_for_cli_render: ffmpeg_cli && ffprobe_cli,
            ready_for_libav_render: libav_feature,
            ffmpeg_cli,
            ffprobe_cli,
            libav_feature,
            vainfo,
            ffmpeg_hwaccels,
        }
    }

    pub fn is_playback_ready(&self) -> bool {
        self.ffprobe_cli || self.libav_feature
    }
}

fn probe_vainfo() -> Option<bool> {
    let status = Command::new("vainfo")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    Some(status.success())
}

fn probe_hwaccels() -> Vec<String> {
    if !ffmpeg_on_path() {
        return Vec::new();
    }
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-hwaccels"])
        .output();
    let Ok(out) = out else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_report_serializes() {
        let r = HardwareReport::probe();
        let j = serde_json::to_string(&r).unwrap();
        let back: HardwareReport = serde_json::from_str(&j).unwrap();
        assert_eq!(r, back);
    }

    #[test]
    fn cli_render_ready_when_ffmpeg_present() {
        let r = HardwareReport::probe();
        if r.ffmpeg_cli && r.ffprobe_cli {
            assert!(r.ready_for_cli_render);
            assert!(r.is_playback_ready());
        }
    }
}

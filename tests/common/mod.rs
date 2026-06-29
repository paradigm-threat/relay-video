//! Shared helpers for workspace integration tests.

use relay_video_core::ffmpeg_cli;
use relay_video_core::project::{JoinSpec, Project, Span};
use relay_video_core::segment::JoinTransition;
use std::path::{Path, PathBuf};

pub fn require_ffmpeg() -> bool {
    if !ffmpeg_cli::ffmpeg_on_path() || !ffmpeg_cli::ffprobe_on_path() {
        eprintln!("SKIP: ffmpeg/ffprobe not on PATH");
        return false;
    }
    true
}

pub fn noise_source(dir: &Path, name: &str, duration_sec: f64) -> PathBuf {
    let p = dir.join(name);
    ffmpeg_cli::generate_noise_source(&p, duration_sec).expect("generate noise source");
    p
}

pub fn two_span_dip_project(source: &Path) -> Project {
    let dur = ffmpeg_cli::ffprobe_media(source).unwrap().duration_sec;
    let mid = dur / 2.0;
    let mut p = Project::new("e2e-noise", source.display().to_string());
    p.spans = vec![
        Span {
            id: "a".into(),
            source_in: 0.0,
            source_out: mid - 0.5,
            join_after: Some(JoinSpec {
                kind: JoinTransition::VideoDipBlack,
                fade_sec: Some(0.35),
                audio_asset: None,
            }),
        },
        Span {
            id: "b".into(),
            source_in: mid + 0.5,
            source_out: dur,
            join_after: None,
        },
    ];
    p
}

//! Playback diagnostics and structured logging.

use relay_video_core::compile::compile_project;
use relay_video_core::project::Project;
use relay_video_core::segment::SegmentKind;
use std::path::Path;

pub const DECODE_BACKEND: &str = "ffmpeg @640px + async wgpu upload (play) / single-frame (scrub)";

pub fn log_open_diagnostics(project: &Project, project_dir: &Path) {
    let compiled = compile_project(project);
    let source = Path::new(&project.source.path);
    let source_exists = source.exists();
    tracing::info!(
        project_dir = %project_dir.display(),
        title = %project.title,
        spans = project.spans.len(),
        recipes = compiled.recipes.len(),
        output_duration_sec = compiled.timeline.output_duration_sec(),
        source = %project.source.path,
        source_exists,
        decode_backend = DECODE_BACKEND,
        "project open diagnostics"
    );
    if !source_exists {
        tracing::warn!(
            source = %project.source.path,
            "source file missing — video decode will fail when wired"
        );
    } else if relay_video_core::ffprobe_on_path() {
        match relay_video_core::ffprobe_media(source) {
            Ok(p) => tracing::info!(
                duration_sec = p.duration_sec,
                width = p.width,
                height = p.height,
                video_codec = %p.video_codec,
                audio_codec = ?p.audio_codec,
                "source probe ok"
            ),
            Err(e) => tracing::warn!(error = %e, "source ffprobe failed"),
        }
    }
    for recipe in &compiled.recipes {
        let patch = project_dir.join(&recipe.relative_path);
        let ok = relay_video_core::patch_is_media_file(&patch);
        if ok {
            tracing::debug!(join_id = %recipe.join_id, path = %patch.display(), "patch ok");
        } else {
            tracing::warn!(
                join_id = %recipe.join_id,
                path = %patch.display(),
                "patch missing or invalid media"
            );
        }
    }
}

pub fn log_play_diagnostics(project: &Project, project_dir: &Path, position_sec: f64) {
    let compiled = compile_project(project);
    let event = compiled.timeline.event_at(position_sec);
    match event {
        Some(e) => {
            let detail = match e.kind {
                SegmentKind::Source => format!(
                    "source {:.1}–{:.1}s",
                    e.source_in_sec.unwrap_or(0.0),
                    e.source_out_sec.unwrap_or(0.0)
                ),
                SegmentKind::VideoPatch | SegmentKind::AudioPatch | SegmentKind::AvPatch => {
                    format!("patch {:?}", e.patch_path)
                }
                SegmentKind::SeekJoin => "seek join".into(),
            };
            tracing::info!(
                position_sec,
                event_id = %e.id,
                kind = ?e.kind,
                detail = %detail,
                decode_backend = DECODE_BACKEND,
                "playback tick — no video surface (decode not wired)"
            );
        }
        None => tracing::warn!(
            position_sec,
            output_duration = compiled.timeline.output_duration_sec(),
            "playback position outside timeline events"
        ),
    }
    let _ = project_dir;
}

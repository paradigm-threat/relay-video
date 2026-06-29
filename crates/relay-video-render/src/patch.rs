use crate::ffmpeg_bake::bake_patch_ffmpeg;
use relay_video_core::compile::PatchRecipe;
use relay_video_core::ffmpeg_cli::{self, FfmpegCliError};
use relay_video_core::project::Project;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PatchError {
    #[error("cancelled")]
    Cancelled,
    #[error("libav not enabled — build with --features libav")]
    NoLibav,
    #[error("encode: {0}")]
    Encode(String),
    #[error("ffmpeg: {0}")]
    Ffmpeg(#[from] FfmpegCliError),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

/// Bake a transition patch to disk (same output used for preview and save).
pub fn bake_patch(project: &Project, recipe: &PatchRecipe, out: &Path) -> Result<(), PatchError> {
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }

    #[cfg(feature = "libav")]
    {
        if let Err(e) = bake_patch_libav(project, recipe, out) {
            tracing::warn!("libav bake failed ({e}), trying ffmpeg CLI");
        } else {
            return Ok(());
        }
    }

    if ffmpeg_cli::ffmpeg_on_path() && ffmpeg_cli::ffprobe_on_path() {
        let source = Path::new(&project.source.path);
        let probe = if source.exists() {
            ffmpeg_cli::ffprobe_media(source).map_err(PatchError::Ffmpeg)?
        } else {
            tracing::warn!(
                source = %project.source.path,
                "source missing; using default probe dimensions for patch bake"
            );
            ffmpeg_cli::FfprobeResult {
                duration_sec: 0.0,
                width: 320,
                height: 240,
                video_codec: "h264".into(),
                audio_codec: Some("aac".into()),
            }
        };
        if recipe.kind.needs_patch() {
            tracing::debug!(
                join_id = %recipe.join_id,
                backend = "ffmpeg_cli",
                out = %out.display(),
                "baking patch"
            );
            return bake_patch_ffmpeg(project, recipe, out, &probe).map_err(PatchError::Ffmpeg);
        }
    }

    tracing::warn!(
        join_id = %recipe.join_id,
        backend = "json_stub",
        out = %out.display(),
        "ffmpeg unavailable or transition needs no media; writing stub"
    );
    bake_patch_stub(project, recipe, out)
}

fn bake_patch_stub(project: &Project, recipe: &PatchRecipe, out: &Path) -> Result<(), PatchError> {
    let meta = serde_json::json!({
        "stub": true,
        "recipe_hash": recipe.recipe_hash,
        "join_id": recipe.join_id,
        "kind": format!("{:?}", recipe.kind),
        "source": project.source.path,
        "fade_sec": recipe.fade_sec,
    });
    std::fs::write(
        out,
        serde_json::to_string(&meta).map_err(|e| PatchError::Encode(e.to_string()))?,
    )?;
    Ok(())
}

#[cfg(feature = "libav")]
fn bake_patch_libav(project: &Project, recipe: &PatchRecipe, out: &Path) -> Result<(), PatchError> {
    use ffmpeg_next as ffmpeg;
    ffmpeg::init().map_err(|e| PatchError::Encode(e.to_string()))?;
    let _ = project;
    let _ = recipe;
    let _ = out;
    Err(PatchError::Encode("libav patch graph not yet implemented".into()))
}

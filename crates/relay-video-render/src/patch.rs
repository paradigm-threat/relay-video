use relay_video_core::compile::PatchRecipe;
use relay_video_core::project::Project;
use std::io::Write;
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
        return bake_patch_libav(project, recipe, out);
    }

    #[cfg(not(feature = "libav"))]
    {
        bake_patch_stub(project, recipe, out)
    }
}

#[cfg(not(feature = "libav"))]
fn bake_patch_stub(project: &Project, recipe: &PatchRecipe, out: &Path) -> Result<(), PatchError> {
    // Deterministic placeholder until libav dev packages are installed.
    // Contains recipe metadata for verification; replaced by real encode with --features libav.
    let meta = serde_json::json!({
        "stub": true,
        "recipe_hash": recipe.recipe_hash,
        "join_id": recipe.join_id,
        "kind": format!("{:?}", recipe.kind),
        "source": project.source.path,
        "fade_sec": recipe.fade_sec,
    });
    let mut f = std::fs::File::create(out)?;
    writeln!(f, "{}", serde_json::to_string(&meta).map_err(|e| PatchError::Encode(e.to_string()))?)?;
    Ok(())
}

#[cfg(feature = "libav")]
fn bake_patch_libav(project: &Project, recipe: &PatchRecipe, out: &Path) -> Result<(), PatchError> {
    use ffmpeg_next as ffmpeg;

    ffmpeg::init().map_err(|e| PatchError::Encode(e.to_string()))?;
    // Phase 2: full filter graph crossfade / dip from source paths.
    // For now write stub if graph not implemented.
    let _ = project;
    let _ = recipe;
    let _ = out;
    Err(PatchError::Encode("libav patch graph not yet implemented".into()))
}

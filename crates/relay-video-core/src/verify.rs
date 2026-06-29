use crate::compile::{compile_project, is_playback_ready, stale_join_ids};
use crate::ffmpeg_cli::patch_is_media_file;
use crate::project::Project;
use crate::stamps::RenderStamps;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum VerifyError {
    #[error("missing project.json in {0}")]
    MissingProject(PathBuf),
    #[error("invalid project.json: {0}")]
    InvalidProject(String),
    #[error("missing stamps/render.lock — run Save and render")]
    MissingStamps,
    #[error("stale patches for joins: {0}")]
    StalePatches(String),
    #[error("patch file missing: {0}")]
    MissingPatch(PathBuf),
    #[error("patch is not valid media: {0}")]
    InvalidPatch(PathBuf),
    #[error("io: {0}")]
    Io(String),
}

/// Verify on-disk project matches compiled recipes and patch files exist.
pub fn verify_project_dir(project_dir: &Path) -> Result<(), VerifyError> {
    let project_path = project_dir.join("project.json");
    if !project_path.is_file() {
        return Err(VerifyError::MissingProject(project_dir.to_path_buf()));
    }
    let raw = std::fs::read_to_string(&project_path)
        .map_err(|e| VerifyError::Io(e.to_string()))?;
    let project = Project::from_json(&raw)
        .map_err(|e| VerifyError::InvalidProject(e.to_string()))?;

    let compiled = compile_project(&project);
    if compiled.recipes.is_empty() {
        return Ok(());
    }

    let stamps_path = project_dir.join("stamps/render.lock");
    if !stamps_path.is_file() {
        return Err(VerifyError::MissingStamps);
    }
    let stamps = RenderStamps::load(&stamps_path).map_err(|e| VerifyError::Io(e.to_string()))?;

    if !is_playback_ready(&compiled.recipes, &stamps) {
        let ids = stale_join_ids(&compiled.recipes, &stamps);
        return Err(VerifyError::StalePatches(ids.join(", ")));
    }

    for recipe in &compiled.recipes {
        let patch = project_dir.join(&recipe.relative_path);
        if !patch.is_file() {
            return Err(VerifyError::MissingPatch(patch));
        }
        if !patch_is_media_file(&patch) {
            return Err(VerifyError::InvalidPatch(patch));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{JoinSpec, Span};
    use crate::segment::JoinTransition;
    use tempfile::TempDir;

    #[test]
    fn verify_hard_cut_project_ok_without_stamps() {
        let dir = TempDir::new().unwrap();
        let p = Project::new("t", "/x.mkv");
        std::fs::write(dir.path().join("project.json"), p.to_json_pretty().unwrap()).unwrap();
        verify_project_dir(dir.path()).unwrap();
    }

    #[test]
    fn verify_stale_without_stamps() {
        let dir = TempDir::new().unwrap();
        let mut p = Project::new("t", "/x.mkv");
        p.spans = vec![
            Span {
                id: "a".into(),
                source_in: 0.0,
                source_out: 1.0,
                join_after: Some(JoinSpec {
                    kind: JoinTransition::VideoDipBlack,
                    fade_sec: Some(0.3),
                    audio_asset: None,
                }),
            },
            Span {
                id: "b".into(),
                source_in: 2.0,
                source_out: 3.0,
                join_after: None,
            },
        ];
        std::fs::write(dir.path().join("project.json"), p.to_json_pretty().unwrap()).unwrap();
        assert_eq!(verify_project_dir(dir.path()), Err(VerifyError::MissingStamps));
    }
}

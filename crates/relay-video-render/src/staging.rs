//! Staging workspace for atomic save (patches rendered off-repo until commit).

use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const STAGING_DIR: &str = ".relay-video/staging";

#[derive(Debug, Error)]
pub enum StagingError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

pub fn staging_root(project_dir: &Path) -> PathBuf {
    project_dir.join(STAGING_DIR)
}

pub fn reset_staging(project_dir: &Path) -> Result<(), StagingError> {
    let root = staging_root(project_dir);
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(root.join("patches"))?;
    fs::create_dir_all(root.join("stamps"))?;
    Ok(())
}

pub fn discard_staging(project_dir: &Path) -> Result<(), StagingError> {
    let root = staging_root(project_dir);
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    Ok(())
}

pub fn has_staging(project_dir: &Path) -> bool {
    staging_root(project_dir).exists()
}

/// Promote staged artifacts into the live project directory.
pub fn commit_staging(project_dir: &Path) -> Result<(), StagingError> {
    let staging = staging_root(project_dir);
    if !staging.exists() {
        return Ok(());
    }

    let stag_patches = staging.join("patches");
    if stag_patches.is_dir() {
        let live = project_dir.join("patches");
        fs::create_dir_all(&live)?;
        for entry in fs::read_dir(&stag_patches)? {
            let entry = entry?;
            let dest = live.join(entry.file_name());
            if dest.exists() {
                fs::remove_file(&dest)?;
            }
            fs::rename(entry.path(), &dest)?;
        }
    }

    for rel in ["project.json", "timeline.json"] {
        promote_file(&staging, project_dir, rel)?;
    }
    promote_file(&staging, project_dir, "stamps/render.lock")?;

    fs::remove_dir_all(&staging)?;
    tracing::info!(project_dir = %project_dir.display(), "staging committed");
    Ok(())
}

fn promote_file(staging: &Path, project_dir: &Path, rel: &str) -> Result<(), StagingError> {
    let src = staging.join(rel);
    if !src.is_file() {
        return Ok(());
    }
    let dest = project_dir.join(rel);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if dest.exists() {
        fs::remove_file(&dest)?;
    }
    fs::rename(src, dest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn staging_roundtrip() {
        let dir = TempDir::new().unwrap();
        reset_staging(dir.path()).unwrap();
        let patch = staging_root(dir.path()).join("patches/v-test.mkv");
        fs::write(&patch, b"data").unwrap();
        fs::write(staging_root(dir.path()).join("project.json"), b"{}").unwrap();
        commit_staging(dir.path()).unwrap();
        assert!(dir.path().join("patches/v-test.mkv").exists());
        assert!(!has_staging(dir.path()));
    }
}

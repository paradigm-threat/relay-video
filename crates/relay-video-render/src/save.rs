use crate::patch::bake_patch;
use crate::staging::{commit_staging, reset_staging, staging_root};
use relay_video_core::compile::{
    compile_project, kdenlive_export_hash, write_timeline, COMPILER_VERSION,
};
use relay_video_core::project::Project;
use relay_video_core::stamps::{PatchStamp, RenderStamps};
use relay_video_core::PatchRecipe;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use thiserror::Error;

#[derive(Debug, Clone)]
pub enum SaveProgress {
    PatchStart { join_id: String },
    PatchDone { join_id: String },
}

#[derive(Debug, Clone)]
pub struct SaveOptions {
    pub export_kdenlive: bool,
    pub export_melt: bool,
}

impl Default for SaveOptions {
    fn default() -> Self {
        Self {
            export_kdenlive: false,
            export_melt: false,
        }
    }
}

#[derive(Debug)]
pub struct SaveReport {
    pub patches_rendered: usize,
    pub kdenlive_written: bool,
}

#[derive(Debug, Error)]
pub enum SaveError {
    #[error("render cancelled")]
    Cancelled,
    #[error("render failed for {join_id}: {message}")]
    RenderFailed { join_id: String, message: String },
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("staging: {0}")]
    Staging(#[from] crate::staging::StagingError),
}

pub struct SaveTransaction<'a> {
    pub project_dir: &'a Path,
    pub project: &'a Project,
    pub edit_generation: u64,
    pub opts: SaveOptions,
    pub should_abort: Box<dyn Fn() -> bool + 'a>,
    pub on_progress: Option<Arc<dyn Fn(SaveProgress) + Send + Sync>>,
}

impl<'a> SaveTransaction<'a> {
    pub fn execute(self) -> Result<SaveReport, SaveError> {
        let t0 = Instant::now();
        tracing::info!(
            project_dir = %self.project_dir.display(),
            edit_generation = self.edit_generation,
            stale_check = true,
            "save transaction begin"
        );

        std::fs::create_dir_all(self.project_dir.join("patches"))?;
        std::fs::create_dir_all(self.project_dir.join("stamps"))?;
        reset_staging(self.project_dir)?;
        let work = staging_root(self.project_dir);

        let compile_t0 = Instant::now();
        let compiled = compile_project(self.project);
        write_timeline(&work.join("timeline.json"), &compiled.timeline)?;
        tracing::debug!(
            recipes = compiled.recipes.len(),
            output_duration_sec = compiled.timeline.output_duration_sec(),
            compile_ms = compile_t0.elapsed().as_millis(),
            "compiled project"
        );

        let stamps_path = work.join("stamps/render.lock");
        let live_stamps_path = self.project_dir.join("stamps/render.lock");
        let mut stamps = RenderStamps::load(&live_stamps_path).unwrap_or_else(|_| RenderStamps {
            schema: RenderStamps::SCHEMA.into(),
            compiler_version: COMPILER_VERSION.into(),
            edit_generation: 0,
            kdenlive_hash: None,
            melt_hash: None,
            patches: Default::default(),
        });

        let stale: Vec<&PatchRecipe> = compiled
            .recipes
            .iter()
            .filter(|r| {
                stamps
                    .patches
                    .get(&r.join_id)
                    .map(|s| s.recipe_hash != r.recipe_hash)
                    .unwrap_or(true)
            })
            .collect();

        tracing::info!(
            stale_patches = stale.len(),
            total_recipes = compiled.recipes.len(),
            "patch render queue"
        );

        let mut rendered = 0usize;
        for recipe in stale {
            if (self.should_abort)() {
                tracing::warn!(
                    rendered_so_far = rendered,
                    cancelled_at = %recipe.join_id,
                    "save transaction cancelled"
                );
                return Err(SaveError::Cancelled);
            }
            if let Some(ref cb) = self.on_progress {
                cb(SaveProgress::PatchStart {
                    join_id: recipe.join_id.clone(),
                });
            }
            let out = work.join(&recipe.relative_path);
            let patch_t0 = Instant::now();
            bake_patch(self.project, recipe, &out).map_err(|e| {
                tracing::error!(
                    join_id = %recipe.join_id,
                    kind = ?recipe.kind,
                    out = %out.display(),
                    elapsed_ms = patch_t0.elapsed().as_millis(),
                    error = %e,
                    "patch bake failed"
                );
                SaveError::RenderFailed {
                    join_id: recipe.join_id.clone(),
                    message: e.to_string(),
                }
            })?;
            tracing::info!(
                join_id = %recipe.join_id,
                kind = ?recipe.kind,
                out = %out.display(),
                recipe_hash = %recipe.recipe_hash,
                elapsed_ms = patch_t0.elapsed().as_millis(),
                "patch baked"
            );
            stamps.patches.insert(
                recipe.join_id.clone(),
                PatchStamp {
                    recipe_hash: recipe.recipe_hash.clone(),
                    relative_path: recipe.relative_path.clone(),
                    rendered_at: chrono_now(),
                },
            );
            rendered += 1;
            if let Some(ref cb) = self.on_progress {
                cb(SaveProgress::PatchDone {
                    join_id: recipe.join_id.clone(),
                });
            }
        }

        if self.opts.export_kdenlive || self.project.export.kdenlive {
            let kh = kdenlive_export_hash(self.project, &compiled.timeline);
            if stamps.kdenlive_hash.as_deref() != Some(&kh) {
                if (self.should_abort)() {
                    return Err(SaveError::Cancelled);
                }
                let path = work.join("export.kdenlive");
                crate::export::write_kdenlive_stub(&path, self.project, &compiled.timeline)?;
                stamps.kdenlive_hash = Some(kh);
            }
        }

        stamps.edit_generation = self.edit_generation;
        stamps.compiler_version = COMPILER_VERSION.into();
        stamps.save(&stamps_path)?;

        let project_path = work.join("project.json");
        std::fs::write(project_path, self.project.to_json_pretty()?)?;

        commit_staging(self.project_dir)?;

        tracing::info!(
            patches_rendered = rendered,
            total_ms = t0.elapsed().as_millis(),
            "save transaction complete"
        );

        Ok(SaveReport {
            patches_rendered: rendered,
            kdenlive_written: stamps.kdenlive_hash.is_some(),
        })
    }
}

fn chrono_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}.{:03}", d.as_secs(), d.subsec_millis())
}

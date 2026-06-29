use crate::patch::bake_patch;
use relay_video_core::compile::{
    compile_project, kdenlive_export_hash, write_timeline, COMPILER_VERSION,
};
use relay_video_core::project::Project;
use relay_video_core::stamps::{PatchStamp, RenderStamps};
use relay_video_core::PatchRecipe;
use std::path::Path;
use thiserror::Error;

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
}

pub struct SaveTransaction<'a> {
    pub project_dir: &'a Path,
    pub project: &'a Project,
    pub edit_generation: u64,
    pub opts: SaveOptions,
    pub should_abort: Box<dyn Fn() -> bool + 'a>,
}

impl<'a> SaveTransaction<'a> {
    pub fn execute(self) -> Result<SaveReport, SaveError> {
        std::fs::create_dir_all(self.project_dir.join("patches"))?;
        std::fs::create_dir_all(self.project_dir.join("stamps"))?;

        let compiled = compile_project(self.project);
        let timeline_path = self.project_dir.join("timeline.json");
        write_timeline(&timeline_path, &compiled.timeline)?;

        let stamps_path = self.project_dir.join("stamps/render.lock");
        let mut stamps = RenderStamps::load(&stamps_path).unwrap_or_else(|_| RenderStamps {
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

        let mut rendered = 0usize;
        for recipe in stale {
            if (self.should_abort)() {
                return Err(SaveError::Cancelled);
            }
            let out = self.project_dir.join(&recipe.relative_path);
            bake_patch(self.project, recipe, &out).map_err(|e| SaveError::RenderFailed {
                join_id: recipe.join_id.clone(),
                message: e.to_string(),
            })?;
            stamps.patches.insert(
                recipe.join_id.clone(),
                PatchStamp {
                    recipe_hash: recipe.recipe_hash.clone(),
                    relative_path: recipe.relative_path.clone(),
                    rendered_at: chrono_now(),
                },
            );
            rendered += 1;
        }

        if self.opts.export_kdenlive || self.project.export.kdenlive {
            let kh = kdenlive_export_hash(self.project, &compiled.timeline);
            if stamps.kdenlive_hash.as_deref() != Some(&kh) {
                if (self.should_abort)() {
                    return Err(SaveError::Cancelled);
                }
                let path = self.project_dir.join("export.kdenlive");
                crate::export::write_kdenlive_stub(&path, self.project, &compiled.timeline)?;
                stamps.kdenlive_hash = Some(kh);
            }
        }

        stamps.edit_generation = self.edit_generation;
        stamps.compiler_version = COMPILER_VERSION.into();
        stamps.save(&stamps_path)?;

        let project_path = self.project_dir.join("project.json");
        std::fs::write(project_path, self.project.to_json_pretty()?)?;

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

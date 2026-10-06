//! Patch / join render readiness for the UI.

use relay_video_core::compile::{compile_project, PatchRecipe};
use relay_video_core::stamps::RenderStamps;
use relay_video_core::{patch_is_media_file, project::Project};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchUiState {
    /// No patch required (hard cut).
    None,
    /// On disk and recipe hash matches.
    Ready,
    /// Needs render before playback.
    Stale,
    /// Currently baking in background save.
    Rendering,
    /// Bake failed or media invalid.
    Error,
}

#[derive(Debug, Clone)]
pub struct JoinPatchStatus {
    pub join_id: String,
    pub kind: String,
    pub state: PatchUiState,
}

pub fn join_patch_statuses(
    project: &Project,
    project_dir: &Path,
    rendering_join: Option<&str>,
) -> Vec<JoinPatchStatus> {
    let compiled = compile_project(project);
    let stamps = RenderStamps::load(&project_dir.join("stamps/render.lock")).ok();
    compiled
        .recipes
        .iter()
        .map(|r| {
            let state = patch_state(project_dir, r, stamps.as_ref(), rendering_join);
            JoinPatchStatus {
                join_id: r.join_id.clone(),
                kind: format!("{:?}", r.kind),
                state,
            }
        })
        .collect()
}

fn patch_state(
    project_dir: &Path,
    recipe: &PatchRecipe,
    stamps: Option<&RenderStamps>,
    rendering_join: Option<&str>,
) -> PatchUiState {
    if let Some(id) = rendering_join {
        if id == recipe.join_id {
            return PatchUiState::Rendering;
        }
    }
    let Some(stamps) = stamps else {
        return PatchUiState::Stale;
    };
    let Some(stamp) = stamps.patches.get(&recipe.join_id) else {
        return PatchUiState::Stale;
    };
    if stamp.recipe_hash != recipe.recipe_hash {
        return PatchUiState::Stale;
    }
    let path = project_dir.join(&recipe.relative_path);
    if patch_is_media_file(&path) {
        PatchUiState::Ready
    } else {
        PatchUiState::Error
    }
}

pub fn color_for(state: PatchUiState) -> egui::Color32 {
    match state {
        PatchUiState::None => egui::Color32::from_gray(120),
        PatchUiState::Ready => egui::Color32::from_rgb(80, 200, 120),
        PatchUiState::Stale => egui::Color32::from_rgb(255, 200, 80),
        PatchUiState::Rendering => egui::Color32::from_rgb(100, 180, 255),
        PatchUiState::Error => egui::Color32::from_rgb(255, 140, 140),
    }
}

pub fn label_for(state: PatchUiState) -> &'static str {
    match state {
        PatchUiState::None => "—",
        PatchUiState::Ready => "ready",
        PatchUiState::Stale => "stale",
        PatchUiState::Rendering => "rendering",
        PatchUiState::Error => "error",
    }
}

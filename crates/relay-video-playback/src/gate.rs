use relay_video_core::compile::{compile_project, is_playback_ready, stale_join_ids};
use relay_video_core::project::Project;
use relay_video_core::stamps::RenderStamps;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackGateState {
    /// All spans and patches ready — full timeline play allowed.
    Ready,
    /// Hard-cut-only edits — can play without patches.
    ReadyHardCutsOnly,
    /// One or more joins need rendered patches.
    StalePatches { join_ids: Vec<String> },
    /// No project loaded.
    Idle,
}

#[derive(Debug)]
pub struct PlaybackGate;

impl PlaybackGate {
    pub fn evaluate(project: &Project, stamps_path: &Path) -> PlaybackGateState {
        let compiled = compile_project(project);
        if compiled.recipes.is_empty() {
            return PlaybackGateState::ReadyHardCutsOnly;
        }
        let stamps = match RenderStamps::load(stamps_path) {
            Ok(s) => s,
            Err(_) => {
                return PlaybackGateState::StalePatches {
                    join_ids: compiled.recipes.iter().map(|r| r.join_id.clone()).collect(),
                };
            }
        };
        if is_playback_ready(&compiled.recipes, &stamps) {
            PlaybackGateState::Ready
        } else {
            PlaybackGateState::StalePatches {
                join_ids: stale_join_ids(&compiled.recipes, &stamps),
            }
        }
    }

    pub fn can_play_full_timeline(state: &PlaybackGateState) -> bool {
        matches!(
            state,
            PlaybackGateState::Ready | PlaybackGateState::ReadyHardCutsOnly
        )
    }
}

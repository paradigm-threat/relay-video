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

#[cfg(test)]
mod tests {
    use super::*;
    use relay_video_core::project::{JoinSpec, Project, Span};
    use relay_video_core::segment::JoinTransition;
    use relay_video_core::stamps::{PatchStamp, RenderStamps};
    use tempfile::TempDir;

    #[test]
    fn gate_idle_hard_cuts_only() {
        let p = Project::new("t", "/x.mkv");
        let dir = TempDir::new().unwrap();
        assert_eq!(
            PlaybackGate::evaluate(&p, &dir.path().join("stamps/render.lock")),
            PlaybackGateState::ReadyHardCutsOnly
        );
        assert!(PlaybackGate::can_play_full_timeline(
            &PlaybackGateState::ReadyHardCutsOnly
        ));
    }

    #[test]
    fn gate_stale_without_stamps() {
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
        let dir = TempDir::new().unwrap();
        match PlaybackGate::evaluate(&p, &dir.path().join("stamps/render.lock")) {
            PlaybackGateState::StalePatches { join_ids } => {
                assert_eq!(join_ids.len(), 1);
            }
            other => panic!("expected stale, got {other:?}"),
        }
        assert!(!PlaybackGate::can_play_full_timeline(
            &PlaybackGateState::StalePatches {
                join_ids: vec!["x".into()],
            }
        ));
    }

    #[test]
    fn gate_ready_when_stamps_match() {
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
        let compiled = compile_project(&p);
        let recipe = &compiled.recipes[0];
        let dir = TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("stamps")).unwrap();
        let mut stamps = RenderStamps {
            schema: RenderStamps::SCHEMA.into(),
            compiler_version: "x".into(),
            edit_generation: 1,
            kdenlive_hash: None,
            melt_hash: None,
            patches: Default::default(),
        };
        stamps.patches.insert(
            recipe.join_id.clone(),
            PatchStamp {
                recipe_hash: recipe.recipe_hash.clone(),
                relative_path: recipe.relative_path.clone(),
                rendered_at: "test".into(),
            },
        );
        stamps
            .save(&dir.path().join("stamps/render.lock"))
            .unwrap();
        assert_eq!(
            PlaybackGate::evaluate(&p, &dir.path().join("stamps/render.lock")),
            PlaybackGateState::Ready
        );
    }
}

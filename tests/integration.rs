mod common;

use relay_video_core::HardwareReport;
use relay_video_core::compile::{compile_project, is_playback_ready};
use relay_video_core::project::{JoinSpec, Project, Span};
use relay_video_core::segment::JoinTransition;
use relay_video_core::stamps::RenderStamps;
use relay_video_playback::gate::{PlaybackGate, PlaybackGateState};
use relay_video_render::save::{SaveOptions, SaveTransaction};
use tempfile::TempDir;

#[test]
fn hardware_readiness_report() {
    let r = HardwareReport::probe();
    println!("{}", serde_json::to_string_pretty(&r).unwrap());
    if common::require_ffmpeg() {
        assert!(r.ffmpeg_cli);
        assert!(r.ready_for_cli_render);
        assert!(r.is_playback_ready());
    }
}

#[test]
fn e2e_save_render_real_patch_media() {
    if !common::require_ffmpeg() {
        return;
    }
    let dir = TempDir::new().unwrap();
    let src = common::noise_source(dir.path(), "source.mkv", 4.0);
    let project = common::two_span_dip_project(&src);

    let report = SaveTransaction {
        project_dir: dir.path(),
        project: &project,
        edit_generation: 1,
        opts: SaveOptions::default(),
        should_abort: Box::new(|| false),
        on_progress: None,
    }
    .execute()
    .expect("save transaction");

    assert_eq!(report.patches_rendered, 1);

    let compiled = compile_project(&project);
    let stamps = RenderStamps::load(&dir.path().join("stamps/render.lock")).unwrap();
    assert!(is_playback_ready(&compiled.recipes, &stamps));

    let patch_path = dir.path().join(&compiled.recipes[0].relative_path);
    assert!(relay_video_core::patch_is_media_file(&patch_path));

    assert!(matches!(
        PlaybackGate::evaluate(&project, &dir.path().join("stamps/render.lock")),
        PlaybackGateState::Ready
    ));

    relay_video_core::verify_project_dir(dir.path()).expect("verify after save");
}

#[test]
fn e2e_stale_gate_before_save() {
    if !common::require_ffmpeg() {
        return;
    }
    let dir = TempDir::new().unwrap();
    let src = common::noise_source(dir.path(), "source.mkv", 3.0);
    let project = common::two_span_dip_project(&src);

    assert!(matches!(
        PlaybackGate::evaluate(&project, &dir.path().join("stamps/render.lock")),
        PlaybackGateState::StalePatches { .. }
    ));
}

#[test]
fn e2e_save_cancel_aborts_without_stamps() {
    if !common::require_ffmpeg() {
        return;
    }
    let dir = TempDir::new().unwrap();
    let src = common::noise_source(dir.path(), "source.mkv", 3.0);
    let project = common::two_span_dip_project(&src);

    let err = SaveTransaction {
        project_dir: dir.path(),
        project: &project,
        edit_generation: 1,
        opts: SaveOptions::default(),
        should_abort: Box::new(|| true),
        on_progress: None,
    }
    .execute()
    .expect_err("cancelled save");

    assert!(matches!(
        err,
        relay_video_render::save::SaveError::Cancelled
    ));
    assert!(!dir.path().join("stamps/render.lock").exists());
}

#[test]
fn e2e_stub_save_when_no_patch_needed() {
    let dir = TempDir::new().unwrap();
    let mut p = Project::new("hard", "/nonexistent.mkv");
    p.spans = vec![
        Span {
            id: "a".into(),
            source_in: 0.0,
            source_out: 10.0,
            join_after: Some(JoinSpec {
                kind: JoinTransition::HardCut,
                fade_sec: None,
                audio_asset: None,
            }),
        },
        Span {
            id: "b".into(),
            source_in: 20.0,
            source_out: 30.0,
            join_after: None,
        },
    ];
    let report = SaveTransaction {
        project_dir: dir.path(),
        project: &p,
        edit_generation: 1,
        opts: SaveOptions::default(),
        should_abort: Box::new(|| false),
        on_progress: None,
    }
    .execute()
    .unwrap();
    assert_eq!(report.patches_rendered, 0);
    assert!(dir.path().join("project.json").exists());
    assert!(dir.path().join("timeline.json").exists());
}

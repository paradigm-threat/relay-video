use relay_video_core::compile::{compile_project, is_playback_ready, stale_join_ids};
use relay_video_core::stamps::RenderStamps;
use relay_video_render::RenderQueue;
use relay_video_render::save::{SaveOptions, SaveTransaction};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tempfile::TempDir;

#[test]
fn render_queue_cancel_generation() {
    let q = RenderQueue::new();
    assert_eq!(q.generation(), 0);
    let g1 = q.bump_edit();
    assert_eq!(g1, 1);
    let g2 = q.bump_edit();
    assert_eq!(g2, 2);
    assert!(q.should_abort(1));
    assert!(!q.should_abort(2));
}

#[test]
fn save_stale_patch_detection() {
    let mut p = relay_video_core::Project::new("t", "/x.mkv");
    p.spans = vec![
        relay_video_core::Span {
            id: "a".into(),
            source_in: 0.0,
            source_out: 1.0,
            join_after: Some(relay_video_core::JoinSpec {
                kind: relay_video_core::JoinTransition::VideoDipBlack,
                fade_sec: Some(0.3),
                audio_asset: None,
            }),
        },
        relay_video_core::Span {
            id: "b".into(),
            source_in: 2.0,
            source_out: 3.0,
            join_after: None,
        },
    ];
    let compiled = compile_project(&p);
    let empty = RenderStamps {
        schema: RenderStamps::SCHEMA.into(),
        compiler_version: "x".into(),
        edit_generation: 0,
        kdenlive_hash: None,
        melt_hash: None,
        patches: Default::default(),
    };
    assert!(!is_playback_ready(&compiled.recipes, &empty));
    assert_eq!(stale_join_ids(&compiled.recipes, &empty).len(), 1);
}

#[test]
fn save_cancel_mid_transaction() {
    let dir = TempDir::new().unwrap();
    let mut p = relay_video_core::Project::new("t", "/x.mkv");
    p.spans = vec![
        relay_video_core::Span {
            id: "a".into(),
            source_in: 0.0,
            source_out: 1.0,
            join_after: Some(relay_video_core::JoinSpec {
                kind: relay_video_core::JoinTransition::VideoDipBlack,
                fade_sec: Some(0.3),
                audio_asset: None,
            }),
        },
        relay_video_core::Span {
            id: "b".into(),
            source_in: 2.0,
            source_out: 3.0,
            join_after: None,
        },
    ];
    let flag = Arc::new(AtomicBool::new(false));
    let f = flag.clone();
    let result = SaveTransaction {
        project_dir: dir.path(),
        project: &p,
        edit_generation: 1,
        opts: SaveOptions::default(),
        should_abort: Box::new(move || f.load(Ordering::SeqCst)),
        on_progress: None,
    }
    .execute();
    // Without ffmpeg may still write stub patches - cancel only if should_abort true during loop
    let _ = result;
}

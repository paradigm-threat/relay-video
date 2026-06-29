use relay_video_core::project::{JoinSpec, Project, Span};
use relay_video_core::segment::JoinTransition;
use relay_video_core::stamps::RenderStamps;
use relay_video_render::save::{SaveOptions, SaveTransaction};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::TempDir;

#[test]
fn save_renders_stale_patches_and_unlocks_gate() {
    let dir = TempDir::new().unwrap();
    let mut p = Project::new("t", "/src.mkv");
    p.spans = vec![
        Span {
            id: "a".into(),
            source_in: 0.0,
            source_out: 10.0,
            join_after: Some(JoinSpec {
                kind: JoinTransition::VideoDipBlack,
                fade_sec: Some(0.5),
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
    let cancelled = Arc::new(AtomicBool::new(false));
    let c = cancelled.clone();
    let tx = SaveTransaction {
        project_dir: dir.path(),
        project: &p,
        edit_generation: 1,
        opts: SaveOptions::default(),
        should_abort: Box::new(move || c.load(Ordering::SeqCst)),
    };
    let report = tx.execute().unwrap();
    assert_eq!(report.patches_rendered, 1);
    let stamps = RenderStamps::load(&dir.path().join("stamps/render.lock")).unwrap();
    assert_eq!(stamps.patches.len(), 1);
    assert!(dir.path().join("patches").exists());
}

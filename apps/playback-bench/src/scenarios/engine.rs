//! VirtualDemuxEngine poll loop over a real FanEdit project.

use crate::report::{tick_log, BenchResult};
use relay_video_core::project::Project;
use relay_video_playback::{PlaybackEngine, VirtualDemuxEngine};
use std::path::Path;
use std::time::{Duration, Instant};

pub fn run(project_dir: &Path, duration: Duration, min_fps: f64) -> Result<BenchResult, String> {
    if !project_dir.is_dir() {
        return Err(format!("project dir not found: {}", project_dir.display()));
    }
    let json_path = project_dir.join("project.json");
    if !json_path.is_file() {
        return Err(format!("missing project.json in {}", project_dir.display()));
    }

    let raw = std::fs::read_to_string(&json_path).map_err(|e| e.to_string())?;
    let project = Project::from_json(&raw).map_err(|e| e.to_string())?;

    eprintln!(
        "engine: {} ({}s bench)",
        project_dir.display(),
        duration.as_secs()
    );

    let mut engine = VirtualDemuxEngine::default();
    engine
        .load_project(&project, project_dir)
        .map_err(|e| e.to_string())?;
    engine.play().map_err(|e| e.to_string())?;

    let poll_interval = Duration::from_micros(16_667);
    let t0 = Instant::now();
    let mut frames = 0u64;
    let mut polls = 0u64;
    let mut last_fv = 0u64;
    let mut last_report = Instant::now();

    while t0.elapsed() < duration {
        engine.poll_stream();
        polls += 1;
        let fv = engine.frame_version();
        if fv > last_fv {
            frames += 1;
            last_fv = fv;
        }
        std::thread::sleep(poll_interval);
        if last_report.elapsed().as_secs_f64() >= 2.0 {
            tick_log("engine", t0.elapsed().as_secs_f64(), frames, polls);
            last_report = Instant::now();
        }
    }

    Ok(BenchResult {
        scenario: "engine",
        frames,
        polls,
        elapsed: t0.elapsed(),
        min_fps,
    })
}

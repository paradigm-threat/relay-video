//! Structured benchmark reporting (stdout + debug NDJSON).

use relay_video_playback::agent_log;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Fail,
}

#[derive(Debug)]
pub struct BenchResult {
    pub scenario: &'static str,
    pub frames: u64,
    pub polls: u64,
    pub elapsed: Duration,
    pub min_fps: f64,
}

impl BenchResult {
    pub fn fps(&self) -> f64 {
        self.frames as f64 / self.elapsed.as_secs_f64().max(0.001)
    }

    pub fn verdict(&self) -> Verdict {
        if self.fps() >= self.min_fps {
            Verdict::Pass
        } else {
            Verdict::Fail
        }
    }

    pub fn print_summary(&self) {
        let fps = self.fps();
        let elapsed_s = self.elapsed.as_secs_f64();
        let status = match self.verdict() {
            Verdict::Pass => "PASS",
            Verdict::Fail => "FAIL",
        };
        eprintln!(
            "[{status}] {}: {fps:.1} fps ({frames} frames, {polls} polls, {elapsed_s:.1}s, min {min:.1})",
            self.scenario,
            frames = self.frames,
            polls = self.polls,
            min = self.min_fps,
        );
        agent_log(
            "bench-app",
            "ALL",
            "playback-bench:summary",
            self.scenario,
            &format!(
                r#"{{"scenario":"{}","fps":{fps:.2},"frames":{},"polls":{},"elapsed_s":{elapsed_s:.2},"min_fps":{},"status":"{status}"}}"#,
                self.scenario, self.frames, self.polls, self.min_fps
            ),
        );
    }
}

pub fn tick_log(scenario: &str, elapsed_s: f64, frames: u64, polls: u64) {
    let fps = frames as f64 / elapsed_s.max(0.001);
    eprintln!("  [{elapsed_s:.1}s] {scenario}: {fps:.1} fps ({frames} frames, {polls} polls)");
    agent_log(
        "bench-app",
        "tick",
        "playback-bench:tick",
        scenario,
        &format!(
            r#"{{"scenario":"{scenario}","fps":{fps:.2},"frames":{frames},"polls":{polls},"elapsed_s":{elapsed_s:.2}}}"#
        ),
    );
}

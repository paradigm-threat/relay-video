//! Headless playback benchmarks against real FanEdit media.

mod fixtures;
mod gpu_ctx;
mod report;
mod scenarios;

use clap::{Parser, ValueEnum};
use fixtures::{resolve_mkv, resolve_project};
use report::{BenchResult, Verdict};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Scenario {
    Stream,
    Engine,
    Gpu,
    Pipeline,
    All,
}

#[derive(Parser)]
#[command(
    name = "relay-video-playback-bench",
    about = "Headless playback benchmarks on real MKV / FanEdit projects (no egui)"
)]
struct Cli {
    #[arg(value_enum, default_value_t = Scenario::All)]
    scenario: Scenario,

    #[arg(long)]
    mkv: Option<PathBuf>,

    #[arg(long)]
    project: Option<PathBuf>,

    #[arg(long, default_value_t = 10)]
    seconds: u64,

    #[arg(long, default_value_t = 20.0)]
    min_fps: f64,

    #[arg(long, default_value_t = 0.0)]
    start_sec: f64,

    #[arg(long)]
    paths: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let mkv = resolve_mkv(cli.mkv.as_deref());
    let project = resolve_project(cli.project.as_deref());
    let duration = Duration::from_secs(cli.seconds);

    if cli.paths {
        println!("mkv: {}", mkv.display());
        println!("project: {}", project.display());
        return ExitCode::SUCCESS;
    }

    eprintln!(
        "relay-video-playback-bench — {}s, min {:.1} fps",
        cli.seconds, cli.min_fps
    );
    eprintln!("  mkv: {}", mkv.display());
    eprintln!("  project: {}", project.display());

    let scenarios: Vec<RunFn> = match cli.scenario {
        Scenario::Stream => vec![run_stream],
        Scenario::Engine => vec![run_engine],
        Scenario::Gpu => vec![run_gpu],
        Scenario::Pipeline => vec![run_pipeline],
        Scenario::All => vec![run_stream, run_engine, run_gpu, run_pipeline],
    };

    let mut results: Vec<BenchResult> = Vec::new();
    let mut failed = false;

    for run in scenarios {
        match run(&mkv, &project, duration, cli.start_sec, cli.min_fps) {
            Ok(r) => {
                r.print_summary();
                if r.verdict() == Verdict::Fail {
                    failed = true;
                }
                results.push(r);
            }
            Err(e) => {
                eprintln!("ERROR: {e}");
                failed = true;
            }
        }
    }

    if results.is_empty() && failed {
        return ExitCode::from(2);
    }

    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

type RunFn = fn(&PathBuf, &PathBuf, Duration, f64, f64) -> Result<BenchResult, String>;

fn run_stream(
    mkv: &PathBuf,
    _project: &PathBuf,
    duration: Duration,
    start_sec: f64,
    min_fps: f64,
) -> Result<BenchResult, String> {
    scenarios::stream::run(mkv, duration, start_sec, min_fps)
}

fn run_engine(
    _mkv: &PathBuf,
    project: &PathBuf,
    duration: Duration,
    _start_sec: f64,
    min_fps: f64,
) -> Result<BenchResult, String> {
    scenarios::engine::run(project, duration, min_fps.min(18.0))
}

fn run_gpu(
    mkv: &PathBuf,
    _project: &PathBuf,
    duration: Duration,
    start_sec: f64,
    min_fps: f64,
) -> Result<BenchResult, String> {
    scenarios::gpu::run(mkv, duration, start_sec, min_fps)
}

fn run_pipeline(
    mkv: &PathBuf,
    _project: &PathBuf,
    duration: Duration,
    start_sec: f64,
    min_fps: f64,
) -> Result<BenchResult, String> {
    scenarios::pipeline::run(mkv, duration, start_sec, min_fps)
}

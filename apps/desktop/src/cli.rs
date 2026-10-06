//! Command-line arguments.

use std::path::PathBuf;

#[derive(Debug, Default)]
pub struct LaunchOptions {
    /// Project directory or path to `project.json`.
    pub open: Option<PathBuf>,
    /// Hide editor chrome — video + transport only (perf debugging).
    pub playback_only: bool,
}

pub fn parse() -> LaunchOptions {
    let mut open = None;
    let mut playback_only = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                eprintln!(
                    "relay-video-desktop [OPTIONS] [PROJECT_DIR|project.json]\n\
                     \n\
                     Open a fan-edit project on launch. If no project.json exists,\n\
                     imports from the primary .kdenlive in the directory.\n\
                     \n\
                     Options:\n\
                       --playback-only   Minimal UI (video + transport) for perf debugging\n"
                );
                std::process::exit(0);
            }
            "--playback-only" => playback_only = true,
            s if s.starts_with('-') => {
                eprintln!("unknown option: {s}");
                std::process::exit(2);
            }
            s => open = Some(PathBuf::from(s)),
        }
    }
    LaunchOptions {
        open,
        playback_only,
    }
}

pub fn resolve_project_dir(path: PathBuf) -> PathBuf {
    if path.file_name().and_then(|n| n.to_str()) == Some("project.json") {
        path.parent()
            .map(PathBuf::from)
            .unwrap_or(path)
    } else {
        path
    }
}

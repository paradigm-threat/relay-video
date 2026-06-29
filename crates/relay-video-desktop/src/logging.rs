//! Dual logging: stderr (human) + log file (debugging).

use std::path::PathBuf;
use tracing_subscriber::{fmt, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

pub struct LogGuard {
    _worker: tracing_appender::non_blocking::WorkerGuard,
    pub log_path: PathBuf,
}

pub fn init() -> LogGuard {
    let log_dir = log_directory();
    let _ = std::fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("relay-video.log");

    let file_appender = tracing_appender::rolling::never(&log_dir, "relay-video.log");
    let (file_writer, worker) = tracing_appender::non_blocking(file_appender);

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        EnvFilter::new(
            "relay_video_desktop=info,\
             relay_video_core=info,\
             relay_video_render=info,\
             relay_video_playback=info,\
             wgpu=warn,\
             egui=warn",
        )
    });

    tracing_subscriber::registry()
        .with(filter)
        .with(
            fmt::layer()
                .with_target(true)
                .with_thread_ids(false)
                .with_writer(std::io::stderr),
        )
        .with(
            fmt::layer()
                .with_target(true)
                .with_ansi(false)
                .with_writer(file_writer),
        )
        .init();

    LogGuard {
        _worker: worker,
        log_path,
    }
}

fn log_directory() -> PathBuf {
    if let Ok(dir) = std::env::var("RELAY_VIDEO_LOG_DIR") {
        return PathBuf::from(dir);
    }
    dirs::cache_dir()
        .or_else(dirs::data_local_dir)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("relay-video")
        .join("logs")
}

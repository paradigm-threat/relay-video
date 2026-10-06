//! Default Spirited Away paths — override with `--mkv` / `--project` or env vars.

use std::path::{Path, PathBuf};

pub const DEFAULT_MKV: &str = "/home/ari/Videos/FanEditRender/Spirited Away (2001) - Kid friendly/ Spirited Away~Sen to Chihiro no Kamikakushi (720p Blu-ray 8bit Dual Audio) [NoobSubs] [FAE6635D].mkv";

pub const DEFAULT_PROJECT: &str =
    "/home/ari/Videos/FanEdits/KidFriendly/Spirited Away (2001) - Kid friendly";

pub fn resolve_mkv(cli: Option<&Path>) -> PathBuf {
    cli.map(Path::to_path_buf)
        .or_else(|| std::env::var("RELAY_VIDEO_BENCH_MKV").ok().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(DEFAULT_MKV))
}

pub fn resolve_project(cli: Option<&Path>) -> PathBuf {
    cli.map(Path::to_path_buf)
        .or_else(|| {
            std::env::var("RELAY_VIDEO_BENCH_PROJECT")
                .ok()
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| PathBuf::from(DEFAULT_PROJECT))
}

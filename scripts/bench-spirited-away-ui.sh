#!/usr/bin/env bash
# Minimal egui window playing Spirited Away — isolates UI vs headless pipeline.
set -euo pipefail
cd "$(dirname "$0")/.."

SECONDS="${1:-10}"
cargo build -p relay-video-playback-bench --release --bin relay-video-playback-bench-ui -q
exec ./target/release/relay-video-playback-bench-ui --seconds "$SECONDS"

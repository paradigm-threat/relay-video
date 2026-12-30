#!/usr/bin/env bash
# Headless Spirited Away playback benchmarks (no desktop app).
set -euo pipefail
cd "$(dirname "$0")/.."

SECONDS="${1:-10}"
SCENARIO="${2:-all}"

cargo build -p relay-video-playback-bench --release -q
exec ./target/release/relay-video-playback-bench "$SCENARIO" --seconds "$SECONDS"

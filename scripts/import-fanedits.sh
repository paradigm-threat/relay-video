#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="${1:-/home/ari/Videos/FanEdits}"
cargo run -q -p relay-video-core --bin relay-video-import -- --write --fanedits-root "$ROOT"

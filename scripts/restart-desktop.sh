#!/usr/bin/env bash
# Rebuild and restart relay-video-desktop with an optional project path.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

pkill -f 'target/.*/relay-video-desktop' 2>/dev/null || true
sleep 0.3

cargo build -p relay-video-desktop --release

PROJECT="${1:-}"
BIN="$ROOT/target/release/relay-video-desktop"
if [[ -n "$PROJECT" ]]; then
  nohup "$BIN" "$PROJECT" >/tmp/relay-video-desktop.log 2>&1 &
else
  nohup "$BIN" >/tmp/relay-video-desktop.log 2>&1 &
fi
echo "Started relay-video-desktop (pid $!) — log: /tmp/relay-video-desktop.log"

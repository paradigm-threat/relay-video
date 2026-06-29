#!/usr/bin/env bash
# Verify project patches match recipes (git pre-commit hook candidate).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PROJECT_DIR="${1:-.}"
cd "$ROOT"
if [[ ! -f "$PROJECT_DIR/project.json" ]]; then
  echo "no project.json in $PROJECT_DIR" >&2
  exit 1
fi
cargo run -q -p relay-video-core --bin relay-video-verify -- "$PROJECT_DIR"

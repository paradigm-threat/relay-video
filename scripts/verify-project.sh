#!/usr/bin/env bash
# Verify project patches match recipes (future git pre-commit hook).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PROJECT_DIR="${1:-.}"
cd "$PROJECT_DIR"
if [[ ! -f project.json ]]; then
  echo "no project.json in $PROJECT_DIR" >&2
  exit 1
fi
cargo run -p relay-video-desktop --quiet -- --verify "$PROJECT_DIR" 2>/dev/null || {
  echo "verify: run 'Save and render' in relay-video-desktop to sync patches" >&2
  exit 1
}

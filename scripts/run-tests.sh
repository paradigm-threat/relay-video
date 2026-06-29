#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
echo "=== relay-video test suite ==="
cargo test --workspace 2>&1
echo ""
echo "=== hardware readiness ==="
cargo test -p relay-video-integration-tests hardware_readiness_report -- --nocapture 2>&1 | tail -20

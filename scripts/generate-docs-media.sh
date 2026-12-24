#!/usr/bin/env bash
# Render the audit scenes from the in-memory egui tests to target/audit/.
# Needs a working wgpu device (lavapipe in the dev container / CI image).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

SQYRE_AUDIT=1 cargo test -p sqyre-ui -p sqyre-app -- --nocapture

echo "Done: target/audit/"

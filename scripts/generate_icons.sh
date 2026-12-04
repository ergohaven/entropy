#!/usr/bin/env bash
# Keep the task icons entrypoint; every platform derives from one PNG source.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
exec python3 "$ROOT/scripts/generate_icons.py"

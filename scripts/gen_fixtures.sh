#!/usr/bin/env bash
# Regenerates the generated test fixtures (STEP + mesh) with the freshly built CLI.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
BIN="${1:-target/debug/mechanical3d}"
OUT="tests/fixtures"
mkdir -p "$OUT"

# A 30 mm cube → cube.step + cube.stl / .obj / .ply / .3mf
cat > "$OUT/cube.json" <<'JSON'
{
  "name": "cube",
  "unit": "mm",
  "density_g_cm3": 7.85,
  "solid": { "op": "box", "min": [0, 0, 0], "max": [30, 30, 30] }
}
JSON
"$BIN" create --recipe "$OUT/cube.json" -o "$OUT/cube.step" --mesh "$OUT/cube.stl" --json > /dev/null
"$BIN" mesh "$OUT/cube.step" -o "$OUT/cube.obj" > /dev/null
"$BIN" mesh "$OUT/cube.step" -o "$OUT/cube.ply" > /dev/null
"$BIN" mesh "$OUT/cube.step" -o "$OUT/cube.3mf" > /dev/null

# Built-in demo mounting plate → mounting_plate.step
"$BIN" create --example -o "$OUT/mounting_plate.step" > /dev/null

ls -l "$OUT"

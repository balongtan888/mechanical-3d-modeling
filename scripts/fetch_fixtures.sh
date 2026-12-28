#!/usr/bin/env bash
# Download the binary SLDPRT test fixture (CC0, cadmpeg corpus) into tests/fixtures.
# Binary fixtures are not stored in git history via text-only API pushes, so CI
# and local test runs fetch the upstream original instead.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$ROOT/tests/fixtures/plane_front_blind.SLDPRT"

if [ -s "$DEST" ]; then
  echo "fixture already present: $DEST ($(wc -c < "$DEST") bytes)"
  exit 0
fi

MIRRORS=(
  "https://raw.githubusercontent.com/cadmpeg/cadmpeg/main/corpus/sldprt/Pair1/plane_front_blind.SLDPRT"
  "https://github.com/cadmpeg/cadmpeg/raw/main/corpus/sldprt/Pair1/plane_front_blind.SLDPRT"
  "https://cdn.jsdelivr.net/gh/cadmpeg/cadmpeg@main/corpus/sldprt/Pair1/plane_front_blind.SLDPRT"
  "https://fastly.jsdelivr.net/gh/cadmpeg/cadmpeg@main/corpus/sldprt/Pair1/plane_front_blind.SLDPRT"
)

mkdir -p "$(dirname "$DEST")"
TMP="$DEST.part"
rm -f "$TMP"

for URL in "${MIRRORS[@]}"; do
  echo "fetching $URL"
  if curl -fL --silent --show-error \
      --connect-timeout 20 --max-time 120 \
      --retry 2 --retry-delay 2 \
      -o "$TMP" "$URL"; then
    SIZE="$(wc -c < "$TMP" | tr -d ' ')"
    if [ "$SIZE" -ge 1000 ]; then
      mv "$TMP" "$DEST"
      echo "downloaded $SIZE bytes -> $DEST"
      exit 0
    fi
    echo "mirror returned only $SIZE bytes, trying next"
  else
    echo "mirror failed (exit $?), trying next"
  fi
  rm -f "$TMP"
done

echo "error: could not download the SLDPRT fixture from any mirror" >&2
exit 1

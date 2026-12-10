#!/usr/bin/env bash
# Build a complete macOS .icns file from a single square PNG.
#
# Usage: scripts/make-icns.sh <source.png> <output.icns>
set -euo pipefail

SRC="${1:?usage: make-icns.sh <source.png> <output.icns>}"
OUT="${2:?usage: make-icns.sh <source.png> <output.icns>}"

if [ ! -f "$SRC" ]; then
    echo "error: icon source not found: $SRC" >&2
    exit 1
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# Normalise to the macOS template once: 1024 canvas, 824 artwork, soft shadow.
MASTER="$WORK/AppIcon-1024.png"
swift "$ROOT/scripts/make-app-icon.swift" "$SRC" "$MASTER" >/dev/null

ICONSET="$WORK/AppIcon.iconset"
mkdir -p "$ICONSET"

# iconutil expects these exact names. Each image is rendered directly from the
# 1024 master at the requested size so Retina variants are crisp.
emit() {
    local size="$1" name="$2"
    sips -s format png -z "$size" "$size" "$MASTER" --out "$ICONSET/$name" >/dev/null
}

emit 16   icon_16x16.png
emit 32   icon_16x16@2x.png
emit 32   icon_32x32.png
emit 64   icon_32x32@2x.png
emit 128  icon_128x128.png
emit 256  icon_128x128@2x.png
emit 256  icon_256x256.png
emit 512  icon_256x256@2x.png
emit 512  icon_512x512.png
emit 1024 icon_512x512@2x.png

mkdir -p "$(dirname "$OUT")"
iconutil -c icns "$ICONSET" -o "$OUT"
echo "icon: $OUT"

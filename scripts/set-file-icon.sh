#!/usr/bin/env bash
# Give a DMG (or any file) the same custom icon as the app.
#
# Usage: scripts/set-file-icon.sh <icon.icns> <target-file>
#
# macOS shows a generic disk-image icon for a .dmg unless the file carries its
# own icon resource. `sips -i` builds that resource from a PNG, `Rez` appends
# it to the target and `SetFile -a C` marks the file as having a custom icon.
set -euo pipefail

if [ $# -ne 2 ]; then
    echo "usage: $0 <icon.icns> <target-file>" >&2
    exit 2
fi

ICNS="$1"
TARGET="$2"

if [ ! -f "$ICNS" ]; then
    echo "error: missing icon: $ICNS" >&2
    exit 1
fi
if [ ! -f "$TARGET" ]; then
    echo "error: missing target: $TARGET" >&2
    exit 1
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

sips -s format png "$ICNS" --out "$TMP_DIR/icon.png" >/dev/null
sips -i "$TMP_DIR/icon.png" >/dev/null
DeRez -only icns "$TMP_DIR/icon.png" > "$TMP_DIR/icon.rsrc"
Rez -append "$TMP_DIR/icon.rsrc" -o "$TARGET"
SetFile -a C "$TARGET"

#!/usr/bin/env bash
# Sign-check, notarize, and staple a Developer ID build.
#
# Usage:
#   APPLE_ID=... APPLE_TEAM_ID=... APPLE_APP_PASSWORD=... \
#     scripts/notarize.sh "dist/Emerald Note.app" dist/EmeraldNote-1.0.0.dmg
#
# APPLE_APP_PASSWORD must be an app-specific password (not the account
# password). This script only runs when those credentials are available; an
# unsigned/ad-hoc build must never be described as notarized.
set -euo pipefail

APP="${1:?usage: notarize.sh <Emerald Note.app> [dmg]}"
DMG="${2:-}"

: "${APPLE_ID:?APPLE_ID is required}"
: "${APPLE_TEAM_ID:?APPLE_TEAM_ID is required}"
: "${APPLE_APP_PASSWORD:?APPLE_APP_PASSWORD is required}"

[ -d "$APP" ] || { echo "error: app not found: $APP" >&2; exit 1; }

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

echo "==> Verifying Developer ID signature"
codesign --verify --deep --strict --verbose=2 "$APP"

echo "==> Notarizing app"
APP_ZIP="$WORK/EmeraldNote.zip"
ditto -c -k --keepParent "$APP" "$APP_ZIP"
xcrun notarytool submit "$APP_ZIP" \
    --apple-id "$APPLE_ID" \
    --team-id "$APPLE_TEAM_ID" \
    --password "$APPLE_APP_PASSWORD" \
    --wait

echo "==> Stapling app"
xcrun stapler staple "$APP"
xcrun stapler validate "$APP"

if [ -n "$DMG" ]; then
    # Rebuild the DMG after stapling the app so the distributed copy contains
    # the stapled bundle, then notarize and staple the DMG itself.
    echo "==> Rebuilding DMG from stapled app"
    rm -f "$DMG"
    hdiutil create \
        -volname "Emerald Note" \
        -srcfolder "$APP" \
        -ov -format UDZO \
        "$DMG" >/dev/null

    echo "==> Notarizing DMG"
    xcrun notarytool submit "$DMG" \
        --apple-id "$APPLE_ID" \
        --team-id "$APPLE_TEAM_ID" \
        --password "$APPLE_APP_PASSWORD" \
        --wait
    echo "==> Stapling DMG"
    xcrun stapler staple "$DMG"
    xcrun stapler validate "$DMG"
fi

echo "==> Gatekeeper assessment"
spctl --assess --type execute --verbose=2 "$APP"
echo "==> Notarization complete"

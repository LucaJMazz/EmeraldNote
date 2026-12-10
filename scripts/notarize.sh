#!/usr/bin/env bash
# Sign-check, notarize, and staple a Developer ID build.
#
# Usage:
#   APPLE_ID=... APPLE_TEAM_ID=... APPLE_APP_PASSWORD=... \
#     SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" \
#     scripts/notarize.sh "dist/Emerald Note.app" dist/EmeraldNote-1.0.0.dmg
#
#   # App-only (no DMG):
#   APPLE_ID=... APPLE_TEAM_ID=... APPLE_APP_PASSWORD=... \
#     scripts/notarize.sh "dist/Emerald Note.app"
#
# APPLE_APP_PASSWORD must be an app-specific password (not the account
# password). When a DMG is supplied, the DMG is signed and notarized in place,
# so the custom background, icon positions, and Applications shortcut are
# preserved. Without a DMG, the app is zipped, notarized, and stapled.
#
# This script only runs when those credentials are available; an unsigned or
# ad-hoc build must never be described as notarized.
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

if [ -n "$DMG" ]; then
    [ -f "$DMG" ] || { echo "error: DMG not found: $DMG" >&2; exit 1; }

    if [ -n "${SIGN_IDENTITY:-}" ] && [ "$SIGN_IDENTITY" != "-" ]; then
        echo "==> Signing DMG"
        codesign --force --timestamp --sign "$SIGN_IDENTITY" "$DMG"
        codesign --verify --verbose=2 "$DMG"
    fi

    echo "==> Notarizing DMG"
    xcrun notarytool submit "$DMG" \
        --apple-id "$APPLE_ID" \
        --team-id "$APPLE_TEAM_ID" \
        --password "$APPLE_APP_PASSWORD" \
        --wait

    echo "==> Stapling DMG"
    xcrun stapler staple "$DMG"
    xcrun stapler validate "$DMG"
else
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
fi

echo "==> Gatekeeper assessment"
spctl --assess --type execute --verbose=2 "$APP"
echo "==> Notarization complete"

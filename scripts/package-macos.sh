#!/usr/bin/env bash
# Build a self-contained macOS .app bundle for EmeraldNote.
#
# The bundle embeds all fonts and icons in the binary (see build.rs), copies the
# app icon, and optionally embeds the official Sparkle framework plus a small
# Swift bridge for auto-updates.
#
# Usage:
#   scripts/package-macos.sh [options]
#
# Options:
#   --version <semver>       Bundle version (default: Cargo.toml version)
#   --build <number>         CFBundleVersion (default: derived from version)
#   --arch native|arm64|x86_64|universal
#                            Architecture(s) to build (default: native)
#   --output <dir>           Output directory (default: ./dist)
#   --sign-identity <id>     codesign identity; "-" means ad-hoc (default: "-")
#   --sparkle-dir <dir>      Directory containing Sparkle.framework and bin/
#   --no-sparkle             Skip Sparkle even if --sparkle-dir is given
#   --dmg                    Also create a compressed DMG
#   --min-macos <version>    LSMinimumSystemVersion (default: 12.0)
#
# Environment overrides:
#   SU_PUBLIC_ED_KEY         Sparkle EdDSA public key (base64)
#   SU_FEED_URL              Stable HTTPS appcast URL
#   COPYRIGHT                NSHumanReadableCopyright
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION=""
BUILD=""
ARCH="native"
OUT_DIR="$ROOT/dist"
SIGN_IDENTITY="-"
SPARKLE_DIR=""
WITH_SPARKLE=1
MAKE_DMG=0
MIN_MACOS="${MACOSX_DEPLOYMENT_TARGET:-12.0}"

# This public key is safe to commit. The matching private key lives only in
# GitHub Actions secrets (SPARKLE_PRIVATE_KEY) and never in the repository.
PUBLIC_ED_KEY="${SU_PUBLIC_ED_KEY:-JvvXLvL+sd1T95c4gonCy6qEe+DG+AubB5DpF6KYaeQ=}"
FEED_URL="${SU_FEED_URL:-https://github.com/LucaJMazz/EmeraldNote/releases/latest/download/appcast.xml}"
COPYRIGHT="${COPYRIGHT:-Copyright © 2026 Luca Mazzanti. All rights reserved.}"

usage() {
    sed -n '2,32p' "$0" | sed 's/^# \{0,1\}//'
    exit "${1:-0}"
}

while [ $# -gt 0 ]; do
    case "$1" in
        --version)      VERSION="$2"; shift 2 ;;
        --build)        BUILD="$2"; shift 2 ;;
        --arch)         ARCH="$2"; shift 2 ;;
        --output)       OUT_DIR="$2"; shift 2 ;;
        --sign-identity) SIGN_IDENTITY="$2"; shift 2 ;;
        --sparkle-dir)  SPARKLE_DIR="$2"; shift 2 ;;
        --no-sparkle)   WITH_SPARKLE=0; shift ;;
        --dmg)          MAKE_DMG=1; shift ;;
        --min-macos)    MIN_MACOS="$2"; shift 2 ;;
        -h|--help)      usage 0 ;;
        *) echo "error: unknown option: $1" >&2; usage 1 ;;
    esac
done

if [ -z "$VERSION" ]; then
    VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
fi
if [ -z "$VERSION" ]; then
    echo "error: could not determine version" >&2
    exit 1
fi

if [ -z "$BUILD" ]; then
    CORE="${VERSION%%-*}"
    IFS=. read -r MAJOR MINOR PATCH <<< "$CORE"
    MAJOR="${MAJOR:-0}"; MINOR="${MINOR:-0}"; PATCH="${PATCH:-0}"
    # Monotonic numeric CFBundleVersion: major * 1,000,000 + minor * 1,000 + patch.
    BUILD=$((10#$MAJOR * 1000000 + 10#$MINOR * 1000 + 10#$PATCH))
fi

HOST_ARCH="$(uname -m)"
if [ "$ARCH" = "native" ]; then
    ARCH="$HOST_ARCH"
fi

case "$ARCH" in
    arm64)     TARGETS=("aarch64-apple-darwin") ;;
    x86_64)    TARGETS=("x86_64-apple-darwin") ;;
    universal) TARGETS=("aarch64-apple-darwin" "x86_64-apple-darwin") ;;
    *) echo "error: unsupported --arch: $ARCH" >&2; exit 1 ;;
esac

echo "==> EmeraldNote $VERSION (build $BUILD), arch: $ARCH"

BINARIES=()
for TARGET in "${TARGETS[@]}"; do
    echo "==> cargo build --release --locked --target $TARGET"
    cargo build --release --locked --target "$TARGET"
    BINARIES+=("target/$TARGET/release/emerald-note")
done

APP="$OUT_DIR/EmeraldNote.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$APP/Contents/Frameworks"

if [ "${#BINARIES[@]}" -eq 1 ]; then
    cp "${BINARIES[0]}" "$APP/Contents/MacOS/EmeraldNote"
else
    lipo -create "${BINARIES[@]}" -output "$APP/Contents/MacOS/EmeraldNote"
fi
chmod +x "$APP/Contents/MacOS/EmeraldNote"

# --- Info.plist -----------------------------------------------------------
sed \
    -e "s|@VERSION@|$VERSION|g" \
    -e "s|@BUILD@|$BUILD|g" \
    -e "s|@MIN_MACOS@|$MIN_MACOS|g" \
    -e "s|@FEED_URL@|$FEED_URL|g" \
    -e "s|@PUBLIC_ED_KEY@|$PUBLIC_ED_KEY|g" \
    -e "s|@COPYRIGHT@|$COPYRIGHT|g" \
    packaging/Info.plist.in > "$APP/Contents/Info.plist"

printf 'APPL????' > "$APP/Contents/PkgInfo"

# --- Icon -----------------------------------------------------------------
"$ROOT/scripts/make-icns.sh" "$ROOT/design/emeraldNote.png" "$APP/Contents/Resources/AppIcon.icns"

# --- Licences -------------------------------------------------------------
mkdir -p "$APP/Contents/Resources/Licenses"
cp "$ROOT"/fonts/OFL-*.txt "$APP/Contents/Resources/Licenses/" 2>/dev/null || true
if [ -f "$SPARKLE_DIR/LICENSE" ]; then
    cp "$SPARKLE_DIR/LICENSE" "$APP/Contents/Resources/Licenses/Sparkle-LICENSE.txt"
fi

# --- Sparkle --------------------------------------------------------------
if [ "$WITH_SPARKLE" -eq 1 ] && [ -n "$SPARKLE_DIR" ] && [ -d "$SPARKLE_DIR/Sparkle.framework" ]; then
    echo "==> Embedding Sparkle from $SPARKLE_DIR"
    ditto "$SPARKLE_DIR/Sparkle.framework" "$APP/Contents/Frameworks/Sparkle.framework"

    BRIDGE_LIBS=()
    for TARGET in "${TARGETS[@]}"; do
        case "$TARGET" in
            aarch64-apple-darwin) SWIFT_ARCH="arm64" ;;
            x86_64-apple-darwin)  SWIFT_ARCH="x86_64" ;;
        esac
        BRIDGE_OUT="$OUT_DIR/libEmeraldSparkle-$TARGET.dylib"
        swiftc -swift-version 5 -emit-library -o "$BRIDGE_OUT" \
            "$ROOT/packaging/SparkleBridge.swift" \
            -F "$SPARKLE_DIR" -framework Sparkle \
            -target "${SWIFT_ARCH}-apple-macosx${MIN_MACOS}" \
            -Xlinker -install_name -Xlinker @rpath/libEmeraldSparkle.dylib \
            -Xlinker -rpath -Xlinker @loader_path
        BRIDGE_LIBS+=("$BRIDGE_OUT")
    done

    if [ "${#BRIDGE_LIBS[@]}" -eq 1 ]; then
        cp "${BRIDGE_LIBS[0]}" "$APP/Contents/Frameworks/libEmeraldSparkle.dylib"
    else
        lipo -create "${BRIDGE_LIBS[@]}" -output "$APP/Contents/Frameworks/libEmeraldSparkle.dylib"
    fi
else
    echo "==> Sparkle not embedded (no --sparkle-dir or --no-sparkle); builds without auto-updates"
fi

# --- Sign -----------------------------------------------------------------
# Sign inside-out: helper executables, nested bundles, the framework, the
# bridge dylib, then the app itself.
sign_helper() {
    local path="$1"
    if [ "$SIGN_IDENTITY" = "-" ]; then
        codesign --force --sign - "$path"
    else
        codesign --force --timestamp --options runtime --sign "$SIGN_IDENTITY" "$path"
    fi
}

sign_app() {
    local path="$1"
    if [ "$SIGN_IDENTITY" = "-" ]; then
        codesign --force --sign - "$path"
    else
        codesign --force --timestamp --options runtime \
            --entitlements "$ROOT/packaging/entitlements.plist" \
            --sign "$SIGN_IDENTITY" "$path"
    fi
}

xattr -cr "$APP" 2>/dev/null || true

SPK="$APP/Contents/Frameworks/Sparkle.framework"
if [ -d "$SPK" ]; then
    for helper in \
        "$SPK/Versions/B/Autoupdate" \
        "$SPK/Versions/B/Updater.app/Contents/MacOS/Updater" \
        "$SPK/Versions/B/XPCServices/Downloader.xpc/Contents/MacOS/Downloader" \
        "$SPK/Versions/B/XPCServices/Installer.xpc/Contents/MacOS/Installer"; do
        [ -e "$helper" ] && sign_helper "$helper"
    done

    for bundle in \
        "$SPK/Versions/B/Updater.app" \
        "$SPK/Versions/B/XPCServices/Downloader.xpc" \
        "$SPK/Versions/B/XPCServices/Installer.xpc"; do
        [ -d "$bundle" ] && sign_helper "$bundle"
    done

    sign_helper "$SPK"
fi

if [ -f "$APP/Contents/Frameworks/libEmeraldSparkle.dylib" ]; then
    sign_helper "$APP/Contents/Frameworks/libEmeraldSparkle.dylib"
fi

sign_app "$APP"

echo "==> Verifying signature"
codesign --verify --deep --strict --verbose=2 "$APP"

# --- DMG ------------------------------------------------------------------
if [ "$MAKE_DMG" -eq 1 ]; then
    DMG="$OUT_DIR/EmeraldNote-$VERSION.dmg"
    rm -f "$DMG"
    echo "==> Creating $DMG"
    hdiutil create \
        -volname "EmeraldNote $VERSION" \
        -srcfolder "$APP" \
        -ov -format UDZO \
        "$DMG" >/dev/null
fi

echo "==> Done: $APP"
if [ "$MAKE_DMG" -eq 1 ]; then
    echo "==> DMG: $OUT_DIR/EmeraldNote-$VERSION.dmg"
fi

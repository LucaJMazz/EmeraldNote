#!/usr/bin/env bash
# Generate and EdDSA-sign a Sparkle appcast for one release.
#
# Usage:
#   scripts/generate-appcast.sh \
#     --dmg dist/EmeraldNote-1.0.0.dmg \
#     --version 1.0.0 --build 10000 \
#     --download-url https://github.com/OWNER/REPO/releases/download/v1.0.0/EmeraldNote-1.0.0.dmg \
#     --sparkle-dir /path/to/Sparkle-2.10.1 \
#     --private-key /path/to/sparkle_private_key.txt \
#     --output dist/appcast.xml
#
# The private key file is Sparkle's exported format: base64 of the 32-byte
# Ed25519 seed. Never commit it.
set -euo pipefail

DMG=""
VERSION=""
BUILD=""
DOWNLOAD_URL=""
SPARKLE_DIR=""
PRIVATE_KEY=""
OUTPUT="dist/appcast.xml"
MIN_MACOS="12.0"
RELEASE_NOTES_URL=""
TITLE="EmeraldNote"

usage() {
    sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'
    exit "${1:-0}"
}

while [ $# -gt 0 ]; do
    case "$1" in
        --dmg)              DMG="$2"; shift 2 ;;
        --version)          VERSION="$2"; shift 2 ;;
        --build)            BUILD="$2"; shift 2 ;;
        --download-url)     DOWNLOAD_URL="$2"; shift 2 ;;
        --sparkle-dir)      SPARKLE_DIR="$2"; shift 2 ;;
        --private-key)      PRIVATE_KEY="$2"; shift 2 ;;
        --output)           OUTPUT="$2"; shift 2 ;;
        --min-macos)        MIN_MACOS="$2"; shift 2 ;;
        --release-notes-url) RELEASE_NOTES_URL="$2"; shift 2 ;;
        --title)            TITLE="$2"; shift 2 ;;
        -h|--help)          usage 0 ;;
        *) echo "error: unknown option: $1" >&2; usage 1 ;;
    esac
done

for value in DMG VERSION BUILD DOWNLOAD_URL SPARKLE_DIR PRIVATE_KEY; do
    if [ -z "${!value}" ]; then
        echo "error: missing required --$(printf '%s' "$value" | tr '[:upper:]_' '[:lower:]-')" >&2
        exit 1
    fi
done

[ -f "$DMG" ] || { echo "error: DMG not found: $DMG" >&2; exit 1; }
[ -x "$SPARKLE_DIR/bin/sign_update" ] || { echo "error: sign_update not found in $SPARKLE_DIR/bin" >&2; exit 1; }
[ -f "$PRIVATE_KEY" ] || { echo "error: private key not found: $PRIVATE_KEY" >&2; exit 1; }

xml_escape() {
    printf '%s' "$1" | sed \
        -e 's/&/\&amp;/g' \
        -e 's/</\&lt;/g' \
        -e 's/>/\&gt;/g' \
        -e 's/"/\&quot;/g'
}

META="$("$SPARKLE_DIR/bin/sign_update" --ed-key-file "$PRIVATE_KEY" "$DMG")"
SIGNATURE="$(printf '%s\n' "$META" | sed -n 's/.*sparkle:edSignature="\([^"]*\)".*/\1/p')"
LENGTH="$(printf '%s\n' "$META" | sed -n 's/.*length="\([^"]*\)".*/\1/p')"

if [ -z "$SIGNATURE" ] || [ -z "$LENGTH" ]; then
    echo "error: could not read signature metadata from sign_update" >&2
    echo "$META" >&2
    exit 1
fi

PUBDATE="$(date -u '+%a, %d %b %Y %H:%M:%S +0000')"
mkdir -p "$(dirname "$OUTPUT")"

cat > "$OUTPUT" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle" xmlns:dc="http://purl.org/dc/elements/1.1/">
    <channel>
        <title>$(xml_escape "$TITLE")</title>
        <link>https://github.com/LucaJMazz/EmeraldNote</link>
        <description>EmeraldNote release feed</description>
        <language>en</language>
        <item>
            <title>Version $(xml_escape "$VERSION")</title>
            <pubDate>$(xml_escape "$PUBDATE")</pubDate>
            <sparkle:version>$(xml_escape "$BUILD")</sparkle:version>
            <sparkle:shortVersionString>$(xml_escape "$VERSION")</sparkle:shortVersionString>
            <sparkle:minimumSystemVersion>$(xml_escape "$MIN_MACOS")</sparkle:minimumSystemVersion>
EOF

if [ -n "$RELEASE_NOTES_URL" ]; then
    cat >> "$OUTPUT" <<EOF
            <sparkle:releaseNotesLink>$(xml_escape "$RELEASE_NOTES_URL")</sparkle:releaseNotesLink>
EOF
fi

cat >> "$OUTPUT" <<EOF
            <enclosure url="$(xml_escape "$DOWNLOAD_URL")" length="$LENGTH" type="application/octet-stream" sparkle:edSignature="$SIGNATURE"/>
        </item>
    </channel>
</rss>
EOF

# Sign the feed itself as well as the enclosure. Sparkle verifies this with the
# same public key, so an attacker cannot swap the enclosure URL or version.
"$SPARKLE_DIR/bin/sign_update" --ed-key-file "$PRIVATE_KEY" --disable-signing-warning "$OUTPUT"

if command -v xmllint >/dev/null 2>&1; then
    xmllint --noout "$OUTPUT"
fi

echo "appcast: $OUTPUT"
echo "signature: $SIGNATURE"
echo "length: $LENGTH"

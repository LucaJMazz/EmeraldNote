# Releasing Emerald Note

This guide is for a person doing a release by hand. It covers the local build,
Sparkle signing, the appcast, checksums, and uploading to GitHub. The same steps
run automatically in `.github/workflows/release.yml` when you push a version
tag, so you can use this document to understand or repair that workflow.

Nothing here publishes a release until you explicitly run the final `gh`
command (or push a tag that triggers CI). Read through the whole checklist
first.

## What you need

- macOS 12 or newer.
- Xcode Command Line Tools (`swiftc`, `codesign`, `hdiutil`, `xmllint`).
- Rust stable (`rustup` is fine).
- The matching Sparkle release: **2.10.1**.
- The Sparkle **private** signing key. It normally lives in your login Keychain
  under the Sparkle `ed25519` account. For CI it is stored as the
  `SPARKLE_PRIVATE_KEY` secret.
- The GitHub CLI, `gh`, for the upload step.

Install `gh` if it is missing:

```sh
brew install gh
gh auth login
```

## 1. Bump the version

Edit the version in `Cargo.toml`:

```toml
[package]
name = "emerald-note"
version = "1.2.3"
```

That version becomes both `CFBundleShortVersionString` and the version shown in
the Settings panel. Use the same version for the Git tag and the GitHub release.
The automated workflow takes the version from the tag, so the tag and
`Cargo.toml` must match; the local `package-macos.sh` flow reads `Cargo.toml`.

The numeric bundle version (`CFBundleVersion`, and `sparkle:version` in the
appcast) is derived automatically:

```text
major * 1,000,000 + minor * 1,000 + patch
```

For `1.2.3` that is `1002003`. Sparkle uses this number, not the human version,
to decide whether an update is newer, so it must always increase.

Run the tests before building anything:

```sh
cargo test --locked
```

## 2. Get Sparkle 2.10.1

Download the official archive and verify its SHA-256:

```sh
SPARKLE_VERSION=2.10.1
SPARKLE_SHA256=1a856d2a9edb8e628de88121d7be04cf0e2167f8641650b78fca00b14244cf27

curl -sSL --fail --retry 3 \
  -o "/tmp/Sparkle-$SPARKLE_VERSION.tar.xz" \
  "https://github.com/sparkle-project/Sparkle/releases/download/$SPARKLE_VERSION/Sparkle-$SPARKLE_VERSION.tar.xz"

echo "$SPARKLE_SHA256  /tmp/Sparkle-$SPARKLE_VERSION.tar.xz" | shasum -a 256 -c -

mkdir -p /tmp/sparkle
tar -xf "/tmp/Sparkle-$SPARKLE_VERSION.tar.xz" -C /tmp/sparkle
test -d /tmp/sparkle/Sparkle.framework
test -x /tmp/sparkle/bin/sign_update
```

Use `/tmp/sparkle` for `--sparkle-dir` below.

## 3. Build the app and DMG

For a universal build (Apple Silicon + Intel):

```sh
scripts/package-macos.sh \
  --arch universal \
  --sparkle-dir /tmp/sparkle \
  --dmg
```

This reads the version from `Cargo.toml` and writes:

- `dist/Emerald Note.app`
- `dist/EmeraldNote-<version>.dmg`

The DMG has the app on the left, an `Applications` shortcut on the right, and
the “Drag to Applications” background. The bundle is ad-hoc signed by default.

For a build you intend to distribute normally, add your Developer ID identity:

```sh
scripts/package-macos.sh \
  --arch universal \
  --sparkle-dir /tmp/sparkle \
  --sign-identity "Developer ID Application: Your Name (TEAMID)" \
  --dmg
```

The app bundle and the mounted volume are both named **Emerald Note**. The DMG
file keeps the no-space `EmeraldNote-<version>.dmg` name so GitHub URLs and the
appcast are predictable.

## 4. Test the built app

Mount the DMG and check the important parts:

```sh
hdiutil attach -noautoopen "dist/EmeraldNote-<version>.dmg"
ls -la "/Volumes/Emerald Note"
readlink "/Volumes/Emerald Note/Applications"
codesign --verify --deep --strict --verbose=2 "/Volumes/Emerald Note/Emerald Note.app"
```

Then drag the app to `Applications`, launch it from `/Applications`, and check:

- Existing notes in `~/Notes` still open.
- Drawing, pressure, tilt, text, saving, loading, and undo still work.
- **Settings → Check for Updates** shows `Checking...` and then a result.
- The Dock icon is the emerald icon.

The default feed only resolves after a stable release exists, so a manual check
before the first real release will show Sparkle's error dialog. That is
expected; the Settings panel then shows a short failure message.

## 5. Notarize (recommended, needs a paid Apple Developer account)

Ad-hoc builds are fine for local testing, but other people will get a Gatekeeper
warning. A Developer ID signed and notarized build is the normal distribution
path.

Set the credentials and run:

```sh
export APPLE_ID="you@example.com"
export APPLE_TEAM_ID="TEAMID"
export APPLE_APP_PASSWORD="app-specific-password"
export SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)"

scripts/notarize.sh "dist/Emerald Note.app" "dist/EmeraldNote-<version>.dmg"
```

`scripts/notarize.sh` signs and notarizes the **existing DMG in place**, so the
custom background, icon positions, and Applications shortcut are preserved. It
then staples the notarization ticket to the DMG and runs a Gatekeeper check.

If you do not have these credentials, skip this step. A build that was not
notarized must never be described as notarized.

## 6. Sign the update and build the appcast

Sparkle needs an EdDSA signature on the DMG. The appcast records that signature
and the file size, and `scripts/generate-appcast.sh` also signs the appcast file
itself.

`scripts/generate-appcast.sh` requires a private-key file, so export the key
from your login Keychain first. The Sparkle tools normally store the key under
the `ed25519` Keychain account:

```sh
/tmp/sparkle/bin/generate_keys -x /tmp/sparkle_private_key.txt
chmod 600 /tmp/sparkle_private_key.txt
```

Keep that file secret. Never commit it, paste it into an issue, or leave it in
the repository. Delete it when you are done:

```sh
rm -f /tmp/sparkle_private_key.txt
```

Generate the appcast:

```sh
VERSION="<version>"
# Same formula package-macos.sh uses: major * 1,000,000 + minor * 1,000 + patch
IFS=. read -r MAJOR MINOR PATCH <<< "${VERSION%%-*}"
BUILD=$((10#${MAJOR:-0} * 1000000 + 10#${MINOR:-0} * 1000 + 10#${PATCH:-0}))

scripts/generate-appcast.sh \
  --dmg "dist/EmeraldNote-$VERSION.dmg" \
  --version "$VERSION" \
  --build "$BUILD" \
  --download-url "https://github.com/LucaJMazz/EmeraldNote/releases/download/v$VERSION/EmeraldNote-$VERSION.dmg" \
  --sparkle-dir /tmp/sparkle \
  --private-key /tmp/sparkle_private_key.txt \
  --output dist/appcast.xml \
  --release-notes-url "https://github.com/LucaJMazz/EmeraldNote/releases/tag/v$VERSION"
```

If the appcast will be hosted somewhere other than this GitHub repository, pass
the real public HTTPS URL to `--download-url` and set `SU_FEED_URL` when
packaging.

The public key already in `Info.plist` must match the private key used here.
The committed public key is:

```text
JvvXLvL+sd1T95c4gonCy6qEe+DG+AubB5DpF6KYaeQ=
```

## 7. Check the signatures and checksums

Verify the app and the disk image:

```sh
codesign --verify --deep --strict --verbose=2 "dist/Emerald Note.app"
hdiutil verify "dist/EmeraldNote-$VERSION.dmg"
xmllint --noout dist/appcast.xml
```

Record the SHA-256 checksums so users can verify their download:

```sh
shasum -a 256 "dist/EmeraldNote-$VERSION.dmg"
shasum -a 256 dist/appcast.xml
```

Verify the EdDSA signatures using the same private-key file:

```sh
/tmp/sparkle/bin/sign_update \
  --verify --ed-key-file /tmp/sparkle_private_key.txt \
  dist/appcast.xml

SIGNATURE="$(sed -n 's/.*sparkle:edSignature="\([^"]*\)".*/\1/p' dist/appcast.xml | head -1)"
/tmp/sparkle/bin/sign_update \
  --verify --ed-key-file /tmp/sparkle_private_key.txt \
  "dist/EmeraldNote-$VERSION.dmg" "$SIGNATURE"
```

The DMG check confirms that the file was not changed after it was signed. The
appcast check confirms that the enclosure URL, version, and signature were not
swapped.

## 8. Upload the release with `gh`

Do this only when you are ready to publish. If you plan to use the automated
workflow in step 9 instead, stop here: pushing the tag publishes the release,
so do not run both paths for the same version.

The automated workflow is triggered by a `v*` tag push. Before a manual
release, disable it so a tag cannot start a second build:

```sh
gh workflow disable Release
```

Re-enable it when the manual release is done:

```sh
gh workflow enable Release
```

The feed URL used by the app is:

```text
https://github.com/LucaJMazz/EmeraldNote/releases/latest/download/appcast.xml
```

That URL resolves only for the **latest non-prerelease** GitHub release, and the
release must contain an asset named exactly `appcast.xml`.

Create the release and upload both assets:

```sh
VERSION="<version>"

# The release commit must already be on GitHub. Push the branch, not a tag.
git push origin HEAD

gh release create "v$VERSION" \
  "dist/EmeraldNote-$VERSION.dmg" \
  "dist/appcast.xml" \
  --target "$(git rev-parse HEAD)" \
  --title "Emerald Note $VERSION" \
  --notes "Release notes for Emerald Note $VERSION."
```

Always pass `--target`, because `gh release create` otherwise creates the tag
from the default branch, which may not be your release commit. Do not also push
a `v*` tag for this version, or CI will run and publish a second build.

If the release already exists, upload or replace the assets:

```sh
gh release upload "v$VERSION" \
  "dist/EmeraldNote-$VERSION.dmg" \
  "dist/appcast.xml" \
  --clobber
```

Check what GitHub has:

```sh
gh release view "v$VERSION" --json tagName,isPrerelease,assets
```

For a test or beta release, add `--prerelease`. Prereleases are intentionally
excluded from `/releases/latest/...`, so the stable app will not see them. Test
them by downloading the assets directly or by pointing a test build at the
prerelease appcast URL.

## 9. The automated path

The same release runs in CI when you push a tag:

```sh
git tag "v$VERSION"
git push origin "v$VERSION"
```

`.github/workflows/release.yml` builds a universal app, embeds Sparkle, signs
and optionally notarizes it, generates the signed appcast, and publishes the
release. It requires:

| Secret | Purpose |
| --- | --- |
| `SPARKLE_PRIVATE_KEY` | Base64 Ed25519 seed for `sign_update`. Required. |
| `SIGN_IDENTITY` | Developer ID identity. Optional. |
| `APPLE_CERTIFICATE_P12` | Base64 Developer ID certificate + private key. Optional. |
| `APPLE_CERTIFICATE_PASSWORD` | Password for the `.p12`. Optional. |
| `APPLE_ID` | Apple account email for notarization. Optional. |
| `APPLE_TEAM_ID` | Apple Developer Team ID. Optional. |
| `APPLE_APP_PASSWORD` | App-specific password for notarization. Optional. |

Two optional repository variables override the endpoints:

| Variable | Purpose |
| --- | --- |
| `SU_FEED_URL` | Appcast URL embedded in the app. Defaults to this repository's `releases/latest/download/appcast.xml`. |
| `SU_DOWNLOAD_URL_PREFIX` | Base URL for the DMG in the appcast. Defaults to this repository's tag download URL. |

If `SPARKLE_PRIVATE_KEY` is missing, the workflow fails before publishing,
because unsigned updates are not acceptable. If the Apple credentials are
missing, the workflow publishes an ad-hoc signed build with a warning that it is
not notarized.

**Pushing the tag publishes the release.** Do not push the tag until the build
and notes are ready.

## 10. Common problems

### The app says “You're up to date” but a newer release exists

- The GitHub release is marked as a prerelease, so `/releases/latest/...` skips
  it. Publish a normal release for stable updates.
- The release does not have an asset named `appcast.xml`, or the asset is
  attached to a different tag.
- `sparkle:version` did not increase. Remember it is the numeric
  `CFBundleVersion`, not `CFBundleShortVersionString`.
- `Cargo.toml`, the Git tag, and the appcast version do not match.
- A prerelease and the stable release after it share the same numeric build.
  Give the stable release a higher version instead of reusing `1.2.3`.

### The check shows a 404 or “couldn't check for updates”

- There is no stable release with an `appcast.xml` asset yet.
- The repository is private. Sparkle downloads without credentials, so the
  repository or the feed host must be public.
- The feed URL was overridden with `SU_FEED_URL` and points at the wrong place.

### Sparkle finds the update but refuses to install it

- The DMG was changed after it was signed. Re-run `generate-appcast.sh`.
- The appcast signature does not match the public key in `Info.plist`.
- The private key used to sign the update is not the one that matches the
  committed public key.

### Gatekeeper blocks the app

- An ad-hoc signed build is not notarized. For local use, right-click the app
  and choose **Open**, or approve it under **System Settings → Privacy &
  Security**.
- For other people, use a Developer ID signed and notarized build.

## Release checklist

- [ ] `cargo test --locked` passes.
- [ ] `Cargo.toml` version is bumped.
- [ ] Sparkle 2.10.1 archive checksum matches.
- [ ] App and DMG build successfully.
- [ ] DMG has the app, `Applications` shortcut, background, and icon.
- [ ] App launches from `/Applications` and sees `~/Notes`.
- [ ] Settings → Check for Updates works.
- [ ] Notarization succeeded, or the build is clearly marked not notarized.
- [ ] DMG and appcast are signed and their signatures verify.
- [ ] SHA-256 checksums are recorded.
- [ ] GitHub release has the DMG and `appcast.xml`.
- [ ] Release is not a prerelease if it should update stable users.

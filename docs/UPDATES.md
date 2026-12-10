# EmeraldNote auto-updates

EmeraldNote uses the official [Sparkle 2](https://sparkle-project.org) framework
for macOS updates. The app bundle ships `Sparkle.framework` plus a small Swift
bridge (`libEmeraldSparkle.dylib`) that the Rust app loads at launch.

## Public configuration

| Item | Value |
| --- | --- |
| Bundle identifier | `com.lucajmazz.emeraldnote` |
| Minimum macOS | `12.0` |
| Sparkle version | `2.10.1` |
| Appcast (feed) URL | `https://github.com/LucaJMazz/EmeraldNote/releases/latest/download/appcast.xml` |
| EdDSA public key | `JvvXLvL+sd1T95c4gonCy6qEe+DG+AubB5DpF6KYaeQ=` |
| Update format | Signed DMG |

The feed URL is stable: every release uploads an `appcast.xml` asset, and
GitHub's `releases/latest/download/...` path always resolves to the newest
published stable release. Tags containing a hyphen (for example
`v1.0.0-beta.1`) are published as GitHub prereleases and are intentionally
excluded from the stable feed; test them by downloading the release assets
directly.

## Repository visibility (required for GitHub Releases)

Sparkle downloads the appcast and the DMG **without credentials**. GitHub release
assets in a private repository are not publicly accessible, so the default
`github.com/.../releases/latest/download/appcast.xml` feed only works when the
repository is public.

The release workflow fails early if the repository is private and either the
feed URL or the download prefix points at GitHub Releases. If the source must
stay private, publish the appcast and DMG from a public host and set the
`SU_FEED_URL` and `SU_DOWNLOAD_URL_PREFIX` repository variables described below.

## How it behaves

- Sparkle checks the feed in the background once per day
  (`SUScheduledCheckInterval = 86400`).
- Automatic checks are enabled, but automatic downloads/installs are disabled
  (`SUAutomaticallyUpdate = false`, `SUAllowsAutomaticUpdates = false`).
- Automatic checks stay quiet: if no update exists, or the network is
  unavailable, nothing interrupts the user. Failures are logged through
  Sparkle's delegate.
- The gear → **Settings** panel has a **Check for Updates** button. It runs
  Sparkle's own user-initiated check, so Sparkle's standard window handles
  checking, the up-to-date result, and the update-available/download flow. The
  panel also shows a short status line: `Checking...`, `You're up to date
  (version x.y.z)`, the newer version, or a one-line failure message.
- Sparkle only offers an update when the appcast version is newer and the
  running macOS meets `sparkle:minimumSystemVersion`.
- Both the DMG and the appcast XML are signed with Ed25519. Sparkle verifies
  the signatures with the public key embedded in `Info.plist`.
- The default feed uses GitHub's `/releases/latest/download/...` path. It
  returns 404 until a stable (non-prerelease) release containing an
  `appcast.xml` asset exists. A manual check in that state shows Sparkle's
  error dialog and the Settings failure message.

## Does this work with a free ad-hoc-signed app?

This project packages ad-hoc signed builds by default (`codesign --sign -`).
That is enough for Sparkle to load and for the Settings check to work, as long
as the build does **not** enable Hardened Runtime or Library Validation (this
project does not). Sparkle's code-signing check exempts ad-hoc-signed apps from
the matching Team ID requirement, and the downloaded update is still protected
by its EdDSA signature.

Ad-hoc signing is not a substitute for Developer ID signing and notarization,
though:

- Gatekeeper warns other users on first launch; they must approve the app in
  System Settings (or right-click → Open).
- Installing one ad-hoc build over another has not been tested here. Sparkle's
  EdDSA check is independent of Apple signing, but Gatekeeper and quarantine
  can still interfere.
- A Developer ID signed and notarized build is the supported distribution path.

## Release process

1. Bump the version in `Cargo.toml` (for example `1.1.0`).
2. Commit and push to `main`.
3. Create and push a version tag:

   ```sh
   git tag v1.1.0
   git push origin v1.1.0
   ```

The `Release` GitHub Actions workflow runs only for tags matching `v*`. It:

1. Builds a universal (Apple Silicon + Intel) release binary.
2. Packages `Emerald Note.app` with the icon, embedded fonts/icons, Sparkle
   framework, and bridge.
3. Signs the app (Developer ID when configured, otherwise ad-hoc).
4. Notarizes and staples when Apple credentials are configured.
5. Generates and signs `appcast.xml`.
6. Publishes a GitHub release containing the DMG and `appcast.xml`.

For a release done by hand (local build, notarization, signing, checksums, and
`gh` upload), follow [`RELEASING.md`](../RELEASING.md) instead. Use one path per
version, not both.

## Required GitHub secrets

| Secret | Required | Purpose |
| --- | --- | --- |
| `SPARKLE_PRIVATE_KEY` | Yes | Base64 Ed25519 seed used by `sign_update`. |
| `SIGN_IDENTITY` | For distribution | Example: `Developer ID Application: Your Name (TEAMID)`. Leave unset for ad-hoc builds. |
| `APPLE_CERTIFICATE_P12` | For distribution | Base64 `.p12` containing the Developer ID Application certificate and private key. |
| `APPLE_CERTIFICATE_PASSWORD` | For distribution | Password for the `.p12`. |
| `APPLE_ID` | For notarization | Apple developer account email. |
| `APPLE_TEAM_ID` | For notarization | Apple Developer Team ID. |
| `APPLE_APP_PASSWORD` | For notarization | App-specific password for notarization. |

Add the update-signing key with the GitHub CLI (the key file is **never**
committed):

```sh
gh secret set SPARKLE_PRIVATE_KEY < /path/to/sparkle_ed25519_private_key.txt
```

If `SPARKLE_PRIVATE_KEY` is missing, the workflow fails before uploading or
publishing (unsigned updates are not acceptable). If the Apple credentials are
missing, the build is still packaged and published, but notarization is skipped
with a warning. A build that was not notarized is never described as notarized.

## Optional repository variables

| Variable | Purpose |
| --- | --- |
| `SU_FEED_URL` | Public HTTPS appcast URL when the source repository is private or the feed is hosted outside GitHub Releases. |
| `SU_DOWNLOAD_URL_PREFIX` | Public URL prefix where the DMG is hosted, for example `https://downloads.example.com/emeraldnote`. The workflow still uploads the DMG to GitHub Releases; mirror it to this prefix as well. |

## Key generation and rotation

The committed public key is `JvvXLvL+sd1T95c4gonCy6qEe+DG+AubB5DpF6KYaeQ=`.
The matching private key was generated outside the repository and must be kept
in GitHub Actions secrets.

To rotate the key:

```sh
# 1. Generate an Ed25519 keypair.
openssl genpkey -algorithm ED25519 -out sparkle_ed25519.pem

# 2. Export Sparkle's expected private-key format (base64 of the 32-byte seed).
openssl pkey -in sparkle_ed25519.pem -outform DER | tail -c 32 | base64 \
  > sparkle_ed25519_private_key.txt

# 3. Derive the public key.
openssl pkey -in sparkle_ed25519.pem -pubout -outform DER | tail -c 32 | base64
```

Put the new public key in the `PUBLIC_ED_KEY` default in
`scripts/package-macos.sh` (or set `SU_PUBLIC_ED_KEY`), update this document,
and store the private key as the `SPARKLE_PRIVATE_KEY` secret. Existing installs
must ship an update signed with the old key before they can trust the new one.

## Manual verification

```sh
# Signature and Gatekeeper status of the bundle.
codesign --verify --deep --strict --verbose=2 "dist/Emerald Note.app"
codesign -dv --verbose=4 "dist/Emerald Note.app"
spctl --assess --type execute --verbose=2 "dist/Emerald Note.app"

# Appcast is well-formed and carries an Ed25519 signature.
xmllint --noout dist/appcast.xml

# The DMG signature matches the appcast enclosure.
/path/to/Sparkle-2.10.1/bin/sign_update \
  --ed-key-file /path/to/sparkle_ed25519_private_key.txt \
  --verify dist/EmeraldNote-1.0.0.dmg '<signature from appcast>'
```

## Known limitations

- Builds made without `SIGN_IDENTITY` and the Apple secrets are **ad-hoc
  signed and not notarized**. They run locally, but Gatekeeper will warn other
  users. Only the Developer ID + notarization path produces a normal
  double-click install experience.
- Sparkle can load and run its check with an ad-hoc-signed build, but the
  supported, fully tested update path uses a Developer ID signed and notarized
  app. See [Does this work with a free ad-hoc-signed app?](#does-this-work-with-a-free-ad-hoc-signed-app).
- The appcast points at GitHub Releases. If the repository is renamed or
  transferred, update `SU_FEED_URL` and the public key documentation together.

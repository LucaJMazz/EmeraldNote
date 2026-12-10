# EmeraldNote

A macOS note-taking app with an endless page, built with Rust and
[egui/eframe](https://github.com/emilk/egui).

Notes and assets are stored in `~/Notes`. The app bundle is named
`Emerald Note.app` and uses the bundle identifier `com.lucajmazz.emeraldnote`.

## Requirements

- macOS 12.0 or newer
- Rust stable
- Xcode Command Line Tools (`swiftc`, `iconutil`, `codesign`, `hdiutil`)

## Develop

```sh
cargo run --release
cargo test
```

All fonts and UI icons are embedded in the binary, so `cargo run` needs no
extra resource paths.

## Package a macOS app

Download [Sparkle 2.10.1](https://github.com/sparkle-project/Sparkle/releases/tag/2.10.1)
and extract it, then:

```sh
scripts/package-macos.sh \
  --arch arm64 \
  --sparkle-dir /path/to/Sparkle-2.10.1 \
  --dmg
```

This produces:

- `dist/Emerald Note.app`
- `dist/EmeraldNote-<version>.dmg` (volume name `Emerald Note`)
- a complete `AppIcon.icns` generated from `design/emeraldNote.png` (normalised
  to the macOS 1024 px template by `scripts/make-app-icon.swift`)

Builds are ad-hoc signed by default. For a distributable build, pass a
Developer ID identity:

```sh
scripts/package-macos.sh \
  --arch universal \
  --sparkle-dir /path/to/Sparkle-2.10.1 \
  --sign-identity "Developer ID Application: Your Name (TEAMID)" \
  --dmg
```

Notarization is handled by `scripts/notarize.sh` when the Apple credentials are
available. A build is never described as notarized unless that step succeeded.

## Releases and auto-updates

Releases are built by `.github/workflows/release.yml`, which runs only for tags
matching `v*`:

```sh
git tag v1.0.0
git push origin v1.0.0
```

The workflow builds a universal app, embeds Sparkle, signs and (when
configured) notarizes it, generates a signed `appcast.xml`, and publishes the
DMG plus the appcast to the GitHub release.

See [`docs/UPDATES.md`](docs/UPDATES.md) for the feed URL, public key, required
GitHub secrets, key rotation, and manual verification commands. See
[`RELEASING.md`](RELEASING.md) for the full step-by-step release checklist,
including the manual build, signing, checksum, and `gh` upload path.

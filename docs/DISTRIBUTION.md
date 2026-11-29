# Distribution channels

GitHub Releases is the only official FileDrop distribution channel today. This
page records how future channels would be added so nobody has to guess, and what
each one still needs. Nothing here is published yet.

## Official channel

| Artifact | Source |
|----------|--------|
| `FileDrop-<version>-linux-x86_64.tar.gz` | CI build on Ubuntu 22.04, tagged `v<version>` |
| `filedrop-<version>-linux-x86_64` | same binary, uncompressed |
| `FileDrop-<version>-android.apk` | CI build signed with the project key |
| `SHA256SUMS.txt` | generated from the uploaded files in the publish job |

Releases are produced by `.github/workflows/release.yml`. A release fails if the
tag does not match `Cargo.toml` and the Android `versionName`, if tests fail, or
if Android signing secrets are missing or produce a debug-signed APK.

## Arch Linux (AUR)

Feasible and straightforward: the Rust client has no non-glibc runtime
dependencies, so a `PKGBUILD` can build from the release tarball's source with
`cargo build --release --locked`.

Still needed:

- an AUR account and a `filedrop`/`filedrop-bin` package repository,
- a maintainer willing to update the `pkgver` on each release,
- a decision between source (`filedrop`) and re-packaged binary (`filedrop-bin`).

## crates.io

The crate name `filedrop` was unregistered on crates.io as of 2026-11-29, and
`cargo install --path . --locked` already works locally, so publishing is mostly
metadata work: repository URL, a `publish` guard if desired, and a release
checklist entry so the crate version tracks the tag.

Caveat: `cargo install filedrop` would install only the Linux TUI, not the
Android app, and crates.io versions cannot be deleted, only yanked. Publish only
after the packaging metadata is reviewed.

## Other Linux repositories

- **Flathub / Snap**: both would need to bundle the binary in a sandbox. FileDrop
  needs LAN broadcast (UDP 45999) and inbound TCP, which flatpak sandboxing and
  snap confinement must explicitly allow. Not attempted.
- **Distribution-native packages (Debian, Fedora)**: would follow from a stable
  release cadence and a maintainer per distribution.

## Google Play

The APK is signed with the project's own key, which is one of the two supported
Play models (the other is Play App Signing, which would move the signing key to
Google and change the certificate users see).

Still needed: a Play developer account, store listing assets, a privacy policy
(the app has no account, no telemetry and no cloud component, so the policy is
short but mandatory), a data-safety declaration, and review of the
`FOREGROUND_SERVICE_DATA_SYNC` and `CAMERA` permission justifications.

## What not to do

- Do not publish an unsigned or debug-signed APK anywhere.
- Do not publish installation instructions for a channel that has no artifact.
- Do not upload the release keystore to any service; the GitHub Actions secrets
  only ever hold a base64 copy for CI builds.

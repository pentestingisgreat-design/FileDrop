# Changelog

All notable changes to FileDrop are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-11-29

First public release. Linux and Android clients that speak one protocol.

### Added

- Linux TUI (Rust, Ratatui, Tokio): Send, Receive, Downloads Organizer,
  Transfer History, Settings and About screens.
- Android app (Kotlin, Jetpack Compose, Material 3): Home, Send, Receive,
  Transfers, Settings and Organizer screens; minimum Android 8.0 (API 26).
- Single and multi-file transfers, recursive folder transfers, and per-file
  progress with speed and remaining time.
- UDP device discovery on the local subnet, plus QR-code and manual address
  pairing on Android.
- Six-character, short-lived pairing codes with per-address rate limiting, and
  a mandatory receiver approval step for every incoming transfer.
- TLS 1.2/1.3 with self-signed identities and SHA-256 certificate pinning, using
  Rustls (Linux) and OkHttp/BouncyCastle (Android).
- SHA-256 verification of every received file before final placement, with
  collision-safe naming that never overwrites.
- User-selectable receive folder on Android: any storage-access-framework
  folder, or public `Downloads/FileDrop` by default.
- Linux receives into `~/Downloads/FileDrop` (XDG-aware) so files are visible
  in a normal file manager.
- Downloads organizer: read-only scan, category preview, collision-safe moves,
  append-only journal and undo. Never deletes files.
- Persistent transfer history on both platforms.
- Protocol specification, architecture, configuration, keybinding,
  troubleshooting, security and testing documentation.

### Known limitations

- Android↔Android across two physical devices is not verified; same-device
  loopback is.
- The Linux TUI discovers peers automatically only; it cannot yet enter a
  manual address (Android can).
- Pairing tokens live in receiver memory and expire after one hour.
- Transfers cannot resume after interruption.
- Windows and macOS clients do not exist.

[1.0.0]: https://github.com/pentestingisgreat-design/FileDrop/releases/tag/v1.0.0

# Changelog

All notable changes to mvFile are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- Renamed the product from FileDrop to **mvFile** across every platform. The
  Linux/Windows executable is now `mvfile` (`mvfile.exe`), the crate and library
  are `mvfile`, configuration lives in `~/.config/mvfile` / `%APPDATA%\mvfile`,
  state in `~/.local/share/mvfile`, and downloads are received into
  `Downloads/mvFile`. The Android app is labelled mvFile and its Kotlin
  namespace is `com.mvfile.app`.
- New visual identity: an abstract three-node "m" mark in blue on a dark tile,
  used for the Windows icon, Linux icon, Android launcher, notification and
  in-app header, plus a matching repository banner. The TUI accent and the
  Android colour scheme moved from teal to blue.
- GitHub repository, release artifact naming, documentation, installer,
  Start Menu entry, Windows version resource and Linux desktop entry all use the
  new name.

### Migration

- On first start, mvFile moves the previous FileDrop configuration and data
  directories into place, preserving the TLS identity (and with it existing
  pairings), transfer history, organizer journal and settings.
- The Windows installer removes the old per-user program folder, `PATH` entry
  and firewall rule, while keeping the same Setup `AppId` so it upgrades the
  existing installation.
- Android keeps the `com.filedrop.app` application id, the signing key, the
  device-identity preferences file and the notification channel id so an
  installed copy upgrades in place and peers keep their pinned certificate.
  Settings and the organizer journal are copied into the renamed preference
  files on first run, and pairing QR codes accept both `mvfile://` and the old
  scheme.
- The discovery magic strings on the wire (`FILEDROP_DISCOVER_V1`,
  `FILEDROP_DEVICE_V1`) are unchanged so old and new clients still interoperate.

## [1.1.0] - 2026-11-30

### Added

- Windows 10/11 client built from the same Rust code base, with per-user Inno
  Setup installer, portable zip, embedded icon and version resource, and
  Windows-specific path handling (reserved names, trailing dots, long-path guard,
  non-atomic rename fallback).
- Tailscale connectivity: interface and daemon detection, tailnet peer probing
  by unicast discovery, listening on both LAN and tailnet addresses, `Tailscale`
  labels on discovered devices, and `tailscale_enabled` / `tailnet_peers`
  configuration.
- `mvfile --check-config` now reports Tailscale status and addresses.
- Windows CI job and Windows release artifacts in the release workflow, with
  Authenticode signing of both the executable and the installer.
- The installer can create the Windows Firewall rule for private networks, so a
  fresh install can receive files without a manual prompt.
- Android: accepts tailnet peers (`100.64.0.0/10`), shows its Tailscale address on
  the Receive screen, and uses the new Neon File Transfer launcher icon.
- Documentation: `docs/WINDOWS.md`, `docs/TAILSCALE.md`.

### Changed

- Android `versionCode` is 2; Windows and Android versions now track 1.1.0.

- The receiver binds one listener per active address (LAN plus tailnet) with a
  single shared session, pairing and history state.

### Fixed

- Windows could bind and advertise the wrong address when a virtual adapter
  (VirtualBox host-only, Docker bridge, hypervisor switch) had a lower interface
  index than the real Wi-Fi/Ethernet adapter. Interface selection is now ranked:
  interfaces with a default route first, virtual adapters dropped when a real LAN
  interface exists, and every usable LAN address bound so a phone reaches the
  machine whichever adapter it is on.
- Listener addresses are recomputed every ten seconds, so Wi-Fi reconnects, DHCP
  changes and starting or stopping Tailscale no longer leave a stale address.
- Connection errors now name the address and distinguish refusal, unreachable
  network and timeout instead of reporting a bare "request timed out".
- `--check-config` lists the addresses that will be advertised.
- `is_local_ip` now also accepts Tailscale's CGNAT and ULA ranges; pairing and
  certificate pinning remain mandatory for every peer.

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
  folder, or public `Downloads/mvFile` by default.
- Linux receives into `~/Downloads/mvFile` (XDG-aware) so files are visible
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

[1.0.0]: https://github.com/pentestingisgreat-design/mvFile/releases/tag/v1.0.0

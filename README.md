# mvFile

![mvFile — direct file transfer over LAN and Tailscale](assets/brand/mvfile-banner.png)

[![CI](https://github.com/pentestingisgreat-design/mvFile/actions/workflows/ci.yml/badge.svg)](https://github.com/pentestingisgreat-design/mvFile/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/pentestingisgreat-design/mvFile)](https://github.com/pentestingisgreat-design/mvFile/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**Secure file transfer over your LAN or your Tailscale tailnet, plus Downloads organization, for Linux, Windows and Android.**

mvFile is one product in two native applications: a keyboard-driven Rust TUI for
Linux and Windows, and a Kotlin/Jetpack Compose app for Android. They speak one
documented, certificate-pinned TLS protocol to send files, folders, and multiple
selections directly over the LAN — or worldwide through a Tailscale tailnet — with
no cloud, no account and no silent overwrites. All clients also organize
Downloads without deleting anything.

- Linux and Windows: Rust + Ratatui + Tokio (one code base, one protocol).
- Android APK: Kotlin + Compose + Material 3, minimum Android 8.0 (API 26).
- Connection modes: **direct LAN** (Wi-Fi, Ethernet, mobile hotspot) and
  **Tailscale** (optional, uses the Tailscale you already run).
- Zero operating cost: no relays, servers, subscriptions or paid APIs.
- Shared protocol: [docs/PROTOCOL.md](docs/PROTOCOL.md).
- Verified interoperability: [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md).
- Downloads: [latest release](https://github.com/pentestingisgreat-design/mvFile/releases/latest).

```
  mvFile v1.1.0  workstation  ● receiving on 192.168.1.20:45998
  ────────────────────────────────────────────────────────────────
   ┌ Main Menu ──────────────────────────┐ ┌ Overview ─────────────┐
   │▸ 1  Send Files            enter     │ │ Pair with another     │
   │  2  Receive Files         enter     │ │ mvFile device...      │
   │  3  Downloads Organizer   enter     │ │                       │
   │  4  Transfer History      enter     │ │ Receiver   online     │
   │  5  Settings              enter     │ │ Certificate pin ...   │
   │  6  About                 enter     │ │                       │
   │  Q  Quit                  leave     │ │                       │
   └─────────────────────────────────────┘ └───────────────────────┘
   i Ready
   ↑/↓ move • Enter open • 1-6 jump • Q quit • ? help
```

## Features

### Local network transfer

- Send one file, multiple files, or whole directories (recursively).
- Discover mvFile devices on the local network automatically.
- Display transfer progress, speed, file count and estimated remaining time.
- Cancel a transfer from either the sender or the receiver.
- Receiver approval is mandatory for every incoming transfer.
- Pairing uses a short-lived six-character code; failed attempts are rate limited.
- TLS with a self-signed identity, pinned to the discovered SHA-256 certificate
  fingerprint.
- SHA-256 verification of every received file before final placement.
- Transfers are written to a temporary directory, then moved into place without
  overwriting existing files.
- Persistent transfer history for sent, received, failed, rejected and cancelled
  transfers.
- Discovery and connections are restricted to private/local and tailnet
  addresses. mvFile never accepts a public internet address.
- Transferred files are never executed.

### Tailscale connectivity (optional)

- Uses the Tailscale client and tailnet you already have; mvFile never asks
  for Tailscale credentials and never changes tailnet settings.
- Worldwide transfers between two home or office devices, for example Windows at
  home and Android in another city.
- Peers reported by the local Tailscale daemon are probed automatically, with the
  same certificate pinning as LAN transfers.
- `tailnet_peers` in the configuration adds peers manually when discovery cannot
  reach them.
- LAN transfers keep working with Tailscale stopped or not installed.
- Tailscale's free Personal plan (up to 6 users, unlimited user devices,
  non-commercial use) is sufficient; see [docs/TAILSCALE.md](docs/TAILSCALE.md).

### Downloads organizer

- Detects your Downloads directory (configurable).
- Read-only scanning; no file is modified during a scan.
- Extension-based categories with sensible defaults: Documents, Images, Videos,
  Audio, Archives, Installers, Code and Other.
- File counts, storage totals and per-category summaries.
- Sort by name, size or modification date.
- Large-file highlighting with a configurable threshold.
- Dry-run previews: source → destination, including collision renames.
- Confirmation before moving files.
- Collision-safe moves: an existing file is never overwritten.
- Append-only operation journal and undo for supported moves.
- Never deletes files and never reorganizes Downloads automatically.

### Terminal interface

Ratatui/crossterm TUI with menu, Send, Receive, Organizer, History, Settings and
About screens. Keyboard-only, context-sensitive footer hints, a scrollable help
overlay, progress gauges, status messages and layouts that adapt to terminal
resizing. No mouse is required.

## Download

All official downloads are on the [GitHub Releases
page](https://github.com/pentestingisgreat-design/mvFile/releases). Every
release publishes a `SHA256SUMS.txt` next to the artifacts.

| Platform | Artifact |
|----------|----------|
| Linux x86_64 | `mvFile-<version>-linux-x86_64.tar.gz` (binary, README, LICENSE) or the bare `mvfile-<version>-linux-x86_64` |
| Windows 10/11 x86_64 | `mvFile-<version>-windows-x86_64-setup.exe` (per-user installer) or `mvFile-<version>-windows-x86_64.zip` (portable) |
| Android 8.0+ | `mvFile-<version>-android.apk` |

The release currently online is 1.1.0, published before the rename; its files
still use the former `FileDrop-1.1.0-…` names and remain valid downloads. Builds
from this tree produce `mvFile-…` artifacts.

The Windows executable and installer are Authenticode-signed with the project's
own certificate (`CN=mvFile contributors`). Because that certificate is
self-signed rather than commercially trusted, SmartScreen still warns on first
run; [docs/WINDOWS.md](docs/WINDOWS.md) explains how to verify the signature and
SHA-256 and proceed.

Always verify the checksum before running a downloaded binary:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

`SHA256SUMS.txt` covers the files downloaded next to it; the command prints
`OK` for each artifact you have. Compare the printed hash by hand if you prefer.

## Requirements

**Linux**

- Linux (developed and tested on Arch Linux; any glibc Linux should work).
- Rust 1.85 or newer (stable).
- A terminal. No runtime libraries beyond glibc are required: TLS is provided by
  Rustls, so there is no OpenSSL dependency.

**Windows**

- Windows 10 or 11, 64-bit. No .NET, Java or Visual C++ runtime is required.
- A real terminal: Windows Terminal, `cmd` or PowerShell. See
  [docs/WINDOWS.md](docs/WINDOWS.md) for installation, firewall and SmartScreen
  notes.

**Android**

- Android 8.0 (API 26) or newer; target SDK 35.
- The installable APK in `android/app/build/outputs/apk/` (or the copy in
  `android/dist/` when present). No Play Store account is required.
- Camera optional for QR pairing; notifications optional for status.

Both devices must be able to reach each other on the local network. Automatic
UDP discovery helps but is not required: Android supports QR and manual address
entry.

## Linux installation

### From a release binary

Download the tarball and checksum file from the release page, verify it, then
install for the current user (no root required):

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
tar -xzf mvFile-*-linux-x86_64.tar.gz
install -Dm755 mvfile ~/.local/bin/mvfile
mvfile --version
```

The published Linux binaries are built in CI on Ubuntu 22.04 and need glibc
2.35 or newer (Debian 12, Ubuntu 22.04, Fedora 36, Arch and newer). Older
distributions should build from source.

### Build from source on Arch Linux

Install the build toolchain if it is not already present:

```bash
sudo pacman -S --needed base-devel rust
```

Clone or copy this repository, then build and install for the current user
(no root required):

```bash
git clone https://github.com/pentestingisgreat-design/mvFile.git
cd mvFile
cargo build --release --locked
install -Dm755 target/release/mvfile ~/.local/bin/mvfile
```

Ensure `~/.local/bin` is on your `PATH`, then run:

```bash
mvfile
```

Alternatively install with Cargo:

```bash
cargo install --path . --locked
```

Building from source needs Rust 1.85 or newer; no C compiler or OpenSSL
development package is required.

A system-wide install is optional and needs elevated privileges:

```bash
sudo install -Dm755 target/release/mvfile /usr/local/bin/mvfile
```

To add a menu entry and icon for the installed binary:

```bash
install -Dm644 packaging/linux/mvfile.desktop ~/.local/share/applications/mvfile.desktop
install -Dm644 packaging/linux/mvfile.svg ~/.local/share/icons/hicolor/scalable/apps/mvfile.svg
gtk-update-icon-cache -f -t ~/.local/share/icons/hicolor 2>/dev/null || true
```

The desktop entry runs `mvfile` in a terminal, so `mvfile` must be on `PATH`.

### Firewall

If you use a host firewall, allow these ports on the local network only:

| Port | Protocol | Purpose |
|------|----------|---------|
| 45999 | UDP | Device discovery |
| 45998 | TCP | Encrypted HTTPS transfers |

Example with UFW, scoped to your LAN:

```bash
sudo ufw allow from 192.168.1.0/24 to any port 45999 proto udp
sudo ufw allow from 192.168.1.0/24 to any port 45998 proto tcp
```

## Android

Install the official APK from the release page. On the phone, opening the
downloaded file asks for confirmation to install an app from that source; this
is Android's normal sideloading flow. mvFile needs no Play Store account and
asks only for the permissions listed in the [Android README](android/README.md).

Updates work the same way: download the newer APK and install it over the
current app. The signing key must stay the same between versions for Android to
authorize an in-place update.

```bash
# or install from a computer with a connected device
adb install -r mvFile-*-android.apk
```

Open mvFile, keep the receiver on, and use **Send → Scan QR** or **Enter
address** on the other phone/computer.

To build the Android app yourself:

```bash
cd android
./gradlew :app:assembleDebug
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

See the [Android README](android/README.md) for permissions, storage,
architecture, and signing.

## Quick start (Linux ↔ Linux)

On both machines, start `mvfile` and open **Receive Files** on the receiving
machine to display its pairing code.

1. Sender: **Send Files** → select the discovered device → enter the
   six-character code.
2. Sender: mark files or folders, press `C`, review the confirmation, press
   `Enter`.
3. Receiver: open **Receive Files**, select the pending request, press `A` to
   approve (or `X` to reject).
4. Both sides show live progress. Either side can cancel.

Received files are placed in `~/Downloads/mvFile` by default, so they sit next
to your other downloads and are visible in any file manager. Point `receive_dir`
at another folder (Documents, a mounted drive, anything writable) to change
that. See
[Usage](docs/USAGE.md) for a full walkthrough.

### Android ↔ Linux

1. Linux: open **Receive Files**; note the code and the LAN address/port.
2. Android: **Send → Enter address**, enter the Linux address and port 45998,
   compare the certificate fingerprint, then enter the pairing code.
3. Android: add files or a folder and send; Linux approves the request.

In the other direction, show the Android QR code under **Receive** and scan it
from another Android device. Linux-to-Android uses the same protocol; Linux's TUI
currently discovers Android over UDP rather than accepting a manual address.

## Downloads Organizer

1. Open **Downloads Organizer**. mvFile scans Downloads read-only.
2. Sort with `1` (name), `2` (size) or `3` (modified).
3. Press `P` to preview the plan. Nothing has moved yet.
4. Press `X`, then `Enter` to confirm the moves.
5. Press `U`, then `Enter` to undo the most recent batch.

Every successful move is recorded in `journal.jsonl`. Undo only restores files
whose destination still exists and whose original path is free; it never
overwrites or deletes anything.

## Configuration

mvFile reads `~/.config/mvfile/config.toml` (respecting
`$XDG_CONFIG_HOME`) and creates a documented default on first run.

```bash
mvfile --check-config
mvfile --config /path/to/config.toml
```

See the [configuration reference](docs/CONFIGURATION.md) and
[`config.example.toml`](config.example.toml).

## Keyboard shortcuts

| Context | Keys |
|---------|------|
| Global | `?`/`F1` help, `Ctrl+C` quit, `Esc` back |
| Main menu | `↑`/`↓` move, `Enter` open, `1`–`6` jump, `Q` quit |
| Send | `Enter` pair/open, `Space` mark, `A` add folder, `a` mark all, `C` continue |
| Receive | `A` approve, `X` reject, `C` cancel, `N` new pairing code |
| Organizer | `S` scan, `P` preview, `1`/`2`/`3` sort, `X` move, `U` undo |
| Settings | `Space` toggle, `S` save |

The complete reference is in [docs/KEYBINDINGS.md](docs/KEYBINDINGS.md) and in the
in-app help overlay.

## File locations

| Path | Purpose |
|------|---------|
| `~/.config/mvfile/config.toml` | Configuration |
| `~/.local/share/mvfile/identity/` | TLS certificate and private key |
| `~/.local/share/mvfile/device-id` | Stable random device identifier |
| `~/.local/share/mvfile/history.jsonl` | Transfer history |
| `~/.local/share/mvfile/journal.jsonl` | Organizer move journal |
| `~/.local/share/mvfile/mvfile.log` | Log file (when enabled) |
| `~/Downloads/mvFile/` | Default receive directory |
| `~/Downloads/mvFile/.mvfile-tmp/` | In-progress transfers; stale entries are cleaned at startup |

## Documentation

- [Windows installation and behaviour](docs/WINDOWS.md)
- [Tailscale setup](docs/TAILSCALE.md)
- [Protocol specification](docs/PROTOCOL.md)
- [Compatibility matrix](docs/COMPATIBILITY.md)
- [Testing evidence](docs/TESTING.md)
- [Android application](android/README.md)
- [Usage guide](docs/USAGE.md)
- [Keyboard reference](docs/KEYBINDINGS.md)
- [Configuration reference](docs/CONFIGURATION.md)
- [Security model](docs/SECURITY.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Troubleshooting](docs/TROUBLESHOOTING.md)
- [Distribution channels](docs/DISTRIBUTION.md)

## Development and verification

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release --locked
```

The test suite covers categorization, scanning, collision handling, previews,
moves and undo, configuration validation, path traversal, pairing and rate
limiting, TLS identity handling, and end-to-end HTTPS transfers on loopback
(authentication, approval, integrity failure, collision safety, cancellation).
Tests use temporary directories and never touch a real Downloads folder.

Android verification:

```bash
cd android
./gradlew :app:testDebugUnitTest :app:assembleDebug
./gradlew :app:assembleDebugAndroidTest
adb shell am instrument -w \
  -e class 'com.mvfile.app.InteropTest#selfInterop' \
  com.mvfile.app.test/androidx.test.runner.AndroidJUnitRunner
```

Real Android→Linux and Linux→Android transfers were also exercised against the
production Rust stack. Exact commands, outputs, and untested combinations are in
[Testing](docs/TESTING.md) and [Compatibility](docs/COMPATIBILITY.md).

## Security

- Transfers use TLS 1.2/1.3 with a self-signed certificate pinned to the SHA-256
  fingerprint advertised by the discovered device.
- The receiver must approve every incoming transfer; there is no auto-approval
  setting.
- Pairing codes are six characters, expire after five minutes, and failed
  attempts are rate limited per peer address.
- Every received file is SHA-256 verified before it is moved into place, and
  existing files are never overwritten.
- The listener binds private/local addresses only (LAN and, when enabled, the
  device's own Tailscale address) and rejects every other peer address.
- Received files are never executed.

The complete threat model and known limitations are in
[docs/SECURITY.md](docs/SECURITY.md). Report vulnerabilities privately as
described in [SECURITY.md](SECURITY.md), not in a public issue.

## Limitations

- Two-device Android↔Android was not completed in this environment (the host
  could not run two API-35 emulators); same-device loopback passed.
- Windows is a build-and-CI-verified platform: the Windows binary, installer
  and Tailscale path have not yet been exercised on real Windows hardware by the
  project, so the first reports from Windows users are the real acceptance test.
- Tailscale transfers were verified between processes on one machine over the
  tailnet interface; two physically separate networks were not available.
- Linux still uses automatic discovery plus the tailnet peer list; Android has
  QR and manual address pairing.
- Both devices must run mvFile; transfers cannot be resumed after an
  interruption.
- The receiver must be running and online to approve a transfer.
- Pairing is per app process/session; tokens are kept in memory and expire after
  one hour. Restarting the receiver requires pairing again.
- No bandwidth throttling or compression.
- One Linux instance per host by default (fixed default ports).
- macOS is not implemented; the protocol and the Rust client are written to
  allow it, but the workspace and packaging do not cover it.
- History and logs are stored in plain text in each app's private data.
- Android releases are distributed directly, not through Google Play.

## Contributing and issues

Bug reports and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md)
first, then open an [issue](https://github.com/pentestingisgreat-design/mvFile/issues).
Security problems go through [SECURITY.md](SECURITY.md) instead.

## License

MIT. See [LICENSE](LICENSE).

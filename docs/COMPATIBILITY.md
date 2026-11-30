# Compatibility matrix

FileDrop 1.0 uses one protocol ([specification](PROTOCOL.md)). This matrix records
what was actually executed, not what the code is expected to do.

| Sender | Receiver | Direction | Evidence | Result |
|--------|----------|-----------|----------|--------|
| Android 1.0.0 (emulator API 35) | Linux 1.0 (Rust production stack) | Android → Linux | `InteropTest#androidToLinux`; two files; Linux auto-approval harness | **Passed** |
| Linux 1.0 (Rust production client + send orchestrator) | Android 1.0.0 (emulator API 35) | Linux → Android | `examples/interop send`; 3 files incl. 20 MiB binary; Android receiver test approved | **Passed** |
| Android 1.0.0 | Android 1.0.0 | loopback on one emulator | `InteropTest#selfInterop` via pinned TLS at `127.0.0.1` | **Passed** (same-device loopback) |
| Android 1.0.0 | Android 1.0.0 | two emulators | second emulator evicted the first on the 7.6 GB host | **Not completed** |
| Linux 1.0 | Linux 1.0 | loopback | 8 integration tests in `tests/network_transfer.rs` | **Passed** |
| Linux 1.0 (tailnet address) | Linux 1.0 (tailnet address) | Tailscale interface `100.86.217.106`, one machine | `tests/tailnet_transfer.rs`: pinned TLS, pairing, approval, 256 KiB SHA-256 verified | **Passed** |
| Windows 1.0 | any | LAN or Tailscale | WiX-free installer and portable zip built in CI; binary not yet run on Windows hardware | **Unverified** |
| macOS client | any | — | not implemented | Not supported |

## What the passing tests exercised

- Certificate pinning and TLS 1.2/1.3 between different key types
  (Android RSA / Linux ECDSA).
- Discovery-independent manual addressing.
- Pairing code → bearer token, including token use on every control/upload call.
- Receiver approval gate.
- Single-file and multi-file sessions.
- A 20 MiB file (above common in-memory buffering thresholds).
- SHA-256 verification on both implementations.
- Non-overwriting placement.
- Android foreground receiver service start.
- Android app launch, navigation surfaces, QR generation, and pairing UI build.

## What remains unverified or untested

- **Two physical Android devices.** No hardware was available. Same-device
  loopback proves the Android wire implementation against itself, but not a
  two-device Wi-Fi path.
- **Android ↔ Android across two emulators.** The host has 7.6 GB RAM. A second
  API-35 emulator caused the first to be killed; the test was abandoned rather
  than reporting an unproven pass.
- **SAF folder picking and organizer moves on a real provider.** Implemented with
  `DocumentFile`/`DocumentsContract`, but not driven end-to-end in this session.
- **QR camera scanning.** ZXing scanner is integrated and the camera permission is
  declared, but an emulator has no useful camera scene; QR *generation* was
  exercised by app launch.
- **Android cancellation/rejection/collision UI paths.** Implemented; the Linux
  suite covers protocol cancellation, rejection and collisions, and Android's
  receiver uses the same duplicate-name policy. No Android-specific automated
  test for these was completed.
- **Network interruption/reconnect.** Interrupted uploads fail and clean up;
  mid-transfer cable/Wi-Fi loss and automatic reconnect were not automated.
- **Large directory trees.** Folder transfer is implemented by recursive SAF
  collection and path-preserving manifests; a multi-thousand-file Android folder
  was not tested.
- **Background execution under Doze/OEM killers.** A foreground dataSync service
  is used, but long background runs on physical OEM firmware were not tested.
- **Windows on real hardware.** The client builds and its unit tests pass on
  `windows-latest`, and the installer and zip are produced by the release
  workflow, but no Windows machine was available to run a transfer, click
  through the firewall prompt, or check SmartScreen behaviour.
- **Tailscale between two sites.** Verified on one machine through its own
  tailnet address, not across two physical networks or two tailnet nodes.
- **Tailscale on Android.** The app accepts and sends to `100.64.0.0/10`
  addresses and shows its tailnet address, but the official Tailscale app was
  not connected on a real device here.
- **macOS.** No client exists. The Rust engine is written to be portable, but
  this is a design claim, not a delivered feature.

## Version compatibility

| App | Protocol | Reads Linux history | Notes |
|-----|----------|---------------------|-------|
| Linux 1.0 | v1 | yes | Rust TUI |
| Android 1.0.0 | v1 | n/a | min API 26, target 35 |

Unknown JSON fields are ignored. Wire changes require a protocol version bump.

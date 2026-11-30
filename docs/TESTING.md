# Testing and verification

Last verification: 2026-11-29. Environment: Linux, Rust 1.99 (minimum supported
1.85), JDK 21 (Temurin), Gradle 8.13, Android SDK 35, API-35 `google_apis` x86_64
emulator with software rendering. The same checks run in CI on every push and
pull request (`.github/workflows/ci.yml`).

## Linux

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release --locked
```

Result: **90 unit tests + 8 integration tests passed**, plus a Tailscale
end-to-end test that binds the receiver to the machine's real tailnet address
and is skipped automatically when no tailnet is present. `clippy` clean; release
binary built at `target/release/filedrop`.

Windows and Android results are reported separately: Windows is built and tested
in CI on `windows-latest` (compilation, unit tests, release build, version
resource, signing and portable packaging), but no Windows hardware was available
here to run a transfer. Interface ranking and the per-address listener machinery
are covered by unit and integration tests that run on Linux; the Windows adapters
that feed them are exercised by CI compilation only. Android runs `testReleaseUnitTest`, builds the release APK and
compiles the instrumentation tests in CI.

The integration suite starts the real TLS receiver and drives it with the real
pinned client. It covers:

- pairing is required for transfers;
- wrong pairing codes and rate limiting;
- receiver approval gating;
- complete transfer, SHA-256 verification, and final placement;
- integrity failure leaves no destination file;
- path-traversal rejection;
- collision-safe numbering without overwrite;
- mid-transfer cancellation.

The TUI was smoke-tested interactively (menu, send, receive, organizer,
settings, help, quit) in a pseudo-terminal. Automated UI snapshot tests are not
used.

## Android build and unit tests

```bash
export JAVA_HOME=/path/to/jdk-21
export ANDROID_HOME=/path/to/android-sdk
./gradlew :app:assembleDebug :app:testDebugUnitTest
```

Result: `BUILD SUCCESSFUL`; JVM tests in `CoreTest` passed (path safety,
collision naming, categories, wire statuses, formatting).

`assembleRelease` produces a debug-key-signed release APK when no release
signing material is configured; with `android/keystore.properties` or the
`ANDROID_KEYSTORE_*` environment variables present it is signed with the project
key instead. Official release builds must use the project key — the release
workflow rejects a debug-signed APK.

## Instrumentation tests (real sockets)

`android/app/src/androidTest/java/com/filedrop/app/InteropTest.kt` runs the
production repository, TLS server/client, pairing, approval, hashing and
placement code.

```bash
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
adb install -r android/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
adb shell am instrument -w \
  -e class 'com.filedrop.app.InteropTest#selfInterop' \
  com.filedrop.app.test/androidx.test.runner.AndroidJUnitRunner
```

Result: `OK (1 test)`. A file sent through pinned TLS to the same Android
receiver was approved, SHA-256 verified, and written to
`Android/data/com.filedrop.app/files/Download/FileDrop/` (the destination in
effect at the time of that run). The test now reads the file back from public
`Downloads/FileDrop/` via MediaStore.

Not yet re-run on a device since the storage change: placement into public
`Downloads/FileDrop/` and into a user-chosen SAF folder are covered by code and
JVM tests only. `:app:compileDebugAndroidTestKotlin` passes.

### Android → Linux

The Linux receiver used the production Rust modules through
`examples/interop receive` (auto-approval only replaces the TUI keypress):

```
RECEIVER_READY {"addr":"0.0.0.0:45998","code":"AHMGWM", ...}
APPROVED 6334bd5e-... from sdk_gphone64_x86_64 (FileDrop)
RESULT {"bytes":56,"files_done":2,"files_total":2,"status":"completed", ...}
```

Android instrumentation result: `OK (1 test)`.
Received: `android-second.txt` (12 B), `android-to-linux.txt` (44 B).

### Linux → Android

Android receiver under instrumentation:

```
READY fingerprint=4ec4f... code=33PPVH port=45998
APPROVING 58d6602c-... from Linux TUI stack files=3
LINUX_TO_ANDROID_OK files=3 bytes=20971575
```

Linux production stack sender:

```
PAIRED token_len=64
RESULT completed sent 3 file(s), 20971575 bytes
```

Files: two small text files plus a 20 MiB random binary. `adb forward` connected
the Linux host to the emulator's HTTPS receiver; the receiver saw a local peer.

### Two emulators

A second API-35 emulator was started, but the 7.6 GB host killed the first
emulator under memory pressure before the sender test could run. The
Android↔Android result above is same-device loopback, not a two-device pass.

## Windows hardware checklist

These need the real Windows machine; CI only proves the source compiles, the unit
suite passes and the installer builds.

1. `filedrop --check-config` prints the Wi-Fi address (`192.168.10.11` in the
   reported setup) as the first LAN address, with the VirtualBox adapter absent.
2. Send from Windows to Android on the same Wi-Fi: Android appears labelled
   `LAN`, transfer completes, received file hash matches.
3. Send from Android to Windows: the header shows the Wi-Fi address and port, the
   pairing code is accepted, the transfer lands in `Downloads\FileDrop`.
4. With the VirtualBox host-only adapter enabled, receiving still works through
   Wi-Fi (the regression that motivated this build).
5. Disable Wi-Fi, re-enable it, wait ~15 s: the header updates and a new transfer
   succeeds without restarting FileDrop.
6. Decline the installer's firewall step once: Windows prompts on first receive;
   allow on private networks and confirm the transfer works.
7. Switch the Wi-Fi profile to Public: receiving is blocked by the firewall rule
   (expected); switching back to Private restores it.

## Not verified

See [the compatibility matrix](COMPATIBILITY.md#what-remains-unverified-or-untested)
for the exact list: physical Android hardware, two-emulator Android↔Android,
camera QR scanning, SAF organizer on a real provider, Android-specific
cancellation/collision UI, and network disconnection/reconnect.

## Reproducing interop

The example harness is part of the repository:

```bash
cargo build --example interop
./target/debug/examples/interop receive --port 45998 --dir /tmp/filedrop-rx
./target/debug/examples/interop send \
  --addr 192.168.1.20:45998 \
  --fingerprint <printed 64-hex> --code <printed code> \
  --file ./some-file
```

It is a test harness over the production modules, not a second implementation.
Remove the auto-approval loop before using it for security testing of human
approval.

# FileDrop for Android

Native Kotlin/Jetpack Compose client for FileDrop. It speaks the same pinned-TLS
protocol as FileDrop for Linux and can exchange files and folders with it.

- Package: `com.filedrop.app`
- Version: 1.0.0 (versionCode 1)
- minSdk: 26 (Android 8.0)
- compileSdk / targetSdk: 35
- UI: Jetpack Compose + Material 3, dark/light/system themes
- Kotlin 2.1.20, AGP 8.9.2, Gradle 8.13, JDK 21

## Features

- **Home** dashboard with receiver status, pairing code, quick actions, recent
  activity, and brand illustration.
- **Send** — nearby discovery, QR scanning, manual IP/port with explicit
  certificate trust, 6-character pairing, multi-file and folder selection via
  SAF, transfer progress/speed/ETA, cancellation.
- **Receive** — large QR code, rotating pairing code, incoming approval cards,
  live progress, received-file location, background receiver.
- **Transfers** — active outgoing/incoming queue and persistent history.
- **Settings** — device name, port, background receiver, theme, organizer folder,
  security summary, version.
- **Organizer** — SAF folder scan into Documents/Images/Videos/Audio/Archives/
  Installers/Code/Other, large-file highlighting, preview, explicit confirmation,
  collision-safe moves, undo.
- Android notifications for the foreground receiver; dark/light themes; responsive
  layouts.

## Build

Prerequisites: JDK 21 and Android SDK platform 35 + build-tools 35.0.0. A local
SDK path is required in `android/local.properties`:

```properties
sdk.dir=/path/to/android-sdk
```

Then:

```bash
cd android
export JAVA_HOME=/path/to/jdk-21
./gradlew :app:assembleDebug
# APK: app/build/outputs/apk/debug/app-debug.apk

./gradlew :app:assembleRelease
# APK: app/build/outputs/apk/release/app-release.apk
```

The release build is signed with the debug keystore so it is installable for
evaluation. It is **not** suitable for Play Store distribution; create a private
release keystore for that.

If no Gradle wrapper JAR is present in a source export, use Gradle 8.13:

```bash
gradle -p android :app:assembleDebug
```

### Install

```bash
adb install -r app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n com.filedrop.app/.MainActivity
```

Or copy the APK to the phone and allow installation from that file manager.

## Permissions

| Permission | Why | Required? |
|------------|-----|-----------|
| `INTERNET` | TLS transfers and discovery | yes |
| `ACCESS_NETWORK_STATE`, `ACCESS_WIFI_STATE` | local network discovery | yes |
| `CHANGE_WIFI_MULTICAST_STATE` | UDP discovery lock | yes |
| `CAMERA` | QR pairing | optional |
| `POST_NOTIFICATIONS` | receiver/transfer status | optional (Android 13+) |
| `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC` | background receiver | yes for background receiving |

No storage permission is requested. Files are picked with the Storage Access
Framework and received into app-specific external storage, so no broad
`READ/WRITE_EXTERNAL_STORAGE` access is needed on any supported version.

## Storage

- Received files: `Android/data/com.filedrop.app/files/Download/FileDrop/`
  (accessible to the app and, on many devices, a file manager; removed on
  uninstall).
- Organizer: only the folder tree explicitly granted through `OpenDocumentTree`.
- Settings/history: app-private SharedPreferences/JSON.
- TLS identity: app-private PKCS#12 with a random password.

Existing files are never overwritten; collisions become `name (1).ext`.

## Networking

- Default TCP receiver port: **45998**.
- UDP discovery port: **45999**.
- Discovery broadcasts `FILEDROP_DISCOVER_V1` and listens for JSON replies.
- Manual connection remains available when multicast/broadcast is blocked.
- The receiver binds the TCP port on all interfaces because mobile Wi-Fi
  addresses change, but rejects every non-loopback/link-local/private source
  before parsing HTTP. Do not port-forward it on a router.
- TLS 1.2/1.3 with a self-signed per-install certificate. The peer certificate's
  SHA-256 fingerprint is pinned for every request. Pairing tokens are 64 hex
  characters and expire after one hour.
- Receiver approval is mandatory. Uploads are refused until approved, then
  streamed, SHA-256 verified, and only then placed.

## Architecture

```
app/src/main/java/com/filedrop/app/
  core/          protocol DTOs, path/crypto utilities, TLS identity
  data/          settings, history, SAF selection, transfer repository
  net/           HTTP-over-TLS receiver, pinned OkHttp client, UDP discovery
  security/      pairing codes, tokens, rate limiting
  transfer/      receiver session state and verified file placement
  service/       foreground dataSync receiver service + notifications
  organizer/     SAF scan/plan/move/undo with persisted journal
  ui/            Compose theme, components, ViewModel, screens
  testing/       instrumentation hook for the live port
```

Single activity, Compose navigation by tab, one `AppViewModel` over a repository
singleton created in `FileDropApplication`. Network and disk work run on
Dispatchers.IO; flows drive Compose state. The receiver HTTP parser is deliberately
small (HTTP/1.1, one request per connection, required Content-Length) to keep the
attack surface limited.

## Tests

```bash
./gradlew :app:testDebugUnitTest
./gradlew :app:assembleDebugAndroidTest

adb install -r app/build/outputs/apk/debug/app-debug.apk
adb install -r app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
adb shell am instrument -w \
  -e class 'com.filedrop.app.InteropTest#selfInterop' \
  com.filedrop.app.test/androidx.test.runner.AndroidJUnitRunner
```

`InteropTest` contains real-socket Android↔Android, Android→Linux, and
Linux→Android receiver scenarios. See [testing](../docs/TESTING.md) and the
[compatibility matrix](../docs/COMPATIBILITY.md) for exact evidence and untested
cases.

## Visual assets

- `res/drawable/ic_filedrop_foreground.xml` — adaptive launcher foreground.
- `res/mipmap-anydpi-v26/ic_launcher*.xml` — adaptive launcher icon.
- `res/drawable/ic_filedrop_logo.xml` — in-app mark.
- `res/drawable/ic_stat_filedrop.xml` — notification icon.
- `res/drawable-nodpi/filedrop_hero.jpg` — generated home illustration; source
  also kept at `../assets/filedrop_hero.jpg`.

Higgsfield was not exposed as a tool in the build environment. No paid
generations were made. The illustration was created with the available image
generator; all interface assets were built as vector/Compose resources rather
than mockups pretending to be functional UI.

## Known limitations

- Two-device Android↔Android was not executed (host RAM killed a second emulator).
- QR *scanning* requires a real camera view; generation and URI parsing are
  implemented.
- Organizer moves depend on the chosen document provider supporting writable
  child documents and may be slow for very large folders.
- Transfers cannot resume after a process/network interruption; they fail safely
  and must be restarted.
- The background receiver is a foreground service; aggressive OEM battery
  managers can still stop it.
- No Android↔Windows/macOS support because those clients do not exist yet.

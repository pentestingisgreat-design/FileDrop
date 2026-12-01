# mvFile for Android

Native Kotlin/Jetpack Compose client for mvFile. It speaks the same pinned-TLS
protocol as mvFile for Linux and can exchange files and folders with it.

- Kotlin namespace: `com.mvfile.app`
- Application id: `com.filedrop.app` (frozen so existing installs upgrade in place)
- Version: 1.1.0 (versionCode 2)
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

## Signing

Release builds are signed with the project key when signing material is
available, and fall back to the debug key otherwise. The fallback exists only so
contributors can install a build; a debug-signed APK is never published as an
official release (the release workflow refuses it).

Create the key yourself and keep it out of Git:

```bash
mkdir -p ~/secrets/mvfile && chmod 700 ~/secrets ~/secrets/mvfile
keytool -genkeypair -v -keystore ~/secrets/mvfile/mvfile-release.jks \
  -storetype PKCS12 -keyalg RSA -keysize 4096 -validity 10000 \
  -alias mvfile -dname "CN=mvFile, O=mvFile"
chmod 600 ~/secrets/mvfile/mvfile-release.jks
```

Keep the key, and a copy of the properties file, in that private directory —
never in the repository and never in a synced or shared folder.

Then point Gradle at it with `android/keystore.properties` (git-ignored):

```properties
storeFile=/home/you/secrets/mvfile/mvfile-release.jks
storePassword=...
keyAlias=mvfile
keyPassword=...
```

`storeFile` is resolved against the `android/` directory unless it is absolute.
The same four values can be supplied through `ANDROID_KEYSTORE_PATH`,
`ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD`,
which is how CI receives them from repository secrets. Back the keystore and its
passwords up: losing them means future releases cannot update installed apps,
because Android rejects an update signed with a different key.

Official mvFile APKs are signed with the project's long-lived release key. Its
distinguished name still reads `CN=FileDrop, O=FileDrop, C=US` because Android
rejects updates signed by a different key; the name is the key's, not the
product's. SHA-256
`23:56:24:7A:46:0F:FF:0F:44:6E:B4:86:70:86:8D:E3:05:38:AF:61:5C:59:52:93:B9:F1:19:33:9A:BC:BA:F7`.
Check any downloaded APK before installing it:

```bash
apksigner verify --print-certs mvFile-<version>-android.apk
```

If no Gradle wrapper JAR is present in a source export, use Gradle 8.13:

```bash
gradle -p android :app:assembleDebug
```

### Install

```bash
adb install -r app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n com.mvfile.app/.MainActivity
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

No broad storage permission is requested. Files are picked, and the receive
folder is granted, through the Storage Access Framework, so
`READ/WRITE_EXTERNAL_STORAGE` is never needed on any supported version.

## Storage

- Received files: the folder chosen under **Settings → Receive folder**. When no
  folder is chosen, they go to the public Downloads collection under
  `Downloads/mvFile/` (Android 10+), which the Files app and other apps can
  open directly. On Android 9 and older without a chosen folder they fall back
  to `Android/data/com.filedrop.app/files/Download/mvFile/` (the application
  id is frozen from the pre-rename release so updates keep working).
- Transfers are staged in app-private cache, SHA-256 verified, then published, so
  a partial or corrupt file never appears in your folder.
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
app/src/main/java/com/mvfile/app/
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
singleton created in `MvFileApplication`. Network and disk work run on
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
  -e class 'com.mvfile.app.InteropTest#selfInterop' \
  com.mvfile.app.test/androidx.test.runner.AndroidJUnitRunner
```

`InteropTest` contains real-socket Android↔Android, Android→Linux, and
Linux→Android receiver scenarios. See [testing](../docs/TESTING.md) and the
[compatibility matrix](../docs/COMPATIBILITY.md) for exact evidence and untested
cases.

## Visual assets

- `res/mipmap-*/ic_launcher*.png` — launcher icons at every density (mdpi–xxxhdpi).
- `res/mipmap-anydpi-v26/ic_launcher*.xml` — adaptive and monochrome launcher icon.
- `res/drawable/ic_mvfile_logo.xml` — in-app mark used by the Home header.
- `res/drawable/ic_stat_mvfile.xml` — notification icon.
- `res/drawable/ic_mvfile_monochrome.xml` — themed-icon layer.
- `res/drawable-nodpi/mvfile_hero.jpg` — home illustration; source also kept at
  `../assets/mvfile_hero.jpg`.

All icons come from the single master design in `../assets/brand/make_brand.py`;
see [the asset notes](../assets/README.md). The illustration was created with the
available image generator; interface assets are real vector/Compose resources,
not mockups.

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

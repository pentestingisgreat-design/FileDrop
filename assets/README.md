# FileDrop visual assets

Consistent identity across the Linux TUI and Android app: deep navy background,
teal (`#35D6C4`) primary, blue (`#5AA9FF`) secondary, warm amber accents.

| Asset | Source | Used by |
|-------|--------|---------|
| Adaptive launcher icon | `android/app/src/main/res/drawable/ic_filedrop_foreground.xml` + `mipmap-anydpi-v26/ic_launcher*.xml` | Android launcher/Android 12 splash |
| In-app mark | `android/app/src/main/res/drawable/ic_filedrop_logo.xml` | Home header |
| Notification icon | `android/app/src/main/res/drawable/ic_stat_filedrop.xml` | Foreground receiver notification |
| Home illustration | `assets/filedrop_hero.jpg`, copied to `android/app/src/main/res/drawable-nodpi/filedrop_hero.jpg` | Android Home |
| TUI text mark | rendered Ratatui header | Linux |

The hero illustration was produced with the image generator available in the
build environment (prompt: two devices exchanging a glowing folder over an
encrypted beam; no text/logos). The source JPEG is preserved here. Interface
chrome, icons, spacing, and typography are implemented as real Compose/vector
resources, not screenshots or mockups.

**Higgsfield:** not exposed as a tool in this session. No credits were purchased
and no paid generations were attempted. This asset set is the original fallback
identity used for the delivered builds.

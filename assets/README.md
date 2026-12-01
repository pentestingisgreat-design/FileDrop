# mvFile visual assets

One identity across Windows, Linux and Android: a near-black navy tile with a
blue, geometric mark and soft radial glow.

| Token | Value |
|-------|-------|
| Background | `#0E1A2C` → `#05080E` gradient, tile radius 22% |
| Primary blue | `#3B82F6` (gradient `#8CC2FF` → `#1D4ED8`) |
| Highlight | `#EAF1FB`, 90–100% |
| Muted text | `#8FA6C4` |

The mark is an abstract lowercase **m** — three nodes joined by two arches, the
initial of mvFile and a picture of three connected devices. It is pure geometry,
so it stays legible from 16 px to 1024 px, and it contains no folder, arrow,
mascot or cloud.

## Source and outputs

Everything is generated from one master design by `assets/brand/make_brand.py`
(`rsvg-convert` and Pillow are the only requirements):

```bash
python3 assets/brand/make_brand.py
```

| Asset | Path | Used by |
|-------|------|---------|
| Master icon (SVG/PNG 1024/512) | `assets/brand/mvfile-icon.svg`, `mvfile-icon.png`, `mvfile-icon-512.png` | source of every platform icon |
| GitHub banner 1280×640 | `assets/brand/mvfile-banner.svg`, `mvfile-banner.png` | README header, repository social preview |
| Monochrome mark | `assets/brand/mvfile-mark-mono.svg` | derived notification icons |
| Windows icon | `packaging/windows/mvfile.ico` (16–256 px) | executable resource, installer |
| Linux icon | `packaging/linux/mvfile.svg`, `mvfile-{16..512}.png` | desktop entry, launchers |
| Android launcher | `android/app/src/main/res/mipmap-*/ic_launcher*.png`, `mipmap-anydpi-v26/ic_launcher*.xml` | launcher, Android 12 splash, themed icons |
| Android in-app marks | `res/drawable/ic_mvfile_logo.xml`, `ic_stat_mvfile.xml`, `ic_mvfile_monochrome.xml` | Home header, notification, monochrome icon |
| Home illustration | `assets/mvfile_hero.jpg`, copied to `res/drawable-nodpi/mvfile_hero.jpg` | Android Home |

The wordmark in the banner is `mvFile` — `mv` in white, `File` in blue, no space.
The banner is also the repository social preview; GitHub only accepts that image
through Settings → Social preview, so upload `assets/brand/mvfile-banner.png`
there after changing the banner.

The home illustration was produced with the image generator available in the
build environment (prompt: laptop and phone exchanging a beam of blue light, no
text, no logos, no folder). All interface chrome, icons and typography are real
Compose/vector resources, not mockups.

**Higgsfield:** not exposed as a tool in this session. No credits were purchased
and no paid generations were attempted.

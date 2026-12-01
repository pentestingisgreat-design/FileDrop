#!/usr/bin/env python3
"""Generate every mvFile brand asset from one master design.

Run from the project root:

    python3 assets/brand/make_brand.py

Outputs:
  assets/brand/mvfile-icon.svg/.png       master icon (1024 px)
  assets/brand/mvfile-banner.svg/.png     GitHub social preview (1280x640)
  packaging/windows/mvfile.ico            Windows executable/installer icon
  packaging/linux/mvfile.svg + PNG sizes  Linux desktop icon
  android/.../res/...                     adaptive/legacy launcher icons and
                                          in-app vector marks

The mark is an abstract lowercase "m" built from three nodes and two arches:
the initial of mvFile and a picture of three connected devices. It uses only
geometry, so it stays crisp from 16 px to 1024 px.
"""

import math
import os
import subprocess
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
BRAND = ROOT / "assets" / "brand"

# Palette -------------------------------------------------------------------
INK = "#EAF1FB"          # near-white
BLUE_LIGHT = "#8CC2FF"
BLUE = "#3B82F6"
BLUE_DEEP = "#1D4ED8"
BG_TOP = "#0E1A2C"
BG_BOTTOM = "#05080E"
MUTED = "#8FA6C4"

# Geometry ------------------------------------------------------------------
# Canvas is 1024x1024; the mark has the same proportions on every platform.
STROKE = 96
STEM_X = (306, 512, 718)
STEM_TOP = 486
STEM_BOTTOM = 712
ARCH_R = (STEM_X[1] - STEM_X[0]) / 2


def icon_svg(size: int = 1024, background: bool = True, padding: float = 1.0) -> str:
    """Master icon. `padding` < 1 shrinks the mark, used for Android safe zones."""
    scale = padding
    cx = 512
    cy = 512
    left = f"M{STEM_X[0]} {STEM_BOTTOM} V{STEM_TOP} A{ARCH_R} {ARCH_R} 0 0 1 {STEM_X[1]} {STEM_TOP}"
    right = f"M{STEM_X[1]} {STEM_TOP} A{ARCH_R} {ARCH_R} 0 0 1 {STEM_X[2]} {STEM_TOP} V{STEM_BOTTOM}"
    mark = f"{left} V{STEM_BOTTOM} {right}"
    # Re-centre the mark (its bounding box is 512 x 377, centred at y=551).
    ty = 512 - 551
    glyph = f"""
  <g transform="translate({cx} {cy}) scale({scale}) translate({-cx} {-cy}) translate(0 {ty})">
    <path d="{mark}" fill="none" stroke="url(#markGlow)" stroke-width="{STROKE + 44}"
          stroke-linecap="round" opacity="0.55"/>
    <path d="{mark}" fill="none" stroke="url(#mark)" stroke-width="{STROKE}"
          stroke-linecap="round"/>
    <circle cx="{STEM_X[0]}" cy="{STEM_BOTTOM}" r="24" fill="{INK}"/>
    <circle cx="{STEM_X[1]}" cy="{STEM_BOTTOM}" r="24" fill="{INK}"/>
    <circle cx="{STEM_X[2]}" cy="{STEM_BOTTOM}" r="24" fill="{INK}"/>
  </g>"""

    bg = ""
    if background:
        bg = f"""
  <rect width="1024" height="1024" rx="228" fill="url(#bg)"/>
  <rect width="1024" height="1024" rx="228" fill="url(#glow)"/>
  <circle cx="512" cy="512" r="330" fill="none" stroke="#3B82F6" stroke-width="2" opacity="0.16"/>
  <circle cx="512" cy="512" r="398" fill="none" stroke="#3B82F6" stroke-width="2" opacity="0.08"/>
  <rect width="1024" height="1024" rx="228" fill="url(#sheen)"/>
  <rect width="1024" height="1024" rx="228" fill="none" stroke="#FFFFFF" stroke-width="2"
        opacity="0.07"/>"""

    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}"
     viewBox="0 0 1024 1024">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="{BG_TOP}"/>
      <stop offset="1" stop-color="{BG_BOTTOM}"/>
    </linearGradient>
    <radialGradient id="glow" cx="50%" cy="38%" r="62%">
      <stop offset="0" stop-color="#2F6FEB" stop-opacity="0.42"/>
      <stop offset="1" stop-color="#2F6FEB" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="mark" x1="0.15" y1="0" x2="0.9" y2="1">
      <stop offset="0" stop-color="{BLUE_LIGHT}"/>
      <stop offset="0.5" stop-color="{BLUE}"/>
      <stop offset="1" stop-color="{BLUE_DEEP}"/>
    </linearGradient>
    <linearGradient id="markGlow" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#5EA0FF" stop-opacity="0.5"/>
      <stop offset="1" stop-color="#1D4ED8" stop-opacity="0.25"/>
    </linearGradient>
    <linearGradient id="sheen" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#FFFFFF" stop-opacity="0.05"/>
      <stop offset="0.55" stop-color="#FFFFFF" stop-opacity="0"/>
    </linearGradient>
  </defs>{bg}{glyph}
</svg>
"""


def mark_path() -> str:
    """The mark as one SVG path: two stems joined by two arches."""
    return (f"M{STEM_X[0]} {STEM_BOTTOM} V{STEM_TOP} "
            f"A{ARCH_R} {ARCH_R} 0 0 1 {STEM_X[1]} {STEM_TOP} V{STEM_BOTTOM} "
            f"M{STEM_X[1]} {STEM_TOP} "
            f"A{ARCH_R} {ARCH_R} 0 0 1 {STEM_X[2]} {STEM_TOP} V{STEM_BOTTOM}")


def monochrome_svg() -> str:
    """Solid white mark for Android notification icons."""
    match = mark_path()
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024"
     viewBox="0 0 1024 1024">
  <path d="{match}" fill="none" stroke="#FFFFFF" stroke-width="{STROKE + 24}"
        stroke-linecap="round"/>
</svg>
"""


def banner_svg() -> str:
    """1280x640 GitHub social preview with the exact wordmark."""
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="640"
     viewBox="0 0 1280 640">
  <defs>
    <linearGradient id="bbg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#0C1727"/>
      <stop offset="0.55" stop-color="#070C15"/>
      <stop offset="1" stop-color="#04070C"/>
    </linearGradient>
    <radialGradient id="bglow" cx="26%" cy="46%" r="46%">
      <stop offset="0" stop-color="#2F6FEB" stop-opacity="0.32"/>
      <stop offset="1" stop-color="#2F6FEB" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="bmark" x1="0.15" y1="0" x2="0.9" y2="1">
      <stop offset="0" stop-color="#BFDBFF"/>
      <stop offset="0.5" stop-color="#5C9DFF"/>
      <stop offset="1" stop-color="#2F6FEB"/>
    </linearGradient>
    <linearGradient id="wordFile" x1="0" y1="0" x2="1" y2="0.6">
      <stop offset="0" stop-color="#6FAEFF"/>
      <stop offset="1" stop-color="#2F6FEB"/>
    </linearGradient>
    <linearGradient id="fade" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0" stop-color="#FFFFFF" stop-opacity="0.10"/>
      <stop offset="1" stop-color="#FFFFFF" stop-opacity="0"/>
    </linearGradient>
  </defs>
  <rect width="1280" height="640" fill="url(#bbg)"/>
  <rect width="1280" height="640" fill="url(#bglow)"/>
  <g opacity="0.10" stroke="#7FB0FF" stroke-width="1.5">
    <circle cx="286" cy="320" r="196" fill="none"/>
    <circle cx="286" cy="320" r="256" fill="none"/>
    <circle cx="286" cy="320" r="318" fill="none"/>
  </g>
  <g transform="translate(142 152)">
    <rect width="336" height="336" rx="75" fill="#0C1728" stroke="#1E3A63" stroke-width="2"/>
    <g transform="translate(168 168) scale(0.46) translate(-512 -547.5)">
      <path d="{mark_path()}"
            fill="none" stroke="url(#bmark)" stroke-width="{STROKE}"
            stroke-linecap="round"/>
      <circle cx="{STEM_X[0]}" cy="{STEM_BOTTOM}" r="24" fill="{INK}"/>
      <circle cx="{STEM_X[1]}" cy="{STEM_BOTTOM}" r="24" fill="{INK}"/>
      <circle cx="{STEM_X[2]}" cy="{STEM_BOTTOM}" r="24" fill="{INK}"/>
    </g>
  </g>
  <text x="520" y="345" font-family="Noto Sans, Liberation Sans, sans-serif"
        font-size="150" font-weight="700" letter-spacing="-4">
    <tspan fill="#F3F7FD">mv</tspan><tspan fill="url(#wordFile)">File</tspan>
  </text>
  <text x="524" y="414" font-family="Noto Sans, Liberation Sans, sans-serif"
        font-size="29" fill="{MUTED}" letter-spacing="3.2">
    DIRECT FILE TRANSFER · LAN + TAILSCALE
  </text>
  <line x1="524" y1="452" x2="1150" y2="452" stroke="url(#fade)" stroke-width="1.5"/>
  <text x="524" y="497" font-family="Noto Sans, Liberation Sans, sans-serif"
        font-size="22" fill="#5F7695" letter-spacing="2.4">
    WINDOWS · LINUX · ANDROID
  </text>
</svg>
"""


# Android vector export -----------------------------------------------------
def android_foreground_svg() -> str:
    """108x108dp adaptive-icon foreground with the mark inside the 66dp safe zone."""
    # Mark drawn in the 1024 space then mapped to dp through the group transform.
    match = mark_path()
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="108" height="108"
     viewBox="0 0 108 108">
  <g transform="translate(54 54) scale(0.0625) translate(-512 -512) translate(0 24)">
    <path d="{match}" fill="none" stroke="url(#m)" stroke-width="{STROKE}"
          stroke-linecap="round"/>
  </g>
  <defs>
    <linearGradient id="m" x1="0.15" y1="0" x2="0.9" y2="1">
      <stop offset="0" stop-color="{BLUE_LIGHT}"/>
      <stop offset="0.5" stop-color="{BLUE}"/>
      <stop offset="1" stop-color="{BLUE_DEEP}"/>
    </linearGradient>
  </defs>
</svg>
"""


ANDROID_PATHS = {
    # One path per gradient stop is not possible on a vector; a single blue
    # stroke keeps the launcher icon deterministic across Android versions.
    "foreground": (
        "M31.5 74.5 L31.5 49.5 A10.6 10.6 0 0 1 52.7 49.5 L52.7 74.5 "
        "M52.7 49.5 A10.6 10.6 0 0 1 73.9 49.5 L73.9 74.5"
    ),
}


def render(svg: str, out: Path, width: int, height: int | None = None) -> None:
    out.parent.mkdir(parents=True, exist_ok=True)
    tmp = out.with_suffix(".tmp.svg")
    tmp.write_text(svg, encoding="utf-8")
    cmd = ["rsvg-convert", "-w", str(width)]
    if height:
        cmd += ["-h", str(height)]
    cmd += ["-o", str(out), str(tmp)]
    subprocess.run(cmd, check=True)
    tmp.unlink()


def main() -> None:
    BRAND.mkdir(parents=True, exist_ok=True)

    icon = icon_svg()
    (BRAND / "mvfile-icon.svg").write_text(icon, encoding="utf-8")
    render(icon, BRAND / "mvfile-icon.png", 1024)
    render(icon, BRAND / "mvfile-icon-512.png", 512)

    banner = banner_svg()
    (BRAND / "mvfile-banner.svg").write_text(banner, encoding="utf-8")
    render(banner, BRAND / "mvfile-banner.png", 1280, 640)

    mono = monochrome_svg()
    (BRAND / "mvfile-mark-mono.svg").write_text(mono, encoding="utf-8")

    # Windows .ico ----------------------------------------------------------
    ico_sizes = [16, 24, 32, 48, 64, 128, 256]
    frames = []
    for size in ico_sizes:
        p = BRAND / f".ico-{size}.png"
        render(icon, p, size)
        frames.append(Image.open(p).convert("RGBA"))
        p.unlink()
    ico = ROOT / "packaging" / "windows" / "mvfile.ico"
    frames[-1].save(ico, format="ICO", sizes=[(s, s) for s in ico_sizes])

    # Linux icon ------------------------------------------------------------
    linux = ROOT / "packaging" / "linux"
    linux.mkdir(parents=True, exist_ok=True)
    (linux / "mvfile.svg").write_text(icon, encoding="utf-8")
    for size in (16, 24, 32, 48, 64, 128, 256, 512):
        render(icon, linux / f"mvfile-{size}.png", size)

    # Android ---------------------------------------------------------------
    res = ROOT / "android" / "app" / "src" / "main" / "res"
    densities = {
        "mdpi": 1.0,
        "hdpi": 1.5,
        "xhdpi": 2.0,
        "xxhdpi": 3.0,
        "xxxhdpi": 4.0,
    }
    for dpi, factor in densities.items():
        out = res / f"mipmap-{dpi}"
        out.mkdir(parents=True, exist_ok=True)
        # Adaptive foreground: 108dp canvas.
        render(icon_svg(background=False), out / "ic_launcher_foreground.png",
               round(108 * factor))
        # Legacy launcher icon: 48dp canvas, rounded dark tile.
        render(icon, out / "ic_launcher.png", round(48 * factor))
        render(icon, out / "ic_launcher_round.png", round(48 * factor))

    # Adaptive background is a flat colour; keep a single dark blue value.
    (res / "mipmap-anydpi-v26").mkdir(parents=True, exist_ok=True)
    adaptive = """<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@color/mvfile_icon_background" />
    <foreground android:drawable="@mipmap/ic_launcher_foreground" />
    <monochrome android:drawable="@drawable/ic_mvfile_monochrome" />
</adaptive-icon>
"""
    (res / "mipmap-anydpi-v26" / "ic_launcher.xml").write_text(adaptive, encoding="utf-8")
    (res / "mipmap-anydpi-v26" / "ic_launcher_round.xml").write_text(adaptive, encoding="utf-8")

    def vector(name: str, size: int, paths: str, color: str = "#3B82F6") -> None:
        body = f"""<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="{size}dp"
    android:height="{size}dp"
    android:viewportWidth="108"
    android:viewportHeight="108">
{paths}
</vector>
"""
        (res / "drawable" / f"{name}.xml").write_text(body, encoding="utf-8")

    res_drawable = res / "drawable"
    res_drawable.mkdir(parents=True, exist_ok=True)

    # In-app logo: blue mark with light nodes.
    logo_paths = f"""    <path
        android:fillColor="#00000000"
        android:pathData="{ANDROID_PATHS['foreground']}"
        android:strokeColor="{BLUE}"
        android:strokeLineCap="round"
        android:strokeWidth="8.4" />
"""
    for x in (31.5, 52.7, 73.9):
        logo_paths += f"""    <path
        android:fillColor="{INK}"
        android:pathData="M{x - 2.6},72 A2.6,2.6 0 1 0 {x + 2.6},72 A2.6,2.6 0 1 0 {x - 2.6},72" />
"""
    vector("ic_mvfile_logo", 96, logo_paths)

    mono_paths = f"""    <path
        android:fillColor="#00000000"
        android:pathData="{ANDROID_PATHS['foreground']}"
        android:strokeColor="#FFFFFFFF"
        android:strokeLineCap="round"
        android:strokeWidth="9.2" />
"""
    vector("ic_stat_mvfile", 24, mono_paths)
    vector("ic_mvfile_monochrome", 108, mono_paths)

    # Remove the superseded icon files so no stale brand asset ships.
    for stale in [
        res_drawable / "ic_filedrop_foreground.xml",
        res_drawable / "ic_filedrop_logo.xml",
        res_drawable / "ic_stat_filedrop.xml",
        res / "drawable-nodpi" / "filedrop_hero.jpg",
    ]:
        if stale.exists():
            stale.unlink()

    print("brand assets written")


if __name__ == "__main__":
    main()

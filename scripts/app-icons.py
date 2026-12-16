#!/usr/bin/env python3
# App icons from the logo: ./Workflowice.sh app-icons [logo.png]. Without an argument, assets/logo.png. The logo is used
# as drawn (a "W" with its own transparency, no tile or backing plate), so it looks the same on dark and light themes,
# panels and the desktop. Writes square icons to src-tauri/icons/* (packages, window, tray), a wide logo for the UI
# (src/assets/logo.png) and one for the README (docs/img/logo.png).
import sys
from pathlib import Path

try:
    from PIL import Image
except ImportError:
    sys.exit("✗ Pillow is required: sudo apt install python3-pil")

ROOT = Path(__file__).resolve().parent.parent
SRC = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "assets/logo.png"
ICONS = ROOT / "src-tauri/icons"

if not SRC.is_file():
    sys.exit(f"✗ Logo file not found: {SRC}")
logo = Image.open(SRC).convert("RGBA")
# The bounds follow what the eye sees: pixels with 1/255 alpha scattered over the canvas are ignored.
box = logo.getchannel("A").point(lambda v: 255 if v > 8 else 0).getbbox()
if not box:
    sys.exit(f"✗ {SRC} has no visible image")
# Fully transparent pixels may still carry a color (black): zero them so it does not bleed into the edges when
# downscaling.
mark = Image.new("RGBA", logo.size, (0, 0, 0, 0))
mark.paste(logo, mask=logo.getchannel("A"))
mark = mark.crop(box)


def scaled(img: Image.Image, w: int, h: int) -> Image.Image:
    """Alpha-aware (premultiplied) downscaling so the edges do not darken."""
    return img.convert("RGBa").resize((w, h), Image.LANCZOS).convert("RGBA")


def square(size: int, fill: float) -> Image.Image:
    """Transparent size×size square; the "W" takes `fill` of the width and is centered."""
    w = round(size * fill)
    h = max(1, round(w * mark.height / mark.width))
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    out.alpha_composite(scaled(mark, w, h), ((size - w) // 2, (size - h) // 2))
    return out


def icon(size: int) -> Image.Image:
    # The "W" is wide (~2.8 : 1): nearly full width in small icons, with a small margin in large ones.
    return square(size, 1.0 if size <= 32 else 0.92)


def wide(height: int) -> Image.Image:
    """Wide logo without margins — for the UI and the README."""
    return scaled(mark, round(height * mark.width / mark.height), height)


pngs = {"32x32.png": 32, "64x64.png": 64, "128x128.png": 128, "128x128@2x.png": 256, "icon.png": 512,
        "Square30x30Logo.png": 30, "Square44x44Logo.png": 44, "Square71x71Logo.png": 71, "Square89x89Logo.png": 89,
        "Square107x107Logo.png": 107, "Square142x142Logo.png": 142, "Square150x150Logo.png": 150,
        "Square284x284Logo.png": 284, "Square310x310Logo.png": 310, "StoreLogo.png": 50}
for name, size in pngs.items():
    icon(size).save(ICONS / name)
# Tray: the panel shows ~22–24 px — the "W" spans the full width.
square(64, 1.0).save(ICONS / "tray.png")
# .ico — every size separately (Windows picks a ready one instead of shrinking 256); .icns — to complete the Tauri set.
sizes = [16, 24, 32, 48, 64, 128, 256]
icon(256).save(ICONS / "icon.ico", sizes=[(s, s) for s in sizes], append_images=[icon(s) for s in sizes[:-1]])
icon(1024).save(ICONS / "icon.icns")
for path in (ROOT / "src/assets/logo.png", ROOT / "docs/img/logo.png"):
    path.parent.mkdir(parents=True, exist_ok=True)
    wide(192).save(path)
# Android: adaptive icon — 108 dp foreground, and the system (Samsung — squircle, others — circle)
# shows only the middle 66 dp. The "W" stays within 58 % of the width so the mask does not clip it; dark background, as in the logo.
ANDROID = ROOT / "src-tauri/gen/android/app/src/main/res"
ANDROID_BG = (0x1D, 0x20, 0x25, 255)
if ANDROID.is_dir():
    for dpi, scale in {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}.items():
        d = ANDROID / f"mipmap-{dpi}"
        d.mkdir(exist_ok=True)
        square(round(108 * scale), 0.58).save(d / "ic_launcher_foreground.png")
        # Old launchers without adaptive icons: a 48 dp square with a dark background and rounded corners / a circle.
        n = round(48 * scale)
        flat = Image.new("RGBA", (n, n), ANDROID_BG)
        flat.alpha_composite(square(n, 0.78))
        from PIL import ImageDraw
        for name, radius in (("ic_launcher.png", n // 5), ("ic_launcher_round.png", n // 2)):
            m = Image.new("L", (n, n), 0)
            ImageDraw.Draw(m).rounded_rectangle((0, 0, n - 1, n - 1), radius=radius, fill=255)
            out = Image.new("RGBA", (n, n), (0, 0, 0, 0))
            out.paste(flat, mask=m)
            out.save(d / name)
    (ANDROID / "mipmap-anydpi-v26").mkdir(exist_ok=True)
    for name in ("ic_launcher.xml", "ic_launcher_round.xml"):
        (ANDROID / "mipmap-anydpi-v26" / name).write_text(
            '<?xml version="1.0" encoding="utf-8"?>\n<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
            '    <background android:drawable="@color/ic_launcher_background" />\n'
            '    <foreground android:drawable="@mipmap/ic_launcher_foreground" />\n'
            '    <monochrome android:drawable="@mipmap/ic_launcher_foreground" />\n</adaptive-icon>\n')
    (ANDROID / "values" / "ic_launcher_background.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n<resources>\n    <color name="ic_launcher_background">#%02X%02X%02X</color>\n</resources>\n'
        % ANDROID_BG[:3])
print(f"✓ Icons from {SRC.name}: {len(pngs) + 3} files in src-tauri/icons, UI logo — src/assets/logo.png, "
      "README logo — docs/img/logo.png" + (", Android icons — src-tauri/gen/android" if ANDROID.is_dir() else ""))

"""Builds every app icon from assets/logo.png.

  Android: android/res/mipmap-*/ic_launcher.png (+ adaptive icon for Android 8+)
  iOS:     ios/Assets.xcassets/AppIcon.appiconset/*

Run:  python3 scripts/gen_icons.py
"""
import json, os
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
logo = Image.open(os.path.join(ROOT, "assets", "logo.png")).convert("RGBA")

# Make it square (pad with the corner colour) so any logo shape works.
corner = logo.getpixel((2, 2))
# A transparent logo stays transparent on Android; iOS needs an opaque icon, so it gets a dark plate.
transparent_bg = "#00000000" if corner[3] == 0 else None
bg_rgb = corner[:3] if corner[3] > 0 else (16, 20, 32)
w, h = logo.size
if w != h:
    side = max(w, h)
    sq = Image.new("RGBA", (side, side), bg_rgb + (255,))
    sq.alpha_composite(logo, ((side - w) // 2, (side - h) // 2))
    logo = sq

def opaque(size):
    """Logo flattened onto its background colour (no alpha: required by iOS)."""
    im = Image.new("RGBA", logo.size, bg_rgb + (255,))
    im.alpha_composite(logo)
    return im.convert("RGB").resize((size, size), Image.LANCZOS)

def clear(size):
    """Logo keeping its transparent background (Android, desktop and in-app)."""
    return logo.resize((size, size), Image.LANCZOS)

# ---------------- Android ----------------
res = os.path.join(ROOT, "android", "res")
dens = {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}
for name, f in dens.items():
    d = os.path.join(res, f"mipmap-{name}")
    os.makedirs(d, exist_ok=True)
    clear(int(48 * f)).save(os.path.join(d, "ic_launcher.png"))
    # Adaptive foreground: 108dp canvas, logo inside the 72dp safe zone, no plate behind it.
    size = int(108 * f)
    inner = int(size * 0.70)
    fg = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    fg.alpha_composite(clear(inner), ((size - inner) // 2, (size - inner) // 2))
    fg.save(os.path.join(d, "ic_launcher_foreground.png"))
any_dir = os.path.join(res, "mipmap-anydpi-v26")
os.makedirs(any_dir, exist_ok=True)
with open(os.path.join(any_dir, "ic_launcher.xml"), "w") as fh:
    fh.write('<?xml version="1.0" encoding="utf-8"?>\n'
             '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
             '    <background android:drawable="@color/ic_launcher_background"/>\n'
             '    <foreground android:drawable="@mipmap/ic_launcher_foreground"/>\n'
             '</adaptive-icon>\n')
vals = os.path.join(res, "values")
os.makedirs(vals, exist_ok=True)
with open(os.path.join(vals, "colors.xml"), "w") as fh:
    fh.write('<?xml version="1.0" encoding="utf-8"?>\n<resources>\n'
             '    <color name="ic_launcher_background">%s</color>\n</resources>\n' % (transparent_bg or '#%02X%02X%02X' % bg_rgb))

# ---------------- iOS ----------------
icon_dir = os.path.join(ROOT, "ios", "Assets.xcassets", "AppIcon.appiconset")
os.makedirs(icon_dir, exist_ok=True)
specs = [  # (idiom, size pt, scale)
    ("iphone", 20, 2), ("iphone", 20, 3), ("iphone", 29, 2), ("iphone", 29, 3),
    ("iphone", 40, 2), ("iphone", 40, 3), ("iphone", 60, 2), ("iphone", 60, 3),
    ("ipad", 20, 1), ("ipad", 20, 2), ("ipad", 29, 1), ("ipad", 29, 2),
    ("ipad", 40, 1), ("ipad", 40, 2), ("ipad", 76, 1), ("ipad", 76, 2), ("ipad", 83.5, 2),
    ("ios-marketing", 1024, 1),
]
images = []
for idiom, pt, sc in specs:
    px = int(round(pt * sc))
    fname = f"icon-{idiom}-{pt}@{sc}x.png"
    opaque(px).save(os.path.join(icon_dir, fname))
    images.append({"idiom": idiom, "size": f"{pt:g}x{pt:g}", "scale": f"{sc}x", "filename": fname})
with open(os.path.join(icon_dir, "Contents.json"), "w") as fh:
    json.dump({"images": images, "info": {"version": 1, "author": "xcode"}}, fh, indent=2)
with open(os.path.join(ROOT, "ios", "Assets.xcassets", "Contents.json"), "w") as fh:
    json.dump({"info": {"version": 1, "author": "xcode"}}, fh, indent=2)
# ---------------- In-app / desktop ----------------
clear(128).save(os.path.join(ROOT, "assets", "logo_128.png"))
clear(512).save(os.path.join(ROOT, "assets", "logo_512.png"))
for n in (16, 32, 64):
    with open(os.path.join(ROOT, "assets", f"icon{n}.rgba"), "wb") as fh:
        fh.write(clear(n).convert("RGBA").tobytes())
print("icons generated")

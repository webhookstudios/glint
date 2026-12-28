#!/usr/bin/env python3
"""Draws the app's icons as Android vector files: Phosphor shapes (the same set the desktop
Glint uses) and the launcher icon's background. Needs fontTools."""
import glob, os, re
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "../app/src/main/res/drawable")
KIT = sorted(glob.glob(os.path.expanduser("~/.cargo/registry/src/*/egui-phosphor-0.15.0")))[-1]

REGULAR = """BANDAIDS PAINT_BRUSH GRADIENT CIRCLE_DASHED EYE EYE_SLASH COPY CLIPBOARD_TEXT IMAGES HEART FOLDERS FOLDER_SIMPLE GEAR_SIX ARROW_LEFT SHARE_NETWORK SLIDERS_HORIZONTAL INFO X CHECK DOTS_THREE_VERTICAL SUN PALETTE CROP ARROW_COUNTER_CLOCKWISE MAGIC_WAND ARROW_U_UP_LEFT ARROW_U_UP_RIGHT APERTURE TRASH CARET_RIGHT INTERSECT_THREE SELECTION ARROW_ARC_LEFT ARROW_ARC_RIGHT FLIP_HORIZONTAL FLIP_VERTICAL BROOM IMAGE_SQUARE LAYOUT""".split()
FILL = "BANDAIDS IMAGES HEART FOLDERS SUN PALETTE CROP INTERSECT_THREE SELECTION APERTURE".split()

VECTOR = """<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="{size}dp" android:height="{size}dp" android:viewportWidth="{box}" android:viewportHeight="{box}">
{body}
</vector>
"""

def save(name, size, box, body):
    with open(os.path.join(OUT, name + ".xml"), "w") as f:
        f.write(VECTOR.format(size=size, box=box, body=body))

def path(d, color, indent="    "):
    return f'{indent}<path android:fillColor="{color}" android:pathData="{d}" />'

codes = dict(re.findall(r'pub const (\w+): &str = "\\u\{(\w+)\}"', open(KIT + "/src/variants/codepoints.rs").read()))
os.makedirs(OUT, exist_ok=True)
for font, names, tail in [("Phosphor.ttf", REGULAR, ""), ("Phosphor-Fill.ttf", FILL, "_fill")]:
    t = TTFont(f"{KIT}/res/{font}")
    glyphs, cmap, top = t.getGlyphSet(), t.getBestCmap(), t["hhea"].ascent
    for n in names:
        g = cmap[int(codes[n], 16)]
        pen = SVGPathPen(glyphs, ntos=lambda v: f"{v:.0f}")
        # Fonts measure up from the baseline, screens down from the top.
        glyphs[g].draw(TransformPen(pen, (1, 0, 0, -1, (1024 - glyphs[g].width) / 2, top)))
        save("ph_" + n.lower() + tail, 24, 1024, path(pen.getCommands(), "#FFFFFFFF"))

with open(os.path.join(OUT, "ic_launcher_background.xml"), "w") as f:
    f.write("""<?xml version="1.0" encoding="utf-8"?>
<shape xmlns:android="http://schemas.android.com/apk/res/android">
    <gradient android:angle="270" android:startColor="@color/icon_top" android:endColor="@color/icon_bottom" />
</shape>
""")
print(len(os.listdir(OUT)), "drawables")

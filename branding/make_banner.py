#!/usr/bin/env python3
"""Builds the README pictures from e2e.sh screenshots: make_banner.py LIGHT_DIR DARK_DIR
Needs Pillow, fonttools and brotli, and node_modules for the fonts."""
import io, os, sys
from fontTools.ttLib import TTFont
from PIL import Image, ImageDraw, ImageFilter, ImageFont
light, dark = map(os.path.abspath, sys.argv[1:3])
os.chdir(os.path.dirname(os.path.abspath(__file__)))
from make_logos import INK, LOGOS, TILE, render
os.makedirs("../docs", exist_ok=True)

def font(family, size, weight):
    f = TTFont(f"../node_modules/@fontsource-variable/{family}/files/{family}-latin-wght-normal.woff2"); f.flavor = None
    b = io.BytesIO(); f.save(b); b.seek(0)
    out = ImageFont.truetype(b, size); out.set_variation_by_axes([weight]); return out

def window(path, width, height=None):
    """A screenshot with its rounded corners cut out."""
    im = Image.open(path).convert("RGB"); im = im.crop((0, 0, im.width, height or im.height)); w, h = im.size
    m = Image.new("L", (w * 4, h * 4)); ImageDraw.Draw(m).rounded_rectangle((2, 2, w * 4 - 3, h * 4 - 3), 52, fill=255)
    im.putalpha(m.resize((w, h), Image.LANCZOS))
    return im.resize((width, round(h * width / w)), Image.LANCZOS)

def place(base, im, x, y):
    shadow = Image.new("RGBA", base.size); shadow.paste((30, 34, 8, 110), (x, y + 18), im.getchannel("A"))
    base.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(26))); base.alpha_composite(im, (x, y))

mark = LOGOS[1][2]
b = Image.new("RGBA", (1280, 640), TILE); d = ImageDraw.Draw(b)
place(b, window(f"{dark}/live-transcript.png", 760), 690, 60)
place(b, window(f"{light}/home.png", 760), 600, 200)
b.alpha_composite(render(mark, 230, tile=False), (36, 48))
d = ImageDraw.Draw(b)
d.text((68, 236), "Oats", INK, font("besley", 124, 500))
d.text((74, 420), "Meeting notes for\nLinux people.", INK, font("hanken-grotesk", 38, 600), spacing=8)
d.text((75, 542), "Unofficial. Open source. Works with Granola.", "#4a5215", font("hanken-grotesk", 20, 600))
b.convert("RGB").save("../docs/banner.png", optimize=True)

for theme, folder in (("light", light), ("dark", dark)):
    for name, height in (("home", None), ("transcript", 480), ("enhanced", 480)):
        window(f"{folder}/{name}.png", 1200, height).save(f"../docs/{name}-{theme}.png", optimize=True)

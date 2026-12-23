#!/usr/bin/env python3
"""Draws the logo candidates: logo-N.svg each, plus a comparison sheet (needs Pillow)."""
import math
from PIL import Image, ImageDraw, ImageFont
INK, TILE = "#292929", "#b2c248"

def smooth(t): return t * t * (3 - 2 * t)
def stroke(points, widths):
    """Outline of a brush stroke with round ends, as one polygon."""
    n = len(points); left, right = [], []
    for i, (x, y) in enumerate(points):
        a, b = points[max(0, i - 1)], points[min(n - 1, i + 1)]
        d = math.hypot(b[0] - a[0], b[1] - a[1]) or 1
        nx, ny, w = -(b[1] - a[1]) / d, (b[0] - a[0]) / d, widths[i] / 2
        left.append((x + nx * w, y + ny * w)); right.append((x - nx * w, y - ny * w))
    def cap(center, start, end_sign):
        a0 = math.atan2(start[1] - center[1], start[0] - center[0]); r = math.dist(center, start)
        return [(center[0] + r * math.cos(a0 + end_sign * math.pi * k / 12), center[1] + r * math.sin(a0 + end_sign * math.pi * k / 12)) for k in range(1, 12)]
    return left + cap(points[-1], left[-1], -1) + right[::-1] + cap(points[0], right[0], -1)

def spiral(turns, r0, r1, start, cw=1, sx=1, sy=1, tilt=0, c=(256, 256), w=(30, 46), n=260, power=1):
    """From the outer end inwards. `w` is the width at the ends and in the middle."""
    pts, ws = [], []
    for i in range(n + 1):
        t = i / n; r = r0 + (r1 - r0) * t ** power; a = start + cw * turns * 2 * math.pi * t
        x, y = r * math.cos(a) * sx, r * math.sin(a) * sy
        pts.append((c[0] + x * math.cos(tilt) - y * math.sin(tilt), c[1] + x * math.sin(tilt) + y * math.cos(tilt)))
        ws.append(w[0] + (w[1] - w[0]) * smooth(min(1, 4 * min(t, 1 - t))) + 1.6 * math.sin(a * 5) + 1.1 * math.sin(a * 11))
    return stroke(pts, ws)

def grain(cx, cy, length, width, angle):
    """A pointed oat, tip along `angle`."""
    out = []
    for i in range(80):
        u = 2 * math.pi * i / 80
        x = math.cos(u) * length / 2; y = math.sin(u) * width / 2 * (1 - .38 * math.cos(u))
        out.append((cx + x * math.cos(angle) - y * math.sin(angle), cy + x * math.sin(angle) + y * math.cos(angle)))
    return out

rad = math.radians
def sprig():
    tail = [(256 + 122 * math.cos(rad(-20)) + 0, 0)]
    coil = spiral(1.55, 118, 22, rad(0), 1, c=(226, 304), w=(34, 42))
    pts = [(344 + 34 * smooth(t) , 304 - 206 * t) for t in [i / 60 for i in range(61)]]
    return [coil, stroke(pts, [34 - 14 * i / 60 for i in range(61)]),
            grain(330, 176, 84, 42, rad(-128)), grain(416, 196, 84, 42, rad(-48)), grain(384, 92, 84, 42, rad(-82))]
def bowl():
    a = [(256 + 158 * math.cos(rad(d)), 262 + 158 * math.sin(rad(d))) for d in [180 - i * 1.5 for i in range(121)]]
    inner = spiral(1.42, 158, 20, 0, -1, c=(256, 262), w=(44, 44), power=.8)
    return [stroke(a, [34 + 10 * smooth(min(1, i / 40)) for i in range(121)]), inner]

LOGOS = [
    ("Reverse coil", "Winds the other way, around an oat", [spiral(1.75, 162, 66, rad(-125), -1, w=(24, 42)), grain(256, 256, 84, 50, rad(-60))]),
    ("Rolled oat", "The coil squashed into a tilted flake", [spiral(2.3, 176, 14, rad(-20), 1, sy=.72, tilt=rad(-38), w=(26, 38))]),
    ("Bowl", "The outer turn stays open as a bowl", bowl()),
    ("Sprig", "The tail grows into an oat stalk", sprig()),
    ("Open O", "One loose turn, an O for Oats", [spiral(1.14, 180, 112, rad(-66), 1, w=(24, 50)), grain(256, 258, 104, 60, rad(-62))]),
]

def render(polys, size, tile=True, ink=INK):
    k = 4; im = Image.new("RGBA", (size * k, size * k)); d = ImageDraw.Draw(im); s = size * k / 512
    if tile: d.rounded_rectangle((16 * s, 16 * s, 496 * s, 496 * s), 112 * s, fill=TILE)
    for p in polys: d.polygon([(x * s, y * s) for x, y in p], fill=ink)
    return im.resize((size, size), Image.LANCZOS)

font = lambda s, b=False: ImageFont.truetype(f"/usr/share/fonts/truetype/dejavu/DejaVuSans{'-Bold' if b else ''}.ttf", s)
sheet = Image.new("RGB", (1500, 560), "#f7f7f2"); d = ImageDraw.Draw(sheet)
for i, (name, idea, polys) in enumerate(LOGOS):
    path = "".join("M" + "L".join(f"{x:.1f} {y:.1f}" for x, y in p) + "Z" for p in polys)
    open(f"logo-{i+1}.svg", "w").write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><title>{name}</title><rect x="16" y="16" width="480" height="480" rx="112" fill="{TILE}"/><path fill="{INK}" d="{path}"/></svg>\n')
    x = 20 + i * 296
    im = render(polys, 260); sheet.paste(im, (x + 8, 24), im)
    d.text((x + 14, 300), f"{i+1}. {name}", INK, font(20, True)); d.text((x + 14, 330), idea, "#72726e", font(13))
    im = render(polys, 110, False); sheet.paste(im, (x + 4, 380), im)
    for px, ox in ((64, 128), (32, 204), (16, 248)):
        im = render(polys, px); sheet.paste(im, (x + ox, 435 - px // 2), im)
sheet.save("logos.png")

# The chosen logo, as the app icon and the in-app mark.
polys = LOGOS[1][2]
render(polys, 512).save("../src-tauri/icons/icon.png")
xs, ys = [x for p in polys for x, _ in p], [y for p in polys for _, y in p]
side = max(max(xs) - min(xs), max(ys) - min(ys)) + 8
box = f"{(max(xs) + min(xs) - side) / 2:.0f} {(max(ys) + min(ys) - side) / 2:.0f} {side:.0f} {side:.0f}"
path = "".join("M" + "L".join(f"{x:.0f} {y:.0f}" for x, y in p) + "Z" for p in polys)
open("../src/Mark.svelte", "w").write(f"""<!-- The rolled oat mark. Generated by branding/make_logos.py. -->
<script lang="ts">
  let {{ size = 20 }}: {{ size?: number }} = $props();
</script>

<svg width={{size}} height={{size}} viewBox="{box}" fill="currentColor" aria-hidden="true">
  <path d="{path}" />
</svg>
""")

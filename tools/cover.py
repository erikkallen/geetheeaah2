"""Draw the cover at the top of the README, docs/cover.png: Miami on the left, New York on the
right, in the game's palette, as pixel art (480 x 230, each pixel 3 x 3).
Usage: python3 tools/cover.py [font.ttf]   (needs Pillow, numpy and Fira Sans Compressed Heavy Italic)
"""
import random, sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

sys.path.insert(0, str(Path(__file__).parent / "textures"))
from _palette import *

W, H, SEA = 480, 230, 186
FONT = sys.argv[1] if len(sys.argv) > 1 else "/usr/share/fonts/TTF/FiraSansCompressed-HeavyItalic.ttf"
rng = random.Random(1986)
BAYER = np.array([[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]) / 16


def bands(w, h, colours):
    """Colours from top to bottom, dithered into each other."""
    at = np.linspace(0, len(colours) - 1.001, h)[:, None] + np.tile(BAYER, (h // 4 + 1, w // 4 + 1))[:h, :w] * 0.999
    return np.array(colours, np.uint8)[np.minimum(at.astype(int), len(colours) - 1)]


img = Image.fromarray(bands(W, H, [INK, NAVY, VIOLET, PLUM, HOT_PINK, CORAL, ORANGE, YELLOW, YELLOW, YELLOW]))
d = ImageDraw.Draw(img)
for _ in range(90):  # stars
    d.point((rng.randrange(W), int(rng.random() ** 2 * 60)), rng.choice([WHITE, LILAC, PURPLE]))

# the sun, in stripes
sun = Image.new("L", (W, H))
ImageDraw.Draw(sun).ellipse((170, 72, 306, 208), fill=255)
for i in range(9):
    ImageDraw.Draw(sun).rectangle((0, 126 + i * 7, W, 126 + i * 7 + i // 2 + 1), fill=0)
img.paste(Image.fromarray(bands(W, H, [LEMON, LEMON, LEMON, LEMON, YELLOW, CORAL, NEON_PINK, HOT_PINK, HOT_PINK])), (0, 0), sun)


def building(x, w, h, wall, lit, dark, step=(6, 7), odds=0.5):
    d.rectangle((x, SEA - h, x + w - 1, SEA), fill=wall)
    for wy in range(SEA - h + 5, SEA - 6, step[1]):
        for wx in range(x + 3, x + w - 4, step[0]):
            d.rectangle((wx, wy, wx + step[0] - 4, wy + step[1] - 4), fill=lit if rng.random() < odds else dark)


# New York: tall, grey, lights on
for x, w, h in ((300, 24, 58), (336, 22, 84), (372, 26, 74), (408, 20, 96), (440, 40, 82)):
    building(x, w, h, NIGHT, ASPHALT, INK, (5, 6), 0.4)
for x, w, h, wall in ((318, 26, 66, SLATE), (350, 30, 102, ASPHALT), (388, 28, 82, UMBER), (420, 26, 112, ASPHALT), (452, 28, 72, SLATE)):
    building(x, w, h, wall, LEMON, INK, (5, 6), 0.42)
    d.line((x, SEA - h, x, SEA), fill=STEEL)
for x, h, r in ((365, 102, 9), (433, 112, 8)):  # stepped tops and a mast
    for i in range(3):
        d.rectangle((x - r + i * 3, SEA - h - 5 * (i + 1), x + r - i * 3, SEA - h - 5 * i), fill=ASPHALT)
    d.line((x, SEA - h - 30, x, SEA - h - 15), fill=STEEL)
    d.point((x, SEA - h - 31), RED)
d.rectangle((394, SEA - 91, 408, SEA - 84), fill=UMBER)  # a water tank
d.polygon(((393, SEA - 91), (401, SEA - 97), (409, SEA - 91)), fill=BRICK)

# Miami: low, pastel, neon
for x, w, h, wall, tube in ((0, 34, 60, PINK, TUBE_CYAN), (34, 40, 44, MINT, TUBE_PINK), (74, 30, 72, LILAC, TUBE_CYAN), (104, 44, 38, SAND, TUBE_PINK), (148, 24, 52, AQUA, TUBE_YELLOW)):
    building(x, w, h, wall, PANE, PANE_LOW, (7, 8), 0.6)
    d.rectangle((x + w - 5, SEA - h, x + w - 1, SEA), fill=tuple(int(c * 0.78) for c in wall))
    d.line((x, SEA - h - 1, x + w - 1, SEA - h - 1), fill=tube)
    d.line((x, SEA - h + 2, x + w - 1, SEA - h + 2), fill=tube)
d.rectangle((86, SEA - 88, 91, SEA - 72), fill=HOT_PINK)  # a fin

# the water has it all again, upside down and broken up
top = np.array(img)
sea = top[SEA:].copy()
for y in range(H - SEA):
    row = top[SEA - 1 - min(int(y * 1.9), SEA - 1)].astype(int)
    row = np.roll(row, round(2.2 * np.sin(y * 1.3)) * (1 + y // 14), axis=0)
    sea[y] = (row * 0.5 + np.array([70, 30, 110]) * 0.5).astype(np.uint8)
top[SEA:] = sea
img = Image.fromarray(top)
d = ImageDraw.Draw(img)
for _ in range(70):
    x, y = rng.randrange(W), rng.randrange(SEA + 2, H)
    d.line((x, y, x + rng.randint(3, 10), y), fill=rng.choice([CORAL, PINK, TURQUOISE]) if 150 < x < 320 else VIOLET)
d.line((0, SEA, W, SEA), fill=INK)


def palm(x, y, tall, lean, size):
    pts = [(x + lean * (i / 20) ** 2, y - tall * i / 20) for i in range(21)]
    for i, (px, py) in enumerate(pts):
        d.rectangle((px - 2 + i // 10, py - 4, px + 2, py + 4), fill=INK)
    cx, cy = pts[-1]
    for a, l in ((-2.95, 1), (-2.5, 1.05), (-2.0, .85), (-1.2, .85), (-0.65, 1.05), (-0.2, 1), (0.3, .75), (2.85, .75)):
        for i in range(30):
            t = i / 29
            fx, fy = cx + np.cos(a) * size * l * t, cy + np.sin(a) * size * l * t * 0.8 + size * 0.75 * t * t
            leaf = size * 0.26 * np.sin(np.pi * min(1, t * 0.9 + 0.1)) + 1
            d.line((fx, fy, fx - np.cos(a) * 3, fy + leaf), fill=PALM if i % 3 == 0 else INK)


palm(16, H + 4, 118, 20, 34)
palm(60, H + 4, 78, -8, 26)

for _ in range(150):  # snow over New York
    x = W - int(rng.random() ** 1.5 * 190)
    y = rng.randrange(H)
    if rng.random() < 0.25:
        d.rectangle((x, y, x + 1, y + 1), fill=WHITE)
    else:
        d.point((x, y), fill=SILVER if rng.random() < 0.5 else WHITE)


def grow(mask, by):
    return mask.filter(ImageFilter.MaxFilter(by * 2 + 1))


def moved(mask, dx, dy):
    out = Image.new("L", (W, H))
    out.paste(mask, (dx, dy))
    return out


def spaced(text, size, at, gap):
    """The letters a little apart, their outlines not over each other."""
    font = ImageFont.truetype(FONT, size)
    m = Image.new("1", (W, H))
    widths = [font.getlength(c) + gap for c in text]
    x = at[0] - (sum(widths) - gap) / 2
    for c, w in zip(text, widths):
        ImageDraw.Draw(m).text((x, at[1]), c, font=font, fill=1, anchor="lm")
        x += w
    return m.convert("L")


def lettering(text, size, at, colours, edge, deep):
    m = spaced(text, size, at, 4)
    x0, y0, x1, y1 = m.getbbox()
    for i in range(6, 0, -1):
        img.paste(INK if i > 4 else deep, (0, 0), moved(grow(m, 2), -i, i))
    img.paste(INK, (0, 0), grow(m, 3))
    img.paste(edge, (0, 0), grow(m, 2))
    img.paste(INK, (0, 0), grow(m, 1))
    fill = Image.new("RGB", (W, H))
    fill.paste(Image.fromarray(bands(W, y1 - y0, colours)), (0, y0))
    img.paste(fill, (0, 0), m)


# chrome: sky above, the horizon, ground below
lettering("GEETHEEAAH", 74, (207, 58), [WHITE, AQUA, CYAN, TURQUOISE, BLUE, NAVY, PLUM, HOT_PINK, CORAL, YELLOW, LEMON], TUBE_PINK, PLUM)
lettering("2", 112, (437, 62), [LEMON, YELLOW, YELLOW, ORANGE, CORAL, HOT_PINK], TUBE_CYAN, NAVY)
d = ImageDraw.Draw(img)
for x, y in ((47, 38), (240, 38), (452, 32)):  # it glints
    d.line((x - 5, y, x + 5, y), fill=WHITE)
    d.line((x, y - 5, x, y + 5), fill=WHITE)
    d.rectangle((x - 1, y - 1, x + 1, y + 1), fill=WHITE)

img.resize((W * 3, H * 3), Image.NEAREST).quantize(128).save(Path(__file__).parent.parent / "docs/cover.png", optimize=True)

"""Texture group: water. Run through ../gen_textures.py (groups run in a fixed order).

The shark (src/water.rs): shark.png from above, nose up, 48x112; shark_jaws.png, its open mouth
coming straight up at you, 4 frames of 96x96 (opening, wide, closing, shut). And what moves on the
water: ripple.png and splash.png (4 frames, played once), bubbles.png (4 frames, of a sinking car).
"""
import math
from _base import *  # noqa: F401,F403

rng = random.Random(1975)  # own sequence: never touches the shared one


def shark():
    img, d = canvas(48, 112)
    p = lambda *pts, fill: d.polygon([(x * S, y * S) for x, y in pts], fill=fill)
    p((24, 84), (8, 110), (12, 111), (24, 98), (36, 111), (40, 110), fill=SLATE)  # tail
    p((14, 40), (0, 58), (2, 61), (16, 54), fill=SLATE)  # side fins
    p((34, 40), (48, 58), (46, 61), (32, 54), fill=SLATE)
    body = [(24, 1), (31, 8), (35, 22), (36, 40), (33, 60), (28, 80), (26, 98), (22, 98), (20, 80), (15, 60), (12, 40), (13, 22), (17, 8)]
    p(*body, fill=SLATE)
    p(*[(24 + (x - 24) * 0.55, y * 0.94 + 3) for x, y in body], fill=STEEL)  # the back, lighter
    for y in (24, 29, 34):  # gills
        for x in (13, 32):
            d.rectangle([x * S, y * S, (x + 3) * S, (y + 1) * S], fill=INK)
    for x in (16, 29):
        d.ellipse([x * S, 12 * S, (x + 3) * S, 15 * S], fill=INK)
    r(d, (22, 42, 26, 62), 1, fill=ASPHALT)  # the back fin
    save(img, "shark", (48, 112))


def jaws(d, x0, open_, blood):
    """The mouth from above, `open_` 0 (shut) .. 1 wide."""
    cx, cy = x0 + 48, 48
    e = lambda w, h, fill, y=cy: d.ellipse([(cx - w) * S, (y - h) * S, (cx + w) * S, (y + h) * S], fill=fill)
    e(38, 44, SLATE)  # the head around it
    e(33, 40, STEEL)
    w, h = 29, 6 + 28 * open_
    e(w + 2, h + 2, ROSE)
    e(w, h, MAROON)
    if open_ > 0.3:
        e(w * 0.6, h * 0.6, INK)
    n = 14
    for i in range(n):  # teeth, pointing in
        a = (i + 0.5) / n * 2 * math.pi
        at = lambda k, b: ((cx + math.cos(b) * w * k) * S, (cy + math.sin(b) * h * k) * S)
        long = 0.68 if open_ > 0.3 else 0.2
        d.polygon([at(1, a - 0.17), at(1, a + 0.17), at(long, a)], fill=WHITE)
    for sx in (-1, 1):  # eyes on the snout
        d.ellipse([(cx + sx * 26 - 3) * S, 13 * S, (cx + sx * 26 + 3) * S, 19 * S], fill=INK)
    for _ in range(int(blood * 14)):
        a, k = rng.uniform(0, 2 * math.pi), rng.uniform(0.2, 1.25)
        x, y, q = cx + math.cos(a) * w * k, cy + math.sin(a) * h * k, rng.uniform(2, 5)
        d.ellipse([(x - q) * S, (y - q) * S, (x + q) * S, (y + q) * S], fill=RED)


def sheet(name, size, frame):
    """4 frames of size x size, side by side; `frame(d, x0, i)` draws one."""
    img, d = canvas(size * 4, size)
    for i in range(4):
        frame(d, i * size, i)
    save(img, name, (size * 4, size))


def ripple(d, x0, i):  # a ring widening, breaking up
    k = 9 + i * 7
    for part in range(8):
        a = part * 45
        d.arc([(x0 + 32 - k) * S, (32 - k) * S, (x0 + 32 + k) * S, (32 + k) * S], a, a + (45 if i < 2 else 48 - i * 10), fill=AQUA, width=4 * S)


def splash(d, x0, i):  # a white crown of water, then drops
    c, out = x0 + 48, (14, 26, 36, 42)[i]
    if i < 3:
        k = out * 0.75
        d.ellipse([(c - k) * S, (48 - k) * S, (c + k) * S, (48 + k) * S], fill=AQUA if i else WHITE)
    if i in (1, 2):
        k = out * (0.35 if i == 1 else 0.6)
        d.ellipse([(c - k) * S, (48 - k) * S, (c + k) * S, (48 + k) * S], fill=WHITE if i == 1 else (0, 0, 0, 0))
    for j in range(18):
        a, k, q = j / 18 * 2 * math.pi + rng.uniform(-0.1, 0.1), out * rng.uniform(0.75, 1.05), (5, 5, 4, 2.6)[i]
        x, y = c + math.cos(a) * k, 48 + math.sin(a) * k
        d.ellipse([(x - q) * S, (y - q) * S, (x + q) * S, (y + q) * S], fill=WHITE if j % 3 else AQUA)


BUBBLES = [(rng.uniform(10, 54), rng.uniform(10, 54), rng.randrange(4)) for _ in range(13)]


def bubbles(d, x0, i):  # each grows, pops and starts again
    for x, y, start in BUBBLES:
        q = (2, 3.5, 5, 0)[(i + start) % 4]
        if q:
            d.ellipse([(x0 + x - q) * S, (y - q) * S, (x0 + x + q) * S, (y + q) * S], fill=WHITE if q < 5 else AQUA)


shark()
sheet("shark_jaws", 96, lambda d, x0, i: jaws(d, x0, (0.55, 1.0, 0.5, 0.0)[i], (0, 0, 0.5, 1)[i]))
sheet("ripple", 64, ripple)
sheet("splash", 96, splash)
sheet("bubbles", 64, bubbles)

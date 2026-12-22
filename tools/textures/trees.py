"""Texture group: trees. Run through ../gen_textures.py (groups run in a fixed order)."""
import math
from _base import *  # noqa: F401,F403


# --- trees (T x T, transparent background; for map blocks with alpha mask) ---
def frond(d, x, y, angle, length, width, bend, col, rib):
    """A palm leaf from (x, y): a curved spine, widest a third along, pointed at the tip."""
    spine, left, right = [], [], []
    n = 14
    for i in range(n + 1):
        t = i / n
        a = angle + bend * t
        spine.append((x, y))
        w = width * math.sin(math.pi * min(1, 0.12 + t * 0.88) ** 0.75)
        left.append((x + math.cos(a + math.pi / 2) * w, y + math.sin(a + math.pi / 2) * w))
        right.append((x - math.cos(a + math.pi / 2) * w, y - math.sin(a + math.pi / 2) * w))
        x, y = x + math.cos(a) * length / n, y + math.sin(a) * length / n
    scale = lambda pts: [(px * S, py * S) for px, py in pts]  # noqa: E731
    d.polygon(scale(left + right[::-1]), fill=col)
    d.line(scale(spine), fill=rib, width=2 * S)


def palm():  # "tree": the city's tree
    img, d = canvas(T, T)  # seen from above: two rings of fronds
    for ring, (length, width, col, rib) in enumerate(((60, 9, GREEN, PALM), (46, 8, LEAF, GREEN))):
        for k in range(9 - 2 * ring):
            a = (k + ring * 0.5) * 2 * math.pi / (9 - 2 * ring)
            frond(d, T / 2, T / 2, a, length, width, 0.5, col, rib)
    d.ellipse([54 * S, 54 * S, 74 * S, 74 * S], fill=PALM)
    for x, y in ((58, 58), (66, 60), (61, 66)):  # coconuts
        d.ellipse([x * S, y * S, (x + 7) * S, (y + 7) * S], fill=BRICK)
    save(img, "tree_top", (T, T))

    img, d = canvas(T, T)  # seen from the side: a leaning trunk and drooping fronds
    for y in range(36, T):
        x = 64 + 8 * math.sin((y - 36) / 92 * math.pi)
        r(d, (x - 5, y, x + 5, y + 1), fill=BRICK if y // 4 % 3 == 0 else TAN)
    for a, bend, col in ((-2.9, -1.5, GREEN), (-0.24, 1.5, GREEN), (-2.4, -1.6, LEAF), (-0.74, 1.6, LEAF), (-1.9, -1.3, GREEN), (-1.2, 1.3, GREEN)):
        frond(d, 64, 38, a, 58, 7, bend, col, PALM)
    save(img, "tree_side", (T, T))


def pine(leaf=(28, 116, 92)):
    dark, light = tuple(int(c * 0.7) for c in leaf), tuple(min(255, int(c * 1.25)) for c in leaf)
    top, d = canvas(T, T)  # star of overlapping branch layers
    for rad, col in ((60, dark), (44, leaf), (26, light)):
        d.regular_polygon((T * S / 2, T * S / 2, rad * S), 8, rotation=22.5 * (rad % 2), fill=col)
    save(top, "pine_top", (T, T))
    side, d = canvas(T, T)
    d.rectangle([58 * S, 80 * S, 70 * S, (T - 1) * S], fill=BRICK)
    for y0, half, col in ((40, 46, dark), (14, 36, leaf), (-6, 24, light)):
        d.polygon([(64 * S, (y0 + 4) * S), ((64 - half) * S, (y0 + 64) * S), ((64 + half) * S, (y0 + 64) * S)], fill=col)
    save(side, "pine_side", (T, T))


palm()
pine()

"""Texture group: trees. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403

# --- trees (T x T, transparent background; for map blocks with alpha mask) ---
def tree(name, leaf, pine=False):
    w = T * S
    dark, light = tuple(int(c * 0.7) for c in leaf), tuple(min(255, int(c * 1.25)) for c in leaf)
    top = Image.new("RGBA", (w, w), (0, 0, 0, 0))  # seen from above: canopy
    d = ImageDraw.Draw(top)
    if pine:  # star of overlapping branch layers
        for r, col in ((60, dark), (44, leaf), (26, light)):
            d.regular_polygon((w / 2, w / 2, r * S), 8, rotation=22.5 * (r % 2), fill=col)
    else:
        for cx, cy, r in ((64, 64, 56), (44, 50, 30), (84, 52, 28), (60, 86, 30), (86, 80, 26)):
            d.ellipse([(cx - r) * S, (cy - r) * S, (cx + r) * S, (cy + r) * S], fill=dark)
        for cx, cy, r in ((52, 50, 22), (80, 56, 20), (62, 78, 22)):
            d.ellipse([(cx - r) * S, (cy - r) * S, (cx + r) * S, (cy + r) * S], fill=leaf)
        for cx, cy, r in ((48, 44, 9), (76, 50, 8), (58, 72, 9)):
            d.ellipse([(cx - r) * S, (cy - r) * S, (cx + r) * S, (cy + r) * S], fill=light)
    top.resize((T, T), Image.LANCZOS).save(OUT / f"{name}_top.png")

    side = Image.new("RGBA", (w, w), (0, 0, 0, 0))  # seen from the side: trunk + crown
    d = ImageDraw.Draw(side)
    d.rectangle([58 * S, 80 * S, 70 * S, (T - 1) * S], fill=(100, 70, 45))
    if pine:
        for y0, half, col in ((40, 46, dark), (14, 36, leaf), (-6, 24, light)):
            d.polygon([(64 * S, (y0 + 4) * S), ((64 - half) * S, (y0 + 64) * S), ((64 + half) * S, (y0 + 64) * S)], fill=col)
    else:
        d.ellipse([10 * S, 6 * S, 118 * S, 96 * S], fill=dark)
        d.ellipse([24 * S, 14 * S, 96 * S, 74 * S], fill=leaf)
        d.ellipse([34 * S, 20 * S, 60 * S, 40 * S], fill=light)
    side.resize((T, T), Image.LANCZOS).save(OUT / f"{name}_side.png")


tree("tree", (70, 140, 55))
tree("pine", (40, 105, 60), pine=True)

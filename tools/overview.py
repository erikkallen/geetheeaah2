"""Draw both cities from above for the README: docs/map.png and docs/map-newyork.png, 6 pixels a cell.
Run it after a map changed. Usage: python3 tools/overview.py"""
import re
from pathlib import Path

import numpy as np
from PIL import Image

ROOT, CELL = Path(__file__).parent.parent, 6
TOP = re.compile(r"\((-?\d+),(-?\d+),(-?\d+)\):\(faces:\((?:Some\()?\(index:(\d+)(?:,rot:(\d))?")

for level, atlas, out in (("map", "tiles", "map"), ("newyork", "tiles_newyork", "map-newyork")):
    sheet = Image.open(ROOT / f"assets/{atlas}.png").convert("RGBA")
    # 16 x 16 tiles, each with a border
    step = sheet.width // 16
    edge = (step - 128) // 2
    cells = {}
    for x, y, z, i, rot in (map(lambda v: int(v or 0), m) for m in TOP.findall((ROOT / f"assets/{level}.ron").read_text())):
        cells[x, z] = max(cells.get((x, z), (-99,)), (y, i, rot))
    xs, zs = [c[0] for c in cells], [c[1] for c in cells]
    x0, z0, w, h = min(xs) - 2, min(zs) - 2, max(xs) - min(xs) + 5, max(zs) - min(zs) + 5
    water = min(cells.items(), key=lambda c: c[0])[1][1]
    img, tiles = Image.new("RGB", (w * CELL, h * CELL)), {}

    def tile(i, rot):
        if (i, rot) not in tiles:
            a, b = i % 16 * step + edge, i // 16 * step + edge
            tiles[i, rot] = sheet.crop((a, b, a + 128, b + 128)).convert("RGB").rotate(-90 * rot).resize((CELL, CELL), Image.BOX)
        return tiles[i, rot]

    for z in range(h):
        for x in range(w):
            y, i, rot = cells.get((x + x0, z + z0), (0, water, 0))
            t = tile(i, rot)
            # higher is lighter, so the skyline shows
            img.paste(Image.fromarray((np.array(t) + (255 - np.array(t)) * min(max(y - 1, 0) * 0.03, 0.3)).astype(np.uint8)), (x * CELL, z * CELL))
    img.quantize(128).save(ROOT / f"docs/{out}.png", optimize=True)
    print(out, img.size)

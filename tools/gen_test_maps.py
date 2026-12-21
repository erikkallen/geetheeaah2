#!/usr/bin/env python3
"""Small test maps for scenarios: assets/maps/test/<name>.ron (see `test_map` in src/scenario.rs).

    python3 tools/gen_test_maps.py

"plain": a flat 33x33 square of sidewalk with one east-west road through the middle (z = 16),
a pistol and an SMG pickup. No cars, no buildings: scenarios place what they need themselves.
"""
from pathlib import Path

ROOT = Path(__file__).parent.parent
OUT = ROOT / "assets/maps/test"
# tile indices in assets/tiles.png (the ATLAS order in tools/gen_map.py)
SIDEWALK, ROAD_NS = 1, 5


def tile(index, rot=0):
    return f"Some((index: {index}, rot: {rot}, flip: false))"


def plain():
    n, road_z = 33, 16
    lines = ["(", "    blocks: {"]
    for x in range(n):
        for z in range(n):
            top, surface = (tile(ROAD_NS, 1), ", surface: Road") if z == road_z else (tile(SIDEWALK), "")
            lines.append(f"        ({x}, 0, {z}): (faces: ({top}, None, None, None, None), collides: true{surface}),")
    lines += ["    },", "    objects: ["]
    for sprite, x, z in [("gun_pistol", 10.5, 10.5), ("gun_smg", 22.5, 10.5)]:
        lines.append(f'        (pos: ({x}, 1.0, {z}), sprite: "{sprite}", size: (0.2, 0.2)),')
    lines += ["    ],", ")", ""]
    return "\n".join(lines)


OUT.mkdir(parents=True, exist_ok=True)
(OUT / "plain.ron").write_text(plain())
print(f"wrote {OUT / 'plain.ron'}")

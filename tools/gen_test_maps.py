#!/usr/bin/env python3
"""Small test maps for scenarios: assets/maps/test/<name>.ron (see `TEST_MAPS` in src/scenario.rs).

    python3 tools/gen_test_maps.py

"plain": a flat 33x33 square of sidewalk with one east-west road through the middle (z = 16),
one small two-storey building against the road (x 24..26, z 13..15: a wall to stand against),
a pistol and an SMG pickup. No cars: scenarios place what they need themselves.

"escape": a 48x48 square of sidewalk with a two-lane ring road (x = 6..7 and 40..41, the same
for z) and a walled
yard in the middle (walls two storeys high round x 20..28, z 20..28, open inside): a place to
hide from the police on the roads.

"strip": a 240 cells long straight east-west road (z = 2) with sidewalk either side: to outrun the
police in a fast car.

"town": 96x96 cells (about 4x the island's area, for the `perf-town` scenario): a road every
12 cells, a 4x4 building 1-4 storeys high in every block, four trees around each building.

"missions": "plain" without the building and pickups, plus an open-air garage (garage floor,
x 4..6, z 4..6) and a phone booth at (16.5, 12.5), north of the road: for the mission scenarios.
"""
from pathlib import Path

ROOT = Path(__file__).parent.parent
OUT = ROOT / "assets/maps/test"
# tile indices in assets/tiles.png (the ATLAS order in tools/gen_map.py)
SIDEWALK, ROAD_NS, ROOF, WALL, GARAGE_FLOOR = 1, 5, 4, 11, 21


def tile(index, rot=0):
    return f"Some((index: {index}, rot: {rot}, flip: false))"


def ground(x, z, road=None):
    """A ground block; `road` = the road tile's rotation (0 north-south, 1 east-west)."""
    top, surface = (tile(ROAD_NS, road), ", surface: Road") if road is not None else (tile(SIDEWALK), "")
    return f"        ({x}, 0, {z}): (faces: ({top}, None, None, None, None), collides: true{surface}),"


def wall(x, level, z):
    faces = ", ".join([tile(ROOF)] + [tile(WALL)] * 4)
    return f"        ({x}, {level}, {z}): (faces: ({faces}), collides: true),"


def done(lines):
    return "\n".join(lines + ["    },", "    objects: [],", ")", ""])


def escape():
    n, ring, lo, hi = 48, (6, 7, 40, 41), 20, 28
    lines = ["(", "    blocks: {"]
    for x in range(n):
        for z in range(n):
            on_ring = ring[0] <= x <= ring[-1] and ring[0] <= z <= ring[-1]
            road = 0 if on_ring and x in ring else 1 if on_ring and z in ring else None
            lines.append(ground(x, z, road))
    for x in range(lo, hi + 1):
        for z in range(lo, hi + 1):
            if x in (lo, hi) or z in (lo, hi):
                lines += [wall(x, level, z) for level in (1, 2)]
    return done(lines)


def strip():
    lines = ["(", "    blocks: {"]
    for x in range(240):
        for z in range(5):
            lines.append(ground(x, z, 1 if z == 2 else None))
    return done(lines)


def plain():
    n, road_z = 33, 16
    lines = ["(", "    blocks: {"]
    for x in range(n):
        for z in range(n):
            top, surface = (tile(ROAD_NS, 1), ", surface: Road") if z == road_z else (tile(SIDEWALK), "")
            lines.append(f"        ({x}, 0, {z}): (faces: ({top}, None, None, None, None), collides: true{surface}),")
    for x in range(24, 27):
        for z in range(13, 16):
            for level in (1, 2):
                faces = ", ".join([tile(ROOF)] + [tile(WALL)] * 4)
                lines.append(f"        ({x}, {level}, {z}): (faces: ({faces}), collides: true),")
    lines += ["    },", "    objects: ["]
    for sprite, x, z in [("gun_pistol", 10.5, 10.5), ("gun_smg", 22.5, 10.5)]:
        lines.append(f'        (pos: ({x}, 1.0, {z}), sprite: "{sprite}", size: (0.2, 0.2)),')
    lines += ["    ],", ")", ""]
    return "\n".join(lines)


def town():
    n, every = 96, 12
    lines = ["(", "    blocks: {"]
    for x in range(n):
        for z in range(n):
            road = x % every == 0 or z % every == 0
            top, surface = (tile(ROAD_NS, 1), ", surface: Road") if road else (tile(SIDEWALK), "")
            lines.append(f"        ({x}, 0, {z}): (faces: ({top}, None, None, None, None), collides: true{surface}),")
            if 4 <= x % every < 8 and 4 <= z % every < 8:
                for level in range(1, 2 + (x // every + z // every) % 4):
                    faces = ", ".join([tile(ROOF)] + [tile(WALL)] * 4)
                    lines.append(f"        ({x}, {level}, {z}): (faces: ({faces}), collides: true),")
    lines += ["    },", "    objects: ["]
    for bx in range(0, n, every):
        for bz in range(0, n, every):
            for dx, dz in [(2.5, 2.5), (9.5, 2.5), (2.5, 9.5), (9.5, 9.5)]:
                lines.append(f'        (pos: ({bx + dx}, 1.0, {bz + dz}), sprite: "tree_top", size: (0.55, 0.55), lift: 0.5, radius: 0.07, trunk: 0.03),')
    lines += ["    ],", ")", ""]
    return "\n".join(lines)


def missions():
    n, road_z = 33, 16
    lines = ["(", "    blocks: {"]
    for x in range(n):
        for z in range(n):
            if z == road_z:
                top, surface = tile(ROAD_NS, 1), ", surface: Road"
            elif 4 <= x <= 6 and 4 <= z <= 6:
                top, surface = tile(GARAGE_FLOOR), ", surface: Garage"
            else:
                top, surface = tile(SIDEWALK), ""
            lines.append(f"        ({x}, 0, {z}): (faces: ({top}, None, None, None, None), collides: true{surface}),")
    lines += ["    },", "    objects: [",
              '        (pos: (16.5, 1.0, 12.5), sprite: "phone_booth", size: (0.3, 0.3), lift: 0.4, radius: 0.12),',
              "    ],", ")", ""]
    return "\n".join(lines)


OUT.mkdir(parents=True, exist_ok=True)
for name, make in [("plain", plain), ("escape", escape), ("strip", strip), ("town", town), ("missions", missions)]:
    (OUT / f"{name}.ron").write_text(make())
    print(f"wrote {OUT / f'{name}.ron'}")

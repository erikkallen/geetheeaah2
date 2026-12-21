"""Pack assets/textures into the editor atlas (assets/tiles.png) and generate a sample city (assets/map.ron).

Format: see src/map.rs. Keys are (x, level, z); +x is east, +z is south, image top of a top face is north.
Usage: python3 tools/gen_map.py [preview.png]
"""
import random, sys
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).parent.parent
TEX = ROOT / "assets/textures"
ATLAS_TILES, TILE = 8, 128  # must match map::ATLAS_TILES

# Atlas order = tile index. Append only, or existing maps get repainted.
ATLAS = ["grass", "sidewalk", "road", "water", "roof",
         "road_ns", "road_ne", "road_nes", "road_nesw", "road_n", "crosswalk_ns",
         "wall_concrete", "wall_concrete_door", "wall_brick", "wall_brick_door",
         "tree_top", "tree_side", "pine_top", "pine_side"]
IDX = {n: i for i, n in enumerate(ATLAS)}

atlas = Image.new("RGBA", (ATLAS_TILES * TILE,) * 2, (255, 0, 255, 255))
for i, n in enumerate(ATLAS):
    atlas.paste(Image.open(TEX / f"{n}.png").resize((TILE, TILE)), (i % ATLAS_TILES * TILE, i // ATLAS_TILES * TILE))
atlas.save(ROOT / "assets/tiles.png")


def rotated(conn, k):  # rotate a set of directions k quarter turns clockwise
    return {"nesw"["nesw".index(c) + k & 3] for c in conn}


def road_tile(conn):
    """(index, rot) for a road connecting `conn`, built from the canonical tiles by rotation."""
    for canon in ("ns", "ne", "nes", "nesw", "n"):
        for k in range(4):
            if rotated(canon, k) == set(conn):
                return IDX[f"road_{canon}"], k
    raise ValueError(conn)


# --- layout: roads every 6 cells, 5x5 city blocks in between ---
random.seed(3)
N, STEP = 31, 6  # 31x31 cells, roads at 0, 6, ..., 30


def is_road(x, z):
    return 0 <= x < N and 0 <= z < N and (x % STEP == 0 or z % STEP == 0)


blocks = {}  # (x, level, z) -> (faces[top,n,e,s,w], collides); corners left out = full box


def tile(index, rot=0):
    return f"Some((index: {index}, rot: {rot}, flip: false))"


def ground(x, z, index, rot=0):
    blocks[(x, 0, z)] = ([tile(index, rot)] + ["None"] * 4, "true")


parks = {(1, 3), (3, 1)}  # city blocks (bx, bz) that become parks, one with a pond
for x in range(N):
    for z in range(N):
        if is_road(x, z):
            conn = [d for d, (dx, dz) in zip("nesw", [(0, -1), (1, 0), (0, 1), (-1, 0)]) if is_road(x + dx, z + dz)]
            idx, rot = road_tile(conn)
            # zebra crossing on straight road right next to a junction
            near_junction = any(len([1 for dx, dz in [(0, -1), (1, 0), (0, 1), (-1, 0)] if is_road(x + a + dx, z + b + dz)]) >= 3
                                for a, b in [(0, -1), (1, 0), (0, 1), (-1, 0)] if is_road(x + a, z + b))
            if len(conn) == 2 and idx == IDX["road_ns"] and near_junction:
                idx = IDX["crosswalk_ns"]
            ground(x, z, idx, rot)
            continue
        bx, bz, lx, lz = x // STEP, z // STEP, x % STEP, z % STEP  # lx, lz in 1..5 inside a city block
        if (bx, bz) in parks:
            pond = (bx, bz) == (1, 3) and 2 <= lx <= 4 and 2 <= lz <= 3
            ground(x, z, IDX["water" if pond else "grass"])
        else:
            ground(x, z, IDX["sidewalk"])

# buildings: 3x3 footprint in the middle of each city block, ring of sidewalk around it
for bx in range(N // STEP):
    for bz in range(N // STEP):
        if (bx, bz) in parks:
            continue
        brick = random.random() < 0.5
        wall, door = ("wall_brick", "wall_brick_door") if brick else ("wall_concrete", "wall_concrete_door")
        height = random.randint(1, 5)
        door_side = random.choice("nesw")
        x0, z0 = bx * STEP + 2, bz * STEP + 2
        for x in range(x0, x0 + 3):
            for z in range(z0, z0 + 3):
                for lvl in range(1, height + 1):
                    # only outward faces of the footprint; door in the middle of one side, ground floor
                    outward = {"n": z == z0, "e": x == x0 + 2, "s": z == z0 + 2, "w": x == x0}
                    middle = {"n": x == x0 + 1, "e": z == z0 + 1, "s": x == x0 + 1, "w": z == z0 + 1}
                    sides = [tile(IDX[door if lvl == 1 and d == door_side and middle[d] else wall]) if outward[d] else "None"
                             for d in "nesw"]
                    top = tile(IDX["roof"]) if lvl == height else "None"
                    blocks[(x, lvl, z)] = ([top] + sides, "true")

# trees: one block above the ground, tree pictures on all four sides and the canopy on top
def plant(x, z, kind):
    side = tile(IDX[f"{kind}_side"])
    blocks[(x, 1, z)] = ([tile(IDX[f"{kind}_top"], random.randrange(4))] + [side] * 4, "true")


for x in range(N):
    for z in range(N):
        if is_road(x, z):
            continue
        bx, bz, lx, lz = x // STEP, z // STEP, x % STEP, z % STEP
        if (bx, bz) in parks:
            if blocks[(x, 0, z)][0][0] != tile(IDX["water"]) and random.random() < 0.45:
                plant(x, z, random.choice(("tree", "tree", "pine")))
        elif lx in (1, 5) and lz in (1, 5):  # street trees on the corners of each city block
            plant(x, z, "tree")

lines = ["(", "    blocks: {"]
for (x, y, z), (faces, collides) in sorted(blocks.items()):
    lines.append(f"        ({x}, {y}, {z}): (faces: ({', '.join(faces)}), collides: {collides}),")
lines += ["    },", ")", ""]
(ROOT / "assets/map.ron").write_text("\n".join(lines))
print(f"{len(blocks)} blocks, {N}x{N} cells")

if len(sys.argv) > 1:  # optional top-down preview (ground + roofs) at 32px per cell
    p, cell = Image.new("RGBA", (N * 32, N * 32)), 32
    tops = {}
    for (x, y, z), (faces, _) in blocks.items():
        if faces[0] != "None" and y >= tops.get((x, z), (-1,))[0]:
            tops[(x, z)] = (y, faces[0])
    for (x, z), (y, face) in tops.items():
        idx, rot = (int(v.split(":")[1]) for v in face[7:-2].split(",")[:2])
        im = atlas.crop((idx % 8 * TILE, idx // 8 * TILE, (idx % 8 + 1) * TILE, (idx // 8 + 1) * TILE))
        im = im.rotate(-90 * rot).resize((cell, cell))
        if y:  # darken roofs a bit by height so buildings read in the preview
            im = Image.blend(im, Image.new("RGBA", im.size, (255, 255, 255, 255)), 0.06 * y)
        p.paste(im, (x * cell, z * cell))
    p.save(sys.argv[1])

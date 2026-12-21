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
    if index == IDX["water"]:
        water.add((x, 0, z))


water = set()  # you can go in, but you drown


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

# buildings: 3x3 footprint in the middle of each city block, ring of sidewalk around it.
# Ground floor is a room: hollow centre cell and an open doorway in the middle of one side.
# Every block gets all faces (inner walls and wall tops show when the game hides the floors above).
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
                    outward = {"n": z == z0, "e": x == x0 + 2, "s": z == z0 + 2, "w": x == x0}
                    middle = {"n": x == x0 + 1, "e": z == z0 + 1, "s": x == x0 + 1, "w": z == z0 + 1}
                    centre = x == x0 + 1 and z == z0 + 1
                    doorway = any(outward[d] and middle[d] for d in door_side)
                    if lvl == 1 and (centre or doorway):
                        continue  # the room and its doorway
                    blocks[(x, lvl, z)] = ([tile(IDX["roof"])] + [tile(IDX[wall])] * 4, "true")

# trees: free-placed objects (top view only), canopy about a third of a level up on a trunk.
# Several fit on one cell. Image names refer to assets/textures.
objects = []


def plant(x, z, kind, size):
    angle = random.uniform(0, 6.283)
    lift = random.uniform(0.28, 0.4)
    objects.append(f'        (pos: ({x:.3f}, 1.0, {z:.3f}), angle: {angle:.3f}, sprite: "{kind}_top", '
                   f'size: ({size:.2f}, {size:.2f}), lift: {lift:.2f}, radius: 0.07, trunk: 0.03),')


for x in range(N):
    for z in range(N):
        if is_road(x, z):
            continue
        bx, bz, lx, lz = x // STEP, z // STEP, x % STEP, z % STEP
        if (bx, bz) in parks:
            if blocks[(x, 0, z)][0][0] == tile(IDX["water"]):
                continue
            for _ in range(random.choice((0, 0, 1, 1, 2, 3))):
                plant(x + random.uniform(0.2, 0.8), z + random.uniform(0.2, 0.8),
                      random.choice(("tree", "tree", "pine")), random.uniform(0.35, 0.6))
        elif lx in (1, 5) and lz in (1, 5):  # street trees on the corners of each city block
            plant(x + 0.5, z + 0.5, "tree", 0.5)

# parked cars in the right-hand lane of straight roads (lanes are 0.375 cells wide)
cars = []
CAR_SPRITES = ["car_red", "car_blue", "car_yellow", "car_white", "car_black"]
for x in range(N):
    for z in range(N):
        if not is_road(x, z) or (x % STEP == 0 and z % STEP == 0) or random.random() > 0.08:
            continue
        north_south = x % STEP == 0
        heading = random.choice((0, 1))  # 0: north/east, 1: south/west
        lane = 0.19 if heading == 0 else -0.19
        if north_south:
            px, pz, angle = x + 0.5 + lane, z + 0.5, (0.0 if heading == 0 else 3.14159)
        else:
            px, pz, angle = x + 0.5, z + 0.5 + lane, (1.5708 if heading == 0 else -1.5708)
        cars.append(f'        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {angle}, sprite: "{random.choice(CAR_SPRITES)}"),')

lines = ["(", "    blocks: {"]
for (x, y, z), (faces, collides) in sorted(blocks.items()):
    walk = ", water: true" if (x, y, z) in water else ""
    lines.append(f"        ({x}, {y}, {z}): (faces: ({', '.join(faces)}), collides: {collides}{walk}),")
lines += ["    },", "    cars: ["] + cars + ["    ],", "    objects: ["] + objects + ["    ],", ")", ""]
(ROOT / "assets/map.ron").write_text("\n".join(lines))
print(f"{len(blocks)} blocks, {len(cars)} cars, {len(objects)} objects, {N}x{N} cells")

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

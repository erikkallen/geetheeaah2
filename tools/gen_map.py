"""Pack assets/textures into the editor atlas (assets/tiles.png) and generate a sample city (assets/map.ron).

Format: see src/map.rs. Keys are (x, level, z); +x is east, +z is south, image top of a top face is north.
Usage: python3 tools/gen_map.py [preview.png]
"""
import math, random, sys
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).parent.parent
TEX = ROOT / "assets/textures"
ATLAS_TILES, TILE = 8, 128  # must match map::ATLAS_TILES, map::ATLAS_TILE_PX

# Atlas order = tile index. Append only, or existing maps get repainted.
ATLAS = ["grass", "sidewalk", "road", "water", "roof",
         "road_ns", "road_ne", "road_nes", "road_nesw", "road_n", "crosswalk_ns",
         "wall_concrete", "wall_concrete_door", "wall_brick", "wall_brick_door",
         "tree_top", "tree_side", "pine_top", "pine_side", "sand", "planks"]
IDX = {n: i for i, n in enumerate(ATLAS)}

# Each tile sits in a SLOT with a GUTTER of copies of its own edge pixels around it: with MSAA the
# GPU samples a little outside a triangle at its edges, and must not pick up the next tile.
GUTTER = 2  # must match map::ATLAS_GUTTER
SLOT = TILE + 2 * GUTTER


def slot_of(i):
    return i % ATLAS_TILES * SLOT, i // ATLAS_TILES * SLOT


atlas = Image.new("RGBA", (ATLAS_TILES * SLOT,) * 2, (255, 0, 255, 255))
for i, n in enumerate(ATLAS):
    t = Image.open(TEX / f"{n}.png").convert("RGBA").resize((TILE, TILE))
    padded = Image.new("RGBA", (SLOT, SLOT))
    for gy in (0, 1, 2):  # 3x3: corners, edges and the tile itself
        for gx in (0, 1, 2):
            sx0, sx1 = ((0, 1), (0, TILE), (TILE - 1, TILE))[gx]
            sy0, sy1 = ((0, 1), (0, TILE), (TILE - 1, TILE))[gy]
            w, h = (GUTTER, TILE, GUTTER)[gx], (GUTTER, TILE, GUTTER)[gy]
            padded.paste(t.crop((sx0, sy0, sx1, sy1)).resize((w, h), Image.NEAREST), ((0, GUTTER, GUTTER + TILE)[gx], (0, GUTTER, GUTTER + TILE)[gy]))
    atlas.paste(padded, slot_of(i))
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


# --- layout: an island with a city grid (roads every 6 cells), beaches, and a marina on the east ---
random.seed(3)
N, STEP = 55, 6  # cells 0..54, roads at 0, 6, ..., 54 where there's land
C = (N - 1) / 2
SEA = 2  # rings of water tiles around the coast; beyond them the clear colour plays open sea


def island(x, z):
    """Wobbly coastline: radius around the centre varies with the angle."""
    a, d = math.atan2(z - C, x - C), math.hypot(x - C, z - C)
    return d < 20.5 + 2.5 * math.sin(2 * a + 0.6) + 2.0 * math.sin(3 * a + 2.1) + 1.2 * math.sin(5 * a + 0.3)


# marina: a basin cut into the east coast, open to the sea, with piers running east from a quay
BASIN_X, BASIN_Z = 41, (25, 35)  # basin from x = 41 to the sea, z 25..35
QUAY_X = (39, 40)  # boardwalk along the basin
PIERS = (27, 30, 33)  # pier rows, PIER_LEN cells into the basin
PIER_LEN = 6


def in_basin(x, z):
    return x >= BASIN_X and BASIN_Z[0] <= z <= BASIN_Z[1]


def pier(x, z):
    return z in PIERS and BASIN_X <= x < BASIN_X + PIER_LEN


def quay(x, z):
    return QUAY_X[0] <= x <= QUAY_X[1] and BASIN_Z[0] <= z <= BASIN_Z[1]


def land(x, z):
    return 0 <= x < N and 0 <= z < N and (island(x, z) and not in_basin(x, z) or pier(x, z))


def coast(x, z):  # land touching water (8 neighbours): beach
    return any(not land(x + dx, z + dz) for dx in (-1, 0, 1) for dz in (-1, 0, 1))


def is_road(x, z):
    # inland only, so a strip of beach always separates road and sea; never on the quay
    return (x % STEP == 0 or z % STEP == 0) and land(x, z) and not coast(x, z) and not quay(x, z) and not pier(x, z)


def road_conn(x, z):
    return [d for d, (dx, dz) in zip("nesw", [(0, -1), (1, 0), (0, 1), (-1, 0)]) if is_road(x + dx, z + dz)]


blocks = {}  # (x, level, z) -> (faces[top,n,e,s,w], collides); corners left out = full box
surfaces = {}  # (x, level, z) -> "Road" | "Crossing" | "Water"; everything else is plain ground


def tile(index, rot=0):
    return f"Some((index: {index}, rot: {rot}, flip: false))"


def ground(x, z, index, rot=0, surface=None):
    blocks[(x, 0, z)] = ([tile(index, rot)] + ["None"] * 4, "true")
    if index == IDX["water"]:
        surface = "Water"  # you can go in, but you drown
    if surface:
        surfaces[(x, 0, z)] = surface


def full_block(bx, bz):  # every cell of the 5x5 city block is plain inland ground
    return all(land(x, z) and not coast(x, z) and not quay(x, z)
               for x in range(bx * STEP + 1, bx * STEP + STEP) for z in range(bz * STEP + 1, bz * STEP + STEP))


nb = N // STEP
built = {(bx, bz) for bx in range(nb) for bz in range(nb) if full_block(bx, bz)}
parks = {(4, 2), (2, 5), (5, 6)} & built  # whole blocks kept green; (4, 2) gets a pond
built -= parks
pond = lambda x, z: (x // STEP, z // STEP) == (4, 2) and 2 <= x % STEP <= 4 and 2 <= z % STEP <= 3

for x in range(-SEA, N + SEA):
    for z in range(-SEA, N + SEA):
        if not land(x, z):
            near = any(land(x + dx, z + dz) for dx in range(-SEA, SEA + 1) for dz in range(-SEA, SEA + 1))
            if near or in_basin(x, z) and x < N:
                ground(x, z, IDX["water"])
            continue
        if is_road(x, z):
            conn = road_conn(x, z)
            if not conn:  # a lone stub left over from the coastline
                ground(x, z, IDX["sidewalk"])
                continue
            idx, rot = road_tile(conn)
            # zebra crossing on straight road right next to a junction
            near_junction = any(len(road_conn(x + a, z + b)) >= 3 for a, b in [(0, -1), (1, 0), (0, 1), (-1, 0)] if is_road(x + a, z + b))
            surface = "Road"
            if len(conn) == 2 and idx == IDX["road_ns"] and near_junction:
                idx, surface = IDX["crosswalk_ns"], "Crossing"  # pedestrians may cross here
            ground(x, z, idx, rot, surface)
        elif pier(x, z) or quay(x, z):
            ground(x, z, IDX["planks"], 1 if pier(x, z) else 0)  # boards across the pier
        elif coast(x, z):
            ground(x, z, IDX["sand"])
        elif (x // STEP, z // STEP) in built:
            ground(x, z, IDX["sidewalk"])
        else:
            ground(x, z, IDX["water" if pond(x, z) else "grass"])

# buildings: 3x3 footprint in the middle of each full city block, ring of sidewalk around it.
# Ground floor is a room: hollow centre cell and an open doorway in the middle of one side.
# Taller towards the middle of the island.
doors = {}
for bx, bz in sorted(built):
    brick = random.random() < 0.5
    wall, door = ("wall_brick", "wall_brick_door") if brick else ("wall_concrete", "wall_concrete_door")
    centre_d = math.hypot(bx * STEP + 3 - C, bz * STEP + 3 - C)
    height = max(1, min(6, round(6 - centre_d / 4 + random.uniform(-1, 1))))
    door_side = doors[(bx, bz)] = random.choice("nesw")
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

# objects: free-placed sprites (assets/textures/<sprite>.png), several may share a cell.
objects = []


def obj(x, z, sprite, w, l=None, angle=None, lift=0.0, radius=0.0, trunk=0.0):
    angle = random.uniform(0, 6.283) if angle is None else angle
    objects.append(f'        (pos: ({x:.3f}, 1.0, {z:.3f}), angle: {angle:.3f}, sprite: "{sprite}", '
                   f'size: ({w:.3f}, {l or w:.3f}), lift: {lift:.2f}, radius: {radius:.2f}, trunk: {trunk:.3f}),')


def plant(x, z, kind, size):  # canopy about a third of a level up on a trunk
    obj(x, z, f"{kind}_top", size, lift=random.uniform(0.28, 0.4), radius=0.07, trunk=0.03)


top = lambda x, z: blocks.get((x, 0, z), ([None],))[0][0]
for x in range(N):
    for z in range(N):
        if top(x, z) == tile(IDX["grass"]):  # parks and the green edges of the island
            for _ in range(random.choice((0, 0, 1, 1, 2, 3))):
                plant(x + random.uniform(0.2, 0.8), z + random.uniform(0.2, 0.8),
                      random.choice(("tree", "tree", "pine")), random.uniform(0.35, 0.6))
        elif top(x, z) == tile(IDX["sand"]) and random.random() < 0.06:
            plant(x + random.uniform(0.2, 0.8), z + random.uniform(0.2, 0.8), "pine", random.uniform(0.3, 0.45))
        elif (x // STEP, z // STEP) in built and x % STEP in (1, 5) and z % STEP in (1, 5):
            plant(x + 0.5, z + 0.5, "tree", 0.5)  # street trees on the corners of each city block

# street lights: posts on the road tile's sidewalk edge, arm over the road; every third cell, sides alternating
POST, PI = 0.06, math.pi
for x in range(N):
    for z in range(N):
        conn = set(road_conn(x, z)) if is_road(x, z) else set()
        if (x + z) % 3 or top(x, z) == tile(IDX["crosswalk_ns"]):
            continue
        side = (x + z) // 3 % 2
        if conn == {"n", "s"}:  # west post points its arm east, east post west
            obj(x + (POST if side else 1 - POST), z + 0.5, "street_light", 0.5, angle=PI / 2 if side else -PI / 2,
                lift=0.6, radius=0.04, trunk=0.015)
        elif conn == {"e", "w"}:
            obj(x + 0.5, z + (POST if side else 1 - POST), "street_light", 0.5, angle=PI if side else 0.0,
                lift=0.6, radius=0.04, trunk=0.015)

# phone booths on the sidewalk ring of some city blocks, beside the side opposite the door
OPPOSITE = {"n": (3, 1, 0), "s": (3, 5, PI), "e": (1, 3, -PI / 2), "w": (5, 3, PI / 2)}  # (lx, lz, facing out)
for bx, bz in sorted(built):
    if random.random() < 0.4:
        lx, lz, a = OPPOSITE[doors[(bx, bz)]]
        kind = random.choice(("phone_booth", "phone_pole"))
        obj(bx * STEP + lx + 0.5, bz * STEP + lz + 0.5, kind, 0.3 if kind == "phone_booth" else 0.25, angle=a,
            lift=0.4 if kind == "phone_booth" else 0.35, radius=0.12 if kind == "phone_booth" else 0.04,
            trunk=0.0 if kind == "phone_booth" else 0.015)

# weapons lying around: in parks, on the beach, at the end of a pier
spots = [(x, z) for x in range(N) for z in range(N) if top(x, z) in (tile(IDX["grass"]), tile(IDX["sand"]))]
for sprite in ("gun_pistol", "gun_pistol", "gun_shotgun", "gun_smg", "ammo", "ammo", "ammo"):
    x, z = random.choice(spots)
    obj(x + 0.5, z + 0.5, sprite, 0.2)
obj(BASIN_X + PIER_LEN - 0.5, PIERS[-1] + 0.5, "gun_smg", 0.2)

# marina: boats moored along both sides of each pier, bow out to sea; lamps on the quay
for pz in PIERS:
    for bx in range(BASIN_X + 1, BASIN_X + PIER_LEN, 2):
        for dz in (-0.55, 1.55):
            if random.random() < 0.75 and BASIN_Z[0] <= pz + dz <= BASIN_Z[1] + 1:
                kind = random.choice(("boat_motor", "boat_motor_blue", "boat_sail"))
                obj(bx + 0.5, pz + dz, kind, 0.42, 1.0, angle=PI / 2 + random.uniform(-0.05, 0.05))
for z in range(BASIN_Z[0], BASIN_Z[1] + 1, 3):
    obj(QUAY_X[1] + 1 - POST, z + 0.5, "street_light", 0.5, angle=-PI / 2, lift=0.6, radius=0.04, trunk=0.015)

# cars in the right-hand lane of straight roads (lanes are 0.375 cells wide); kinds per sprite: assets/defs.json
cars = []
CAR_SPRITES = ["car_red", "car_blue", "car_yellow", "car_white", "car_black",
               "car_sport", "car_sport_yellow", "car_old", "car_old_cream", "truck_cargo", "truck_blue",
               "motorbike", "motorbike_red"]
for x in range(N):
    for z in range(N):
        conn = set(road_conn(x, z)) if is_road(x, z) else set()
        if conn not in ({"n", "s"}, {"e", "w"}) or random.random() > 0.08:
            continue
        north_south = conn == {"n", "s"}
        heading = random.choice((0, 1))  # 0: north/east, 1: south/west
        lane = 0.19 if heading == 0 else -0.19
        if north_south:
            px, pz, angle = x + 0.5 + lane, z + 0.5, (0.0 if heading == 0 else 3.14159)
        else:
            px, pz, angle = x + 0.5, z + 0.5 + lane, (1.5708 if heading == 0 else -1.5708)
        cars.append(f'        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {angle}, sprite: "{random.choice(CAR_SPRITES)}", parked: false),')

# parking bays: lay-bys painted on the sidewalk along the curb, so they never touch a road cell
# and parked cars stay out of the traffic lanes. Cells 2 and 4 of each side of a city block
# (trees stand on 1 and 5, phones and doors on 3); about 4 in 10 have a parked car in them.
BAY = (0.34, 0.8)  # width, length; must match parking::BAY_SIZE
CURB = 0.3  # bay centre this far from the cell centre towards the road
bays = []
for bx, bz in sorted(built):
    x0, z0 = bx * STEP, bz * STEP
    for side, (dx, dz) in {"n": (0, -1), "s": (0, 1), "w": (-1, 0), "e": (1, 0)}.items():
        for k in (2, 4):
            lx, lz = {"n": (k, 1), "s": (k, 5), "w": (1, k), "e": (5, k)}[side]
            if not is_road(x0 + lx + dx, z0 + lz + dz):
                continue
            px, pz = x0 + lx + 0.5 + dx * CURB, z0 + lz + 0.5 + dz * CURB
            bay_angle = 0.0 if dx else 1.5708  # length along the curb
            bays.append(f"        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {bay_angle}, size: ({BAY[0]}, {BAY[1]})),")
            if random.random() < 0.4:
                angle = bay_angle + random.choice((0.0, 3.14159))  # either way round
                cars.append(f'        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {angle:.5f}, sprite: "{random.choice(CAR_SPRITES)}", parked: true),')

lines = ["(", "    blocks: {"]
for (x, y, z), (faces, collides) in sorted(blocks.items()):
    walk = f", surface: {surfaces[(x, y, z)]}" if (x, y, z) in surfaces else ""
    lines.append(f"        ({x}, {y}, {z}): (faces: ({', '.join(faces)}), collides: {collides}{walk}),")
lines += ["    },", "    cars: ["] + cars + ["    ],", "    objects: ["] + objects + ["    ],", "    parking: ["] + bays + ["    ],", ")", ""]
(ROOT / "assets/map.ron").write_text("\n".join(lines))
print(f"{len(blocks)} blocks, {len(cars)} cars, {len(objects)} objects, {len(bays)} parking bays, {N}x{N} cells")

if len(sys.argv) > 1:  # optional top-down preview (ground, roofs, objects, cars) at 32px per cell
    cell, off, W = 32, SEA + 2, N + 2 * (SEA + 2)
    p = Image.new("RGBA", (W * cell,) * 2, (79, 128, 187, 255))  # the open sea, like the game's clear colour
    tops = {}
    for (x, y, z), (faces, _) in blocks.items():
        if faces[0] != "None" and y >= tops.get((x, z), (-1,))[0]:
            tops[(x, z)] = (y, faces[0])
    for (x, z), (y, face) in tops.items():
        idx, rot = (int(v.split(":")[1]) for v in face[7:-2].split(",")[:2])
        sx, sy = slot_of(idx)
        im = atlas.crop((sx + GUTTER, sy + GUTTER, sx + GUTTER + TILE, sy + GUTTER + TILE))
        im = im.rotate(-90 * rot).resize((cell, cell))
        if y:  # lighten roofs a bit by height so buildings read in the preview
            im = Image.blend(im, Image.new("RGBA", im.size, (255, 255, 255, 255)), 0.06 * y)
        p.paste(im, ((x + off) * cell, (z + off) * cell))
    import re
    for line in objects + cars:
        x, z = (float(v) for v in re.search(r"pos: \(([-\d.]+), [-\d.]+, ([-\d.]+)\)", line).groups())
        angle = float(re.search(r"angle: ([-\d.]+)", line).group(1))
        name = re.search(r'sprite: "(\w+)"', line).group(1)
        im = Image.open(TEX / f"{name}.png")
        if m := re.search(r"size: \(([\d.]+), ([\d.]+)\)", line):
            w, l = float(m.group(1)), float(m.group(2))
        else:  # cars: 128 sprite px per cell
            w, l = im.width / 128, im.height / 128
        im = im.resize((max(1, round(w * cell)), max(1, round(l * cell)))).rotate(-math.degrees(angle), expand=True)
        p.alpha_composite(im, (round((x + off) * cell - im.width / 2), round((z + off) * cell - im.height / 2)))
    p.save(sys.argv[1])

"""Pack assets/textures into the editor atlas (assets/tiles.png) and generate a sample city (assets/map.ron).

Format: see src/map.rs. Keys are (x, level, z); +x is east, +z is south, image top of a top face is north.
Usage: python3 tools/gen_map.py [preview.png]
"""
import json, math, random, re, sys
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).parent.parent
TEX = ROOT / "assets/textures"
ATLAS_TILES, TILE = 16, 128  # must match map::ATLAS_TILES, map::ATLAS_TILE_PX

# Atlas order = tile index. Append only, or existing maps get repainted.
ATLAS = ["grass", "sidewalk", "road", "water", "roof",
         "road_ns", "road_ne", "road_nes", "road_nesw", "road_n", "crosswalk_ns",
         "wall_concrete", "wall_concrete_door", "wall_brick", "wall_brick_door",
         "tree_top", "tree_side", "pine_top", "pine_side", "sand", "planks",
         "garage_floor", "wall_garage_door",
         "dirt", "field_crops", "field_wheat", "concrete", "metal_plate", "roof_tiles", "roof_metal",
         "wall_metal", "wall_container_red", "wall_container_blue", "wall_container_green", "wall_barn",
         "wall_barn_door", "wall_house", "wall_house_door", "wall_house_blue", "wall_house_blue_door",
         "wall_plaster", "wall_plaster_blue", "wall_glass", "wall_brick_dark", "wall_stone",
         "wall_shop_red", "wall_shop_green", "wall_shop_blue", "wall_house_yellow", "wall_house_yellow_door",
         "roof_tar", "roof_gravel", "roof_slate", "roof_edge", "roof_corner", "roof_tar_edge", "roof_tar_corner",
         "roof_gravel_edge", "roof_gravel_corner", "roof_tiles_edge", "roof_tiles_edge_e", "roof_tiles_corner",
         "roof_slate_edge", "roof_slate_edge_e", "roof_slate_corner", "roof_metal_edge", "roof_metal_edge_e", "roof_metal_corner",
         "wall_hospital", "wall_gunshop", "wall_clothes"]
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
surfaces = {}  # (x, level, z) -> "Road" | "Crossing" | "Water" | "Garage"; everything else is plain ground


def tile(index, rot=0, flip=False):
    return f"Some((index: {index}, rot: {rot}, flip: {str(flip).lower()}))"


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
# Looks (walls, a shop front on the ground floor, the roof) come from their own random sequence,
# so choosing them moves nothing else; the old brick/concrete draw stays for the same reason.
lrng = random.Random(97)
CITY_WALLS = ("wall_brick", "wall_concrete", "wall_plaster", "wall_plaster_blue", "wall_glass", "wall_brick_dark", "wall_stone")
SHOPS = ("wall_shop_red", "wall_shop_green", "wall_shop_blue")
wall_deck = list(CITY_WALLS) * 3  # dealt, not drawn: with only ~17 buildings every style shows up
lrng.shuffle(wall_deck)
doors = {}
for bx, bz in sorted(built):
    random.random()  # was: brick or concrete
    wall = wall_deck.pop()
    ground_floor = lrng.choice(SHOPS) if lrng.random() < 0.6 else wall
    roof = lrng.choice(("roof", "roof_tar", "roof_gravel"))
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
                blocks[(x, lvl, z)] = ([tile(IDX[roof])] + [tile(IDX[ground_floor if lvl == 1 else wall])] * 4, "true")

# garages: on a few buildings whose doorway faces a road, the doorway is a garage entrance. The
# doorway and the room behind it get the garage floor (surface Garage: stopping a car there opens
# the repair and upgrade menu, src/garage.rs) and the walls either side of it closed roller
# shutters, so it reads as a row of bays with one open. Own random sequence: nothing else moves.
grng = random.Random(23)
SIDE_STEP = {"n": (0, -1), "e": (1, 0), "s": (0, 1), "w": (-1, 0)}


def doorway_cell(bx, bz):
    x0, z0, side = bx * STEP + 2, bz * STEP + 2, doors[(bx, bz)]
    return {"n": (x0 + 1, z0), "s": (x0 + 1, z0 + 2), "e": (x0 + 2, z0 + 1), "w": (x0, z0 + 1)}[side]


def faces_road(b):  # the cell beyond the sidewalk in front of the doorway is a road
    (x, z), (dx, dz) = doorway_cell(*b), SIDE_STEP[doors[b]]
    return is_road(x + 2 * dx, z + 2 * dz)


garages = grng.sample([b for b in sorted(built) if faces_road(b)], 3)
for bx, bz in garages:
    (x, z), side = doorway_cell(bx, bz), doors[(bx, bz)]
    dx, dz = SIDE_STEP[side]
    for cx, cz in ((x, z), (bx * STEP + 3, bz * STEP + 3)):  # the doorway and the room
        ground(cx, cz, IDX["garage_floor"], surface="Garage")
    face = "nesw".index(side) + 1
    for sx, sz in ((x + dz, z + dx), (x - dz, z - dx)):  # the wall cells either side
        faces, collides = blocks[(sx, 1, sz)]
        faces = list(faces)
        faces[face] = tile(IDX["wall_garage_door"])
        blocks[(sx, 1, sz)] = (faces, collides)
print("garages at", ", ".join(f"{doorway_cell(*b)}" for b in garages))

# objects: free-placed sprites (assets/textures/<sprite>.png), several may share a cell.
objects = []
taken = []  # (x, y, z, footprint radius) of every object, so decorations keep clear of them


def obj(x, z, sprite, w, l=None, angle=None, lift=0.0, radius=0.0, trunk=0.0, y=1.0):
    angle = random.uniform(0, 6.283) if angle is None else angle
    objects.append(f'        (pos: ({x:.3f}, {y:.1f}, {z:.3f}), angle: {angle:.3f}, sprite: "{sprite}", '
                   f'size: ({w:.3f}, {l or w:.3f}), lift: {lift:.2f}, radius: {radius:.2f}, trunk: {trunk:.3f}),')
    taken.append((x, y, z, radius or max(w, l or w) / 2))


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
heights = {}
for bx, bz in sorted(built):
    heights[(bx, bz)] = max(lvl for (x, lvl, z) in blocks if (x, z) == (bx * STEP + 2, bz * STEP + 2))
    if random.random() < 0.4:
        lx, lz, a = OPPOSITE[doors[(bx, bz)]]
        kind = random.choice(("phone_booth", "phone_pole"))
        obj(bx * STEP + lx + 0.5, bz * STEP + lz + 0.5, kind, 0.3 if kind == "phone_booth" else 0.25, angle=a,
            lift=0.05 if kind == "phone_booth" else 0.35, radius=0.12 if kind == "phone_booth" else 0.04,
            trunk=0.0 if kind == "phone_booth" else 0.015)

# weapons lying around: in parks, on the beach, at the end of a pier
spots = [(x, z) for x in range(N) for z in range(N) if top(x, z) in (tile(IDX["grass"]), tile(IDX["sand"]))]
for sprite in ("gun_pistol", "gun_pistol", "gun_shotgun", "gun_smg", "ammo", "ammo", "ammo"):
    x, z = random.choice(spots)
    # off a tree trunk in that cell (no random numbers: everything after stays as it was)
    u, v = next(((u, v) for u, v in ((0.5, 0.5), (0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75))
                 if all(math.hypot(tx - x - u, tz - z - v) >= 0.1 + tf + 0.03 for tx, _, tz, tf in taken)), (0.5, 0.5))
    obj(x + u, z + v, sprite, 0.2)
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
bay_spots = []  # (x, z, angle) of each bay, so decorations stay off them
for bx, bz in sorted(built):
    x0, z0 = bx * STEP, bz * STEP
    for side, (dx, dz) in {"n": (0, -1), "s": (0, 1), "w": (-1, 0), "e": (1, 0)}.items():
        for k in (2, 4):
            lx, lz = {"n": (k, 1), "s": (k, 5), "w": (1, k), "e": (5, k)}[side]
            if not is_road(x0 + lx + dx, z0 + lz + dz):
                continue
            px, pz = x0 + lx + 0.5 + dx * CURB, z0 + lz + 0.5 + dz * CURB
            bay_angle = 0.0 if dx else 1.5708  # length along the curb
            bay_spots.append((px, pz, bay_angle))
            bays.append(f"        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {bay_angle}, size: ({BAY[0]}, {BAY[1]})),")
            if random.random() < 0.4:
                angle = bay_angle + random.choice((0.0, 3.14159))  # either way round
                cars.append(f'        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {angle:.5f}, sprite: "{random.choice(CAR_SPRITES)}", parked: true),')

# decorations (assets/defs/decorations.json presets) on the rooftops and along the streets. Own
# random sequence and placed last, so everything above stays exactly as it was. Rules: ground
# props only on sidewalk, grass or boards (never a road, crossing, doorway or the cell in front of
# one), off the parking bays, clear of every other object; along the block ring they stand at the
# curb (>= 0.3 from the cell centre towards the road) or against the wall, so the middle of the
# sidewalk stays free to walk around the block. Roof props keep 0.3 from the roof edges.
DECOR = json.loads((ROOT / "assets/defs/decorations.json").read_text())["objects"]
drng = random.Random(11)
SIDES = {"n": (0, -1), "e": (1, 0), "s": (0, 1), "w": (-1, 0)}
FACE = {"n": PI, "e": -PI / 2, "s": 0.0, "w": PI / 2}  # angle that turns a sprite's front (image bottom) that way
RING = {"n": lambda k: (k, 1), "s": lambda k: (k, 5), "w": lambda k: (1, k), "e": lambda k: (5, k)}  # side's k-th ring cell
door_front = {(bx * STEP + RING[d](3)[0], bz * STEP + RING[d](3)[1]) for (bx, bz), d in doors.items()}  # sidewalk at the doorway
WALKABLE = {tile(IDX[n]) for n in ("sidewalk", "grass", "planks")}


def decor_size(name):
    d = DECOR[name]
    im = Image.open(TEX / f"{d['sprite']}.png")
    return d["size"], d["size"] * im.height / im.width  # stretched to the image like the editor does


def footprint(x, z, name, angle):  # corners of the sprite on the ground
    w, l = decor_size(name)
    c, s_ = math.cos(angle), math.sin(angle)
    return [(x + u * c - v * s_, z + u * s_ + v * c) for u in (-w / 2, w / 2) for v in (-l / 2, l / 2)]


def in_bay(px, pz, margin=0.03):
    for bx_, bz_, a in bay_spots:
        hx, hz = (BAY[1] / 2, BAY[0] / 2) if a else (BAY[0] / 2, BAY[1] / 2)
        if abs(px - bx_) <= hx + margin and abs(pz - bz_) <= hz + margin:
            return True
    return False


def ground_ok(px, pz):
    cx, cz = math.floor(px), math.floor(pz)
    return (top(cx, cz) in WALKABLE and (cx, 0, cz) not in surfaces and (cx, 1, cz) not in blocks
            and (cx, cz) not in door_front and not in_bay(px, pz))


def roof_ok(px, pz, lvl, edge=0.3):  # on the roof and `edge` away from its edges (and from the room's hole)
    return all((math.floor(px + a), lvl, math.floor(pz + b)) in blocks and (math.floor(px + a), lvl + 1, math.floor(pz + b)) not in blocks
               for a in (-edge, 0, edge) for b in (-edge, 0, edge))


decor_count = {}


def decorate(x, z, name, angle, y=1.0, gap=0.04):
    """Place preset `name` if its footprint is on free ground (or roof) and clear of other objects."""
    w, l = decor_size(name)
    d = DECOR[name]
    fp = d.get("radius") or max(w, l) / 2
    corners = footprint(x, z, name, angle) + [(x, z)]
    if y == 1.0 and not all(ground_ok(px, pz) for px, pz in corners):
        return False
    if y > 1.0 and not all(roof_ok(px, pz, round(y) - 1) for px, pz in corners):
        return False
    if any(abs(ty - y) < 0.5 and math.hypot(tx - x, tz - z) < fp + tf + gap for tx, ty, tz, tf in taken):
        return False
    obj(x, z, d["sprite"], w, l, angle=angle, lift=d.get("lift", 0.0), radius=d.get("radius", 0.0), trunk=d.get("trunk", 0.0), y=y)
    decor_count[name] = decor_count.get(name, 0) + 1
    return True


# rooftops: a hatch, a few aircon units, vents and fans; a water tank on tall buildings; antennas,
# dishes and skylights now and then. Biggest first, each tried at a few random spots.
for (bx, bz), h in sorted(heights.items()):
    x0, z0 = bx * STEP + 2, bz * STEP + 2
    kinds = ["water_tank"] if h >= 4 and drng.random() < 0.6 else []
    kinds += [drng.choice(("aircon_large", "aircon_unit", "aircon_unit", "aircon_small")) for _ in range(drng.randint(1, 3))]
    kinds += ["roof_hatch"] * (drng.random() < 0.8) + ["skylight"] * drng.randint(0, 2)
    kinds += [drng.choice(("roof_vent", "roof_fan")) for _ in range(drng.randint(0, 2))]
    kinds += ["satellite_dish"] * (drng.random() < 0.4) + ["antenna"] * (drng.random() < 0.4)
    for name in kinds:
        for _ in range(25):
            if decorate(x0 + drng.uniform(0.3, 2.7), z0 + drng.uniform(0.3, 2.7), name, drng.randrange(4) * PI / 2, y=h + 1.0):
                break

# block rings: things at the curb of the middle cell of each side but the door's (bins, mailboxes,
# newspaper boxes; a bus shelter on a few sides along the main roads), a hydrant and trash at some
# corners, bollards at a few corner tips, planters beside some doors, a dumpster against the wall.
MAIN = {24, 30}  # the roads through the middle of the island
shelters = 0
for bx, bz in sorted(built):
    x0, z0 = bx * STEP, bz * STEP
    door = doors[(bx, bz)]
    cell = RING
    for side, (dx, dz) in SIDES.items():
        along = (abs(dz), abs(dx))  # direction along the curb
        lx, lz = cell[side](3)
        cx, cz = x0 + lx + 0.5, z0 + lz + 0.5
        if side == door:
            if drng.random() < 0.4:  # planters against the wall either side of the door
                for k in (2, 4):
                    px, pz = cell[side](k)
                    decorate(x0 + px + 0.5 - dx * 0.3, z0 + pz + 0.5 - dz * 0.3, drng.choice(("planter", "planter_round")), FACE[side])
            continue
        road_line = x0 + lx + dx if dx else z0 + lz + dz
        if shelters < 3 and road_line in MAIN and is_road(x0 + lx + dx, z0 + lz + dz) and drng.random() < 0.5:
            if decorate(cx + dx * 0.22, cz + dz * 0.22, "bus_shelter", FACE[side] + PI):  # open side to the road
                shelters += 1
                continue
        r = drng.random()
        props = [] if r < 0.25 else ["trash_can"] if r < 0.4 else ["mailbox"] if r < 0.55 else ["newspaper_box", drng.choice(("trash_can", "trash_can_full"))] if r < 0.75 else [drng.choice(("trash_can_full", "mailbox")), "newspaper_box"]
        for i, name in enumerate(props):
            off = (i - (len(props) - 1) / 2) * 0.24 + drng.uniform(-0.05, 0.05)
            decorate(cx + dx * 0.36 + along[0] * off, cz + dz * 0.36 + along[1] * off, name, FACE[side] + PI)  # facing the sidewalk
        if drng.random() < 0.3:  # dumpster against the wall, beside the building
            px, pz = cell[side](drng.choice((2, 4)))
            decorate(x0 + px + 0.5 - dx * 0.3, z0 + pz + 0.5 - dz * 0.3, "dumpster", FACE[side] + PI)
    for lx, lz in ((1, 1), (5, 1), (1, 5), (5, 5)):
        ox, oz = (-1 if lx == 1 else 1), (-1 if lz == 1 else 1)  # towards the corner tip
        cx, cz = x0 + lx + 0.5, z0 + lz + 0.5
        r = drng.random()
        if r < 0.3:  # hydrant at the curb on one of the two streets
            if drng.random() < 0.5:
                decorate(cx + ox * 0.36, cz - oz * 0.2, "hydrant", drng.uniform(0, 2 * PI))
            else:
                decorate(cx - ox * 0.2, cz + oz * 0.36, "hydrant", drng.uniform(0, 2 * PI))
        elif r < 0.5:
            decorate(cx + ox * 0.36, cz - oz * 0.22, drng.choice(("trash_can", "trash_can_full")), 0.0)
        elif r < 0.62:  # bollards around the corner tip
            for u, v in ((0.4, 0.12), (0.36, 0.36), (0.12, 0.4)):
                decorate(cx + ox * u, cz + oz * v, "bollard", 0.0, gap=0.02)

# parks: benches facing a quarter turn, with a bin beside some; the quay: benches facing the
# marina between the lamps, a planter at each end
for bx, bz in sorted(parks):
    for _ in range(5):
        for _ in range(25):
            x, z = bx * STEP + drng.uniform(1.3, 5.7), bz * STEP + drng.uniform(1.3, 5.7)
            a = drng.randrange(4) * PI / 2
            if decorate(x, z, "bench", a, gap=0.12):
                if drng.random() < 0.5:
                    side = (math.sin(a + PI / 2) * 0.25, -math.cos(a + PI / 2) * 0.25)
                    decorate(x + side[0], z + side[1], drng.choice(("trash_can", "trash_can_full")), 0.0)
                break
for z in range(BASIN_Z[0] + 1, BASIN_Z[1], 3):
    if decorate(QUAY_X[1] + 0.35, z + 0.5, "bench", -PI / 2) and drng.random() < 0.5:
        decorate(QUAY_X[1] + 0.35, z + 0.85, "trash_can", 0.0)
for z in BASIN_Z:
    decorate(QUAY_X[0] + 0.5, z + 0.5, "planter", 0.0)
print("decorations:", ", ".join(f"{n} {c}" for n, c in sorted(decor_count.items())))

# pickups (assets/defs/pickups.json) lying around: health and vests in the parks, behind the
# buildings and on the quay; pistols here and there, the bigger guns in out-of-the-way places
# (behind a building, the beach; the pier end has one already); ammo and a little cash. Open sky above (no room or
# doorway), never a road, crossing, garage, the cell in front of a door or a bay, clear of every
# other object and 2 cells from each other. Own random sequence and placed last, after the
# decorations: the rest of the map stays as it was. No roofs: no ramp or stairs leads up there.
prng = random.Random(31)
PICKUP = 0.2  # sprite size, objects.json "gun_pistol"
OPEN = WALKABLE | {tile(IDX["sand"])}
PICKUPS = {d["sprite"] for d in json.loads((ROOT / "assets/defs/pickups.json").read_text())["pickups"].values()}
placed = [(float(m[1]), float(m[2])) for line in objects  # the guns placed above
          if (m := re.search(r'pos: \(([-\d.]+), [-\d.]+, ([-\d.]+)\).*sprite: "(\w+)"', line)) and m[3] in PICKUPS]


def pickup_ok(x, z):
    for px, pz in ((x, z), (x - 0.1, z - 0.1), (x + 0.1, z - 0.1), (x - 0.1, z + 0.1), (x + 0.1, z + 0.1)):
        cx, cz = math.floor(px), math.floor(pz)
        if (top(cx, cz) not in OPEN or (cx, 0, cz) in surfaces or (cx, cz) in door_front
                or any((cx, lvl, cz) in blocks for lvl in range(1, 8))):
            return False
    return (not in_bay(x, z, 0.12) and all(math.hypot(px - x, pz - z) >= 2.0 for px, pz in placed)
            and all(abs(ty - 1.0) >= 0.5 or math.hypot(tx - x, tz - z) >= PICKUP / 2 + tf + 0.1 for tx, ty, tz, tf in taken))


def behind(bx, bz):  # against a wall of the building, on a side without the door
    side = prng.choice([s for s in SIDES if s != doors[(bx, bz)]])
    (lx, lz), (dx, dz) = RING[side](prng.choice((2, 3, 4))), SIDES[side]
    return bx * STEP + lx + 0.5 - dx * 0.3, bz * STEP + lz + 0.5 - dz * 0.3


cells = lambda pred: [(x, z) for x in range(N) for z in range(N) if pred(x, z)]
in_cell = lambda c: (c[0] + prng.uniform(0.2, 0.8), c[1] + prng.uniform(0.2, 0.8))
park_cells = cells(lambda x, z: (x // STEP, z // STEP) in parks and top(x, z) == tile(IDX["grass"]))
green_cells = cells(lambda x, z: top(x, z) == tile(IDX["grass"]) and (x // STEP, z // STEP) not in parks)
quay_cells = cells(quay)
beach_cells = cells(lambda x, z: top(x, z) == tile(IDX["sand"]))
blocks_built = sorted(built)
where = {
    "park": lambda: in_cell(prng.choice(park_cells)),
    "green": lambda: in_cell(prng.choice(green_cells)),
    "quay": lambda: in_cell(prng.choice(quay_cells)),
    "beach": lambda: in_cell(prng.choice(beach_cells)),
    "behind": lambda: behind(*prng.choice(blocks_built)),
}
PLAN = [  # (sprite, how many, where)
    ("health_pack", 4, "park"), ("health_pack", 3, "behind"), ("health_pack", 1, "quay"),
    ("armor_vest", 2, "park"), ("armor_vest", 2, "behind"), ("armor_vest", 1, "quay"),
    ("gun_pistol", 3, "behind"), ("gun_pistol", 2, "green"), ("gun_pistol", 1, "park"),
    ("gun_shotgun", 1, "beach"), ("gun_shotgun", 1, "behind"),
    ("gun_smg", 1, "beach"), ("gun_smg", 1, "behind"),
    ("ammo", 3, "behind"), ("ammo", 2, "green"), ("ammo", 1, "beach"),
    ("cash", 2, "behind"), ("cash", 1, "park"), ("cash", 1, "beach"),
]
pickup_count = {}
for sprite, n, spot in PLAN:
    for _ in range(n):
        for _ in range(60):
            x, z = where[spot]()
            if pickup_ok(x, z):
                obj(x, z, sprite, PICKUP, angle=prng.uniform(0, 2 * PI))
                placed.append((x, z))
                pickup_count[sprite] = pickup_count.get(sprite, 0) + 1
                break
print("pickups:", ", ".join(f"{n} {c}" for n, c in sorted(pickup_count.items())))

# --- the mainland: a ring of land around the city's island, across a channel. Four bridges carry
# city roads over the water to a ring road; farms lie in the north, suburbs in the west and south,
# industry in the east (platforms at different heights with ramps and walkways, warehouses,
# container yards under cranes). Built after the city with its own random sequence, so the city
# stays exactly as it was; only the beach and the objects where the bridges land change.
mrng = random.Random(61)
CH = (-7, 61)  # the channel: water strictly between these, in x and z, around the island
RR = (-10, 64)  # the mainland ring road, x and z
LO, HI = -45, 100  # a box around everything
corners = {}  # (x, level, z) -> top-corner heights (NW, NE, SE, SW) of the blocks that aren't full boxes


def mainland(x, z):
    if CH[0] < x < CH[1] and CH[0] < z < CH[1]:
        return False
    a, dx, dz = math.atan2(z - C, x - C), abs(x - C), abs(z - C)  # a rounded square with a wobbly coast
    return (dx ** 6 + dz ** 6) ** (1 / 6) < 64 + 2.0 * math.sin(3 * a + 1.0) + 1.5 * math.sin(7 * a + 0.4)


def mcoast(x, z):
    return any(not mainland(x + dx, z + dz) for dx in (-1, 0, 1) for dz in (-1, 0, 1))


def area(x, z):
    return "farms" if z < RR[0] else "industry" if x > RR[1] else "suburbs"


# roads: (axis the line runs along, fixed coordinate, from, to, dirt). Cells on the beach are left out.
SEGS = [("z", x, RR[0], HI, False) for x in RR] + [("x", z, LO, HI, False) for z in RR]  # the ring, on to the coast
SEGS += [("z", x, RR[0], HI, False) for x in (-20, -30)] + [("x", z, LO, RR[0], False) for z in (0, 10, 20, 30, 40, 50)]  # west suburbs
SEGS += [("x", z, LO, RR[1], False) for z in (74, 84)] + [("z", x, RR[1], HI, False) for x in (0, 10, 20, 30, 40, 52)]  # south suburbs
SEGS += [("z", 78, RR[0], HI, False)] + [("x", z, RR[1], HI, False) for z in (6, 18, 34, 50, 76)]  # industry
SEGS += [("x", -24, LO, HI, True), ("z", 24, -24, RR[0], False), ("z", 24, LO, -24, True)]  # farms
SEGS += [("z", x, LO, RR[0], True) for x in (-24, 4, 44, 80)] + [("z", RR[1], LO, RR[0], True)]
rd = {}  # (x, z) -> dirt road?
for along, k, a, b, dirt in SEGS:
    for t in range(a, b + 1):
        x, z = (t, k) if along == "x" else (k, t)
        if mainland(x, z) and not mcoast(x, z):
            rd[(x, z)] = rd.get((x, z), True) and dirt  # paved wins
bridges = []  # cells of each bridge, from the ring road to the city's road
for (x, z), (dx, dz) in (((24, RR[0]), (0, 1)), ((30, RR[1]), (0, -1)), ((RR[1], 18), (-1, 0)), ((RR[0], 30), (1, 0))):
    cells = []
    while not is_road(x + dx, z + dz):
        x, z = x + dx, z + dz
        cells.append((x, z))
        rd[(x, z)] = False
        assert len(cells) < 40, "a bridge that never reaches the city"
    bridges.append(cells)
road_cell = lambda x, z: is_road(x, z) or (x, z) in rd
conn_all = lambda x, z: [d for d, (dx, dz) in SIDES.items() if road_cell(x + dx, z + dz)]

# the bridges' landings on the city's beach: clear away what stood there (trees, pickups)
clear = {(x + a, z + b) for cells in bridges for x, z in cells for a in (-1, 0, 1) for b in (-1, 0, 1) if not mainland(x, z)}
keep = [i for i, (tx, ty, tz, _) in enumerate(taken) if (math.floor(tx), math.floor(tz)) not in clear]
objects[:], taken[:] = [objects[i] for i in keep], [taken[i] for i in keep]

# ground: roads, beach, lots (the pieces of land between roads and beach), water all around
for x in range(LO, HI):
    for z in range(LO, HI):
        if (x, z) in rd:
            continue  # below, once every road is known
        if mainland(x, z):
            ground(x, z, IDX["sand" if mcoast(x, z) else "grass"])
        elif (x, 0, z) not in blocks and (CH[0] < x < CH[1] and CH[0] < z < CH[1]
                                          or any(mainland(x + a, z + b) for a in range(-SEA, SEA + 1) for b in range(-SEA, SEA + 1))):
            ground(x, z, IDX["water"])
for (x, z), dirt in rd.items():
    conn = conn_all(x, z)
    if dirt:
        ground(x, z, IDX["dirt"], surface="Road")
        continue
    idx, rot = road_tile(conn)
    near_junction = any(len(conn_all(x + a, z + b)) >= 3 for a, b in SIDES.values() if road_cell(x + a, z + b))
    if len(conn) == 2 and idx == IDX["road_ns"] and near_junction and not any((x, z) in b for b in bridges):
        ground(x, z, IDX["crosswalk_ns"], surface="Crossing")
    else:
        ground(x, z, idx, rot, surface="Road")
for cells in bridges:  # the city's road ends where a bridge lands: join them
    x, z = cells[-1]
    d = next((x + a, z + b) for a, b in SIDES.values() if is_road(x + a, z + b))
    ground(*d, *road_tile(conn_all(*d)), surface="Road")

lots = []  # (area, cells) of each piece of land between roads and beach
free = {(x, z) for x in range(LO, HI) for z in range(LO, HI) if mainland(x, z) and not mcoast(x, z) and (x, z) not in rd}
while free:
    todo, lot = [free.pop()], set()
    while todo:
        c = todo.pop()
        lot.add(c)
        for a, b in SIDES.values():
            if (c[0] + a, c[1] + b) in free:
                free.remove((c[0] + a, c[1] + b))
                todo.append((c[0] + a, c[1] + b))
    lots.append((area(*min(lot)), lot))
lots.sort(key=lambda l: min(l[1]))
parts = {}  # what got built, by area, for the checks at the end


def part(where, what, n=1):
    parts.setdefault(where, {}).setdefault(what, 0)
    parts[where][what] += n


def box(x, z, levels, top, wall, lvl0=1, faces=None):
    """A solid stack of blocks from level lvl0 up; `faces` overrides walls: {(level, side): name}."""
    for lvl in range(lvl0, lvl0 + levels):
        f = [tile(IDX[top])] + [tile(IDX[wall])] * 4
        for side in "nesw":
            if faces and (lvl, side) in faces:
                f["nesw".index(side) + 1] = tile(IDX[faces[(lvl, side)]])
        blocks[(x, lvl, z)] = (f, "true")


def ramp(x, z, lvl, rising):  # one level up over one cell, towards `rising`
    box(x, z, 1, "metal_plate", "concrete", lvl)
    corners[(x, lvl, z)] = {"n": (8, 8, 0, 0), "e": (0, 8, 8, 0), "s": (0, 0, 8, 8), "w": (8, 0, 0, 8)}[rising]


def edge_obj(x, z, side, sprite, w, l, y=1.0, lift=0.0):
    """A strip one cell long (fence, railing) along side `side` of cell (x, z), just inside it."""
    dx, dz = SIDES[side]
    inset = 0.5 - l / 2
    obj(x + 0.5 + dx * inset, z + 0.5 + dz * inset, sprite, w, l, angle=0.0 if dz else PI / 2, lift=lift, y=y)


def mplant(x, z, kind="tree"):
    plant_size = mrng.uniform(0.4, 0.6)
    obj(x, z, f"{kind}_top", plant_size, angle=mrng.uniform(0, 2 * PI), lift=mrng.uniform(0.28, 0.4), radius=0.07, trunk=0.03)


def near_road(c, diag=True):
    n = [(a, b) for a in (-1, 0, 1) for b in (-1, 0, 1)] if diag else list(SIDES.values())
    return any(road_cell(c[0] + a, c[1] + b) for a, b in n)


def suburb(lot):
    """Houses with gardens on plots of 3x3 behind a sidewalk ring, a picket fence in front."""
    walk = {c for c in lot if near_road(c)}
    inner = lot - walk
    for c in walk:
        ground(*c, IDX["sidewalk"])
    if not inner:
        return
    ix, iz = min(x for x, _ in inner), min(z for _, z in inner)
    used = set()
    for px in range(ix, max(x for x, _ in inner) + 1, 4):
        for pz in range(iz, max(z for _, z in inner) + 1, 4):
            plot = {(px + a, pz + b) for a in range(3) for b in range(3)}
            edge = {"n": lambda x, z: z == pz, "s": lambda x, z: z == pz + 2, "w": lambda x, z: x == px, "e": lambda x, z: x == px + 2}
            front = next((s for s in "nswe" if all((x + SIDES[s][0], z + SIDES[s][1]) in walk for x, z in plot if edge[s](x, z))), None)
            if not plot <= inner or front is None:
                continue
            used |= plot
            dx, dz = SIDES[front]
            # the house: the two rows (or columns) away from the street, two cells of the three wide
            o = mrng.choice((0, 1))
            if front in "ns":
                rows = (pz + 1, pz + 2) if front == "n" else (pz, pz + 1)
                cells = [(px + o + a, r) for a in (0, 1) for r in rows]
                door_row = [(px + o + a, rows[0] if front == "n" else rows[1]) for a in (0, 1)]
            else:
                cols = (px + 1, px + 2) if front == "w" else (px, px + 1)
                cells = [(c, pz + o + a) for a in (0, 1) for c in cols]
                door_row = [(cols[0] if front == "w" else cols[1], pz + o + a) for a in (0, 1)]
            mrng.random()  # was: blue or not; the looks come from lrng, so the layout stays
            wall = lrng.choice(("wall_house", "wall_house_blue", "wall_house_yellow"))
            roof = lrng.choice(("roof_tiles", "roof_slate"))
            levels = 1 if mrng.random() < 0.65 else 2
            door = mrng.choice(door_row)
            for c in cells:
                box(*c, levels, roof, wall, faces={(1, front): wall + "_door"} if c == door else None)
            part("suburbs", "houses")
            # the gate: the front yard cell in front of the door; a picket fence either side of it
            gate = (door[0] + dx, door[1] + dz)
            for x, z in plot:
                if (x + dx, z + dz) in walk and (x, z) != gate:
                    edge_obj(x, z, front, "fence", 1.0, 0.125)
                    part("suburbs", "fences")
            garden = [c for c in plot if c not in cells and c != gate]
            for _ in range(mrng.randint(1, 2)):
                gx, gz = mrng.choice(garden)
                mplant(gx + mrng.uniform(0.3, 0.7), gz + mrng.uniform(0.3, 0.7))
    for c in inner - used:  # what's left: a little green with trees
        if mrng.random() < 0.3:
            mplant(c[0] + mrng.uniform(0.25, 0.75), c[1] + mrng.uniform(0.25, 0.75), mrng.choice(("tree", "pine")))


def farm(lot, farmstead):
    """Fields with a fence along the road; on some, a farmyard by the road with a barn and a house."""
    x0, x1 = min(x for x, _ in lot), max(x for x, _ in lot)
    z0, z1 = min(z for _, z in lot), max(z for _, z in lot)
    yard = set()
    if farmstead and x1 - x0 >= 10 and z1 - z0 >= 8:
        for zr, out in ((z1, 1), (z0, -1)):  # the yard against a road to the south, else the north
            cells = {(x, zr - out * b) for x in range(x0, x0 + 8) for b in range(7)}
            if cells <= lot and all(road_cell(x, zr + out) for x in range(x0, x0 + 8)):
                yard = cells
                side = "s" if out == 1 else "n"
                barn = [(x0 + 1 + a, zr - out * (3 + b)) for a in range(4) for b in range(3)]
                doors = {(x0 + 2, zr - out * 3), (x0 + 3, zr - out * 3)}
                for c in barn:
                    box(*c, 2, "roof_metal", "wall_barn", faces={(1, side): "wall_barn_door"} if c in doors else None)
                house = [(x0 + 6 + a, zr - out * (3 + b)) for a in range(2) for b in range(2)]
                for c in house:
                    box(*c, 1, "roof_tiles", "wall_house", faces={(1, side): "wall_house_door"} if c == house[0] else None)
                for _ in range(3):
                    obj(x0 + mrng.uniform(1.4, 5.6), zr - out * mrng.uniform(0.3, 1.2) + 0.5, "hay_bale", 0.35, angle=mrng.uniform(0, 2 * PI), radius=0.15)
                part("farms", "barns")
                part("farms", "farmhouses")
                break
    for c in yard:
        ground(*c, IDX["dirt"])
    crop, rot = mrng.choice(("field_crops", "field_wheat")), mrng.choice((0, 1))
    for c in lot - yard:
        if near_road(c, diag=False):
            ground(*c, IDX["grass"])  # verge, the fence on its field side
            for s, (dx, dz) in SIDES.items():
                if road_cell(c[0] - dx, c[1] - dz) and (c[0] + dx, c[1] + dz) in lot - yard:
                    edge_obj(*c, s, "fence", 1.0, 0.125)
                    part("farms", "fences")
            if mrng.random() < 0.12:
                mplant(c[0] + 0.5, c[1] + 0.5)
        elif not any((c[0] + a, c[1] + b) in yard for a in (-1, 0, 1) for b in (-1, 0, 1)):
            ground(*c, IDX[crop], rot)
            part("farms", "field cells")
        else:
            ground(*c, IDX["grass"])


def industry(lot, kind):
    """Concrete yard with a warehouse, a container yard under a crane, or platforms at levels 1 and 2
    with ramps between them and a metal walkway on level 2 from one tower to another."""
    for c in lot:
        ground(*c, IDX["concrete"])
    x0, x1 = min(x for x, _ in lot), max(x for x, _ in lot)
    z0, z1 = min(z for _, z in lot), max(z for _, z in lot)
    w, d = x1 - x0 + 1, z1 - z0 + 1
    inside = lambda cells: all(c in lot and all((c[0] + a, c[1] + b) in lot for a in (-1, 0, 1) for b in (-1, 0, 1)) for c in cells)
    if kind == "platforms" and w >= 11 and d >= 11:
        bx, bz = x0 + 1, z0 + 1
        a = [(bx + i, bz + j) for i in range(4) for j in range(4)] + [(bx + 1, bz + 4)]  # level 1, and a step towards B
        for c in a:
            box(*c, 1, "metal_plate", "concrete")
        for j in (1, 2):  # up to A from the yard, from the east
            ramp(bx + 4, bz + j, 1, "w")
        ramp(bx + 1, bz + 4, 2, "s")  # from A up to tower B, on the step
        towers = ([(bx + i, bz + 5 + j) for i in range(3) for j in range(3)], [(bx + 6 + i, bz + 5 + j) for i in range(3) for j in range(3)])
        for t in towers:
            for c in t:
                box(*c, 2, "metal_plate", "concrete")
        for i in (3, 4, 5):  # the walkway on level 2 between the towers, open underneath
            box(bx + i, bz + 6, 1, "metal_plate", "metal_plate", 2)
            for s in "ns":
                edge_obj(bx + i, bz + 6, s, "railing", 1.0, 0.09, y=3.0)
        part("industry", "platforms", 3)
        part("industry", "ramps", 3)
        part("industry", "walkways")
        return True
    if kind == "warehouse":
        cells = [(x, z) for x in range(x0 + 1, x1) for z in range(z0 + 1, min(z1, z0 + 7))]
        if len(cells) < 12:
            return False
        front = "n"
        for c in cells:
            shutter = c[1] == z0 + 1 and (c[0] - x0) % 3 == 0
            box(*c, 2, "roof_metal", "wall_metal", faces={(1, front): "wall_garage_door"} if shutter else None)
        part("industry", "warehouses")
        return True
    if kind == "containers":
        n = 0
        for z in range(z0 + 1, z1, 2):
            for x in range(x0 + 1, x1 - 1, 3):
                pair = [(x, z), (x + 1, z)]
                if not inside(pair):
                    continue
                colour, high = mrng.choice(("red", "blue", "green")), mrng.choice((1, 1, 2, 3))
                for c in pair:
                    box(*c, high, f"wall_container_{colour}", f"wall_container_{colour}")
                n += 1
        if n < 3:
            return False
        part("industry", "containers", n)
        obj((x0 + x1 + 1) / 2, (z0 + z1 + 1) / 2, "crane", 2.0, 6.0, angle=0.0 if d >= w else PI / 2, lift=3.3)
        part("industry", "cranes")
        return True
    return False


kinds = ["platforms", "warehouse", "containers"]
farmsteads = 0
for where, lot in lots:
    if where == "suburbs":
        suburb(lot)
    elif where == "farms":
        farm(lot, farmsteads < 2 or mrng.random() < 0.6)
        farmsteads = parts.get("farms", {}).get("barns", 0)
    else:
        want = kinds[0] if kinds else mrng.choice(("warehouse", "containers", "containers"))
        for k in (want, "containers", "warehouse"):
            if industry(lot, k):
                if kinds and k == kinds[0]:
                    kinds.pop(0)
                break

# the bridges: railings along both sides where they cross beach and water
for cells in bridges:
    for x, z in cells:
        if not mainland(x, z) or mcoast(x, z):
            for s in ("ew" if x in (24, 30) else "ns"):
                edge_obj(x, z, s, "railing", 1.0, 0.09)
    part("bridges", "bridges")

# street lights on the mainland's paved roads, like the city's; traffic and parked cars, far fewer
# than in the city (quiet streets; every AI car costs frame time); parking bays along the suburb and industry curbs
for (x, z), dirt in sorted(rd.items()):
    conn = set(conn_all(x, z))
    if dirt or (x + z) % 3 or top(x, z) == tile(IDX["crosswalk_ns"]):
        continue
    side = (x + z) // 3 % 2
    if conn == {"n", "s"}:
        obj(x + (POST if side else 1 - POST), z + 0.5, "street_light", 0.5, angle=PI / 2 if side else -PI / 2, lift=0.6, radius=0.04, trunk=0.015)
    elif conn == {"e", "w"}:
        obj(x + 0.5, z + (POST if side else 1 - POST), "street_light", 0.5, angle=PI if side else 0.0, lift=0.6, radius=0.04, trunk=0.015)
for (x, z) in sorted(rd):
    conn = set(conn_all(x, z))
    if conn not in ({"n", "s"}, {"e", "w"}) or mrng.random() > 0.008:
        continue
    heading = mrng.choice((0, 1))
    lane = 0.19 if heading == 0 else -0.19
    if conn == {"n", "s"}:
        px, pz, angle = x + 0.5 + lane, z + 0.5, (0.0 if heading == 0 else 3.14159)
    else:
        px, pz, angle = x + 0.5, z + 0.5 + lane, (1.5708 if heading == 0 else -1.5708)
    cars.append(f'        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {angle}, sprite: "{mrng.choice(CAR_SPRITES)}", parked: false),')
    part(area(x, z), "cars")
OPEN |= {tile(IDX[n]) for n in ("concrete", "dirt")}
WALKABLE |= {tile(IDX[n]) for n in ("concrete", "dirt")}
for where, lot in lots:
    if where == "farms":
        continue
    for x, z in sorted(lot):
        if top(x, z) not in (tile(IDX["sidewalk"]), tile(IDX["concrete"])) or (x, 1, z) in blocks:
            continue
        roads = [(s, (dx, dz)) for s, (dx, dz) in SIDES.items() if road_cell(x + dx, z + dz)]
        if len(roads) != 1 or mrng.random() > 0.12:
            continue
        (s, (dx, dz)), = roads
        if set(conn_all(x + dx, z + dz)) not in ({"n", "s"}, {"e", "w"}):
            continue
        px, pz = x + 0.5 + dx * CURB, z + 0.5 + dz * CURB
        if any(abs(px - tx) < 0.6 and abs(pz - tz) < 0.6 and abs(ty - 1.0) < 0.5 for tx, ty, tz, _ in taken):
            continue  # a street light or a tree at the curb
        bay_angle = 0.0 if dx else 1.5708
        bay_spots.append((px, pz, bay_angle))
        bays.append(f"        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {bay_angle}, size: ({BAY[0]}, {BAY[1]})),")
        part(where, "parking bays")
        if mrng.random() < 0.2:  # quieter than the city
            angle = bay_angle + mrng.choice((0.0, 3.14159))
            cars.append(f'        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {angle:.5f}, sprite: "{mrng.choice(CAR_SPRITES)}", parked: true),')

# street furniture (decorations.json presets): phones, bins and mailboxes on suburb sidewalks,
# dumpsters in the industrial yards; pickups in every area. Only on open ground (no block on
# level 1 in the 8 cells around), so nothing ends up in a gap between two buildings.
open_cell = lambda x, z: all((x + a, 1, z + b) not in blocks for a in (-1, 0, 1) for b in (-1, 0, 1))
for where, lot in lots:
    spots = [c for c in sorted(lot) if open_cell(*c) and top(*c) in WALKABLE]
    if where == "farms" or not spots:
        continue
    for _ in range(max(1, len(lot) // 40)):
        x, z = mrng.choice(spots)
        name = mrng.choice(("trash_can", "mailbox", "trash_can_full")) if where == "suburbs" else mrng.choice(("dumpster", "trash_can_full"))
        decorate(x + mrng.uniform(0.25, 0.75), z + mrng.uniform(0.25, 0.75), name, mrng.randrange(4) * PI / 2)
    if where == "suburbs" and mrng.random() < 0.3:
        x, z = mrng.choice(spots)
        if all(math.hypot(tx - x - 0.5, tz - z - 0.5) > 0.5 for tx, _, tz, _ in taken):
            obj(x + 0.5, z + 0.5, "phone_pole", 0.25, angle=mrng.randrange(4) * PI / 2, lift=0.35, radius=0.04, trunk=0.015)
            part(where, "phones")
MPLAN = [("health_pack", "suburbs"), ("armor_vest", "suburbs"), ("gun_pistol", "suburbs"), ("cash", "suburbs"),
         ("health_pack", "industry"), ("gun_smg", "industry"), ("ammo", "industry"), ("gun_shotgun", "industry"),
         ("health_pack", "farms"), ("gun_shotgun", "farms"), ("ammo", "farms"), ("cash", "farms")]
for sprite, where in MPLAN:
    spots = [c for a, lot in lots if a == where for c in sorted(lot) if open_cell(*c)]
    for _ in range(60):
        x, z = mrng.choice(spots)
        x, z = x + mrng.uniform(0.2, 0.8), z + mrng.uniform(0.2, 0.8)
        if pickup_ok(x, z):
            obj(x, z, sprite, PICKUP, angle=mrng.uniform(0, 2 * PI))
            placed.append((x, z))
            part(where, "pickups")
            break

# shops (src/shops.rs): a hospital, a gun shop and a clothes shop in three city buildings that
# aren't garages. Their ground floor gets the shop's front and the room behind the doorway a floor
# sign (a map object) to stand on for the menu. Own random sequence, objects appended at the end:
# nothing else moves.
srng = random.Random(71)
SHOP_LOOKS = (("shop_hospital", "wall_hospital"), ("shop_guns", "wall_gunshop"), ("shop_clothes", "wall_clothes"))
shops = dict(zip((s for s, _ in SHOP_LOOKS), srng.sample([b for b in sorted(built) if b not in garages], len(SHOP_LOOKS))))
for sprite, wall in SHOP_LOOKS:
    bx, bz = shops[sprite]
    for x in range(bx * STEP + 2, bx * STEP + 5):
        for z in range(bz * STEP + 2, bz * STEP + 5):
            if (x, 1, z) in blocks:
                faces, collides = blocks[(x, 1, z)]
                blocks[(x, 1, z)] = ([faces[0]] + [tile(IDX[wall])] * 4, collides)
    obj(bx * STEP + 3.5, bz * STEP + 3.5, sprite, 0.4, angle=0.0, lift=0.02)
print("shops at", ", ".join(f"{s} {doorway_cell(*b)}" for s, b in shops.items()))

# roof borders: each roof cell open to the sky gets its roof's _edge or _corner version on the
# sides with no block beside it (a parapet on flat roofs, an eave on the others), turned or
# mirrored to fit. Rows of tiles and metal ribs run east-west, so those roofs are only mirrored.
ROOFS = {"roof": False, "roof_tar": False, "roof_gravel": False, "roof_tiles": True, "roof_slate": True, "roof_metal": True}
MID = {"n": (0.5, 0), "e": (1, 0.5), "s": (0.5, 1), "w": (0, 0.5)}


def shown(sides, rot, flip):
    """The sides of a face that show the texture's `sides`, under map::tile_uv's flip and rotation."""
    def tex_side(face_side):
        u, v = MID[face_side]
        u = 1 - u if flip else u
        for _ in range(rot):
            u, v = v, 1 - u
        return next(k for k, m in MID.items() if m == (u, v))
    return {s for s in "nesw" if tex_side(s) in sides}


def border_tile(roof, open_sides):
    variants = [("edge", "n"), ("corner", "ne")] + [("edge_e", "e")] * ROOFS[roof]
    for suffix, sides in variants:
        for rot in (0, 2) if ROOFS[roof] else range(4):
            for flip in (False, True):
                if shown(set(sides), rot, flip) == open_sides:
                    return tile(IDX[f"{roof}_{suffix}"], rot, flip)
    raise AssertionError(f"no {roof} border for open sides {sorted(open_sides)}")


assert shown({"n"}, 1, False) == {"e"} and shown({"e"}, 0, True) == {"w"} and shown({"n", "e"}, 2, True) == {"s", "e"}
roof_tops = {tile(IDX[r]): r for r in ROOFS}
bordered = 0
for (x, lvl, z), (faces, collides) in list(blocks.items()):
    if lvl == 0 or faces[0] not in roof_tops or (x, lvl + 1, z) in blocks:
        continue
    open_sides = {d for d, (dx, dz) in SIDES.items() if (x + dx, lvl, z + dz) not in blocks}
    if open_sides:
        blocks[(x, lvl, z)] = ([border_tile(roof_tops[faces[0]], open_sides)] + list(faces[1:]), collides)
        bordered += 1
print(f"{bordered} roof cells with a border")
# every wall and roof look is in use, and no roof cell open to the sky on a side is left plain
used = {f for faces, _ in blocks.values() for f in faces}
looks = CITY_WALLS + SHOPS + ("wall_house", "wall_house_blue", "wall_house_yellow", "wall_house_yellow_door") + tuple(ROOFS)
assert all(tile(IDX[n]) in used for n in looks), f"looks never used: {[n for n in looks if tile(IDX[n]) not in used]}"
assert not [k for k, (faces, _) in blocks.items() if k[1] and faces[0] in roof_tops and (k[0], k[1] + 1, k[2]) not in blocks
            and any((k[0] + dx, k[1], k[2] + dz) not in blocks for dx, dz in SIDES.values())], "a roof edge without a border"

# checks: every new road can be reached from the middle of the city, every area has its parts
seen, todo = {(24, 24)}, [(24, 24)]
while todo:
    x, z = todo.pop()
    for a, b in SIDES.values():
        if road_cell(x + a, z + b) and (x + a, z + b) not in seen:
            seen.add((x + a, z + b))
            todo.append((x + a, z + b))
assert set(rd) <= seen, f"roads cut off from the city: {sorted(set(rd) - seen)[:10]}"
for where, need in {"suburbs": ("houses", "fences", "parking bays", "pickups"), "farms": ("barns", "field cells", "fences", "pickups"),
                    "industry": ("platforms", "ramps", "walkways", "warehouses", "containers", "cranes", "pickups"), "bridges": ("bridges",)}.items():
    missing = [n for n in need if not parts.get(where, {}).get(n)]
    assert not missing, f"{where}: no {missing}"
    if where != "bridges":
        assert any(area(*c) == where for c in seen - {(x, z) for x in range(N) for z in range(N)}), f"no road into the {where}"
# every shop: its sign in the room, an open doorway onto the sidewalk, and on foot from there to
# the middle of the city (cells with no building on level 1, not water)
for sprite, (bx, bz) in shops.items():
    assert sum(f'sprite: "{sprite}"' in o for o in objects) == 1, f"{sprite}: not exactly one sign"
    room, door, front = (bx * STEP + 3, bz * STEP + 3), doorway_cell(bx, bz), (bx * STEP + RING[doors[(bx, bz)]](3)[0], bz * STEP + RING[doors[(bx, bz)]](3)[1])
    assert (room[0], 1, room[1]) not in blocks and (door[0], 1, door[1]) not in blocks, f"{sprite}: the room or doorway is walled up"
    assert top(*front) == tile(IDX["sidewalk"]) and (front[0], 1, front[1]) not in blocks, f"{sprite}: no sidewalk in front of the doorway"
    reach, todo = {front}, [front]
    while todo and (24, 24) not in reach:
        x, z = todo.pop()
        for a, b in SIDES.values():
            c = (x + a, z + b)
            if c not in reach and top(*c) not in (None, tile(IDX["water"])) and (c[0], 1, c[1]) not in blocks:
                reach.add(c)
                todo.append(c)
    assert (24, 24) in reach, f"{sprite}: can't walk from the doorway to the middle of the city"
print("mainland:", "; ".join(f"{w}: " + ", ".join(f"{n} {c}" for n, c in sorted(p.items())) for w, p in sorted(parts.items())))
focus = [sum(k[i] + 0.5 for k in blocks) / len(blocks) for i in (0, 2)]
assert all(0 <= f < N for f in focus), f"the editor's focus (the middle of all blocks) {focus} is off the city's island"
print(f"editor focus at ({focus[0]:.1f}, {focus[1]:.1f})")

lines = ["(", "    blocks: {"]
for (x, y, z), (faces, collides) in sorted(blocks.items()):
    walk = f", surface: {surfaces[(x, y, z)]}" if (x, y, z) in surfaces else ""
    shape = f"corners: {corners[(x, y, z)]}, " if (x, y, z) in corners else ""
    lines.append(f"        ({x}, {y}, {z}): ({shape}faces: ({', '.join(faces)}), collides: {collides}{walk}),")
lines += ["    },", "    cars: ["] + cars + ["    ],", "    objects: ["] + objects + ["    ],", "    parking: ["] + bays + ["    ],", ")", ""]
(ROOT / "assets/map.ron").write_text("\n".join(lines))
print(f"{len(blocks)} blocks, {len(cars)} cars, {len(objects)} objects, {len(bays)} parking bays, "
      f"{HI - LO}x{HI - LO} cells ({LO}..{HI - 1}), the city's island {N}x{N}")

if len(sys.argv) > 1:  # optional top-down preview (ground, roofs, objects, cars) at 32px per cell
    cell, off, W = 16, 2 - LO, HI - LO + 4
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
        if "flip: true" in face:
            im = im.transpose(Image.FLIP_LEFT_RIGHT)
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

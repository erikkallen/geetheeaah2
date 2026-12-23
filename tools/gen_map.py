"""Pack assets/textures into the editor atlas (assets/tiles.png) and generate a sample city (assets/map.ron).

Format: see src/map.rs. Keys are (x, level, z); +x is east, +z is south, image top of a top face is north.
Usage: python3 tools/gen_map.py [preview.png [new_york_preview.png]]
"""
import json
import re, math, random, re, sys
from pathlib import Path
from types import SimpleNamespace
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
         "wall_hospital", "wall_gunshop", "wall_clothes", "wall_police",
         "wall_deco_aqua", "wall_deco_lemon", "wall_hotel", "wall_memphis", "wall_arcade", "wall_video", "wall_diner", "wall_mural",
         "wall_church", "wall_church_tower", "roof_church_cross", "wall_church_plain", "roof_church", "roof_church_ridge",
         # New York (tools/newyork.py)
         "wall_tenement", "wall_tenement_dark", "wall_brownstone", "wall_soot", "wall_burnt", "wall_boarded", "wall_graffiti", "wall_shutters",
         "wall_deli", "wall_liquor", "wall_pawn", "wall_peep", "wall_chapel", "wall_chapel_tower", "sidewalk_worn", "lot_rubble", "quay_stone",
         "grass_dead", "water_harbour", "roof_ny", "roof_ny_edge", "roof_ny_corner", "roof_ny_grey", "roof_ny_grey_edge", "roof_ny_grey_corner"]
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


def grid_road(x, z):
    # inland only, so a strip of beach always separates road and sea; never on the quay
    return (x % STEP == 0 or z % STEP == 0) and land(x, z) and not coast(x, z) and not quay(x, z) and not pier(x, z)


# the city's roads: the grid lines joined to the middle of the city (a stub the coast cuts off
# from the rest stays sidewalk: no traffic could ever reach it)
city_roads, todo = {(24, 24)}, [(24, 24)]
while todo:
    x, z = todo.pop()
    for c in ((x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)):
        if c not in city_roads and grid_road(*c):
            city_roads.add(c)
            todo.append(c)


def is_road(x, z):
    return (x, z) in city_roads


def road_conn(x, z):
    return [d for d, (dx, dz) in zip("nesw", [(0, -1), (1, 0), (0, 1), (-1, 0)]) if is_road(x + dx, z + dz)]


blocks = {}  # (x, level, z) -> (faces[top,n,e,s,w], collides); corners left out = full box
surfaces = {}  # (x, level, z) -> "Road" | "Crossing" | "Water" | "Garage"; everything else is plain ground


def tile(index, rot=0, flip=False):
    return f"Some((index: {index}, rot: {rot}, flip: {str(flip).lower()}))"


def ground(x, z, index, rot=0, surface=None):
    blocks[(x, 0, z)] = ([tile(index, rot)] + ["None"] * 4, "true")
    surfaces.pop((x, 0, z), None)
    if index in (IDX["water"], IDX["water_harbour"]):
        surface = "Water"  # you can go in, but you drown
    if surface:
        surfaces[(x, 0, z)] = surface


def lay_road(x, z, conn, crossing=False):
    """A paved road cell joining `conn`; a zebra crossing if asked and the road runs straight
    through. The crossing keeps the road's turn: crosswalk_ns is drawn north-south and turned a
    quarter for an east-west road (dropping that turn drew crossings across east-west roads the
    wrong way round, their curbs cutting the road)."""
    idx, rot = road_tile(conn)
    surface = "Road"
    if crossing and idx == IDX["road_ns"]:
        idx, surface = IDX["crosswalk_ns"], "Crossing"  # pedestrians may cross here
    ground(x, z, idx, rot, surface)


def is_crossing(x, z):
    return surfaces.get((x, 0, z)) == "Crossing"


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
            # zebra crossing on straight road right next to a junction
            near_junction = any(len(road_conn(x + a, z + b)) >= 3 for a, b in [(0, -1), (1, 0), (0, 1), (-1, 0)] if is_road(x + a, z + b))
            lay_road(x, z, conn, near_junction)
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
CITY_WALLS = ("wall_brick", "wall_concrete", "wall_plaster", "wall_plaster_blue", "wall_glass", "wall_brick_dark", "wall_stone",
              "wall_deco_aqua", "wall_deco_lemon", "wall_hotel", "wall_memphis")
SHOPS = ("wall_shop_red", "wall_shop_green", "wall_shop_blue", "wall_arcade", "wall_video", "wall_diner", "wall_mural")
# dealt, not drawn: with only ~17 buildings every style shows up (the first round comes last off the deck)
wall_deck, shop_deck = ([w for _ in range(3) for w in lrng.sample(looks, len(looks))] for looks in (CITY_WALLS, SHOPS))
doors = {}
for bx, bz in sorted(built):
    random.random()  # was: brick or concrete
    wall = wall_deck.pop()
    ground_floor = shop_deck.pop() if lrng.random() < 0.7 else wall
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
            plant(x + random.uniform(0.2, 0.8), z + random.uniform(0.2, 0.8), "tree", random.uniform(0.3, 0.45))
        elif (x // STEP, z // STEP) in built and x % STEP in (1, 5) and z % STEP in (1, 5):
            plant(x + 0.5, z + 0.5, "tree", 0.5)  # street trees on the corners of each city block

# street lights: posts on the road tile's sidewalk edge, arm over the road; every third cell, sides alternating
POST, PI = 0.06, math.pi
for x in range(N):
    for z in range(N):
        conn = set(road_conn(x, z)) if is_road(x, z) else set()
        if (x + z) % 3 or is_crossing(x, z):
            continue
        side = (x + z) // 3 % 2
        if conn == {"n", "s"}:  # west post points its arm east, east post west
            obj(x + (POST if side else 1 - POST), z + 0.5, "street_light", 0.5, angle=PI / 2 if side else -PI / 2,
                lift=0.6, radius=0.04, trunk=0.015)
        elif conn == {"e", "w"}:
            obj(x + 0.5, z + (POST if side else 1 - POST), "street_light", 0.5, angle=PI if side else 0.0,
                lift=0.6, radius=0.04, trunk=0.015)

# phone booths on the sidewalk ring of some city blocks, beside the side opposite the door
OPPOSITE = {"n": (3, 5, 0.0), "s": (3, 1, PI), "e": (1, 3, PI / 2), "w": (5, 3, -PI / 2)}  # (lx, lz, facing out)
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
    ("pill", 2, "park"), ("pill", 1, "behind"),  # stamina (assets/defs/stamina.json)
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

# --- the islands around the city: a small island group (loosely after the Isles of Scilly: a few
# islands of different sizes with bays, headlands and islets, some joined at low tide). Farms on
# the north island, suburbs on the west and south ones, industry on the east; the north and west
# islands join by an isthmus, the south and east by a causeway, and a bridge carries a city road
# to each. Coasts: an ellipse's distance field plus value noise. Roads: a ring along each coast
# and a few cross roads, routed over the land (A*, straight runs of at least 3 cells, never
# touching another road but at a junction), so they follow the land instead of a grid. Own random
# sequences (geo, mrng), built after the city: the city stays as it was, only the beach and
# the objects where the bridges land change.
geo = random.Random(61)
mrng = random.Random(62)
LO, HI = -50, 106  # a box around everything
corners = {}  # (x, level, z) -> top-corner heights (NW, NE, SE, SW) of the blocks that aren't full boxes
ISLES = {  # name: (area, centre x, z, radius x, z)
    "north": ("farms", 18, -20, 34, 13),
    "west": ("suburbs", -20, 30, 13, 28),
    "south": ("suburbs", 28, 76, 32, 12),
    "east": ("industry", 76, 32, 14, 32),
}
JOINS = (((-8, -16), (-20, 6)), ((50, 78), (74, 58)))  # the isthmus (north-west) and the causeway (south-east)
ISLETS = ((56, -16, 4, 3), (-40, -36, 5, 4), (-44, 74, 4, 5), (98, 88, 5, 4), (68, -4, 3, 3), (4, 64, 3, 2), (100, -12, 4, 3), (-8, 66, 3, 3))
CITY_CLEAR = 30  # no new land within this many cells of the city's centre: the channel stays open


def value_noise(step):
    lat = {(i, j): geo.uniform(-1, 1) for i in range(LO // step - 1, HI // step + 2) for j in range(LO // step - 1, HI // step + 2)}
    ease = lambda t: t * t * (3 - 2 * t)

    def at(x, z):
        i, j = math.floor(x / step), math.floor(z / step)
        u, v = ease(x / step - i), ease(z / step - j)
        a = lat[(i, j)] + (lat[(i + 1, j)] - lat[(i, j)]) * u
        b = lat[(i, j + 1)] + (lat[(i + 1, j + 1)] - lat[(i, j + 1)]) * u
        return a + (b - a) * v
    return at


coarse, fine = value_noise(11), value_noise(4)


def ellipse(x, z, cx, cz, rx, rz):  # about how many cells inside the edge (negative: outside)
    return (1 - math.hypot((x - cx) / rx, (z - cz) / rz)) * min(rx, rz)


def seg_dist(x, z, a, b):
    (ax, az), (bx, bz) = a, b
    t = max(0.0, min(1.0, ((x - ax) * (bx - ax) + (z - az) * (bz - az)) / ((bx - ax) ** 2 + (bz - az) ** 2)))
    return math.hypot(x - ax - t * (bx - ax), z - az - t * (bz - az))


def shape(x, z):
    """Above 0 on land: the islands with bays and headlands, the joins a little wobbly, islets."""
    n = fine(x, z)
    isle = max(ellipse(x, z, *i[1:]) for i in ISLES.values()) + 6.0 * coarse(x, z) + 1.8 * n
    join = max(4.5 - seg_dist(x, z, a, b) for a, b in JOINS) + 0.8 * n
    islet = max(ellipse(x, z, *i) for i in ISLETS) + 1.2 * n
    return max(isle, join, islet)


BOX = [(x, z) for x in range(LO, HI) for z in range(LO, HI)]
open_sea = lambda x, z: math.hypot(x - C, z - C) < CITY_CLEAR
LAND = {c for c in BOX if not open_sea(*c) and shape(*c) > 0}
nb4 = lambda c: [(c[0] + a, c[1] + b) for a, b in SIDES.values()]
nb8 = lambda c: [(c[0] + a, c[1] + b) for a in (-1, 0, 1) for b in (-1, 0, 1) if a or b]


def flood(start, inside):
    seen, todo = {start}, [start]
    while todo:
        for n in nb4(todo.pop()):
            if n not in seen and inside(n):
                seen.add(n)
                todo.append(n)
    return seen


for _ in range(2):  # smooth: no one-cell spits or notches
    LAND -= {c for c in LAND if sum(n in LAND for n in nb4(c)) <= 1}
    LAND |= {c for c in BOX if c not in LAND and not open_sea(*c) and sum(n in LAND for n in nb4(c)) >= 3}
in_box = lambda c: LO <= c[0] < HI and LO <= c[1] < HI
sea = flood((LO, LO), lambda c: in_box(c) and c not in LAND)
LAND |= {c for c in BOX if c not in sea and not open_sea(*c)}  # no lakes
comps, left = [], set(LAND)
while left:
    comp = flood(min(left), lambda c: c in left)
    left -= comp
    if len(comp) >= 8:
        comps.append(comp)
LAND = set().union(*comps)

dist = {}  # land cell -> steps (8 ways) to the water: 1 on the beach
todo = sorted(c for c in LAND if any(n not in LAND for n in nb8(c)))
for c in todo:
    dist[c] = 1
while todo:
    nxt = []
    for c in todo:
        for n in nb8(c):
            if n in LAND and n not in dist:
                dist[n] = dist[c] + 1
                nxt.append(n)
    todo = nxt

zone = {}  # land cell -> its island ("islet" for the small ones), by the nearest ellipse
for comp in comps:
    here = [k for k, i in ISLES.items() if any(ellipse(*c, *i[1:]) > 0 for c in comp)]
    for c in comp:
        zone[c] = max(here, key=lambda k: ellipse(*c, *ISLES[k][1:])) if here else "islet"
AREA = lambda c: ISLES[zone[c]][0] if zone.get(c, "islet") != "islet" else "islets"


def mainland(x, z):
    return (x, z) in LAND


def mcoast(x, z):
    return dist.get((x, z)) == 1


# roads: rd maps each cell to "dirt?"; on_bridge holds the cells of the bridges
rd = {}
on_bridge = set()
road_cell = lambda x, z: is_road(x, z) or (x, z) in rd
conn_all = lambda x, z: [d for d, (dx, dz) in SIDES.items() if road_cell(x + dx, z + dz)]
buildable = lambda c: c in LAND and dist[c] >= 2  # never on the beach: a verge or sidewalk between road and sand


def straight(c, axis):
    return road_cell(*c) and set(conn_all(*c)) == ({"e", "w"} if axis[0] else {"n", "s"})


def junction_ok(c):
    """A road may join at c: c and two cells either way are one straight road (room for the T and
    its crossings, junctions at least 3 apart), not a bridge."""
    return c not in on_bridge and any(all(straight((c[0] + k * a[0], c[1] + k * a[1]), a) for k in (-2, -1, 0, 1, 2)) for a in ((1, 0), (0, 1)))


ROOM = 6  # roads keep this far apart where they can: room for a row of houses either side


def route(s, goals, extra=lambda c: 0.0, minrun=3, turn=3.0):
    """New road cells from road cell `s` to one of the road cells `goals`, over buildable land,
    touching no other road on the way (not even at a corner), with at least `minrun` cells between
    turns. A* with a cost per turn and for running close to other roads (but near its ends);
    `extra` adds a cost per cell. None if there is no way."""
    import heapq
    goals = set(goals)
    if not goals:
        return None
    gap, ring_ = {}, [c for c in rd] + [(x, z) for x in range(N) for z in range(N) if is_road(x, z)]
    for c in ring_:
        gap[c] = 0
    for k in range(1, ROOM):
        ring_ = [n for c in ring_ for n in nb8(c) if n not in gap and not gap.setdefault(n, k) is None]
    ends = [s] + sorted(goals)
    crowded = lambda c: (ROOM - gap[c]) * 3.0 if c in gap and min(max(abs(c[0] - e[0]), abs(c[1] - e[1])) for e in ends) > ROOM else 0.0
    exempt = {s} | {n for n in nb8(s) if road_cell(*n)}
    gl = sorted(goals)
    h = lambda c: min(abs(c[0] - g[0]) + abs(c[1] - g[1]) for g in gl)
    dirs = list(SIDES.values())
    best, came = {(s, -1, minrun): 0.0}, {}
    heap = [(h(s), 0.0, s, -1, minrun)]
    while heap:
        _, g, c, d, run = heapq.heappop(heap)
        if g > best.get((c, d, run), math.inf):
            continue
        touch = [n for n in nb4(c) if n in goals] if c != s else []
        for k, (dx, dz) in enumerate(dirs):
            if d >= 0 and k == (d + 2) % 4:
                continue
            turning = d >= 0 and k != d
            if turning and run < minrun:
                continue
            v = (c[0] + dx, c[1] + dz)
            if touch and v != touch[0]:
                continue  # beside a goal: join it, or it would join by itself
            if v in goals and c != s:
                path, st = [], (c, d, run)
                while st in came:
                    path.append(st[0])
                    st = came[st]
                return path[::-1]
            if not buildable(v) or road_cell(*v):
                continue
            allow = set(exempt) if c == s else set()
            vg = [n for n in nb4(v) if n in goals]
            if len(vg) > 1:
                continue
            if vg:
                allow |= {vg[0]} | {n for n in nb8(vg[0]) if road_cell(*n)}
            if any(road_cell(*n) and n not in allow for n in nb8(v)):
                continue
            st = (v, k, 1 if turning else min(run + 1, minrun))
            ng = g + 1 + turn * turning + extra(v) + crowded(v)
            if ng < best.get(st, math.inf):
                best[st], came[st] = ng, (c, d, run)
                heapq.heappush(heap, (ng + h(v), ng, v, k, st[2]))
    return None


def lay(path, dirt=False):
    for c in path:
        rd[c] = rd.get(c, True) and dirt  # paved wins


def ring(name, inset, n=10):
    """A road around the island about `inset` cells in from the coast, through n points on it."""
    _, cx, cz, rx, rz = ISLES[name]
    pts = []
    for k in range(n):
        a, last = 2 * PI * k / n + 0.3, None
        for t in range(200):
            c = (round(cx + t * 0.5 * math.cos(a) * rx / max(rx, rz)), round(cz + t * 0.5 * math.sin(a) * rz / max(rx, rz)))
            if zone.get(c) == name and dist[c] >= inset:
                last = c
            elif last:
                break
        if last and all(abs(last[0] - p[0]) + abs(last[1] - p[1]) >= 6 for p in pts):
            pts.append(last)
    contour = lambda c: 0.6 * abs(dist[c] - inset)
    lay([pts[0]])
    i = 0
    while True:
        for j in range(i + 1, i + 4):
            target = pts[j % len(pts)]
            fresh = target not in rd
            lay([target])
            path = route(pts[i], {target}, contour, minrun=4, turn=8.0)
            if path is not None:
                lay(path)
                break
            if fresh:
                del rd[target]
        else:
            raise AssertionError(f"{name}: no ring road from {pts[i]}")
        if j >= len(pts):
            return pts
        i = j


def joins(name):
    return [c for c in sorted(rd) if zone.get(c) == name and junction_ok(c)]


def connect(s, name, towards, many=25, dirt=False):
    """A road from road cell s to the ring of island `name`, joining near `towards`."""
    goals = sorted(joins(name), key=lambda c: math.hypot(c[0] - towards[0], c[1] - towards[1]))[:many]
    path = route(s, goals)
    assert path is not None, f"no road from {s} to the {name} island"
    lay(path, dirt)
    return path


for name, inset in (("north", 5), ("west", 6), ("south", 6), ("east", 6)):
    ring(name, inset)

# bridges: a city road carried straight on over the water to the island across, then a road to its ring
bridges = []  # cells of each bridge, from the city to the island
for (x, z), (dx, dz), name in (((24, None), (0, -1), "north"), ((30, None), (0, 1), "south"),
                               ((None, 18), (1, 0), "east"), ((None, 30), (-1, 0), "west")):
    line = [(x, t) if z is None else (t, z) for t in range(N)]
    x, z = max([c for c in line if is_road(*c)], key=lambda c: c[0] * dx + c[1] * dz)
    cells = []
    while not (buildable((x, z)) and zone[(x, z)] == name):
        x, z = x + dx, z + dz
        cells.append((x, z))
        assert len(cells) < 40, f"a bridge to the {name} island that never gets there"
    lay(cells)
    on_bridge |= set(cells[:-1])
    bridges.append(cells)
    connect(cells[-1], name, cells[-1])
# the isthmus and the causeway: a road over each, ring to ring
for (a, b), (p, q) in zip(JOINS, (("north", "west"), ("south", "east"))):
    goals = sorted(joins(q), key=lambda c: math.hypot(c[0] - b[0], c[1] - b[1]))[:25]
    path = next(filter(None, (route(s, goals) for s in sorted(joins(p), key=lambda c: math.hypot(c[0] - a[0], c[1] - a[1]))[:8])), None)
    assert path, f"no road from the {p} island to the {q} island"
    lay(path)
# cross roads over the middle of the bigger islands (dirt tracks between the farm fields)
for name, along, offsets in (("north", 0, (-0.45, 0.0, 0.45)), ("west", 1, (-0.3, 0.3)), ("south", 0, (-0.35, 0.35)), ("east", 1, (0.0,))):
    _, cx, cz, rx, rz = ISLES[name]
    for f in offsets:
        if along == 0:
            a, b = (cx + f * rx, cz - rz), (cx + f * rx, cz + rz)
        else:
            a, b = (cx - rx, cz + f * rz), (cx + rx, cz + f * rz)
        s = min(joins(name), key=lambda c: math.hypot(c[0] - a[0], c[1] - a[1]))
        goals = [c for c in sorted(joins(name), key=lambda c: math.hypot(c[0] - b[0], c[1] - b[1]))[:25] if abs(c[0] - s[0]) + abs(c[1] - s[1]) > 8]
        path = route(s, goals)
        if path:
            lay(path, dirt=name == "north")

# straight lines where the routes above jog, double back or run side by side: (drop, lay), each a
# list of lines (x0, z0, x1, z1) or, laid as a dirt track, (x0, z0, x1, z1, True)
def cells_of(line):
    x0, z0, x1, z1 = line[:4]
    return [(x, z) for x in range(x0, x1 + 1) for z in range(z0, z1 + 1)]


STRAIGHTEN = {
    "north": ([(18, -27, 26, -26), (26, -24, 26, -23), (27, -23, 47, -23), (34, -16, 36, -15)],
              [(18, -25, 48, -25), (48, -24, 48, -24), (33, -24, 33, -15, True)]),
    "west": ([(-29, 8, -15, 45)],  # the whole ring: a street down each side, cross streets, a loop to the west
             [(-17, -2, -17, 45), (-23, 10, -23, 45), (-29, 26, -29, 35), (-22, 10, -18, 10), (-22, 23, -18, 23),
              (-28, 26, -24, 26), (-28, 35, -18, 35), (-22, 45, -18, 45), (-16, 30, -12, 30)]),
    "south": ([(28, 65, 29, 70), (28, 64, 29, 64), (31, 69, 31, 70), (23, 72, 28, 73), (7, 71, 17, 73),  # keeps the corner at the church
               (28, 80, 36, 82), (34, 81, 40, 82), (40, 78, 40, 80)],
              [(30, 64, 30, 70), (18, 71, 34, 71), (18, 72, 18, 73), (18, 77, 37, 77), (29, 83, 37, 83), (37, 81, 37, 82)]),
    "east": ([(84, 23, 85, 25), (65, 40, 66, 49), (71, 51, 76, 53), (82, 51, 86, 52)],
             [(85, 22, 86, 22), (86, 23, 86, 24), (64, 41, 64, 50), (65, 50, 86, 50)]),
}
for name, (drop, new) in STRAIGHTEN.items():
    for c in (c for line in drop for c in cells_of(line)):
        rd.pop(c, None)
    for line in new:
        assert all(buildable(c) for c in cells_of(line)), f"{name}: the road {line} leaves the land"
        lay(cells_of(line), len(line) > 4)

# the city's dead ends joined into loops: a park loop in the north, a road along the west and the
# north-east beach, one past the end of the marina and one in the south. After the city was built, so
# nothing else in it moves. Two stubs stay: (38, 30) and (39, 36), the way onto the quay.
for c in cells_of((30, 11, 37, 12)):  # a beach outside the road along the north-east
    ground(*c, IDX["sand"])
for c in cells_of((41, 25, 43, 25)):  # the boardwalk goes on along the basin
    ground(*c, IDX["planks"], 1)
city_drop = {(18, 8), (8, 18), (24, 46)}
city_new = {c for line in ((13, 9, 17, 9), (9, 13, 9, 17), (9, 19, 9, 23), (18, 42, 18, 42), (29, 12, 36, 12), (36, 13, 36, 13),
                           (40, 24, 42, 24), (25, 45, 29, 45)) for c in cells_of(line)}
city_roads -= city_drop
city_roads |= city_new
for c in city_drop:
    ground(*c, IDX["grass"])
relaid = {c for n in city_new | city_drop for a in range(-2, 3) for b in range(-2, 3) if is_road(*(c := (n[0] + a, n[1] + b)))}
for x, z in relaid:
    lay_road(x, z, conn_all(x, z), any(len(conn_all(*n)) >= 3 for n in nb4((x, z)) if road_cell(*n)))
# what stood there goes; the lamps of the relaid cells come back in their usual places
gone = lambda i, c: c in city_new | city_drop or c in relaid and "street_light" in objects[i]
keep = [i for i, (tx, ty, tz, _) in enumerate(taken) if not gone(i, (math.floor(tx), math.floor(tz)))]
objects[:], taken[:] = [objects[i] for i in keep], [taken[i] for i in keep]
cars[:] = [c for c in cars if tuple(math.floor(float(v)) for v in re.search(r"pos: \(([-\d.]+), [-\d.]+, ([-\d.]+)\)", c).groups()) not in city_drop]


def lamp(x, z):  # every third cell of a straight road, sides alternating
    conn, side = set(conn_all(x, z)), (x + z) // 3 % 2
    if (x + z) % 3 or is_crossing(x, z):
        return
    if conn == {"n", "s"}:
        obj(x + (POST if side else 1 - POST), z + 0.5, "street_light", 0.5, angle=PI / 2 if side else -PI / 2, lift=0.6, radius=0.04, trunk=0.015)
    elif conn == {"e", "w"}:
        obj(x + 0.5, z + (POST if side else 1 - POST), "street_light", 0.5, angle=PI if side else 0.0, lift=0.6, radius=0.04, trunk=0.015)


for c in sorted(relaid):
    lamp(*c)

# the bridges' landings on the city's beach: clear away what stood there (trees, pickups)
clear = {(x + a, z + b) for cells in bridges for x, z in cells for a in (-1, 0, 1) for b in (-1, 0, 1) if not mainland(x, z)}
keep = [i for i, (tx, ty, tz, _) in enumerate(taken) if (math.floor(tx), math.floor(tz)) not in clear]
objects[:], taken[:] = [objects[i] for i in keep], [taken[i] for i in keep]

# ground: roads, beach, lots (the pieces of land between roads and beach), the sea a few cells out
SHORE = 3  # the sea is drawn this far out from any land; beyond it the clear colour plays open sea
CHANNEL = 45  # and this far from the city's centre: the channels between the islands
near_land = set()
disc = [(a, b) for a in range(-SHORE, SHORE + 1) for b in range(-SHORE, SHORE + 1) if a * a + b * b <= SHORE * SHORE]
for x, z in {c for c in LAND if dist[c] == 1} | {(x, z) for (x, y, z) in blocks if y == 0}:
    near_land.update((x + a, z + b) for a, b in disc)
for x, z in BOX:
    if (x, z) in rd:
        continue  # below, once every road is known
    if mainland(x, z):
        ground(x, z, IDX["sand" if mcoast(x, z) else "grass"])
    elif (x, 0, z) not in blocks and ((x, z) in near_land or math.hypot(x - C, z - C) < CHANNEL):
        ground(x, z, IDX["water"])
for (x, z), dirt in sorted(rd.items()):
    if dirt:
        ground(x, z, IDX["dirt"], surface="Road")
        continue
    near_junction = any(len(conn_all(*n)) >= 3 for n in nb4((x, z)) if road_cell(*n))
    lay_road(x, z, conn_all(x, z), near_junction and (x, z) not in on_bridge)
for cells in bridges:  # the city's road ends where a bridge lands: join them
    x, z = cells[0]
    d = next((x + a, z + b) for a, b in SIDES.values() if is_road(x + a, z + b))
    lay_road(*d, conn_all(*d))

lots = []  # (island, area, cells) of each piece of land between roads and beach
free = {c for c in LAND if buildable(c) and c not in rd}
while free:
    lot = flood(min(free), lambda c: c in free)
    free -= lot
    lots.append((zone[min(lot)], AREA(min(lot)), lot))
lots.sort(key=lambda l: min(l[2]))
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


def edge_obj(x, z, side, sprite, w, l, y=1.0, lift=0.0, out=None):
    """A strip one cell long (fence, railing) along side `side` of cell (x, z), just inside it, and
    posts that block cars and people along it (`out`: how far past the cell's edge they stand)."""
    dx, dz = SIDES[side]
    inset = 0.5 - l / 2
    obj(x + 0.5 + dx * inset, z + 0.5 + dz * inset, sprite, w, l, angle=0.0 if dz else PI / 2, lift=lift, y=y)
    barrier(x, z, side, sprite, y, -l / 2 if out is None else out)


POST_R = 0.2  # radius of a barrier post: posts a third of a cell apart leave no gap a car or a person gets through


def barrier(x, z, side, sprite, y, out):
    """Invisible posts (size 0: nothing drawn; an object's circle is all that collides, see
    map.rs) along side `side` of cell (x, z), `out` cells past its edge."""
    dx, dz = SIDES[side]
    for u in (-1 / 3, 0.0, 1 / 3):
        px, pz = x + 0.5 + dx * (0.5 + out) + abs(dz) * u, z + 0.5 + dz * (0.5 + out) + abs(dx) * u
        obj(px, pz, sprite, 0.0, angle=0.0, radius=POST_R, y=y)


def mplant(x, z, kind="tree"):
    plant_size = mrng.uniform(0.4, 0.6)
    obj(x, z, f"{kind}_top", plant_size, angle=mrng.uniform(0, 2 * PI), lift=mrng.uniform(0.28, 0.4), radius=0.07, trunk=0.03)


def near_road(c, diag=True):
    n = [(a, b) for a in (-1, 0, 1) for b in (-1, 0, 1)] if diag else list(SIDES.values())
    return any(road_cell(c[0] + a, c[1] + b) for a, b in n)


def suburb(lot):
    """Houses with gardens on plots of 3x3 behind a sidewalk ring, a picket fence in front; where
    only 2x2 is left, a cottage with its door on the sidewalk. Behind them vegetable plots, sheds
    and trees."""
    walk = {c for c in lot if near_road(c)}
    inner = lot - walk
    for c in walk:
        ground(*c, IDX["sidewalk"])
    if not inner:
        return
    used, gap = set(), set()
    for size in (3, 2):
        for px, pz in sorted(inner):
            plot = {(px + a, pz + b) for a in range(size) for b in range(size)}
            if plot & gap:
                continue
            edge = {"n": lambda x, z: z == pz, "s": lambda x, z: z == pz + size - 1, "w": lambda x, z: x == px, "e": lambda x, z: x == px + size - 1}
            front = next((s for s in "nswe" if all((x + SIDES[s][0], z + SIDES[s][1]) in walk for x, z in plot if edge[s](x, z))), None)
            if not plot <= inner or front is None:
                continue
            used |= plot
            gap |= {(x + a, z + b) for x, z in plot for a in (-1, 0, 1) for b in (-1, 0, 1)}
            dx, dz = SIDES[front]
            # the house: the two rows (or columns) away from the street, two cells of the three wide
            o = mrng.choice((0, 1)) if size == 3 else 0
            if size == 2:
                cells = sorted(plot)
                door_row = [c for c in cells if edge[front](*c)]
            elif front in "ns":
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
            levels = 1 if size == 2 or mrng.random() < 0.65 else 2
            door = mrng.choice(door_row)
            for c in cells:
                box(*c, levels, roof, wall, faces={(1, front): wall + "_door"} if c == door else None)
            part(CUR, "houses")
            if size == 2:
                continue
            # the gate: the front yard cell in front of the door; a picket fence either side of it
            gate = (door[0] + dx, door[1] + dz)
            for x, z in plot:
                if (x + dx, z + dz) in walk and (x, z) != gate:
                    edge_obj(x, z, front, "fence", 1.0, 0.125)
                    part(CUR, "fences")
            garden = [c for c in plot if c not in cells and c != gate]
            for _ in range(mrng.randint(1, 2)):
                gx, gz = mrng.choice(garden)
                mplant(gx + mrng.uniform(0.3, 0.7), gz + mrng.uniform(0.3, 0.7))
    for c in sorted(inner - used):  # what's left: vegetable plots and sheds behind the houses, a little green with trees
        beside = any(n in used for n in nb4(c))
        if beside and mrng.random() < 0.3:
            ground(*c, IDX["field_crops"], mrng.choice((0, 1)))
            part(CUR, "vegetable plots")
        elif not beside and not any((n[0], 1, n[1]) in blocks for n in nb8(c)) and mrng.random() < 0.12:
            box(*c, 1, "planks", "wall_barn", faces={(1, mrng.choice("nesw")): "wall_barn_door"})
            part(CUR, "sheds")
        elif mrng.random() < 0.3:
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
                part(CUR, "barns")
                part(CUR, "farmhouses")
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
                    part(CUR, "fences")
            if mrng.random() < 0.12:
                mplant(c[0] + 0.5, c[1] + 0.5)
        elif not any((c[0] + a, c[1] + b) in yard for a in (-1, 0, 1) for b in (-1, 0, 1)):
            ground(*c, IDX[crop], rot)
            part(CUR, "field cells")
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
    # the platforms' 9x8 footprint, with a cell of yard all round, nearest the lot's corner
    spot = kind == "platforms" and next((c for c in sorted(lot, key=lambda c: (c[0] - x0 + c[1] - z0, c))
                                         if inside([(c[0] + i, c[1] + j) for i in range(9) for j in range(8)])), None)
    if spot:
        bx, bz = spot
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
        part(CUR, "platforms", 3)
        part(CUR, "ramps", 3)
        part(CUR, "walkways")
        # containers in the rest of the yard, two cells clear of the platforms
        industry(lot - {(bx + i, bz + j) for i in range(-1, 10) for j in range(-1, 9)}, "containers")
        return True
    if kind == "warehouse":
        # the biggest rectangle (up to 6 deep) with a cell of yard all round it: the lot's bounding
        # box alone could reach over a road that bends into it (a road ending blind at the wall)
        cells = []
        for z in range(z0, z1 + 1):
            for depth in range(6, 2, -1):
                run = []
                for x in range(x0, x1 + 2):
                    if x <= x1 and inside([(x, z + j) for j in range(depth)]):
                        run.append(x)
                        continue
                    if len(run) * depth > len(cells):
                        cells = [(a, z + j) for a in run for j in range(depth)]
                    run = []
        if len(cells) < 12:
            return False
        front, zf = "n", min(z for _, z in cells)
        for c in cells:
            shutter = c[1] == zf and (c[0] - x0) % 3 == 0
            box(*c, 2, "roof_metal", "wall_metal", faces={(1, front): "wall_garage_door"} if shutter else None)
        part(CUR, "warehouses")
        return True
    if kind == "containers":
        stacks = []  # (x, z, colour, levels): a pair of cells from (x, z) east
        for z in range(z0 + 1, z1, 2):
            for x in range(x0 + 1, x1 - 1, 3):
                if inside([(x, z), (x + 1, z)]):
                    stacks.append((x, z, mrng.choice(("red", "blue", "green")), mrng.choice((1, 1, 2, 3))))
        if len(stacks) < 3:
            return False  # nothing built: the lot is free for something else
        for x, z, colour, high in stacks:
            for c in ((x, z), (x + 1, z)):
                box(*c, high, f"wall_container_{colour}", f"wall_container_{colour}")
        part(CUR, "containers", len(stacks))
        x, z, _, _ = stacks[len(stacks) // 2]  # the crane over the middle stack, never over a road
        obj(x + 1.0, z + 0.5, "crane", 2.0, 6.0, angle=0.0 if d >= w else PI / 2, lift=3.3)
        part(CUR, "cranes")
        return True
    return False


def town_building(lot, at, wall, sign=None, garage=False):
    """A 3x3 building at `at` (its north-west cell) like the city's (a room behind a doorway, two floors) whose doorway looks
    across one sidewalk cell at a paved road: a shop (`sign`: its floor sign, src/shops.rs) or a
    garage (src/garage.rs). Returns its cells and the sidewalk in front, or None if it doesn't fit."""
    for x0, z0 in (at,):
        fp = {(x0 + a, z0 + b) for a in range(3) for b in range(3)}
        if not fp <= lot or any(near_road(c) for c in fp):
            continue
        for side, (dx, dz) in SIDES.items():
            door = {"n": (x0 + 1, z0), "s": (x0 + 1, z0 + 2), "e": (x0 + 2, z0 + 1), "w": (x0, z0 + 1)}[side]
            front, street = (door[0] + dx, door[1] + dz), (door[0] + 2 * dx, door[1] + 2 * dz)
            if front not in lot or rd.get(street) is not False or len(conn_all(*street)) != 2:
                continue
            room = (x0 + 1, z0 + 1)
            for x, z in fp:
                ground(x, z, IDX["sidewalk"])
                for lvl in (1, 2):
                    if lvl == 1 and (x, z) in (room, door):
                        continue
                    face = wall if lvl == 1 else "wall_plaster"
                    box(x, z, 1, "roof_tar", face, lvl)
            if garage:
                for c in (door, room):
                    ground(*c, IDX["garage_floor"], surface="Garage")
                for sx, sz in ((door[0] + dz, door[1] + dx), (door[0] - dz, door[1] - dx)):
                    faces, collides = blocks[(sx, 1, sz)]
                    faces = list(faces)
                    faces["nesw".index(side) + 1] = tile(IDX["wall_garage_door"])
                    blocks[(sx, 1, sz)] = (faces, collides)
                part(CUR, "garages")
            else:
                obj(room[0] + 0.5, room[1] + 0.5, sign, 0.4, angle=0.0, lift=0.02)
                part(CUR, "shops")
            door_front.add(front)
            outer_shops.append((sign or "garage", door, front))
            return fp | {front}
    return None


# the outer islands' own shops and garage, at fixed spots; then the lots get built up
outer_shops = []  # (sign or "garage", doorway, sidewalk in front)
TOWN = {"south": (((1, 82), "wall_clothes", "shop_clothes", False), ((10, 76), "wall_brick", None, True)),
        "west": (((-19, 47), "wall_gunshop", "shop_guns", False),)}
# the churches (built at the end): (north-west cell, side of the door); no lot builds there
CHURCHES = ((32, 38, "n"), (12, -16, "s"), (36, 68, "s"), (-21, 40, "s"), (83, 52, "n"))  # a city park, the north, south, west and east islands
churchyards = {(x, z) for x0, z0, _ in CHURCHES for x in range(x0 - 1, x0 + 4) for z in range(z0 - 1, z0 + 5) if not near_road((x, z))}
lots = [(z, a, set(l) - churchyards) for z, a, l in lots]
for name, buildings in TOWN.items():
    CUR = name
    for at, wall, sign, garage in buildings:
        big = next(l for _, _, l in lots if at in l)
        used = town_building(big, at, wall, sign, garage)
        assert used, f"no room for {sign or 'a garage'} on the {name} island"
        big -= {(x + a, z + b) for x, z in used for a in (-1, 0, 1) for b in (-1, 0, 1)} - {c for c in big if near_road(c)}
# the biggest yards get the platforms, a warehouse and containers; the rest one of the last two
kinds = {id(l): k for l, k in zip(sorted((l for _, a, l in lots if a == "industry"), key=len, reverse=True), ("platforms", "warehouse", "containers"))}
farmsteads = 0
for CUR, where, lot in lots:
    if where == "suburbs":
        suburb(lot)
    elif where == "farms":
        farm(lot, farmsteads < 3 or mrng.random() < 0.6)
        farmsteads = parts.get(CUR, {}).get("barns", 0)
    elif where == "industry":
        want = kinds.get(id(lot)) or mrng.choice(("warehouse", "containers", "containers"))
        for k in (want, "containers", "warehouse"):
            if industry(lot, k):
                break
    else:  # the islets: a few trees
        for c in sorted(lot):
            if mrng.random() < 0.25:
                mplant(c[0] + mrng.uniform(0.25, 0.75), c[1] + mrng.uniform(0.25, 0.75), "pine")

# the bridges: railings along both sides where they cross beach and water, posts just outside
for cells in bridges:
    for x, z in cells:
        if not buildable((x, z)):
            for s in ("ew" if cells[0][0] == cells[1][0] else "ns"):
                edge_obj(x, z, s, "railing", 1.0, 0.09, out=0.17)
    part("bridges", "bridges")

# street lights on the islands' paved roads, like the city's; traffic and parked cars, far fewer
# than in the city (quiet streets; every AI car costs frame time); parking bays along the suburb and industry curbs
for (x, z), dirt in sorted(rd.items()):
    if not dirt:
        lamp(x, z)
for (x, z) in sorted(rd):
    conn = set(conn_all(x, z))
    if conn not in ({"n", "s"}, {"e", "w"}) or mrng.random() > 0.012:
        continue
    heading = mrng.choice((0, 1))
    lane = 0.19 if heading == 0 else -0.19
    if conn == {"n", "s"}:
        px, pz, angle = x + 0.5 + lane, z + 0.5, (0.0 if heading == 0 else 3.14159)
    else:
        px, pz, angle = x + 0.5, z + 0.5 + lane, (1.5708 if heading == 0 else -1.5708)
    cars.append(f'        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {angle}, sprite: "{mrng.choice(CAR_SPRITES)}", parked: false),')
    part(zone.get((x, z), "bridges"), "cars")
OPEN |= {tile(IDX[n]) for n in ("concrete", "dirt")}
WALKABLE |= {tile(IDX[n]) for n in ("concrete", "dirt")}
for name, where, lot in lots:
    if where not in ("suburbs", "industry"):
        continue
    for x, z in sorted(lot):
        if top(x, z) not in (tile(IDX["sidewalk"]), tile(IDX["concrete"])) or (x, 1, z) in blocks or (x, z) in door_front:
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
        part(name, "parking bays")
        if mrng.random() < 0.2:  # quieter than the city
            angle = bay_angle + mrng.choice((0.0, 3.14159))
            cars.append(f'        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {angle:.5f}, sprite: "{mrng.choice(CAR_SPRITES)}", parked: true),')

# street furniture (decorations.json presets): bins and mailboxes on suburb sidewalks, dumpsters
# in the industrial yards; a phone on some suburb lots and at least one on every island; pickups
# (pills too) on every island. Only on open ground (no block on level 1 in the 8 cells around),
# so nothing ends up in a gap between two buildings.
open_cell = lambda x, z: all((x + a, 1, z + b) not in blocks for a in (-1, 0, 1) for b in (-1, 0, 1))


def phone(name, spots):
    for _ in range(30):
        x, z = mrng.choice(spots)
        if (x, z) not in door_front and all(math.hypot(tx - x - 0.5, tz - z - 0.5) > 0.5 for tx, _, tz, _ in taken):
            obj(x + 0.5, z + 0.5, "phone_pole", 0.25, angle=mrng.randrange(4) * PI / 2, lift=0.35, radius=0.04, trunk=0.015)
            part(name, "phones")
            return


for name, where, lot in lots:
    spots = [c for c in sorted(lot) if open_cell(*c) and top(*c) in WALKABLE]
    if where not in ("suburbs", "industry") or not spots:
        continue
    for _ in range(max(1, len(lot) // 40)):
        x, z = mrng.choice(spots)
        kind = mrng.choice(("trash_can", "mailbox", "trash_can_full")) if where == "suburbs" else mrng.choice(("dumpster", "trash_can_full"))
        decorate(x + mrng.uniform(0.25, 0.75), z + mrng.uniform(0.25, 0.75), kind, mrng.randrange(4) * PI / 2)
    if where == "suburbs" and mrng.random() < 0.3:
        phone(name, spots)
for name in ISLES:  # by a road, where people pass
    if not parts.get(name, {}).get("phones"):
        phone(name, [c for _, _, lot in lots for c in sorted(lot) if zone[c] == name and open_cell(*c) and top(*c) in WALKABLE and near_road(c, diag=False)])
MPLAN = {"farms": ("health_pack", "gun_shotgun", "ammo", "cash", "pill"),
         "suburbs": ("health_pack", "armor_vest", "gun_pistol", "cash", "pill"),
         "industry": ("health_pack", "gun_smg", "ammo", "gun_shotgun", "pill")}
for name, (where, *_) in ISLES.items():
    spots = [c for z_, _, lot in lots if z_ == name for c in sorted(lot) if open_cell(*c)]
    for sprite in MPLAN[where]:
        for _ in range(60):
            x, z = mrng.choice(spots)
            x, z = x + mrng.uniform(0.2, 0.8), z + mrng.uniform(0.2, 0.8)
            if pickup_ok(x, z):
                obj(x, z, sprite, PICKUP, angle=mrng.uniform(0, 2 * PI))
                placed.append((x, z))
                part(name, "pickups")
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

# the police station (src/police.rs, src/shops.rs): a city building facing a road that isn't a
# garage or a shop. Its ground floor gets the blue-and-white police front, the room the front desk
# sign (BUSTED lets you go outside its door; the desk sells a lost star), and the two parking bays
# in front of it police cars (the bays' cars recoloured, or new ones in empty bays). Own random
# sequence, objects and cars appended or changed in place: nothing else moves.
strng = random.Random(83)
station = strng.choice([b for b in sorted(built) if b not in garages and b not in shops.values() and faces_road(b)])
bx, bz = station
for x in range(bx * STEP + 2, bx * STEP + 5):
    for z in range(bz * STEP + 2, bz * STEP + 5):
        if (x, 1, z) in blocks:
            faces, collides = blocks[(x, 1, z)]
            blocks[(x, 1, z)] = ([faces[0]] + [tile(IDX["wall_police"])] * 4, collides)
obj(bx * STEP + 3.5, bz * STEP + 3.5, "shop_police", 0.4, angle=0.0, lift=0.02)
side = doors[station]
station_bays = [(px, pz, a) for px, pz, a in bay_spots
                if (math.floor(px), math.floor(pz)) in {(bx * STEP + RING[side](k)[0], bz * STEP + RING[side](k)[1]) for k in (2, 4)}]
for px, pz, a in station_bays:
    at = f"pos: ({px:.3f}, 1.0, {pz:.3f})"
    i = next((i for i, c in enumerate(cars) if at in c), None)
    car = f'        ({at}, angle: {a + strng.choice((0.0, 3.14159)):.5f}, sprite: "police_car", parked: true),'
    if i is None:
        cars.append(car)
    else:
        cars[i] = re.sub(r'sprite: "\w+"', 'sprite: "police_car"', cars[i])
print("police station at", doorway_cell(*station), "with", len(station_bays), "bays")

# the Pink Flamingo, Lola's nightclub (assets/missions/lola_2_singer.luau drops Candy at its door):
# the city building nearest the marina and the beach. The sunset mural on the ground floor, neon
# glass above, a boarded dance floor in the room and pink umbrellas on the roof. No random numbers.
CLUB = (6, 3)
assert CLUB in built and CLUB not in garages and CLUB not in shops.values() and CLUB != station and faces_road(CLUB)
cx, cz = CLUB[0] * STEP + 2, CLUB[1] * STEP + 2
for (x, lvl, z), (faces, collides) in list(blocks.items()):
    if lvl and cx <= x < cx + 3 and cz <= z < cz + 3:
        blocks[(x, lvl, z)] = ([faces[0]] + [tile(IDX["wall_mural" if lvl == 1 else "wall_glass"])] * 4, collides)
for c in (doorway_cell(*CLUB), (cx + 1, cz + 1)):
    ground(*c, IDX["planks"])
for u, v in ((0.5, 0.5), (1.5, 0.5), (2.5, 0.5), (0.5, 1.5), (2.5, 1.5), (0.5, 2.5), (1.5, 2.5), (2.5, 2.5)):
    y = heights[CLUB] + 1.0
    if all(abs(ty - y) > 0.5 or math.hypot(tx - cx - u, tz - cz - v) > 0.25 + tf for tx, ty, tz, tf in taken):
        obj(cx + u, cz + v, "umbrella_pink", 0.42, angle=0.0, lift=0.3, radius=0.02, trunk=0.01, y=y)
print("the Pink Flamingo's door at", doorway_cell(*CLUB))

# the bank, for heists: a tall stone building downtown with its door on the main street, two parking
# bays in front and a metal vault floor in the room. No random numbers.
BANK = (4, 5)
assert BANK in built and BANK not in garages and BANK not in shops.values() and BANK not in (station, CLUB) and faces_road(BANK)
cx, cz = BANK[0] * STEP + 2, BANK[1] * STEP + 2
for (x, lvl, z), (faces, collides) in list(blocks.items()):
    if lvl and cx <= x < cx + 3 and cz <= z < cz + 3:
        blocks[(x, lvl, z)] = ([faces[0]] + [tile(IDX["wall_stone"])] * 4, collides)
ground(*doorway_cell(*BANK), IDX["concrete"])
ground(cx + 1, cz + 1, IDX["metal_plate"])
print("the bank's door at", doorway_cell(*BANK))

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


def border_roofs():
    n = 0
    for (x, lvl, z), (faces, collides) in list(blocks.items()):
        if lvl == 0 or faces[0] not in roof_tops or (x, lvl + 1, z) in blocks:
            continue
        open_sides = {d for d, (dx, dz) in SIDES.items() if (x + dx, lvl, z + dz) not in blocks}
        if open_sides:
            blocks[(x, lvl, z)] = ([border_tile(roof_tops[faces[0]], open_sides)] + list(faces[1:]), collides)
            n += 1
    print(f"{n} roof cells with a border")


border_roofs()
# every wall and roof look is in use, and no roof cell open to the sky on a side is left plain
used = {f for faces, _ in blocks.values() for f in faces}
looks = CITY_WALLS + SHOPS + ("wall_house", "wall_house_blue", "wall_house_yellow", "wall_house_yellow_door") + tuple(ROOFS)
assert all(tile(IDX[n]) in used for n in looks), f"looks never used: {[n for n in looks if tile(IDX[n]) not in used]}"
assert not [k for k, (faces, _) in blocks.items() if k[1] and faces[0] in roof_tops and (k[0], k[1] + 1, k[2]) not in blocks
            and any((k[0] + dx, k[1], k[2] + dz) not in blocks for dx, dz in SIDES.values())], "a roof edge without a border"

# checks: every road can be reached from the middle of the city, every island has its parts
seen, todo = {(24, 24)}, [(24, 24)]
while todo:
    x, z = todo.pop()
    for a, b in SIDES.values():
        if road_cell(x + a, z + b) and (x + a, z + b) not in seen:
            seen.add((x + a, z + b))
            todo.append((x + a, z + b))
assert set(rd) <= seen, f"roads cut off from the city: {sorted(set(rd) - seen)[:10]}"
# no road runs under a building, and every dead end has room to turn round: the cell past its end
# and the two beside that one are ground (not water), with no block on them and no post or other
# solid object (fences, railings, hay bales) standing in them
solid = set()
for o in objects:
    if float(re.search(r"radius: ([\d.]+)", o).group(1)) >= 0.15:
        ox, oz = (float(v) for v in re.search(r"pos: \(([-\d.]+), [-\d.]+, ([-\d.]+)\)", o).groups())
        solid.add((math.floor(ox), math.floor(oz)))
roads = set(rd) | {(x, z) for x in range(N) for z in range(N) if is_road(x, z)}
assert not [c for c in roads if (c[0], 1, c[1]) in blocks], "a road under a building"
dead_ends = [c for c in roads if len(conn_all(*c)) == 1]
for x, z in dead_ends:
    (a, b), = [SIDES[d] for d in conn_all(x, z)]
    apron = [(x - a + b * k, z - b + a * k) for k in (-1, 0, 1)]
    bad = [c for c in apron if top(*c) in (None, tile(IDX["water"])) or (c[0], 1, c[1]) in blocks or c in solid]
    assert not bad, f"the dead end at {(x, z)} has no room to turn round: {bad}"
print(f"{len(dead_ends)} dead ends, each with room to turn round")
NEED = {"suburbs": ("houses", "fences", "parking bays", "pickups", "phones"), "farms": ("barns", "field cells", "fences", "pickups", "phones"),
        "industry": ("platforms", "ramps", "walkways", "warehouses", "containers", "cranes", "pickups", "phones")}
for name, (where, *_) in ISLES.items():
    need = NEED[where] + ("garages", "shops") * (name == "south") + ("shops",) * (name == "west")
    missing = [n for n in need if not parts.get(name, {}).get(n)]
    assert not missing, f"the {name} island: no {missing}"
assert parts["bridges"]["bridges"] == 4
# every shop: its sign in the room, an open doorway onto the sidewalk, and on foot from there to
# the middle of the city (cells with no building on level 1, not water)
for sprite, (bx, bz) in shops.items():
    assert sum(f'sprite: "{sprite}"' in o for o in objects) == 1 + sum(s == sprite for s, _, _ in outer_shops), f"{sprite}: not exactly one sign"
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
# the police station: its desk sign, an open doorway onto the sidewalk, on foot from there to
# the middle of the city, and two bays in front with police cars in them
assert sum('sprite: "shop_police"' in o for o in objects) == 1, "not exactly one police desk"
room, door = (bx * STEP + 3, bz * STEP + 3), doorway_cell(*station)
front = (bx * STEP + RING[side](3)[0], bz * STEP + RING[side](3)[1])
assert (room[0], 1, room[1]) not in blocks and (door[0], 1, door[1]) not in blocks, "the police station is walled up"
assert top(*front) == tile(IDX["sidewalk"]) and (front[0], 1, front[1]) not in blocks, "no sidewalk in front of the police station"
reach, todo = {front}, [front]
while todo and (24, 24) not in reach:
    x, z = todo.pop()
    for a, b in SIDES.values():
        c = (x + a, z + b)
        if c not in reach and top(*c) not in (None, tile(IDX["water"])) and (c[0], 1, c[1]) not in blocks:
            reach.add(c)
            todo.append(c)
assert (24, 24) in reach, "can't walk from the police station to the middle of the city"
assert len(station_bays) == 2 and sum('"police_car", parked: true' in c for c in cars) == 2, "the police station's bays"
print("islands:", "; ".join(f"{w}: " + ", ".join(f"{n} {c}" for n, c in sorted(p.items())) for w, p in sorted(parts.items())))
focus = [sum(k[i] + 0.5 for k in blocks) / len(blocks) for i in (0, 2)]
assert all(0 <= f < N for f in focus), f"the editor's focus (the middle of all blocks) {focus} is off the city's island"
print(f"editor focus at ({focus[0]:.1f}, {focus[1]:.1f})")

# the beaches: umbrellas with a towel or two beside them, now and then a surfboard. Own random
# sequence and placed last, so nothing else moves. Only where the cells around are sand too.
brng = random.Random(1984)
beach = 0
for x, z in sorted((x, z) for x, y, z in blocks if y == 0 and top(x, z) == tile(IDX["sand"]) and (x, 1, z) not in blocks):
    px, pz = x + brng.uniform(0.3, 0.7), z + brng.uniform(0.3, 0.7)
    if brng.random() > 0.15 or any(math.hypot(tx - px, tz - pz) < 0.45 + tf for tx, _, tz, tf in taken):
        continue
    if not all(top(math.floor(px + a), math.floor(pz + b)) == tile(IDX["sand"]) for a in (-0.33, 0.33) for b in (-0.33, 0.33)):
        continue
    turn = brng.uniform(-0.4, 0.4)
    obj(px, pz, brng.choice(("umbrella_pink", "umbrella_cyan")), 0.42, angle=turn, lift=0.3, radius=0.02, trunk=0.01)
    for side in brng.choice(((-1,), (1,), (-1, 1))):
        obj(px + side * 0.24, pz + 0.12, brng.choice(("beach_towel", "beach_towel_blue")), 0.16, 0.32, angle=turn, lift=0.02)
    if brng.random() < 0.3:
        obj(px, pz - 0.3, "surfboard", 0.09, 0.36, angle=PI / 2 + turn, lift=0.01)
    beach += 1
print(f"{beach} beach umbrellas")
assert beach >= 20, "hardly any umbrellas on the beaches"

# churches: white, with a pink gable roof and a neon cross on the bell tower over the door. 3 cells
# wide and 4 deep; behind the doorway a room (as in the shops) with the "church" mat
# (assets/defs/churches.json): the spot for saving the game, Map::way_out leads outside. At the spots
# in CHURCHES, placed last: only the trees, benches and fences there go.
for x0, z0, side in CHURCHES:
    dz = SIDES[side][1]
    rows = range(z0, z0 + 4) if side == "n" else range(z0 + 3, z0 - 1, -1)  # from the door to the back
    mid, door, room, front = x0 + 1, rows[0], rows[1], rows[0] + dz
    street = (mid, front + dz)
    site = {(x, z) for x in range(x0, x0 + 3) for z in rows}
    assert not any((x + a, 1, z + b) in blocks for x, z in site for a in (-1, 0, 1) for b in (-1, 0, 1)), f"the church at {(x0, z0)} touches a building"
    assert not any(road_cell(*c) or (c[0], 0, c[1]) in surfaces for c in site | {(mid, front)}) and surfaces.get((street[0], 0, street[1])) == "Road", f"the church at {(x0, z0)} isn't beside a road"
    keep = []
    for i, (tx, ty, tz, tf) in enumerate(taken):
        gone = x0 - 0.3 < tx < x0 + 3.3 and min(rows) - 0.3 < tz < max(rows) + 1.3 or (math.floor(tx), math.floor(tz)) in {(x, front) for x in range(x0, x0 + 3)}
        is_lamp = "street_light" in objects[i]
        if gone and not is_lamp:
            assert re.search(r'sprite: "(\w+)"', objects[i])[1] not in PICKUPS | {"phone_pole", "phone_booth"}, f"in the way of the church: {objects[i]}"
        else:
            keep.append(i)
    objects[:], taken[:] = [objects[i] for i in keep], [taken[i] for i in keep]
    for x in range(x0 - 1, x0 + 4):  # a churchyard, and a path to the door
        for z in range(z0 - 1, z0 + 5):
            if top(x, z) in (tile(IDX["field_crops"]), tile(IDX["field_wheat"]), tile(IDX["field_crops"], 1), tile(IDX["field_wheat"], 1)):
                ground(x, z, IDX["grass"])
    ground(mid, front, IDX["sidewalk"])
    ground(mid, door, IDX["planks"])
    ground(mid, room, IDX["planks"])
    for x, z in sorted(site):
        if (x, z) not in ((mid, door), (mid, room)):
            box(x, z, 1, "wall_church_plain", "wall_church")
        if x == mid:
            box(x, z, 1, "roof_church_ridge", "wall_church_plain", 2)
        else:  # the roof slopes up to the middle, a gable at either end
            slope = [tile(IDX["roof_church"], flip=x > mid)] + ["None"] * 4
            for z_, face in ((z0, "n"), (z0 + 3, "s")):
                if z == z_:
                    slope["nesw".index(face) + 1] = tile(IDX["wall_church_plain"])
            blocks[(x, 2, z)] = (slope, "true")
            corners[(x, 2, z)] = (0, 8, 8, 0) if x < mid else (8, 0, 0, 8)
    box(mid, door, 2, "roof_church_cross", "wall_church_tower", 2, faces={(2, s): "wall_church" for s in "nesw"})
    obj(mid + 0.5, room + 0.5, "church", 0.4, angle=0.0, lift=0.02)
print("churches at", ", ".join(f"{(x + 1, z + (0 if s == 'n' else 3))}" for x, z, s in CHURCHES))

# the big weapons (assets/defs/weapons.json), hidden where it takes effort to get: up on roofs you can only
# jump to from the roof of a car, on top of the industry's platforms, or far from any road
for sprite, x, y, z in (
        ("gun_launcher", 67.5, 3, 40.5),  # top of the industry's platforms, up the ramps
        ("gun_launcher", 13.5, 3, -14.5),  # the northern church's roof: from a car
        ("gun_grenade", 82.25, 2, 48.75),  # a low flat roof in the east: from a car
        ("gun_grenade", 59.5, 2, 73.5),  # a cottage's roof in the south-east: from a car
        ("gun_grenade", -8.5, 1, 64.5),  # the ground farthest from any road
        ("gun_molotov", -15.5, 2, -4.5),  # a cottage's roof in the north-west: from a car
        ("gun_molotov", 22.5, 1, -35.5),  # the northern beach's tip
        ("gun_molotov", 46.5, 1, 27.5)):  # the end of the northernmost pier
    near = [o for o, (tx, ty, tz, tf) in zip(objects, taken) if abs(ty - y) < 0.5 and math.hypot(tx - x, tz - z) < PICKUP / 2 + tf + 0.1]
    assert not near and (math.floor(x), y - 1, math.floor(z)) in blocks, f"{sprite} at {(x, y, z)}: {near or 'nothing to stand on'}"
    obj(x, z, sprite, PICKUP, angle=0.6, y=y)

# the ferry's pier: from the road in the city's north-east corner out over the beach (src/ferry.rs,
# tools/newyork.py). What stood there goes, but the street lights.
FERRY_X, FERRY_Z = (37, 45), (14, 15)
keep = [i for i, (tx, ty, tz, tf) in enumerate(taken) if "street_light" in objects[i] or not (FERRY_X[0] - 0.2 < tx < FERRY_X[1] + 1.2 and FERRY_Z[0] - 0.2 < tz < FERRY_Z[1] + 1.2)]
objects[:], taken[:] = [objects[i] for i in keep], [taken[i] for i in keep]
for x in range(FERRY_X[0], FERRY_X[1] + 1):
    for z in FERRY_Z:
        ground(x, z, IDX["planks"], 1)
for x in (FERRY_X[0] + 5, FERRY_X[1] - 1):
    for z, turn in ((FERRY_Z[0] + 0.07, PI), (FERRY_Z[1] + 0.93, 0.0)):
        obj(x + 0.5, z, "street_light", 0.5, angle=turn, lift=0.6, radius=0.04, trunk=0.015)
for sprite, x, z in (("gun_pistol", 40.0, 16.5), ("ammo", 38.6, 16.6)):  # the pickups that lay there, beside it now
    obj(x, z, sprite, PICKUP, angle=0.6)
obj(FERRY_X[1] + 0.3, FERRY_Z[1], "ferry_dock", 0.6, angle=PI / 2, lift=0.02)


def write_map(name):
    lines = ["(", "    blocks: {"]
    for (x, y, z), (faces, collides) in sorted(blocks.items()):
        walk = f", surface: {surfaces[(x, y, z)]}" if (x, y, z) in surfaces else ""
        shape = f"corners: {corners[(x, y, z)]}, " if (x, y, z) in corners else ""
        lines.append(f"        ({x}, {y}, {z}): ({shape}faces: ({', '.join(faces)}), collides: {collides}{walk}),")
    lines += ["    },", "    cars: ["] + cars + ["    ],", "    objects: ["] + objects + ["    ],", "    parking: ["] + bays + ["    ],", ")", ""]
    # most of a map test is reading this file: leave out spaces and the objects' zeros (map.rs's defaults)
    text = "\n".join(re.sub(r", (lift|radius|trunk|angle): 0\.0+(?=[,)])", "", l) if "lift: " in l else l for l in lines)
    (ROOT / "assets" / name).write_text(re.sub(r"(?m)^ +", "", text).replace(", ", ",").replace(": ", ":"))


write_map("map.ron")
print(f"{len(blocks)} blocks, {len(cars)} cars, {len(objects)} objects, {len(bays)} parking bays, "
      f"{HI - LO}x{HI - LO} cells ({LO}..{HI - 1}), the city's island {N}x{N}")

def preview(file, x0, z0, w, h):  # top-down (ground, roofs, objects, cars), 16 px per cell
    cell = 16
    p = Image.new("RGBA", (w * cell, h * cell), (20, 170, 184, 255))  # the open sea, like the game's clear colour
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
        p.paste(im, ((x - x0) * cell, (z - z0) * cell))
    for line in objects + cars:
        x, z = (float(v) for v in re.search(r"pos: \(([-\d.]+), [-\d.]+, ([-\d.]+)\)", line).groups())
        angle = float(re.search(r"angle: ([-\d.]+)", line).group(1))
        name = re.search(r'sprite: "(\w+)"', line).group(1)
        if "size: (0.000, 0.000)" in line:
            continue  # a barrier post: nothing to draw
        im = Image.open(TEX / f"{name}.png")
        if m := re.search(r"size: \(([\d.]+), ([\d.]+)\)", line):
            sw, sl = float(m.group(1)), float(m.group(2))
        else:  # cars: 128 sprite px per cell
            sw, sl = im.width / 128, im.height / 128
        im = im.resize((max(1, round(sw * cell)), max(1, round(sl * cell)))).rotate(-math.degrees(angle), expand=True)
        p.alpha_composite(im, (round((x - x0) * cell - im.width / 2), round((z - z0) * cell - im.height / 2)))
    p.save(file)


if len(sys.argv) > 1:
    preview(sys.argv[1], LO - 2, LO - 2, HI - LO + 4, HI - LO + 4)

# New York last: it starts from an empty map again, with these helpers
import newyork  # noqa: E402

newyork.build(SimpleNamespace(**globals()))
if len(sys.argv) > 2:
    preview(sys.argv[2], 76, -83, 62, 56)

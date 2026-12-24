"""New York in the 80s, level 2 of the game: its atlas (assets/tiles_newyork.png) and map (assets/newyork.ron).

    python3 tools/newyork.py [preview.png]      (after tools/gen_textures.py; then tools/pixelate.py for the 8-bit atlas)

Coordinates of its own, the middle near (24, 24). Manhattan is a grid of avenues (x) and streets (z), from
north to south: Harlem, then brownstones, the park and the tenements under the elevated railway side by side,
midtown with the neon square, downtown with its alleys, and the docks on the Hudson (west). Brooklyn lies
across the East River, over two bridges. Helpers shared with the city: tools/mapkit.py. Own random sequence.

Every road is in ROADS, what gets built on a block between them depends on where it is (`district`), and
what must be at a certain spot (shops, stations, churches, garages, landmarks) is in SPECIAL. Named places
for the missions are printed at the end; the list in docs/new-york.md is that output.
"""
import sys
from mapkit import *  # noqa: F401,F403
import mapkit as g

# ---------------------------------------------------------------- the atlas
# Index = place in the list. The first 88 are the city's (ATLAS in tools/gen_map.py): the game looks some tiles
# up by number, whichever atlas it draws with, so what means something there is at the same number here:
#   0 1 2 3 4       grass, sidewalk, road, water, roof (small test maps are built of these)
#   5 .. 10         road tiles: straight, corner, T, crossing, end, zebra crossing (src/checks/map_data.rs)
#   0 3 15 17 19 23 24 25   soft ground, no tyre marks (soft_tiles in assets/defs/tracks.json)
#   20 21 22 26 27  boards, garage floor, garage door, concrete, steel plate
#   24 25           fields: New York has none, so empty
#   31 32 33        containers; 36 .. 39, 48, 49 houses; 44 the bank; 79 the club
#   68 .. 71        the fronts of the hospital, gun shop, clothes shop and police station
#   80 .. 85        the church
# Windows and neon glow by their colour, not their number (src/daynight.rs). Append only, or the map gets repainted.
ATLAS = ["grass_dead", "sidewalk_worn", "ny_road", "water_harbour", "roof_ny",  # 0
         "ny_road_ns", "ny_road_ne", "ny_road_nes", "ny_road_nesw", "ny_road_n", "ny_road_cross",  # 5
         "wall_tenement", "wall_tenement_dark", "ny_wall_escape", "ny_wall_buff",  # 11
         "ny_mud", "ny_wall_office", "ny_lawn", "ny_wall_deco", "ny_path", "ny_boards",  # 15
         "ny_garage_floor", "ny_garage_door", "lot_rubble", None, None, "ny_concrete", "ny_steel", "ny_helipad", "ny_roof_iron",  # 21
         "ny_wall_iron", "ny_container_red", "ny_container_blue", "ny_container_green", "ny_wall_warehouse",  # 30
         "ny_front_loading", "ny_brownstone", "ny_brownstone_door", "ny_brownstone_dark", "ny_brownstone_dark_door",  # 35
         "ny_wall_project", "ny_wall_glass", "wall_soot", "wall_burnt", "ny_bank",  # 40
         "wall_shutters", "wall_boarded", "wall_graffiti", "ny_rowhouse", "ny_rowhouse_door",  # 45
         "roof_ny_grey", "ny_roof_silver", "ny_roof_brown", "roof_ny_edge", "roof_ny_corner", "roof_ny_grey_edge", "roof_ny_grey_corner",  # 50
         "ny_roof_silver_edge", "ny_roof_silver_corner", "ny_roof_brown_edge", "ny_roof_brown_corner", "ny_deck", "ny_court", "quay_stone",  # 57
         "ny_wall_ghost", "ny_roof_iron_edge", "ny_roof_iron_edge_e", "ny_roof_iron_corner",  # 64
         "ny_hospital", "wall_pawn", "ny_clothes", "ny_police",  # 68
         "wall_deli", "wall_liquor", "wall_peep", "ny_front_bar", "ny_front_pizza", "ny_front_records", "ny_front_coffee", "ny_club",  # 72
         "wall_chapel", "wall_chapel_tower", "ny_chapel_cross", "ny_chapel_plain", "ny_chapel_roof", "ny_chapel_ridge",  # 80
         None, None,  # 86
         "ny_front_laundry", "ny_front_loans", "ny_front_hotel", "ny_front_cinema", "ny_front_lobby",  # 88
         "ny_wall_granite", "ny_wall_girder", "ny_wall_hull", "ny_ad_cola", "ny_ad_tv", "ny_ad_show", "ny_ad_smoke",  # 93
         "ny_plaza", "ny_plaza_wet", "ny_track_ns", "ny_platform",  # 100
         "ny_bridge_ns", "ny_road_ns_patched", "ny_road_ns_potholes",  # 104
         "ny_cobble_ns", "ny_cobble_ne", "ny_cobble_nes", "ny_cobble_nesw", "ny_cobble_n", "ny_cobble_cross",  # 107
         "wall_brownstone", "ny_sidewalk"]  # 113
ROLES = {"grass": 0, "sidewalk": 1, "road": 2, "water": 3, "roof": 4, "road_ns": 5, "road_ne": 6, "road_nes": 7, "road_nesw": 8, "road_n": 9,
         "crosswalk_ns": 10, "planks": 20, "garage_floor": 21, "wall_garage_door": 22, "concrete": 26, "metal_plate": 27,
         "wall_church": 80, "wall_church_tower": 81, "roof_church_cross": 82, "wall_church_plain": 83, "roof_church": 84, "roof_church_ridge": 85}
make_atlas(ATLAS, "tiles_newyork.png", {"roof_ny": False, "roof_ny_grey": False, "ny_roof_silver": False, "ny_roof_brown": False, "ny_roof_iron": True}, ROLES)
assert [IDX[n] for n in ("ny_bank", "ny_hospital", "ny_club", "wall_chapel", "ny_front_laundry", "ny_wall_granite", "ny_bridge_ns", "ny_cobble_ns")] == [44, 68, 79, 80, 88, 93, 104, 107]
DECOR.update(json.loads((ROOT / "assets/defs/newyork.json").read_text())["objects"])
WALKABLE.update(tile(IDX[n]) for n in ("sidewalk_worn", "quay_stone", "lot_rubble", "grass_dead", "ny_lawn", "ny_path", "ny_mud", "ny_concrete", "ny_plaza", "ny_plaza_wet", "ny_boards"))

rng = random.Random(1977)
T = lambda name, rot=0: tile(IDX[name], rot)

# ---------------------------------------------------------------- the roads: lines (x0, z0, x1, z1)
ROADS = [
    # avenues of the upper town; -22 stops at the projects' lawn, -3, 6 and 24 at the park and the church
    (-32, -42, -32, 58), (-22, -30, -22, 45), (-12, -42, -12, 45), (1, -42, 1, -18), (14, -42, 14, 45),
    (24, -42, 24, 77), (34, -42, 34, 45), (44, -42, 44, 58), (-3, 10, -3, 45), (6, 10, 6, 45),
    # Harlem
    (-32, -42, 44, -42), (-12, -36, 44, -36), (-32, -30, 44, -30), (-32, -24, 1, -24), (14, -24, 44, -24), (-32, -18, 44, -18),
    # the brownstones, the way through the park, the tenements
    (-32, -9, -12, -9), (-32, 0, -12, 0), (-12, -5, -2, -5), (-2, -5, -2, -1), (-2, -1, 7, -1), (7, -4, 7, -1), (7, -4, 14, -4),
    (14, -11, 44, -11), (14, -4, 24, -4), (34, -4, 44, -4), (14, 3, 44, 3),
    # midtown; 31st stops at the neon square
    (-32, 10, 44, 10), (-32, 17, 44, 17), (-32, 24, 44, 24), (-32, 31, 6, 31), (14, 31, 44, 31), (-32, 38, 44, 38), (-32, 45, 44, 45),
    # downtown: other lines than midtown's, so hardly a street runs on
    (-26, 45, -26, 58), (-17, 45, -17, 71), (-8, 45, -8, 77), (1, 45, 1, 77), (10, 45, 10, 77), (31, 45, 31, 71), (38, 45, 38, 64),
    (-32, 51, -8, 51), (1, 51, 44, 51), (-32, 58, 44, 58), (-17, 64, 38, 64), (-17, 71, 31, 71), (-8, 77, 24, 77),
    # the docks
    (-45, 24, -32, 24), (-45, 24, -45, 51), (-45, 38, -32, 38), (-45, 51, -32, 51),
    # Brooklyn
    (73, 17, 73, 76), (81, 17, 81, 76), (89, 17, 89, 76), (97, 17, 97, 76),
    (73, 17, 97, 17), (73, 26, 97, 26), (73, 35, 81, 35), (89, 35, 97, 35), (73, 44, 97, 44), (73, 51, 89, 51), (73, 58, 97, 58), (73, 67, 97, 67), (73, 76, 97, 76),
]
BRIDGES = [(45, 17, 72, 17), (45, 58, 72, 58)]  # the steel one and the long stone one
COBBLED = lambda x, z: x < -32 or x >= 69 and z >= 58 or -17 <= x <= 1 and z > 58
rd = {}  # road cells
span = lambda l: [(x, z) for x in range(l[0], l[2] + 1) for z in range(l[1], l[3] + 1)]
for line in ROADS + BRIDGES:
    for c in span(line):
        rd[c] = False
on_bridge = {c for line in BRIDGES for c in span(line)}
conn_all = lambda x, z: [d for d, (dx, dz) in SIDES.items() if (x + dx, z + dz) in rd]
nb4 = lambda c: [(c[0] + a, c[1] + b) for a, b in SIDES.values()]
nb8 = lambda c: [(c[0] + a, c[1] + b) for a in (-1, 0, 1) for b in (-1, 0, 1) if a or b]

# ---------------------------------------------------------------- the land
SHORE = 4  # the roads along the water are this far from it
disc = lambda r: [(a, b) for a in range(-r, r + 1) for b in range(-r, r + 1) if a * a + b * b <= r * r + 1]
LAND = {(x + a, z + b) for x, z in rd if (x, z) not in on_bridge for a, b in disc(SHORE)}
LAND |= {(x, z) for x in range(-50, -32) for z in range(17, 57)}  # the docks' quay
LAND |= {(x + a, z + b) for x, z in ((56, -36), (57, -33), (56, -30)) for a, b in disc(3)}  # the island in the river
box_ = [(x, z) for x in range(-60, 110) for z in range(-52, 95)]
sea, todo = {box_[0]}, [box_[0]]
while todo:
    for c in nb4(todo.pop()):
        if c not in sea and c not in LAND and -60 <= c[0] < 110 and -52 <= c[1] < 95:
            sea.add(c)
            todo.append(c)
LAND = {c for c in box_ if c not in sea}
PIERS = [(-55, 20, -51, 21), (-55, 45, -51, 46), (-55, 53, -51, 54), (8, 82, 9, 87)]  # the last is the ferry's
FERRY = PIERS[-1]
for z in (-38, -27, -14, -6, 5):  # rotten little ones on the Hudson, and on the other side of town
    PIERS.append((-39, z, -37, z))
for z in (-21, -8, 28, 41, 48):
    PIERS.append((49, z, 51, z))
for z in (22, 40, 63, 71):
    PIERS.append((66, z, 68, z))
piers = {c for p in PIERS for c in span(p)}
SHIP = (-54, 27, -52, 39)  # a freighter at the docks' quay, bow north

ringed = {n for c in rd if c not in on_bridge for n in nb8(c)}  # sidewalk along every road


def flood(start, inside):
    seen, todo = {start}, [start]
    while todo:
        for n in nb4(todo.pop()):
            if n not in seen and inside(n):
                seen.add(n)
                todo.append(n)
    return seen


lots, free = [], {c for c in LAND if c not in rd}
while free:
    lot = flood(min(free), lambda c: c in free)
    free -= lot
    lots.append(lot)
# the ones along the water aren't blocks but quay
shore = [l for l in lots if any(n not in LAND for c in l for n in nb4(c))]
lots = [l for l in lots if l not in shore]
quay = set().union(*shore)


def district(x, z):
    if x >= 65:
        return "Brooklyn"
    if x > 48:
        return "river"
    if x < -32:
        return "docks"
    if z > 45:
        return "downtown"
    if z > 10:
        return "midtown"
    if z < -18:
        return "Harlem"
    return "West Side" if x < -12 else "park" if x < 14 else "East Side"


for x, z in LAND | piers:
    if (x, z) in piers:
        ground(x, z, IDX["ny_boards"], 0 if (x, z) in span(FERRY) else 1)
    elif (x, z) in quay:
        ground(x, z, IDX["sidewalk_worn" if (x, z) in ringed else "ny_concrete" if x < -32 and z > 12 else "lot_rubble" if 50 < x < 65 else "quay_stone"])
    else:
        ground(x, z, IDX["sidewalk_worn"])
wet = {(x + a, z + b) for x, z in LAND | piers | on_bridge | set(span(SHIP)) for a, b in disc(2)} | set(span((49, 14, 68, 20))) | set(span((49, 54, 68, 62)))
wet |= {c for c in sea if c not in wet and sum(n in wet for n in nb4(c)) >= 3}  # no holes
for c in wet - LAND - piers - on_bridge:
    ground(*c, IDX["water"])

COBBLES = dict(zip(("road_ns", "road_ne", "road_nes", "road_nesw", "road_n", "crosswalk_ns"), range(IDX["ny_cobble_ns"], IDX["ny_cobble_ns"] + 6)))
to_cobble = {IDX[k]: v for k, v in COBBLES.items()}
for c in sorted(rd):
    conn = conn_all(*c)
    lay_road(*c, conn, c not in on_bridge and any(len(conn_all(*n)) >= 3 for n in nb4(c) if n in rd))
    idx, rot = road_tile(conn)
    if is_crossing(*c):
        idx = IDX["crosswalk_ns"]
    if c in on_bridge:
        idx = IDX["ny_bridge_ns"]
    elif COBBLED(*c):
        idx = to_cobble[idx]
    elif idx == IDX["road_ns"] and rng.random() < 0.22:  # nobody has paid for the roads since 1975
        idx = IDX[rng.choice(("ny_road_ns_patched", "ny_road_ns_patched", "ny_road_ns_potholes"))]
        rot += rng.choice((0, 2))
    blocks[(c[0], 0, c[1])] = ([tile(idx, rot % 4)] + ["None"] * 4, "true")

# ---------------------------------------------------------------- buildings
UPPER = {  # walls by district, ground floors, roofs, heights
    "Harlem": (("wall_tenement", "wall_tenement_dark", "ny_wall_escape", "wall_burnt", "wall_brownstone", "ny_wall_buff"),
               ("wall_boarded", "wall_graffiti", "wall_shutters", "wall_liquor", "wall_boarded", "wall_deli", "ny_front_records", "wall_graffiti"),
               ("roof_ny", "ny_roof_brown", "roof_ny_grey"), (2, 4)),
    "East Side": (("wall_tenement", "ny_wall_escape", "ny_wall_buff", "wall_tenement_dark", "ny_wall_ghost"),
                  ("wall_deli", "ny_front_laundry", "ny_front_pizza", "wall_shutters", "ny_front_bar", "ny_front_loans", "wall_graffiti"),
                  ("roof_ny", "ny_roof_silver", "roof_ny_grey"), (3, 5)),
    "midtown": (("ny_wall_deco", "ny_wall_office", "ny_wall_buff", "wall_soot", "ny_wall_glass", "ny_wall_deco"),
                ("ny_front_lobby", "ny_front_coffee", "ny_front_hotel", "ny_front_records", "wall_deli", "wall_peep", "ny_front_pizza", "ny_front_lobby", "wall_shutters"),
                ("roof_ny_grey", "ny_roof_silver", "roof_ny"), (4, 6)),
    "downtown": (("ny_wall_office", "wall_soot", "ny_wall_glass", "ny_wall_deco", "ny_wall_office", "wall_soot"),
                 ("ny_front_lobby", "ny_front_lobby", "ny_front_coffee", "wall_shutters", "ny_front_loans"),
                 ("roof_ny_grey", "ny_roof_silver", "roof_ny"), (5, 6)),
    "docks": (("ny_wall_warehouse",), ("ny_front_loading",), ("ny_roof_iron",), (2, 3)),
    "Brooklyn": (("ny_wall_warehouse", "wall_tenement", "ny_wall_ghost", "ny_wall_buff"),
                 ("wall_deli", "ny_front_bar", "wall_graffiti", "ny_front_laundry", "wall_boarded", "ny_front_pizza"),
                 ("roof_ny", "ny_roof_brown", "ny_roof_silver"), (2, 3)),
}
UPPER["West Side"] = UPPER["Harlem"]
roofs = []  # (x0, z0, width, depth, height) of each building, for what stands on them
places = {}  # name -> (x, z)
last_wall = None


def outer(x, z, x0, z0, w, d):  # which sides of the building this cell is on
    return [s for s, on in zip("nesw", (z == z0, x == x0 + w - 1, z == z0 + d - 1, x == x0)) if on]


def tower(x0, z0, w, d, h, wall, front, roof, lvl0=1, solid=()):
    """A building's shell: its walls, and only the roof over the inside (`solid` levels are filled)."""
    for x in range(x0, x0 + w):
        for z in range(z0, z0 + d):
            for lvl in range(lvl0, h + 1):
                if outer(x, z, x0, z0, w, d) or lvl == h or lvl in solid:
                    box(x, z, 1, roof, front if lvl == 1 else wall, lvl)


def building(x0, z0, w, d, where, h=None, wall=None, front=None, roof=None, clutter=True):
    global last_wall
    walls, fronts, tops, (lo, hi) = UPPER[where]
    h = h or rng.randint(lo, hi)
    wall = wall or rng.choice([v for v in walls if v != last_wall] or walls)
    front, roof, last_wall = front or rng.choice(fronts), roof or rng.choice(tops), wall
    if where in ("midtown", "downtown") and w >= 5 and d >= 4 and h >= 5 and clutter:  # set back higher up
        low = rng.randint(2, h - 2)
        tower(x0, z0, w, d, low, wall, front, roof, solid=(low,))
        tower(x0 + 1, z0 + 1, w - 2, d - 2, h, wall, wall, roof, lvl0=low + 1)
        roofs.append((x0 + 1, z0 + 1, w - 2, d - 2, h))
    else:
        tower(x0, z0, w, d, h, wall, front, roof)
        if clutter:
            roofs.append((x0, z0, w, d, h))
    if h >= 4 and wall in ("wall_tenement", "ny_wall_escape", "wall_tenement_dark", "ny_wall_buff"):  # an iron fire escape on a side to the street
        for z, out, a in ((z0, -1, PI), (z0 + d - 1, 1, 0.0)):
            c = (x0 + w // 2, z + out)
            if c in ringed and (c[0], 1, c[1]) not in blocks and rng.random() < 0.8:
                obj(x0 + w / 2, z + 0.5 + out * 0.65, "fire_escape", 0.8, 0.3, angle=a, y=2.0)


def widths(total, sizes):
    """`total` cells cut into widths out of `sizes`, never one cell left over."""
    out = []
    while total:
        ok = [s for s in sizes if s == total or total - s >= min(sizes)]
        out.append(rng.choice(ok or [total]))
        total -= out[-1]
    return out


FRONT = {"n": (0, -1), "s": (0, 1)}


def special(x0, z0, w, d, side, kind, where, h=None, wall=None):
    """A building with a doorway in the middle of its `side`, and a room behind it: a shop, a garage..."""
    look = {"garage": ("ny_garage_door", None), "hospital": ("ny_hospital", "shop_hospital"), "gun shop": ("wall_pawn", "shop_guns"), "clothes shop": ("ny_clothes", "shop_clothes"),
            "police station": ("ny_police", "shop_police"), "bank": ("ny_bank", None), "club": ("ny_club", None)}
    front, sign = look[kind]
    walls, _, tops, _ = UPPER[where]
    wall, h, roof = wall or rng.choice(walls), h or 2, rng.choice(tops)  # low: from above you see little of a tall one's front
    tower(x0, z0, w, d, h, wall, front if kind != "garage" else wall, roof, solid=(1,))
    dz = FRONT[side][1]
    door = (x0 + (w - 1) // 2, z0 if side == "n" else z0 + d - 1)
    room = (door[0], door[1] - dz)
    for c in (door, room):
        del blocks[(c[0], 1, c[1])]
    for x in range(x0, x0 + w):  # inside, out of sight: no roof, so no parapets there
        for z in range(z0, z0 + d):
            if (x, 2, z) not in blocks:
                if (x, z) == room:  # a ceiling
                    box(x, z, 1, "ny_concrete", wall, 2)
                elif h > 1:
                    blocks[(x, 1, z)] = ([T("ny_concrete")] + blocks[(x, 1, z)][0][1:], "true")
    door_front.add((door[0], door[1] + dz))
    if kind == "garage":
        for c in (door, room):
            ground(*c, IDX["garage_floor"], surface="Garage")
        for x in (door[0] - 1, door[0] + 1):
            faces = list(blocks[(x, 1, door[1])][0])
            faces["nesw".index(side) + 1] = T("ny_garage_door")
            blocks[(x, 1, door[1])] = (faces, "true")
    elif kind == "bank":
        ground(*door, IDX["ny_concrete"])
        ground(*room, IDX["ny_steel"])
    elif kind == "club":
        for c in (door, room):
            ground(*c, IDX["ny_plaza_wet"])
    if sign:
        obj(room[0] + 0.5, room[1] + 0.5, sign, 0.4, angle=0.0, lift=0.02)
    if kind != "garage":  # its front once more on the roof, leaning back: that you can read from above
        board(door[0], h + 1, door[1], "n", front)
    if kind == "hospital":
        blocks[(door[0], h, door[1] - 2 * dz)][0][0] = T("ny_helipad")
    else:
        roofs.append((x0, z0, w, d, h))
    return door


def named(name, x, z):
    assert name not in places, name
    places[name] = (x, z)


# what must stand at a certain spot: a cell of the block, which end of it, how wide, the door's side, what, its name
SPECIAL = [
    ((-20, 34), "e", 0, "n", "parking", None),
    ((16, 33), "w", 3, "n", "police station", "police station"),
    ((26, 12), "w", 5, "s", "hospital", "midtown hospital"),
    ((22, 20), "e", 3, "s", "clothes shop", "midtown clothes shop"),  # near the middle: you start at this door
    ((-1, 33), "e", 4, "n", "club", "the club"),
    ((-30, 12), "w", 3, "s", "garage", "midtown garage"),
    ((12, 66), "w", 5, "n", "bank", "the bank"),
    ((26, 60), "w", 4, "s", "garage", "downtown garage"),
    ((-15, 60), "w", 4, "n", "gun shop", "downtown gun shop"),
    ((3, -40), "w", 3, "s", "gun shop", "Harlem gun shop"),
    ((26, -34), "w", 3, "n", "garage", "Harlem garage"),
    ((-10, -28), "w", 5, "s", "hospital", "Harlem hospital"),
    ((36, -28), "e", 3, "n", "clothes shop", "Harlem clothes shop"),
    ((16, 5), "w", 3, "s", "garage", "East Side garage"),
    ((75, 28), "w", 3, "n", "garage", "Brooklyn garage"),
    ((91, 37), "w", 5, "s", "hospital", "Brooklyn hospital"),
    ((75, 53), "w", 5, "s", "gun shop", "Brooklyn gun shop"),
]
CHURCHES = {"Harlem church": (6, -23, "s"), "East Side church": (38, -16, "s"), "midtown church": (-19, 19, "n"),
            "Trinity": (4, 53, "n"), "Brooklyn church": (83, 60, "n")}
open_lots, yards, gardens = [], [], []
keep_clear = set()  # sidewalk where nothing may stand: ramps, stairs, the ways in


def raised(cells, levels, top_, wall):
    for c in cells:
        box(*c, levels, top_, wall)


def slope(x, z, lvl, rising, top_="ny_steel", wall="ny_concrete"):
    ramp(x, z, lvl, rising)
    blocks[(x, lvl, z)] = ([T(top_)] + [T(wall)] * 4, "true")


def car_slope(x, z, lvl):
    """One level up over two cells, eastwards: a car is too long for a steeper one."""
    for i in range(2):
        slope(x + i, z, lvl, "e", "ny_deck")
        corners[(x + i, lvl, z)] = (4 * i, 4 * i + 4, 4 * i + 4, 4 * i)


def parking_deck(x0, z0, w, d):
    """Two decks for cars, up a ramp each from the west side, straight on along the row z0 + 1."""
    raised([(x, z) for x in range(x0, x0 + w) for z in range(z0, z0 + d)], 1, "ny_deck", "ny_concrete")
    raised([(x, z) for x in range(x0 + 3, x0 + w) for z in range(z0, z0 + d) if z > z0 + 1 or x > x0 + 4], 2, "ny_deck", "ny_concrete")
    for z in (z0 + 1, z0 + 2):
        car_slope(x0, z, 1)
        keep_clear.add((x0 - 1, z))
    for z in (z0, z0 + 1):
        car_slope(x0 + 3, z, 2)
    named("parking deck, top", x0 + w - 1.5, z0 + d / 2)


def rubble(x0, z0, w, d):
    for x in range(x0, x0 + w):
        for z in range(z0, z0 + d):
            ground(x, z, IDX["lot_rubble"])
    open_lots.append((x0, z0, w, d))


def row(x0, z0, w, d, where):
    """Buildings side by side from west to east, now and then a lot where one burnt down."""
    x = x0
    wide = {"Harlem": (2, 3, 4), "East Side": (2, 3, 3), "midtown": (3, 4, 7), "downtown": (3, 4, 5), "docks": (5, 6, 11), "Brooklyn": (2, 3), "West Side": (2, 3)}[where]
    for w_ in widths(w, wide):
        if rng.random() < {"Harlem": 0.24, "Brooklyn": 0.08, "East Side": 0.07}.get(where, 0):
            rubble(x, z0, w_, d)
        else:
            building(x, z0, w_, d, where)
        x += w_


def terraces(x0, z0, w, d):
    """Row houses with stoops along both streets, yards between them."""
    look = rng.choice(("ny_brownstone", "ny_brownstone_dark", "ny_brownstone") if x0 < 60 else ("ny_rowhouse", "ny_brownstone", "ny_rowhouse"))
    for z, side in ((z0, "n"), (z0 + d - 2, "s")):
        h = rng.randint(2, 3)
        for x in range(x0, x0 + w):
            for zz in (z, z + 1):
                street = zz == (z if side == "n" else z + 1)
                box(x, zz, h, "ny_roof_brown" if look != "ny_brownstone_dark" else "roof_ny", look, faces={(1, side): look + "_door"} if street and (x - x0) % 2 == 0 else None)
        roofs.append((x0, z, w, 2, h))
    for x in range(x0, x0 + w):
        for z in range(z0 + 2, z0 + d - 2):
            ground(x, z, IDX[rng.choice(("grass_dead", "grass_dead", "ny_mud", "ny_path"))])
    gardens.append((x0, z0 + 2, w, d - 4))


def alleys(x0, z0, w, d):
    """Offices with alleys one cell wide between them, too narrow for the sun."""
    x = x0
    while x < x0 + w:
        left = x0 + w - x
        w_ = left if left <= 5 else rng.choice([s for s in (3, 4, 5) if left - s - 1 >= 2])
        if d >= 9:
            cut = rng.randint(3, d - 4)
            building(x, z0, w_, cut, "downtown")
            building(x, z0 + cut + 1, w_, d - cut - 1, "downtown")
        else:
            building(x, z0, w_, d, "downtown")
        x += w_ + 1


def neon_square(x0, z0, x1, z1):
    """Broadway's square: open paving, wet from the rain, with the signs on every side."""
    for x in range(x0, x1 + 1):
        for z in range(z0, z1 + 1):
            ground(x, z, IDX["ny_plaza_wet" if rng.random() < 0.3 else "ny_plaza"])
    # a theatre in the middle, all adverts, more of them leaning back on its roof
    ads = ("ny_ad_cola", "ny_ad_tv", "ny_ad_show", "ny_ad_smoke")
    cx, cz = x0 + 2, z0 + 5
    tower(cx, cz, 3, 3, 2, "ny_ad_cola", "ny_front_cinema", "roof_ny")
    k = 0
    for (x, lvl, z) in sorted(c for c in blocks if cx <= c[0] < cx + 3 and cz <= c[2] < cz + 3 and c[1] == 2):
        faces = list(blocks[(x, lvl, z)][0])
        for i in range(1, 5):
            faces[i], k = T(ads[k % 4]), k + 1
        blocks[(x, lvl, z)] = (faces, "true")
    for i in range(3):
        board(cx + i, 3, cz + 1, "n", ads[i])
    named("neon square", x0 + 3.5, z0 + 3.5)
    named("cinema", cx + 1.5, cz + 3.5)


def board(x, lvl, z, rising, ad):  # an advert on a slope: seen from above by day, glowing at night
    box(x, z, 1, ad, "ny_steel", lvl)
    corners[(x, lvl, z)] = {"n": (8, 8, 0, 0), "s": (0, 0, 8, 8)}[rising]
    if rising == "s":  # upright for whoever looks from above: the picture's top is north
        blocks[(x, lvl, z)] = ([T(ad)] + blocks[(x, lvl, z)][0][1:], "true")


def projects(x0, z0, x1, z1):
    """Three grey slabs on a worn lawn, a court between them."""
    for x in range(x0, x1 + 1):
        for z in range(z0, z1 + 1):
            ground(x, z, IDX["ny_path" if z in (z0 + 4,) or x in (x0 + 6, x0 + 12) else "ny_lawn" if rng.random() < 0.6 else "grass_dead"])
    for x, z, w, d in ((x0 + 1, z0, 5, 3), (x0 + 7, z0 + 6, 5, 3), (x0 + 13, z0, 4, 3)):
        building(x, z, w, d, "Harlem", h=6, wall="ny_wall_project", front="wall_graffiti" if x == x0 + 7 else "ny_wall_project", roof="roof_ny_grey")
    ground(x0 + 2, z0 + 6, IDX["ny_court"])
    ground(x0 + 2, z0 + 7, IDX["ny_court"], 2)
    ground(x0 + 14, z0 + 6, IDX["ny_court"])
    ground(x0 + 14, z0 + 7, IDX["ny_court"], 2)
    gardens.append((x0, z0, x1 - x0 + 1, z1 - z0 + 1))
    named("the projects, court", x0 + 2.5, z0 + 7.0)


def warehouse(x0, z0, x1, z1):
    for x in range(x0, x1 + 1):
        for z in range(z0, z1 + 1):
            ground(x, z, IDX["ny_concrete"])
    building(x0 + 1, z0 + 1, 9, 4, "docks", h=2)
    building(x0 + 1, z0 + 7, 5, 4, "docks", h=3, wall="ny_wall_iron", front="ny_front_loading")
    yards.append((x0 + 6, z0 + 5, 4, 6))
    named("docks warehouse", x0 + 5.5, z0 + 5.6)


def containers(x0, z0, x1, z1):
    """Stacks with lanes between them; steps from stack to stack lead to the highest."""
    for x in range(x0, x1 + 1):
        for z in range(z0, z1 + 1):
            ground(x, z, IDX["ny_concrete"])
    for i, z in enumerate(range(z0 + 1, z1, 3)):
        for j, x in enumerate(range(x0 + 1, x1 - 1, 3)):
            high = ((1, 2, 3), (2, 1, 1), (1, 3, 2))[i % 3][j % 3]
            colour = rng.choice(("red", "blue", "green"))
            for c in ((x, z), (x + 1, z)):
                box(*c, high, "ny_container_" + colour, "ny_container_" + colour)
    yards.append((x0, z0, x1 - x0 + 1, z1 - z0 + 1))
    # up a loading ramp onto the first, over steel plates onto the next
    slope(x0, z0 + 1, 1, "e")
    keep_clear.add((x0 - 1, z0 + 1))
    slope(x0 + 3, z0 + 1, 2, "e")
    box(x0 + 3, z0 + 1, 1, "ny_steel", "ny_steel")
    slope(x0 + 6, z0 + 1, 3, "e")
    raised([(x0 + 6, z0 + 1)], 2, "ny_steel", "ny_steel")
    named("container yard", x0 + 3.5, z0 + 5.5)


def el_station(x0, z0, x1, z1):
    """The stairs up to the elevated railway's platform, and a low roof next to them to step onto."""
    for z in range(z0, z1 + 1):
        box(x0 - 1, z, 1, "ny_platform", "ny_wall_girder", 2)
    slope(x0, z1, 1, "n")
    box(x0, z1 - 1, 1, "ny_steel", "ny_concrete")
    slope(x0, z1 - 1, 2, "n")
    raised([(x0, z) for z in range(z0, z1 - 1)], 2, "ny_platform", "ny_concrete")
    keep_clear.add((x0, z1 + 1))
    building(x0 + 1, z0, 3, z1 - z0 + 1, "East Side", h=2, wall="wall_tenement", clutter=False)
    building(x0 + 4, z0, x1 - x0 - 3, z1 - z0 + 1, "East Side", h=4)
    named("el station, platform", x0 - 0.5, z0 + 1.5)
    named("el station, stairs", x0 + 0.5, z1 + 1.5)


def churchyard(x0, z0, x1, z1, name):
    for x in range(x0, x1 + 1):
        for z in range(z0, z1 + 1):
            ground(x, z, IDX["grass_dead" if rng.random() < 0.7 else "ny_lawn"])
    cx, cz, side = CHURCHES[name]
    church(cx, cz, side)
    front = (cx + 1, cz - 1 if side == "n" else cz + 4)
    while front not in ringed:  # the path to the street
        ground(*front, IDX["sidewalk_worn"])
        keep_clear.add(front)
        front = (front[0], front[1] + FRONT[side][1])
    ground(*front, IDX["sidewalk_worn"])
    door_front.add(front)
    gardens.append((x0, z0, x1 - x0 + 1, z1 - z0 + 1))
    named(name, front[0] + 0.5, front[1] + 0.5)


for lot in sorted(lots, key=min):
    (x0, z0), (x1, z1) = min(lot), max(lot)
    where = district(x0, z0)
    if len(lot) != (x1 - x0 + 1) * (z1 - z0 + 1):
        assert where == "park", (min(lot), max(lot))
    if where == "park":
        continue
    x0, z0, x1, z1 = x0 + 1, z0 + 1, x1 - 1, z1 - 1  # inside the ring of sidewalk
    w, d = x1 - x0 + 1, z1 - z0 + 1
    inside = lambda c: x0 <= c[0] <= x1 and z0 <= c[1] <= z1
    yard = next((n for n, c in CHURCHES.items() if inside(c[:2])), None)
    if yard:
        cx = CHURCHES[yard][0]
        if where in ("Harlem", "downtown"):
            churchyard(x0, z0, x1, z1, yard)
        else:  # a strip for the church, the rest built up
            churchyard(cx - 1 if cx > x0 else x0, z0, cx + 3, z1, yard)
            if cx + 4 <= x1:
                row(cx + 4, z0, x1 - cx - 3, d, where) if x1 - cx - 3 > 1 else rubble(cx + 4, z0, x1 - cx - 3, d)
            if cx - 1 > x0:
                row(x0, z0, cx - 1 - x0, d, where) if cx - 1 - x0 > 1 else rubble(x0, z0, cx - 1 - x0, d)
        continue
    for at, end, sw, side, kind, name in SPECIAL:
        if not inside(at):
            continue
        if kind == "parking":
            parking_deck(x0, z0, w, d)
            w = 0
            break
        sx = x0 if end == "w" else x1 - sw + 1
        door = special(sx, z0, sw, d, side, kind, where)
        named(name, door[0] + 0.5, door[1] + 0.5 + FRONT[side][1])
        w -= sw
        x0 = x0 + sw if end == "w" else x0
        break
    if not w:
        continue
    if (x0, z0) == (36, 5):
        el_station(x0, z0, x1, z1)
    elif where == "Harlem" and x0 < -12 and z0 < -30:
        projects(x0, z0, x1, z1)
    elif where == "midtown" and d > 8:
        neon_square(x0, z0, x1, z1)
    elif where == "docks":
        (warehouse if z0 < 38 else containers)(x0, z0, x1, z1)
    elif where == "West Side" or where == "Brooklyn" and d >= 6 and w >= 4 and (x0 + z0) % 5:
        terraces(x0, z0, w, d)
    elif where == "downtown" and w == x1 - x0 + 1 and w >= 6:
        alleys(x0, z0, w, d)
    elif d >= 6 and where == "Brooklyn":
        row(x0, z0, w, 3, where)
        rubble(x0, z0 + 3, w, d - 5 if d > 6 else 1)
        row(x0, z1 - 1, w, 2, where)
    else:
        row(x0, z0, w, d, where)

assert not [n for *_, n in SPECIAL if n and n not in places] and set(CHURCHES) <= set(places), "a shop or church without its block"

# adverts leaning on the roofs round the neon square
for (x, z, rising, ad) in ((3, 29, "n", "ny_ad_tv"), (4, 29, "n", "ny_ad_cola"), (3, 33, "n", "ny_ad_smoke"), (16, 28, "n", "ny_ad_show"), (17, 28, "n", "ny_ad_tv"), (20, 33, "n", "ny_ad_cola"), (21, 33, "n", "ny_ad_smoke")):
    levels = [k[1] for k in blocks if k[0] == x and k[2] == z]
    if max(levels) >= 2 and (x, max(levels), z) not in corners:
        board(x, max(levels) + 1, z, rising, ad)

# ---------------------------------------------------------------- the park
park = {(x, z) for x in range(-11, 14) for z in range(-17, 10) if (x, z) not in rd}
POND = (-4.5, 4.0, 4.6, 2.9)
in_pond = lambda x, z: ((x - POND[0]) / POND[2]) ** 2 + ((z - POND[1]) / POND[3]) ** 2 < 1
paths = set()
for a, b in (((-11, -14), (13, -12)), ((-11, 8), (13, 6)), ((3, -17), (1, -2)), ((-8, -17), (-8, -6)), ((9, -3), (10, 9)), ((3, 0), (2, 9)), ((-11, 0), (3, 1))):
    n = max(abs(a[0] - b[0]), abs(a[1] - b[1]))
    for k in range(n + 1):
        t = k / n
        x, z = a[0] + (b[0] - a[0]) * t + 1.4 * math.sin(3 * PI * t) * (a[0] == b[0] or abs(a[1] - b[1]) > 5), a[1] + (b[1] - a[1]) * t + 1.4 * math.sin(2 * PI * t) * (abs(a[0] - b[0]) > 12)
        paths.add((round(x), round(z)))
statue = (3, -9)
paths |= {(statue[0] + a, statue[1] + b) for a in (-1, 0, 1) for b in (-1, 0, 1)}
for c in sorted(park):
    if c in ringed and (c[0] in (-11, 13) or c[1] in (-17, 9)):
        continue  # the sidewalk round it
    if in_pond(*c):
        ground(*c, IDX["water"])
    else:
        ground(*c, IDX["ny_path" if c in paths else "ny_lawn" if math.sin(c[0] * 0.7) + math.cos(c[1] * 0.6) > -0.7 else "grass_dead"])
obj(statue[0] + 0.5, statue[1] + 0.5, "park_statue", 0.6, angle=0.3, radius=0.28)
named("park, statue", statue[0] + 0.5, statue[1] + 1.5)
named("park, pond", -4.5, 7.5)

# ---------------------------------------------------------------- the elevated railway, over the avenue at x = 34
EL_X, EL_Z = 34, (-41, 44)
for z in range(EL_Z[0], EL_Z[1] + 1):
    box(EL_X, z, 1, "ny_track_ns", "ny_wall_girder", 2)
    if len(conn_all(EL_X, z)) == 2 and not is_crossing(EL_X, z) and z % 2:
        for x in (EL_X + 0.06, EL_X + 0.94):
            obj(x, z + 0.5, "el_pillar", 0.12, angle=0.0, radius=0.04)
for z in EL_Z:  # buffers
    box(EL_X, z, 1, "ny_steel", "ny_wall_girder", 3)
for x0, z in ((EL_X, 5.3), (EL_X, 7.6), (EL_X, -24.0), (EL_X, -21.7)):  # two trains, going nowhere
    obj(x0 + 0.5, z, "subway_car", 0.375, 2.19, angle=0.0, lift=0.02, y=3.0)
    for k in range(-4, 5):
        obj(x0 + 0.5, z + k * 0.24, "subway_car", 0.0, angle=0.0, radius=0.18, y=3.0)

# ---------------------------------------------------------------- the bridges
for x0, z, x1, _ in BRIDGES:
    sea_cells = [x for x in range(x0, x1 + 1) if (x, z - 1) not in LAND and (x, z + 1) not in LAND]
    lo, hi = sea_cells[0], sea_cells[-1]
    stone = z == 58
    towers = (lo + 4, hi - 4)
    for x in sea_cells:
        tower_ = stone and x in towers
        for s in "ns":
            if not tower_:
                edge_obj(x, z, s, "railing", 1.0, 0.09, out=0.17)
    for x in towers if stone else ():
        for side in (-1, 1):
            blocks.pop((x, 0, z + side), None)
            surfaces.pop((x, 0, z + side), None)
            box(x, z + side, 6, "ny_wall_granite", "ny_wall_granite", 0)
        for lvl in (3, 5):  # two arches' worth of stone over the road
            box(x, z, 1, "ny_wall_granite", "ny_wall_granite", lvl)
    if stone:
        a, b = towers
        for p, q in ((a - 8, a), (a, b), (b, b + 8)):
            for side in (0.03, 0.97):
                obj((p + q + 1) / 2, z + side, "bridge_cable", 0.1, float(q - p), angle=PI / 2, y=1.0)
    else:  # girders over the steel bridge
        for x in range(lo, hi + 1, 4):
            for side in (-1, 1):
                blocks.pop((x, 0, z + side), None)
                surfaces.pop((x, 0, z + side), None)
                box(x, z + side, 3, "ny_steel", "ny_wall_girder", 0)
            box(x, z, 1, "ny_steel", "ny_wall_girder", 2)
    named("stone bridge, middle" if stone else "steel bridge, middle", (lo + hi + 1) / 2, z + 0.5)

# ---------------------------------------------------------------- the docks: a freighter, cranes, sheds
sx0, sz0, sx1, sz1 = SHIP
for x in range(sx0, sx1 + 1):
    for z in range(sz0, sz1 + 1):
        if z == sz0 and x != sx0 + 1:
            continue  # the bow
        surfaces.pop((x, 0, z), None)
        box(x, z, 1, "ny_steel", "ny_wall_hull", 1)
        ground(x, z, IDX["water"])
raised([(x, z) for x in range(sx0, sx1 + 1) for z in (sz1 - 2, sz1 - 1)], 3, "ny_deck", "ny_container_red")  # the bridge house
for z, c in ((sz0 + 3, "blue"), (sz0 + 6, "green")):
    raised([(sx0, z), (sx0 + 1, z)], 2, "ny_container_" + c, "ny_container_" + c)
for z in (sz0 + 8, sz0 + 9):  # the gangway: up from the quay onto a landing stage
    box(-51, z, 1, "ny_steel", "ny_concrete")
    slope(-50, z, 1, "w")
    ground(-51, z, IDX["ny_concrete"])
    keep_clear.add((-49, z))
named("freighter, gangway", -48.5, sz0 + 9.0)
named("freighter, deck", sx0 + 1.5, sz0 + 5.0)
for z in (22.5, 43.0):  # portal cranes, their jibs out over the water
    obj(-48.6, z, "dock_crane", 2.0, 5.0, angle=-PI / 2, y=1.0)
    for dx in (0.6, 2.2):
        for dz in (-0.75, 0.75):
            obj(-48.6 + dx - 0.0, z + dz, "dock_crane", 0.0, angle=0.0, radius=0.15)

# ---------------------------------------------------------------- the ferry's pier, its sign facing the harbour
fx = FERRY[0] + 1.0
obj(fx, FERRY[3] + 0.3, "ferry_dock", 0.6, angle=PI, lift=0.02)
named("ferry pier", fx, FERRY[3] - 1.0)
for z in (FERRY[1] + 1, FERRY[3]):
    for x, a in ((FERRY[0] + 0.07, PI / 2), (FERRY[2] + 0.93, -PI / 2)):
        obj(x, z + 0.5, "street_light", 0.5, angle=a, lift=0.6, radius=0.04, trunk=0.015)
for x, z in ((3.5, 85.5), (15.0, 86.0), (-58.5, 24.0), (-58.0, 50.0), (58.5, 10.5), (60.0, 40.0)):
    if (math.floor(x), 0, math.floor(z)) in blocks:
        obj(x, z, "harbour_buoy", 0.3, angle=0.0, radius=0.12)

# ---------------------------------------------------------------- phones: where the missions ring
PHONES = {"Harlem": (-9.3, -36, 1), "125th Street": (18.5, -24, 1), "the projects": (-20.5, -30, -1), "West Side": (-18.5, -9, 1), "park gate": (-6.5, 10, -1),
          "East Side": (28.5, 3, 1), "under the el": (37.5, -11, 1), "neon square": (10.5, 24, 1), "midtown": (27.5, 24, 1), "terminal": (18.5, 45, -1),
          "docks": (-38.5, 38, -1), "downtown": (-4.5, 58, 1), "Wall Street": (20.5, 64, 1), "ferry": (4.5, 77, 1),
          "Brooklyn": (85.5, 26, 1), "Brooklyn waterfront": (78.5, 67, 1), "Brooklyn Heights": (93.5, 58, -1)}


def phone(name, x, street, side):
    """On the sidewalk along `street`, on its south (1) or north (-1) side, back to the wall."""
    z = street + (1.72 if side > 0 else -0.72)
    obj(x, z, "phone_booth", 0.3, angle=PI if side > 0 else 0.0, lift=0.05, radius=0.12)
    assert (math.floor(x), math.floor(z)) in ringed and (math.floor(x), 1, math.floor(z)) not in blocks and (math.floor(x), math.floor(z)) not in door_front, name
    places[f"phone: {name}"] = (x, z)


for name, (x, street, side) in PHONES.items():
    phone(name, x, street, side)

# ---------------------------------------------------------------- parking bays, cars, lamps, traffic lights
CARS = ("ny_cab",) * 6 + ("ny_sedan_brown", "ny_sedan_green", "ny_sedan_blue", "ny_wagon", "ny_van", "ny_truck")
PARKED = ("ny_sedan_brown", "ny_sedan_green", "ny_wagon", "ny_sedan_blue", "ny_cab", "ny_van", "ny_muscle")
BUSY = {"midtown": 0.05, "downtown": 0.035, "Harlem": 0.02, "East Side": 0.03, "West Side": 0.025, "Brooklyn": 0.022, "docks": 0.02, "park": 0.02, "river": 0.04}


def bay(x, z, s, sprite=None):
    dx, dz = SIDES[s]
    px, pz, angle = x + 0.5 + dx * CURB, z + 0.5 + dz * CURB, 0.0 if dx else 1.5708
    if any(abs(ty - 1.0) < 0.5 and math.hypot(tx - px, tz - pz) < 0.42 + tf for tx, ty, tz, tf in taken):
        return
    bay_spots.append((px, pz, angle))
    bays.append(f"        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {angle}, size: ({BAY[0]}, {BAY[1]})),")
    if sprite:
        turn = angle + rng.choice((0.0, 3.14159))
        cars.append(f'        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {turn:.5f}, sprite: "{sprite}", parked: true),')


for x, z in sorted(rd):  # every fifth cell of a straight road a lamp, sides alternating
    conn = set(conn_all(x, z))
    if (x + 2 * z) % 5 or is_crossing(x, z) or conn not in ({"n", "s"}, {"e", "w"}):
        continue
    side = (x + z) // 5 % 2
    if x == EL_X and conn == {"n", "s"} and z % 2:
        continue  # a pillar stands there
    if doors := door_front & set(nb4((x, z))):  # not in front of a door
        side = max(doors) > (x, z)
    if conn == {"n", "s"}:
        obj(x + (POST if side else 1 - POST), z + 0.5, "street_light", 0.5, angle=PI / 2 if side else -PI / 2, lift=0.6, radius=0.04, trunk=0.015)
    else:
        obj(x + 0.5, z + (POST if side else 1 - POST), "street_light", 0.5, angle=PI if side else 0.0, lift=0.6, radius=0.04, trunk=0.015)

station = tuple(math.floor(v) for v in places["police station"])
for x in (station[0] - 1, station[0] + 1):
    bay(x, station[1], "n", "ny_police_car")
assert len(bays) == 2, "the police station's bays"
free_of_bays = keep_clear | door_front | {(x + a, z) for x, z in door_front for a in (-1, 1) if (x, z) == station}
for x, z in sorted(ringed):
    where = district(x, z)
    if (x, z) in rd or (x, 1, z) in blocks or (x, z) in free_of_bays or top(x, z) != T("sidewalk_worn") or where in ("park", "river"):
        continue
    roads = [s for s, (dx, dz) in SIDES.items() if (x + dx, z + dz) in rd]
    if len(roads) != 1 or (x, 2, z) in blocks:
        continue
    dx, dz = SIDES[roads[0]]
    c = (x + dx, z + dz)
    if set(conn_all(*c)) in ({"n", "s"}, {"e", "w"}) and not is_crossing(*c) and c not in on_bridge and rng.random() < 0.11:
        bay(x, z, roads[0], rng.choice(PARKED) if rng.random() < 0.55 else None)

for c in sorted(rd):
    conn = set(conn_all(*c))
    if conn in ({"n", "s"}, {"e", "w"}) and rng.random() < BUSY[district(*c)] * 0.75:
        way = rng.choice((1, -1))
        along = conn == {"n", "s"}
        x, z = c[0] + 0.5 + (0.19 * way if along else 0), c[1] + 0.5 + (0 if along else 0.19 * way)
        angle = (0.0 if way > 0 else 3.14159) if along else 1.5708 * way
        cars.append(f'        (pos: ({x:.3f}, 1.0, {z:.3f}), angle: {angle}, sprite: "{rng.choice(CARS)}", parked: false),')
    if len(conn) == 4:
        if district(*c) in ("midtown", "downtown") and c[0] != EL_X:
            for x, z, a in ((0.07, 0.07, PI / 2), (0.93, 0.93, -PI / 2)):
                obj(c[0] + x, c[1] + z, "traffic_light", 0.3, angle=a, radius=0.03)
    if len(conn) >= 3 and rng.random() < 0.4:  # they steam (src/newyork.rs)
        obj(c[0] + 0.5, c[1] + 0.5, "manhole", 0.3, angle=0.0, lift=0.012)

# ---------------------------------------------------------------- what stands and lies about
free_cell = lambda x, z: (math.floor(x), math.floor(z)) not in keep_clear


def put(name, x, z, angle=None, **k):
    return free_cell(x, z) and decorate(x, z, name, rng.randrange(4) * PI / 2 if angle is None else angle, **k)


def tries(n, name, spot, **k):
    for _ in range(n):
        if put(name, *spot(), **k):
            return True
    return False


for i, (x, z) in enumerate(((17.5, -18), (-28.5, 10), (12.5, 45), (30.5, 38), (-20.5, 45), (77.5, 58), (28.5, -30))):  # subway stairs along the buildings
    done = any(put("subway_entrance", x + dx, z + (1.68 if side else -0.68), PI / 2) for dx in (0, 1, -1, 2, -2, 3) for side in (1, 0))
    assert done, f"no room for the subway at {(x, z)}"

for x0, z0, w, d in open_lots:
    for u in range(w):  # a fence along the street, a length of it gone
        for z, s in ((z0, "n"), (z0 + d - 1, "s")):
            if (x0 + u, z + SIDES[s][1]) in ringed and rng.random() < 0.6:
                edge_obj(x0 + u, z, s, "fence_chain", 1.0, 0.125)

for x, z in LAND:  # the mouths of the alleys stay open
    for dx, dz in SIDES.values():
        gap = lambda c: (c[0], 1, c[1]) not in blocks and (c[0] + dz, 1, c[1] + dx) in blocks and (c[0] - dz, 1, c[1] - dx) in blocks
        if gap((x + dx, z + dz)) or gap((x, z)):
            keep_clear.add((x, z))

STUFF = {"Harlem": ("trash_bags",) * 5 + ("burn_barrel", "burn_barrel", "crates", "trash_can_full", "dumpster", "hydrant"),
         "East Side": ("trash_bags",) * 4 + ("trash_can_full", "newspaper_box", "mailbox", "dumpster", "crates", "hydrant"),
         "midtown": ("trash_bags", "trash_bags", "newspaper_box", "newspaper_box", "hot_dog_cart", "news_stand", "mailbox", "trash_can_full", "hydrant"),
         "downtown": ("trash_bags", "trash_bags", "newspaper_box", "hot_dog_cart", "news_stand", "mailbox", "dumpster", "trash_can_full", "hydrant"),
         "docks": ("crates", "crates", "crates", "burn_barrel", "dumpster", "trash_bags"),
         "Brooklyn": ("trash_bags",) * 3 + ("trash_can_full", "mailbox", "hydrant", "trash_can", "crates"),
         "West Side": ("trash_bags", "trash_bags", "trash_can_full", "trash_can", "mailbox", "hydrant", "trash_can")}
AT_CURB = {"hydrant", "mailbox", "newspaper_box", "trash_can_full", "trash_can"}
for x, z in sorted(ringed):  # along the walls and at the kerbs
    where = district(x, z)
    roads = [s for s, (dx, dz) in SIDES.items() if (x + dx, z + dz) in rd]
    if (x, z) in rd or len(roads) != 1 or where not in STUFF or rng.random() > 0.27:
        continue
    s = roads[0]
    dx, dz = SIDES[s]
    name = rng.choice(STUFF[where])
    off = 0.36 if name in AT_CURB else -0.26 if name in ("dumpster", "crates", "hot_dog_cart", "news_stand") else -0.3
    u = rng.uniform(-0.25, 0.25)
    put(name, x + 0.5 + dx * off + abs(dz) * u, z + 0.5 + dz * off + abs(dx) * u, FACE[s] + (PI if off > 0 else 0))
for px, pz, a in bay_spots:  # meters where it costs something to park
    if district(px, pz) in ("midtown", "downtown"):
        s = 1 if (a and (math.floor(px), math.floor(pz) + 1) in rd) or (not a and (math.floor(px) + 1, math.floor(pz)) in rd) else -1
        put("parking_meter", *((px + 0.3, pz - 0.24 * s) if a else (px - 0.24 * s, pz + 0.3)), 0.0)

for x0, z0, w, d in open_lots:
    for name in ("burn_barrel", "trash_bags", "crates", "trash_bags", "tree_bare", "wrecked_car", "trash_bags"):
        tries(8, name, lambda: (x0 + rng.uniform(0.4, w - 0.4), z0 + rng.uniform(0.4, d - 0.4)))
for x0, z0, w, d in gardens:
    for _ in range(max(2, w * d // 9)):
        tries(5, rng.choice(("tree_bare", "tree_bare", "trash_can", "crates", "bench")), lambda: (x0 + rng.uniform(0.3, w - 0.3), z0 + rng.uniform(0.3, d - 0.3)))
for x0, z0, w, d in yards:
    for _ in range(9):
        tries(8, rng.choice(("crates", "crates", "dumpster", "burn_barrel", "trash_bags", "wrecked_car")), lambda: (x0 + rng.uniform(0.3, w - 0.3), z0 + rng.uniform(0.3, d - 0.3)))
for c in sorted(park):  # the park: trees, benches along the paths, and people's rubbish
    x, z = c[0] + rng.uniform(0.3, 0.7), c[1] + rng.uniform(0.3, 0.7)
    if c in paths:
        if rng.random() < 0.18:
            put("bench", c[0] + 0.5, c[1] + 0.2, PI)
        elif rng.random() < 0.08:
            put(rng.choice(("trash_can_full", "burn_barrel", "trash_bags")), x, z)
    elif top(*c) in (T("ny_lawn"), T("grass_dead")) and rng.random() < 0.34:
        put("tree_bare", x, z, rng.uniform(0, 6.28))
for c in sorted(quay):  # the waterfront
    x, z = c[0] + rng.uniform(0.3, 0.7), c[1] + rng.uniform(0.3, 0.7)
    if c in ringed or rng.random() > 0.13:
        continue
    if c[0] < -32 and c[1] > 12:
        put(rng.choice(("crates", "crates", "crates", "burn_barrel", "dumpster", "trash_bags")), x, z)
    else:
        put(rng.choice(("bench", "trash_bags", "tree_bare", "bollard", "crates", "burn_barrel", "wrecked_car", "bollard")), x, z)
for c in sorted(ringed):  # street trees, dead or asleep, on some corners
    if sum(n in rd for n in nb4(c)) == 0 and c not in quay and c not in rd and district(*c) not in ("docks", "park") and rng.random() < 0.3:
        put("tree_bare", c[0] + 0.5, c[1] + 0.5, rng.uniform(0, 6.28))

for x0, z0, w, d, h in roofs:  # a wooden water tower on every other roof
    y = h + 1.0
    if min(w, d) < 2:
        continue
    kinds = (("water_tower", rng.random() < 0.55), ("roof_hatch", rng.random() < 0.5), ("aircon_unit", rng.random() < 0.4), ("antenna", rng.random() < 0.4), ("skylight", rng.random() < 0.3), ("roof_vent", w * d >= 9))
    for name in [n for n, on in kinds if on]:
        tries(6, name, lambda: (x0 + rng.uniform(0.4, w - 0.4), z0 + rng.uniform(0.4, d - 0.4)), y=y)

# ---------------------------------------------------------------- pickups: some about, the big guns well hidden
PICKUP = 0.2


def pickup(sprite, x, z, y=1.0):
    near = [t for t in taken if abs(t[1] - y) < 0.5 and math.hypot(t[0] - x, t[2] - z) < PICKUP / 2 + t[3] + 0.05]
    assert not near and (math.floor(x), round(y) - 1, math.floor(z)) in blocks and (math.floor(x), round(y), math.floor(z)) not in blocks, f"{sprite} at {(x, y, z)}: {near}"
    obj(x, z, sprite, PICKUP, angle=0.6, y=y)


HIDDEN = [("gun_launcher", 56.5, -33.5, 1), ("gun_grenade", 38.5, 7.5, 3), ("gun_launcher", -35.5, 41.5, 4), ("gun_grenade", -53.5, 28.5, 2),
          ("gun_molotov", -14.5, 35.5, 3), ("gun_smg", 38.5, 5.5, 3), ("gun_molotov", 67.5, 40.5, 1), ("gun_smg", -38.5, -26.5, 1), ("gun_shotgun", 50.5, 41.5, 1)]
spots = sorted((x, z) for (x, y, z) in blocks if y == 0 and top(x, z) in WALKABLE and (x, 1, z) not in blocks and (x, 2, z) not in blocks and (x, z) not in door_front and free_cell(x, z))
by_place = {}
for c in spots:
    by_place.setdefault(district(*c), []).append(c)
    if top(*c) == T("lot_rubble"):
        by_place.setdefault("lot", []).append(c)
PLAN = {"Harlem": ("cash", "ammo", "health_pack"), "lot": ("gun_shotgun", "gun_pistol", "ammo", "pill", "cash", "gun_molotov"), "West Side": ("cash", "health_pack", "gun_pistol"),
        "park": ("armor_vest", "pill", "health_pack", "gun_pistol", "pill", "cash"), "East Side": ("cash", "ammo", "armor_vest"), "midtown": ("cash", "cash", "ammo", "health_pack", "pill"),
        "downtown": ("cash", "cash", "ammo", "armor_vest", "health_pack"), "docks": ("gun_smg", "ammo", "health_pack", "gun_shotgun"),
        "Brooklyn": ("health_pack", "ammo", "gun_pistol", "cash", "armor_vest", "pill")}
found = []
for where, sprites in PLAN.items():
    for sprite in sprites:
        for _ in range(300):
            c = rng.choice(by_place[where])
            x, z = c[0] + rng.uniform(0.2, 0.8), c[1] + rng.uniform(0.2, 0.8)
            if ground_ok(x, z) and all(abs(t[1] - 1) > 0.5 or math.hypot(t[0] - x, t[2] - z) > 0.16 + t[3] for t in taken) and all(math.hypot(x - a, z - b) > 4 for a, b in found):
                pickup(sprite, x, z)
                found.append((x, z))
                break
        else:
            raise AssertionError(f"no room for {sprite} in {where}")
for h in HIDDEN:
    try:
        pickup(*h)
    except AssertionError as e:
        print("!!", e)

border_roofs()


def hollow():
    """Takes out what no one can ever see, the walls between two buildings: a smaller file loads faster."""
    size = [(min(k[i] for k in blocks) - 1, max(k[i] for k in blocks) + 1) for i in range(3)]
    first = (size[0][0], size[1][1], size[2][0])
    air, todo = {first}, [first]
    while todo:
        x, y, z = todo.pop()
        for n in ((x + 1, y, z), (x - 1, y, z), (x, y, z + 1), (x, y, z - 1), (x, y + 1, z), (x, y - 1, z)):
            if n not in air and all(lo <= v <= hi for v, (lo, hi) in zip(n, size)) and (n not in blocks or n in corners):
                air.add(n)  # what isn't a full box can be seen past
                todo.append(n)
    for x, y, z in [k for k in blocks if k[1] > 0]:
        if (x, y, z) not in air and not any(n in air for n in ((x + 1, y, z), (x - 1, y, z), (x, y, z + 1), (x, y, z - 1), (x, y + 1, z), (x, y - 1, z))):
            del blocks[(x, y, z)]
        elif (x, y, z) not in corners:  # nor the sides that face another block, or the inside
            faces = blocks[(x, y, z)][0]
            for i, (dx, dz) in enumerate(SIDES.values()):
                if (x + dx, y, z + dz) not in air:
                    faces[i + 1] = "None"
            if (x, y + 1, z) not in air:
                faces[0] = "None"


hollow()
turnable = {T(n): IDX[n] for n in ("sidewalk_worn", "ny_concrete", "ny_plaza_wet", "lot_rubble", "ny_lawn", "grass_dead", "ny_mud", "ny_path")}
for k, (faces, _) in blocks.items():  # the same cracks and puddles all over, but not all the same way round
    if k[1] == 0 and faces[0] in turnable and rng.random() < 0.65:
        cracked = turnable[faces[0]] == IDX["sidewalk_worn"]
        faces[0] = tile(IDX["ny_sidewalk"] if cracked and rng.random() < 0.8 else turnable[faces[0]], rng.randint(1, 3) if not cracked or rng.random() < 0.4 else 0)

# ---------------------------------------------------------------- checks, and out with it
seen = flood((24, 24), lambda c: c in rd)
assert seen == set(rd), f"roads cut off: {sorted(set(rd) - seen)[:10]}"
assert not [c for c in rd if (c[0], 1, c[1]) in blocks], "a road under a building"
assert not [c for c in rd if len(conn_all(*c)) == 1], "a dead end"
middle = [sum(k[i] + 0.5 for k in blocks) / len(blocks) for i in (0, 2)]
lo, hi = [min(k[i] for k in blocks) for i in (0, 2)], [max(k[i] for k in blocks) for i in (0, 2)]
write_map("newyork.ron", compact=True)
print(f"New York: {len(blocks)} blocks, {hi[0] - lo[0] + 1} x {hi[1] - lo[1] + 1} cells from {lo} to {hi}, middle at ({middle[0]:.1f}, {middle[1]:.1f}), {len(rd)} road cells, "
      f"{sum('parked: false' in c for c in cars)} cars driving, {sum('parked: true' in c for c in cars)} parked, {len(bays)} bays, {len(objects)} objects")
for name, (x, z) in sorted(places.items()):
    print(f"| {name} | ({x:g}, {z:g}) |")
if len(sys.argv) > 1:
    preview(sys.argv[1], lo[0], lo[1], hi[0] - lo[0] + 1, hi[1] - lo[1] + 1)

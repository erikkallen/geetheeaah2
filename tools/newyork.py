"""New York: downtown in the 80s, across the sea to the north-east. The ferry (src/ferry.rs) goes there.
Run by gen_map.py, with its helpers; written to its own file, assets/newyork.ron, which the game puts next
to the city's (src/newyork.rs). Avenues every 9 cells, streets every 6; a block is a sidewalk round
two or three buildings side by side, or a lot where one used to be. Own random sequence.
"""
import json
import math
import random

AVENUES = tuple(range(94, 131, 9))  # x
STREETS = tuple(range(-76, -33, 6))  # z
QUAY = 3  # cells of sidewalk and stone between the outer roads and the water
PIER_Z = (-46, -45)  # the ferry's pier, two cells wide, from the west quay
PIER_X = (85, 90)
WALLS = ("wall_tenement", "wall_tenement", "wall_tenement_dark", "wall_brownstone", "wall_soot", "wall_burnt", "wall_brick_dark")
FRONTS = ("wall_boarded", "wall_graffiti", "wall_shutters", "wall_deli", "wall_liquor", "wall_peep", "wall_boarded", "wall_shutters", "wall_graffiti")
ROOFS = ("roof_ny", "roof_ny_grey")
# (avenue, street, west or east half): (what, ground floor, floor sign, side of its door)
SPECIAL = {
    (0, 4, 0): ("garage", "wall_shutters", None, "n"),
    (1, 2, 1): ("hospital", "wall_hospital", "shop_hospital", "s"),
    (2, 4, 0): ("pawn shop", "wall_pawn", "shop_guns", "s"),
    (3, 3, 1): ("police", "wall_police", "shop_police", "n"),
    (1, 5, 0): ("church", "wall_chapel", "church", "n"),
}
PARKS = {(2, 1), (0, 6)}
LOTS = {(0, 2, 1), (1, 4, 1), (3, 5, 0), (2, 6, 1), (3, 0, 0), (1, 0, 1)}  # halves with only rubble left
CARS = ("car_yellow",) * 5 + ("car_old", "car_old_cream", "car_wagon", "car_black", "truck_cargo")
PARKED = ("car_old", "car_old_cream", "car_wagon", "car_black", "car_blue", "car_white", "car_yellow")
PI = math.pi


def build(g):
    rng = random.Random(1977)
    I = g.IDX
    for things in (g.blocks, g.surfaces, g.corners, g.objects, g.taken, g.cars, g.bays, g.bay_spots, g.rd, g.city_roads, g.door_front):
        things.clear()
    g.WALKABLE.update(g.tile(I[n]) for n in ("sidewalk_worn", "quay_stone", "lot_rubble", "grass_dead"))
    g.DECOR.update(json.loads((g.ROOT / "assets/defs/newyork.json").read_text())["objects"])
    for r in ROOFS:
        g.ROOFS[r] = False
        g.roof_tops[g.tile(I[r])] = r
    x0, x1, z0, z1 = AVENUES[0], AVENUES[-1], STREETS[0], STREETS[-1]
    near_water = lambda x, z: min(x - x0, x1 - x, z - z0, z1 - z) + QUAY  # 0: the outermost ring of land

    for x in range(x0, x1 + 1):
        for z in range(z0, z1 + 1):
            if x in AVENUES or z in STREETS:
                g.rd[(x, z)] = False
    for x in range(PIER_X[0] - 9, x1 + QUAY + 4):  # ground, and the sea around it
        for z in range(z0 - QUAY - 3, z1 + QUAY + 4):
            if (x, z) in g.rd:
                conn = g.conn_all(x, z)
                g.lay_road(x, z, conn, any(len(g.conn_all(*n)) >= 3 for n in g.nb4((x, z)) if n in g.rd))
            elif z in PIER_Z and PIER_X[0] <= x <= PIER_X[1]:
                g.ground(x, z, I["planks"], 1)
            elif near_water(x, z) < 0:
                g.ground(x, z, I["water_harbour"])
            else:
                g.ground(x, z, I["quay_stone" if near_water(x, z) < QUAY - 1 else "sidewalk_worn"])

    def wall_stack(x, z, height, front, wall, roof):
        for lvl in range(1, height + 1):
            g.box(x, z, 1, roof, front if lvl == 1 else wall, lvl)

    roofs = []  # (x0, z0, width, height) of each building
    open_lots, park_cells = [], []
    last = None
    for i, a in enumerate(AVENUES[:-1]):
        for j, s in enumerate(STREETS[:-1]):
            if (i, j) in PARKS:
                for x in range(a + 2, a + 8):
                    for z in range(s + 2, s + 5):
                        g.ground(x, z, I["grass_dead"])
                        park_cells.append((x, z))
                continue
            for half in (0, 1):
                bx, bz = a + 2 + 3 * half, s + 2
                cells = [(x, z) for x in range(bx, bx + 3) for z in range(bz, bz + 3)]
                if (i, j, half) in LOTS:
                    for c in cells:
                        g.ground(*c, I["lot_rubble"])
                    open_lots.append((bx, bz))
                    continue
                middle = 1 - abs(i - 1.5) / 4 - abs(j - 3) / 7  # tallest in the middle
                height = max(2, min(6, round(1.5 + 4 * middle + rng.uniform(-1.2, 1.2))))
                wall = rng.choice([w for w in WALLS if w != last])
                last, roof = wall, rng.choice(ROOFS)
                kind, front, sign, side = SPECIAL.get((i, j, half), (None, rng.choice(FRONTS), None, None))
                if kind == "church":
                    wall, roof, height = "wall_chapel", "roof_ny", 2
                room, door = (bx + 1, bz + 1), None
                if kind:
                    door = (bx + 1, bz if side == "n" else bz + 2)
                    step = -1 if side == "n" else 1
                    g.door_front.add((door[0], door[1] + step))
                for x, z in cells:
                    g.ground(x, z, I["sidewalk_worn"])
                    wall_stack(x, z, height, front, wall, roof)
                    if (x, z) in (room, door):
                        del g.blocks[(x, 1, z)]
                    elif (x, z) == room:
                        for lvl in range(1, height):  # nobody ever sees the inside
                            del g.blocks[(x, lvl, z)]
                if kind == "church":
                    g.box(*door, 2, "roof_church_cross", "wall_chapel_tower", 2)
                    g.ground(*room, I["planks"])
                    g.ground(*door, I["planks"])
                if kind == "garage":
                    for c in (door, room):
                        g.ground(*c, I["garage_floor"], surface="Garage")
                    for x in (door[0] - 1, door[0] + 1):
                        faces = list(g.blocks[(x, 1, door[1])][0])
                        faces["nesw".index(side) + 1] = g.tile(I["wall_garage_door"])
                        g.blocks[(x, 1, door[1])] = (faces, "true")
                if sign:
                    g.obj(room[0] + 0.5, room[1] + 0.5, sign, 0.4, angle=0.0, lift=0.02)
                    print(f"  {kind} at {door}")
                if kind != "church":
                    roofs.append((bx, bz, 3, height))
                else:
                    assert g.top(*door) == g.tile(I["planks"])

    # the police station's two cars, then parking bays along the curbs with what people drive here
    def bay(x, z, dx, dz, sprite=None):
        px, pz, angle = x + 0.5 + dx * g.CURB, z + 0.5 + dz * g.CURB, 0.0 if dx else 1.5708
        g.bay_spots.append((px, pz, angle))
        g.bays.append(f"        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {angle}, size: ({g.BAY[0]}, {g.BAY[1]})),")
        if sprite:
            turn = angle + rng.choice((0.0, 3.14159))
            g.cars.append(f'        (pos: ({px:.3f}, 1.0, {pz:.3f}), angle: {turn:.5f}, sprite: "{sprite}", parked: true),')

    for i, a in enumerate(AVENUES[:-1]):
        for j, s in enumerate(STREETS[:-1]):
            for k in (2, 4, 5, 7):
                for z, dz in ((s + 1, -1), (s + 5, 1)):
                    here = SPECIAL.get((i, j, k // 5), (None,) * 4)
                    if here[0] == "police" and dz == (-1 if here[3] == "n" else 1):
                        bay(a + k, z, 0, dz, "police_car")
                    elif rng.random() < 0.5:
                        bay(a + k, z, 0, dz, rng.choice(PARKED) if rng.random() < 0.45 else None)
            for k in (2, 4):
                for x, dx in ((a + 1, -1), (a + 8, 1)):
                    if rng.random() < 0.4:
                        bay(x, s + k, dx, 0, rng.choice(PARKED) if rng.random() < 0.45 else None)

    # street lights, bare trees on the corners, traffic: mostly cabs
    for c in sorted(g.rd):
        g.lamp(*c)
        conn = set(g.conn_all(*c))
        if conn in ({"n", "s"}, {"e", "w"}) and rng.random() < 0.05:
            way = rng.choice((1, -1))
            along = conn == {"n", "s"}
            x, z = c[0] + 0.5 + (0.19 * way if along else 0), c[1] + 0.5 + (0 if along else 0.19 * way)
            angle = (0.0 if way > 0 else 3.14159) if along else 1.5708 * way
            g.cars.append(f'        (pos: ({x:.3f}, 1.0, {z:.3f}), angle: {angle}, sprite: "{rng.choice(CARS)}", parked: false),')
    # posts for the pier: lamps at its root and end
    for x in (PIER_X[0] + 1, PIER_X[1]):
        for z, angle in ((PIER_Z[0] + 0.07, 0.0), (PIER_Z[1] + 0.93, PI)):
            g.obj(x + 0.5, z, "street_light", 0.5, angle=angle + PI, lift=0.6, radius=0.04, trunk=0.015)
    g.obj(PIER_X[0] + 0.7, PIER_Z[1], "ferry_dock", 0.6, angle=-PI / 2, lift=0.02)

    put = lambda name, x, z, angle=None, **k: g.decorate(x, z, name, rng.randrange(4) * PI / 2 if angle is None else angle, **k)

    for x, z in park_cells:  # Tompkins Square, more or less
        if rng.random() < 0.55:
            put("tree_bare", x + rng.uniform(0.3, 0.7), z + rng.uniform(0.3, 0.7), rng.uniform(0, 6.28))
        elif rng.random() < 0.3:
            put("bench", x + 0.5, z + 0.5)
        elif rng.random() < 0.3:
            put(rng.choice(("trash_bags", "crates", "burn_barrel")), x + 0.5, z + 0.5)
    for bx, bz in open_lots:
        for u in range(3):  # a fence along the street, one length of it gone
            for z, side in ((bz, "n"), (bz + 2, "s")):
                if u != 1 or rng.random() < 0.3:
                    g.edge_obj(bx + u, z, side, "fence_chain", 1.0, 0.125)
        put("burn_barrel", bx + 1.5, bz + 1.5)
        for name in ("trash_bags", "crates", "trash_bags", "tree_bare", "wrecked_car", "trash_bags"):
            for _ in range(8):
                if put(name, bx + rng.uniform(0.4, 2.6), bz + rng.uniform(0.5, 2.5), rng.uniform(0, 6.28)):
                    break
    # subway stairs on a few corners, along the buildings
    for i, j in ((0, 3), (2, 2), (3, 5), (1, 6)):
        x, z = AVENUES[i] + 1.5, STREETS[j] + 3.0
        assert g.decorate(x + 0.18, z, "subway_entrance", 0.0), f"no room for the subway at {(x, z)}"
    # rubbish night never ended: against the walls and at the curbs of every block
    for i, a in enumerate(AVENUES[:-1]):
        for j, s in enumerate(STREETS[:-1]):
            put("tree_bare", a + 1.5, s + 1.5, rng.uniform(0, 6.28)) if rng.random() < 0.5 else None
            put("hydrant", a + 8.6, s + 5.6) if rng.random() < 0.5 else None
            for _ in range(rng.randint(3, 6)):
                name = rng.choice(("trash_bags", "trash_bags", "trash_bags", "crates", "trash_can_full", "newspaper_box", "mailbox", "dumpster", "burn_barrel"))
                north = rng.random() < 0.5
                z = s + (1.72 if north else 5.28)  # against the front of the buildings
                put(name, a + rng.uniform(1.4, 8.6), z, 0.0 if north else PI)
    for i, j, dx in ((0, 1, 4.5), (1, 3, 4.5), (2, 5, 4.5), (3, 2, 4.5)):  # phones: the Ma Bell kind
        x, z = AVENUES[i] + dx, STREETS[j] + 1.72
        g.obj(x, z, "phone_booth", 0.3, angle=PI, lift=0.05, radius=0.12)
    for x in AVENUES:  # manholes in the middle of the crossings: src/newyork.rs lets them steam
        for z in STREETS:
            if rng.random() < 0.45:
                g.obj(x + 0.5, z + 0.5, "manhole", 0.3, angle=0.0, lift=0.012)

    for bx, bz, w, h in roofs:  # a water tank on nearly every roof
        y = h + 1.0
        for name, n in (("water_tank", rng.random() < 0.6), ("roof_hatch", True), ("aircon_unit", rng.random() < 0.5), ("antenna", rng.random() < 0.6), ("roof_vent", 2)):
            for _ in range(int(n)):
                for _ in range(6):
                    if put(name, bx + rng.uniform(0.4, w - 0.4), bz + rng.uniform(0.4, 2.6), y=y):
                        break

    spots = [(x, z) for (x, y, z) in g.blocks if y == 0 and g.top(x, z) in g.WALKABLE and (x, 1, z) not in g.blocks and near_water(x, z) >= 0]
    for sprite, where in (("gun_shotgun", "lot"), ("gun_pistol", "lot"), ("ammo", "lot"), ("ammo", ""), ("cash", "lot"), ("cash", ""), ("cash", ""),
                          ("health_pack", ""), ("health_pack", "park"), ("armor_vest", "park"), ("pill", "park"), ("pill", ""), ("gun_smg", "quay")):
        ok = {"lot": lambda c: g.top(*c) == g.tile(I["lot_rubble"]), "park": lambda c: c in park_cells,
              "quay": lambda c: near_water(*c) == 0, "": lambda c: True}[where]
        for _ in range(200):
            c = rng.choice([c for c in spots if ok(c)])
            x, z = c[0] + rng.uniform(0.2, 0.8), c[1] + rng.uniform(0.2, 0.8)
            if g.ground_ok(x, z) and all(math.hypot(tx - x, tz - z) > 0.15 + tf for tx, ty, tz, tf in g.taken if ty < 1.5):
                g.obj(x, z, sprite, g.PICKUP, angle=0.6)
                break
        else:
            raise AssertionError(f"no room for {sprite}")

    g.border_roofs()
    n = sum('parked: false' in c for c in g.cars)
    assert n >= 10 and not [c for c in g.rd if (c[0], 1, c[1]) in g.blocks], "New York's traffic and roads"
    g.write_map("newyork.ron")
    print("New York:", {k: v for k, v in sorted(g.decor_count.items()) if k in ("trash_bags", "burn_barrel", "crates", "tree_bare", "wrecked_car", "subway_entrance")}, f"{n} cars driving")

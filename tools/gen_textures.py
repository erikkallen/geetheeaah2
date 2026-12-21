"""Generate simple top-down textures into assets/textures.

Sprites face up (north): cars 32x64, trucks 40x96, motorbikes 16x40, people 32x32 (dead 48x48), pickups and blood 64x64.
Tiles and map objects (trees, lamps, phones) are 128x128; tiles are seamless.
Usage: python3 tools/gen_textures.py [out_dir] [preview.png]
"""
import random, sys
from pathlib import Path
from PIL import Image, ImageDraw

OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent.parent / "assets/textures"
OUT.mkdir(parents=True, exist_ok=True)
S = 4  # supersample factor for smooth edges
random.seed(7)


def save(img, name, size):
    img.resize(size, Image.LANCZOS).save(OUT / f"{name}.png")


def canvas(w, h):
    img = Image.new("RGBA", (w * S, h * S), (0, 0, 0, 0))
    return img, ImageDraw.Draw(img)


def noise_tile(base, var, n):
    img = Image.new("RGBA", (T, T), base)
    px = img.load()
    for _ in range(n):
        d = random.randint(-var, var)
        px[random.randrange(T), random.randrange(T)] = tuple(max(0, min(255, v + d)) for v in base[:3]) + (255,)
    return img


# --- tiles (T x T, no supersampling so they stay seamless) ---
# Scale: cars are 32px wide, a lane is 48px, a road tile is 16px sidewalk + 96px road + 16px sidewalk.
T, M = 128, 16  # tile size, sidewalk margin on road tiles
LINE = (235, 235, 235, 255)

grass = noise_tile((76, 140, 60, 255), 22, 8000)
px = grass.load()
for _ in range(400):  # blades
    x, y = random.randrange(T), random.randrange(T)
    px[x, y] = px[x, (y + 1) % T] = (52, 110, 42, 255)
grass.save(OUT / "grass.png")

water = noise_tile((48, 110, 180, 255), 10, 4000)
d = ImageDraw.Draw(water)
for _ in range(14):  # wave highlights, wrap horizontally
    x, y = random.randrange(T), random.randrange(T)
    for o in (0, -T):
        d.line([(x + o, y), (x + o + 10, y)], fill=(130, 180, 230, 255), width=2)
water.save(OUT / "water.png")

sidewalk = noise_tile((170, 168, 160, 255), 12, 4000)
d = ImageDraw.Draw(sidewalk)
for i in range(0, T, 32):  # 32px slabs; seam on top/left edge only so tiling stays even
    d.line([(0, i), (T - 1, i)], fill=(130, 128, 122, 255))
    d.line([(i, 0), (i, T - 1)], fill=(130, 128, 122, 255))
sidewalk.save(OUT / "sidewalk.png")

road = noise_tile((62, 62, 66, 255), 10, 5000)
road.save(OUT / "road.png")

# road autotiles: road_<dirs>.png, dirs = which edges connect (n,e,s,w).
# Sidewalk margin, 2px curb, dashed centre line (none at 3+/4-way junctions).
DIRS = {"n": (0, -1), "e": (1, 0), "s": (0, 1), "w": (-1, 0)}
LO, HI, C = M, T - M - 1, T // 2  # road spans LO..HI, centre line at C-1..C


def road_tile(conn):
    tile = sidewalk.copy()
    def inside(x, y):
        if LO <= x <= HI and LO <= y <= HI:
            return True
        return LO <= x <= HI and ("n" in conn and y < LO or "s" in conn and y > HI) or \
               LO <= y <= HI and ("w" in conn and x < LO or "e" in conn and x > HI)
    tp, rp = tile.load(), road.load()
    for y in range(T):
        for x in range(T):
            if inside(x, y):
                curb = any(0 <= x + dx * k < T and 0 <= y + dy * k < T and not inside(x + dx * k, y + dy * k)
                           for dx, dy in DIRS.values() for k in (1, 2))
                tp[x, y] = (200, 198, 190, 255) if curb else rp[x, y]
    if len(conn) <= 2:
        for k in conn:  # dashes 8 on / 8 off from centre to edge; T % 16 == 0 keeps them aligned across tiles
            dx, dy = DIRS[k]
            for i in range(C):
                if i % 16 < 8:
                    x = C + dx * i - (dx < 0)
                    y = C + dy * i - (dy < 0)
                    for w in (-1, 0):
                        tp[x + (w if dy else 0), y + (w if dx else 0)] = LINE
    return tile


for mask in range(1, 16):
    conn = "".join(k for i, k in enumerate("nesw") if mask >> i & 1)
    road_tile(conn).save(OUT / f"road_{conn}.png")

cross = road_tile("ns")  # zebra crossing on a north-south road (pedestrians walk east-west)
d = ImageDraw.Draw(cross)
for x in range(LO + 6, HI - 6, 14):
    d.rectangle([x, C - 20, x + 7, C + 19], fill=LINE)
cross.save(OUT / "crosswalk_ns.png")
cross.rotate(90).save(OUT / "crosswalk_ew.png")


# --- building faces (T x T, one per block level; image top is up) ---
def wall(name, base, var, door=False, bricks=False):
    img = noise_tile(base, var, 3000)
    d = ImageDraw.Draw(img)
    if bricks:
        mortar = tuple(int(c * 0.75) for c in base[:3])
        for row, y in enumerate(range(0, T, 8)):
            d.line([(0, y), (T - 1, y)], fill=mortar)
            for x in range((row % 2) * 8, T, 16):
                d.line([(x, y), (x, y + 7)], fill=mortar)
    d.line([(0, T - 1), (T - 1, T - 1)], fill=tuple(int(c * 0.6) for c in base[:3]), width=3)  # floor line
    glass, frame = (70, 100, 130), (235, 235, 230)
    wins = [(20, 24), (76, 24)] if door else [(20, 24), (76, 24), (20, 72), (76, 72)]
    for x, y in wins:
        d.rectangle([x - 2, y - 2, x + 33, y + 33], fill=frame)
        d.rectangle([x, y, x + 31, y + 31], fill=glass)
        d.line([(x + 16, y), (x + 16, y + 31)], fill=frame, width=2)
        d.line([(x + 6, y + 4), (x + 12, y + 4)], fill=(150, 180, 210), width=2)  # glint
    if door:
        d.rectangle([46, 70, 81, T - 1], fill=(90, 60, 40), outline=(60, 40, 25), width=2)
        d.ellipse([72, 98, 76, 102], fill=(220, 190, 80))
    img.save(OUT / f"{name}.png")


wall("wall_concrete", (196, 186, 166, 255), 8)
wall("wall_concrete_door", (196, 186, 166, 255), 8, door=True)
wall("wall_brick", (160, 80, 60, 255), 14, bricks=True)
wall("wall_brick_door", (160, 80, 60, 255), 14, door=True, bricks=True)

roof = noise_tile((110, 110, 115, 255), 18, 9000)  # flat gravel roof, seamless
roof.save(OUT / "roof.png")


# --- cars (32x64, facing up) ---
def car(name, body, roof=None):
    w, h = 32 * S, 64 * S
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    dark = tuple(int(c * 0.6) for c in body)
    roof = roof or tuple(min(255, int(c * 1.1)) for c in body)
    for wx in (3 * S, 25 * S):  # wheels
        for wy in (12 * S, 44 * S):
            d.rounded_rectangle([wx, wy, wx + 4 * S, wy + 10 * S], S, fill=(25, 25, 25))
    d.rounded_rectangle([5 * S, 3 * S, 27 * S, 61 * S], 6 * S, fill=body, outline=dark, width=S)
    d.rounded_rectangle([8 * S, 17 * S, 24 * S, 23 * S], 2 * S, fill=(40, 55, 75))  # windshield
    d.rounded_rectangle([8 * S, 23 * S, 24 * S, 44 * S], 2 * S, fill=roof)
    d.rounded_rectangle([8 * S, 44 * S, 24 * S, 49 * S], 2 * S, fill=(40, 55, 75))  # rear window
    for hx in (7 * S, 21 * S):
        d.ellipse([hx, 4 * S, hx + 4 * S, 6 * S], fill=(255, 245, 190))  # headlights
        d.rectangle([hx, 58 * S, hx + 4 * S, 59 * S], fill=(200, 30, 30))  # taillights
    save(img, name, (32, 64))


car("car_red", (200, 40, 40))
car("car_blue", (40, 80, 190))
car("car_yellow", (230, 190, 40))  # taxi-ish
car("car_white", (230, 230, 230))
car("car_black", (45, 45, 50), roof=(70, 70, 78))


# --- people (32x32, facing up) ---
def person_frame(shirt, hair, skin, cap, step):
    """One frame; step -1..1 moves the left foot forward/back, right foot and arms opposite."""
    w = 32 * S
    img = Image.new("RGBA", (w, w), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    for fx, sgn in ((11, -1), (17, 1)):  # shoes, under the body
        fy = 15 + sgn * step * 5
        d.ellipse([fx * S, fy * S, (fx + 4) * S, (fy + 6) * S], fill=(35, 30, 30))
    for ax, sgn in ((6, 1), (22, -1)):  # arms swing against the feet
        ay = sgn * step * 2
        d.ellipse([ax * S, (13 + ay) * S, (ax + 4) * S, (21 + ay) * S], fill=shirt)
        d.ellipse([ax * S, (9 + ay) * S, (ax + 4) * S, (13 + ay) * S], fill=skin)
    d.ellipse([8 * S, 12 * S, 24 * S, 22 * S], fill=shirt, outline=tuple(int(c * 0.6) for c in shirt), width=S)
    d.ellipse([11 * S, 10 * S, 21 * S, 20 * S], fill=skin)  # head
    d.chord([11 * S, 10 * S, 21 * S, 20 * S], 0, 180, fill=hair)  # hair on back half
    if cap:
        d.ellipse([11 * S, 10 * S, 21 * S, 20 * S], fill=cap)
        d.ellipse([13 * S, 7 * S, 19 * S, 13 * S], fill=tuple(int(c * 0.7) for c in cap))  # visor
    return img.resize((32, 32), Image.LANCZOS)


WALK = (0, 1, 0, -1)  # frame order of the walk cycle: pass, left forward, pass, right forward


def person(name, shirt, hair, skin=(230, 190, 150), cap=None):
    """<name>.png = idle frame; <name>_walk.png = 4 frames of 32x32 side by side (128x32)."""
    person_frame(shirt, hair, skin, cap, 0).save(OUT / f"{name}.png")
    sheet = Image.new("RGBA", (32 * len(WALK), 32), (0, 0, 0, 0))
    for i, step in enumerate(WALK):
        sheet.paste(person_frame(shirt, hair, skin, cap, step), (32 * i, 0))
    sheet.save(OUT / f"{name}_walk.png")
    dead(name, shirt, hair, skin, cap)


BLOOD, BLOOD_DARK = (130, 10, 12), (85, 5, 8)


def blood_pool(d, rng, cx, cy, r, scale=S):
    """Irregular splat of overlapping blobs around (cx, cy), radius ~r; dark rim, wet centre."""
    blobs = [(cx + rng.uniform(-r, r) * 0.6, cy + rng.uniform(-r, r) * 0.6, r * rng.uniform(0.35, 0.6)) for _ in range(9)]
    blobs += [(cx + rng.uniform(-r, r), cy + rng.uniform(-r, r), r * rng.uniform(0.06, 0.12)) for _ in range(7)]  # droplets
    for grow, col in ((1, BLOOD_DARK), (0.8, BLOOD)):
        for x, y, br in blobs:
            br *= grow
            d.ellipse([(x - br) * scale, (y - br) * scale, (x + br) * scale, (y + br) * scale], fill=col)
    x, y, br = blobs[0]
    d.ellipse([(x - br * 0.3) * scale, (y - br * 0.4) * scale, x * scale, (y - br * 0.1) * scale], fill=(175, 40, 40))  # shine


def dead(name, shirt, hair, skin, cap):
    """<name>_dead.png (48x48): run over and splayed flat on a blood pool, a tyre print across."""
    rng = random.Random(name)  # own stream: doesn't shift the tiles' noise
    img, d = canvas(48, 48)
    blood_pool(d, rng, 24, 25, 15)
    dark = tuple(int(c * 0.6) for c in shirt)
    limbs = ((16, 18, 5, 10), (32, 18, 43, 13), (19, 30, 12, 43), (29, 30, 38, 41))  # arms out, legs apart
    for i, (x0, y0, x1, y1) in enumerate(limbs):
        d.line([(x0 * S, y0 * S), (x1 * S, y1 * S)], fill=shirt if i < 2 else (50, 50, 70), width=4 * S)
        hx, hy = x1, y1
        d.ellipse([(hx - 2) * S, (hy - 2) * S, (hx + 2) * S, (hy + 2) * S], fill=skin if i < 2 else (35, 30, 30))
    d.ellipse([13 * S, 17 * S, 35 * S, 31 * S], fill=shirt, outline=dark, width=S)  # torso, flattened wide
    d.ellipse([27 * S, 7 * S, 37 * S, 16 * S], fill=skin)  # head lolled to the side
    d.chord([27 * S, 7 * S, 37 * S, 16 * S], 200, 20, fill=cap or hair)
    for y in range(4, 46, 4):  # bloody tyre print across the body
        d.rectangle([(9 + y // 6) * S, y * S, (16 + y // 6) * S, (y + 2) * S], fill=(70, 4, 6, 190))
    save(img, f"{name}_dead", (48, 48))


person("player", (30, 160, 90), (40, 30, 20), cap=(220, 60, 40))
person("person_1", (60, 90, 200), (50, 35, 20))
person("person_2", (200, 70, 140), (230, 200, 90), skin=(245, 210, 180))
person("person_3", (240, 160, 40), (20, 20, 20), skin=(150, 100, 70))
person("person_4", (120, 120, 120), (110, 60, 30), skin=(200, 150, 110))
person("person_5", (150, 50, 50), (200, 200, 200), skin=(235, 195, 160))


# --- trees (T x T, transparent background; for map blocks with alpha mask) ---
def tree(name, leaf, pine=False):
    w = T * S
    dark, light = tuple(int(c * 0.7) for c in leaf), tuple(min(255, int(c * 1.25)) for c in leaf)
    top = Image.new("RGBA", (w, w), (0, 0, 0, 0))  # seen from above: canopy
    d = ImageDraw.Draw(top)
    if pine:  # star of overlapping branch layers
        for r, col in ((60, dark), (44, leaf), (26, light)):
            d.regular_polygon((w / 2, w / 2, r * S), 8, rotation=22.5 * (r % 2), fill=col)
    else:
        for cx, cy, r in ((64, 64, 56), (44, 50, 30), (84, 52, 28), (60, 86, 30), (86, 80, 26)):
            d.ellipse([(cx - r) * S, (cy - r) * S, (cx + r) * S, (cy + r) * S], fill=dark)
        for cx, cy, r in ((52, 50, 22), (80, 56, 20), (62, 78, 22)):
            d.ellipse([(cx - r) * S, (cy - r) * S, (cx + r) * S, (cy + r) * S], fill=leaf)
        for cx, cy, r in ((48, 44, 9), (76, 50, 8), (58, 72, 9)):
            d.ellipse([(cx - r) * S, (cy - r) * S, (cx + r) * S, (cy + r) * S], fill=light)
    top.resize((T, T), Image.LANCZOS).save(OUT / f"{name}_top.png")

    side = Image.new("RGBA", (w, w), (0, 0, 0, 0))  # seen from the side: trunk + crown
    d = ImageDraw.Draw(side)
    d.rectangle([58 * S, 80 * S, 70 * S, (T - 1) * S], fill=(100, 70, 45))
    if pine:
        for y0, half, col in ((40, 46, dark), (14, 36, leaf), (-6, 24, light)):
            d.polygon([(64 * S, (y0 + 4) * S), ((64 - half) * S, (y0 + 64) * S), ((64 + half) * S, (y0 + 64) * S)], fill=col)
    else:
        d.ellipse([10 * S, 6 * S, 118 * S, 96 * S], fill=dark)
        d.ellipse([24 * S, 14 * S, 96 * S, 74 * S], fill=leaf)
        d.ellipse([34 * S, 20 * S, 60 * S, 40 * S], fill=light)
    side.resize((T, T), Image.LANCZOS).save(OUT / f"{name}_side.png")


tree("tree", (70, 140, 55))
tree("pine", (40, 105, 60), pine=True)


# --- vehicles (facing up, 32px = one car width) ---
GLASS, TYRE = (40, 55, 75), (25, 25, 25)


def r(d, box, rad=0, **kw):  # rounded rect in unscaled pixels
    d.rounded_rectangle([v * S for v in box], rad * S, **kw)


def lights(d, xs, front, back, w=4):
    for hx in xs:
        r(d, (hx, front, hx + w, front + 2), 1, fill=(255, 245, 190))
        r(d, (hx, back, hx + w, back + 1), fill=(200, 30, 30))


def truck(name, cab, box):  # 40x96: cab in front, cargo box behind
    img, d = canvas(40, 96)
    for wx in (2, 34):
        for wy in (10, 58, 72, 84):
            r(d, (wx, wy, wx + 4, wy + 9), 1, fill=TYRE)
    r(d, (5, 2, 35, 26), 5, fill=cab, outline=tuple(int(c * 0.6) for c in cab), width=1)
    r(d, (8, 6, 32, 12), 2, fill=GLASS)
    r(d, (3, 28, 37, 94), 1, fill=box, outline=tuple(int(c * 0.7) for c in box), width=1)
    for y in range(34, 92, 8):  # roof ribs
        d.line([(5 * S, y * S), (35 * S, y * S)], fill=tuple(int(c * 0.85) for c in box), width=S)
    lights(d, (7, 29), 2, 93)
    save(img, name, (40, 96))


def sports(name, body):  # 32x64: low, wide, long bonnet, racing stripes
    img, d = canvas(32, 64)
    for wx in (2, 26):
        for wy in (10, 44):
            r(d, (wx, wy, wx + 4, wy + 11), 1, fill=TYRE)
    d.polygon([(v[0] * S, v[1] * S) for v in ((10, 2), (22, 2), (28, 12), (28, 58), (24, 62), (8, 62), (4, 58), (4, 12))],
              fill=body, outline=tuple(int(c * 0.6) for c in body))
    r(d, (8, 24, 24, 32), 3, fill=GLASS)
    r(d, (9, 32, 23, 44), 2, fill=tuple(int(c * 0.8) for c in body))
    r(d, (9, 44, 23, 48), 1, fill=GLASS)
    for sx in (13, 17):  # stripes
        d.rectangle([sx * S, 2 * S, (sx + 2) * S, 24 * S], fill=(240, 240, 240))
        d.rectangle([sx * S, 48 * S, (sx + 2) * S, 62 * S], fill=(240, 240, 240))
    r(d, (6, 59, 26, 61), fill=(30, 30, 30))  # spoiler
    lights(d, (6, 22), 3, 57)
    save(img, name, (32, 64))


def old_car(name, body):  # 32x64: round fenders, chrome bumpers, split windshield
    img, d = canvas(32, 64)
    for wx in (2, 26):
        for wy in (12, 44):
            r(d, (wx, wy, wx + 4, wy + 9), 2, fill=TYRE)
    for fy in (8, 40):  # fenders bulge over the wheels
        d.ellipse([3 * S, fy * S, 29 * S, (fy + 18) * S], fill=body)
    r(d, (6, 3, 26, 61), 8, fill=body, outline=tuple(int(c * 0.6) for c in body), width=S)
    r(d, (8, 20, 15, 26), 2, fill=GLASS)
    r(d, (17, 20, 24, 26), 2, fill=GLASS)
    r(d, (8, 26, 24, 42), 4, fill=tuple(min(255, int(c * 1.15)) for c in body))
    r(d, (9, 42, 23, 46), 2, fill=GLASS)
    for y in (1, 61):
        r(d, (5, y, 27, y + 2), 1, fill=(205, 210, 215))  # chrome bumpers
    for hx in (7, 21):
        d.ellipse([hx * S, 4 * S, (hx + 4) * S, 8 * S], fill=(255, 245, 190))
    save(img, name, (32, 64))


def motorbike(name, body):  # 16x40: two wheels in line, tank, seat, handlebar
    img, d = canvas(16, 40)
    r(d, (6, 1, 10, 11), 2, fill=TYRE)
    r(d, (6, 29, 10, 39), 2, fill=TYRE)
    d.line([(1 * S, 10 * S), (15 * S, 10 * S)], fill=(60, 60, 60), width=2 * S)  # handlebar
    for gx in (0, 13):
        r(d, (gx, 9, gx + 3, 11), 1, fill=(20, 20, 20))
    d.ellipse([4 * S, 11 * S, 12 * S, 21 * S], fill=body, outline=tuple(int(c * 0.6) for c in body))  # tank
    r(d, (5, 20, 11, 31), 2, fill=(30, 28, 28))  # seat
    d.ellipse([6 * S, 3 * S, 10 * S, 6 * S], fill=(255, 245, 190))
    r(d, (6, 32, 10, 33), fill=(200, 30, 30))
    save(img, name, (16, 40))


truck("truck_cargo", (230, 230, 230), (190, 120, 50))
truck("truck_blue", (40, 80, 190), (200, 200, 205))
sports("car_sport", (220, 30, 30))
sports("car_sport_yellow", (240, 200, 20))
old_car("car_old", (120, 170, 160))
old_car("car_old_cream", (225, 210, 170))
motorbike("motorbike", (30, 30, 35))
motorbike("motorbike_red", (200, 40, 40))


# --- map objects (T x T top views, transparent, like tree_top) ---
def obj(draw, name, px=T):
    img, d = canvas(px, px)
    draw(d)
    save(img, name, (px, px))


def phone_booth(d):  # square booth roof: red with a white phone sign, door on the south side
    r(d, (20, 20, 108, 108), 6, fill=(150, 20, 20))
    r(d, (26, 26, 102, 102), 4, fill=(200, 35, 35))
    r(d, (40, 104, 88, 112), 2, fill=GLASS)  # door glass peeks out
    r(d, (44, 54, 84, 74), 4, fill=(245, 245, 245))
    d.arc([50 * S, 50 * S, 78 * S, 68 * S], 200, 340, fill=(200, 35, 35), width=4 * S)  # handset
    for hx in (49, 73):
        r(d, (hx, 60, hx + 6, 66), 2, fill=(200, 35, 35))


def phone_pole(d):  # wall-mounted payphone hood, open on the south side
    d.pieslice([24 * S, 24 * S, 104 * S, 104 * S], 180, 360, fill=(60, 120, 200))
    d.pieslice([34 * S, 34 * S, 94 * S, 94 * S], 180, 360, fill=(80, 150, 230))
    r(d, (50, 50, 78, 64), 3, fill=(50, 50, 55))  # phone unit
    r(d, (54, 53, 74, 58), 1, fill=(160, 200, 160))  # display


def street_light(d):  # post at the centre (= object position), arm reaching north to the lamp head
    d.ellipse([40 * S, 4 * S, 88 * S, 52 * S], fill=(255, 230, 150, 50))  # glow
    d.ellipse([50 * S, 14 * S, 78 * S, 42 * S], fill=(255, 240, 180, 90))
    r(d, (60, 30, 68, 66), 3, fill=(70, 75, 80))  # arm
    r(d, (54, 16, 74, 40), 6, fill=(60, 65, 70), outline=(40, 42, 45), width=1)
    r(d, (58, 20, 70, 36), 4, fill=(255, 240, 180))
    d.ellipse([58 * S, 58 * S, 70 * S, 70 * S], fill=(50, 52, 56))  # post top


def double_light(d):  # two heads on a T-bar over a median
    r(d, (24, 60, 104, 68), 3, fill=(70, 75, 80))
    for hx in (14, 94):
        r(d, (hx, 52, hx + 20, 76), 6, fill=(60, 65, 70), outline=(40, 42, 45), width=1)
        r(d, (hx + 4, 56, hx + 16, 72), 4, fill=(255, 240, 180))
    d.ellipse([58 * S, 58 * S, 70 * S, 70 * S], fill=(50, 52, 56))


obj(phone_booth, "phone_booth")
obj(phone_pole, "phone_pole")
obj(street_light, "street_light")
obj(double_light, "street_light_double")


# --- pickups (64x64, on the ground; gun points up) ---
METAL, DARK, WOOD = (90, 95, 100), (35, 37, 40), (130, 85, 50)


def pickup(draw, name):
    img, d = canvas(64, 64)
    d.ellipse([4 * S, 4 * S, 60 * S, 60 * S], fill=(255, 220, 60, 70))  # glow so it reads as an item
    draw(d)
    save(img, name, (64, 64))


def pistol(d):
    r(d, (29, 10, 35, 40), 1, fill=METAL, outline=DARK, width=1)  # slide
    r(d, (27, 36, 37, 54), 2, fill=DARK)  # grip
    d.ellipse([30 * S, 36 * S, 38 * S, 44 * S], outline=DARK, width=S)  # trigger guard


def shotgun(d):
    r(d, (30, 4, 34, 34), 1, fill=METAL, outline=DARK, width=1)  # barrel
    r(d, (29, 14, 35, 26), 1, fill=WOOD)  # pump
    r(d, (28, 32, 36, 42), 1, fill=DARK)  # receiver
    d.polygon([(v[0] * S, v[1] * S) for v in ((28, 42), (36, 42), (38, 60), (26, 60))], fill=WOOD)  # stock


def smg(d):
    r(d, (30, 8, 34, 20), 1, fill=METAL)  # barrel
    r(d, (27, 18, 37, 40), 2, fill=DARK, outline=METAL, width=1)
    r(d, (37, 22, 47, 27), 1, fill=DARK)  # side magazine
    r(d, (29, 40, 35, 52), 1, fill=METAL)  # wire stock
    d.line([(26 * S, 52 * S), (38 * S, 52 * S)], fill=METAL, width=2 * S)


def ammo(d):
    r(d, (18, 20, 46, 44), 3, fill=(80, 100, 50), outline=(50, 65, 30), width=1)
    r(d, (22, 28, 42, 36), 1, fill=(220, 190, 70))
    for bx in (25, 30, 35):
        r(d, (bx, 29, bx + 3, 35), 1, fill=(180, 120, 40))


pickup(pistol, "gun_pistol")
pickup(shotgun, "gun_shotgun")
pickup(smg, "gun_smg")
pickup(ammo, "ammo")


# --- blood pools (64x64, flat on the ground) ---
for i in range(1, 4):
    img, d = canvas(64, 64)
    blood_pool(d, random.Random(f"blood{i}"), 32, 32, 14 + 4 * i)
    save(img, f"blood_{i}", (64, 64))


# --- coast and marina (appended last so earlier textures keep their noise) ---
sand = noise_tile((222, 200, 150, 255), 14, 6000)
sand.save(OUT / "sand.png")

planks = noise_tile((150, 105, 65, 255), 12, 5000)  # boards run north-south; seams wrap so it tiles
d = ImageDraw.Draw(planks)
for i, x in enumerate(range(0, T, 16)):
    d.line([(x, 0), (x, T - 1)], fill=(90, 60, 35))
    y = (i * 37) % T  # staggered board ends
    d.line([(x, y), (x + 15, y)], fill=(100, 68, 40))
    for nx in (x + 4, x + 11):  # nails
        planks.putpixel((nx, (y + 3) % T), (60, 55, 50, 255))
planks.save(OUT / "planks.png")


def boat(name, hull, deck, sail=False):  # 40x96, bow up
    img, d = canvas(40, 96)
    bow = [(20, 2), (32, 22), (35, 40), (35, 88), (31, 94), (9, 94), (5, 88), (5, 40), (8, 22)]
    d.polygon([(x * S, y * S) for x, y in bow], fill=hull, outline=tuple(int(c * 0.6) for c in hull))
    d.polygon([(x * S, y * S) for x, y in ((20, 8), (29, 24), (31, 40), (31, 86), (9, 86), (9, 40), (11, 24))], fill=deck)
    if sail:
        d.line([(20 * S, 20 * S), (20 * S, 80 * S)], fill=(90, 90, 95), width=2 * S)  # boom
        d.polygon([(20 * S, 22 * S), (31 * S, 70 * S), (20 * S, 78 * S)], fill=(245, 245, 240), outline=(200, 200, 200))
        d.ellipse([18 * S, 34 * S, 22 * S, 38 * S], fill=(70, 70, 75))  # mast
    else:
        r(d, (11, 40, 29, 60), 3, fill=(235, 235, 235), outline=(170, 170, 170), width=1)  # cabin
        r(d, (13, 42, 27, 48), 2, fill=GLASS)
        r(d, (14, 88, 26, 95), 1, fill=(40, 40, 45))  # outboard motor
    save(img, name, (40, 96))


boat("boat_motor", (240, 240, 245), (190, 150, 100))
boat("boat_motor_blue", (40, 80, 170), (220, 210, 190))
boat("boat_sail", (230, 230, 225), (170, 130, 90), sail=True)

# --- car damage: overlay, fire, explosion, wrecks, scorch mark ---
# Own random generator, so everything above stays byte-identical.
from PIL import ImageFilter  # noqa: E402

dmg = random.Random(42)


def layer(w, h):
    return Image.new("RGBA", (w * S, h * S), (0, 0, 0, 0))


def soft_blob(img, cx, cy, rad, colour, alpha, blur=0.4):
    """Composite a soft round blob (unscaled pixels) onto img."""
    blob = layer(img.width // S, img.height // S)
    ImageDraw.Draw(blob).ellipse([(cx - rad) * S, (cy - rad) * S, (cx + rad) * S, (cy + rad) * S], fill=colour + (alpha,))
    if blur:
        blob = blob.filter(ImageFilter.GaussianBlur(rad * S * blur))
    return Image.alpha_composite(img, blob)


def crack(d, x, y, length, rng, colour=(235, 240, 245, 230)):
    """A crack in glass: a jagged line with a couple of branches."""
    for _ in range(rng.randint(3, 5)):
        ang = rng.uniform(0, 6.283)
        px, py = x, y
        for _ in range(rng.randint(2, 4)):
            ang += rng.uniform(-0.6, 0.6)
            step = length * rng.uniform(0.3, 0.6)
            nx, ny = px + step * __import__("math").cos(ang), py + step * __import__("math").sin(ang)
            d.line([(px * S, py * S), (nx * S, ny * S)], fill=colour, width=max(1, S // 2))
            px, py = nx, ny


def car_damage():  # 32x64 overlay for any car: dents, cracked windscreen, scratches, soot
    img = layer(32, 64)
    for _ in range(9):  # soot smudges, mostly at the front (engine) and the wheel arches
        cx, cy = dmg.choice([(16, 8), (8, 14), (24, 14), (8, 48), (24, 48), (16, 30)])
        img = soft_blob(img, cx + dmg.uniform(-4, 4), cy + dmg.uniform(-4, 4), dmg.uniform(3, 6), (20, 18, 16), dmg.randint(70, 130))
    for _ in range(6):  # dents: a dark crescent with a light rim
        cx, cy, rad = dmg.uniform(7, 25), dmg.uniform(6, 58), dmg.uniform(2, 3.5)
        img = soft_blob(img, cx, cy, rad, (0, 0, 0), 90, blur=0.25)
        img = soft_blob(img, cx - 0.8, cy - 0.8, rad * 0.6, (255, 255, 255), 50, blur=0.3)
    d = ImageDraw.Draw(img)
    crack(d, 13, 20, 5, dmg)  # windscreen (y 17-23)
    crack(d, 20, 46, 3, dmg)  # rear window
    for _ in range(7):  # scratches
        x, y = dmg.uniform(6, 26), dmg.uniform(5, 59)
        dx, dy = dmg.uniform(-6, 6), dmg.uniform(-3, 3)
        d.line([(x * S, y * S), ((x + dx) * S, (y + dy) * S)], fill=(215, 215, 210, 170), width=max(1, S // 2))
    # only on the body: nothing may show on the road beside the car
    body = Image.new("L", img.size, 0)
    ImageDraw.Draw(body).rounded_rectangle([5 * S, 3 * S, 27 * S, 61 * S], 6 * S, fill=255)
    from PIL import ImageChops
    img.putalpha(ImageChops.multiply(img.getchannel("A"), body))
    save(img, "car_damage", (32, 64))


def flame_frame(rng, size, phase):
    """Flames seen from above: yellow-white core, orange, red, dark smoke at the tips."""
    img = layer(size, size)
    c = size / 2
    import math
    for i in range(7):  # smoke tongues around the edge
        a = i / 7 * 6.283 + phase * 0.9 + rng.uniform(-0.3, 0.3)
        rr = size * rng.uniform(0.28, 0.36)
        img = soft_blob(img, c + math.cos(a) * rr, c + math.sin(a) * rr, size * rng.uniform(0.12, 0.17), (40, 35, 32), rng.randint(120, 180))
    for i in range(6):  # flame tongues
        a = i / 6 * 6.283 - phase * 1.3 + rng.uniform(-0.4, 0.4)
        rr = size * rng.uniform(0.12, 0.22)
        img = soft_blob(img, c + math.cos(a) * rr, c + math.sin(a) * rr, size * rng.uniform(0.12, 0.17), (225, 70, 20), 230, blur=0.3)
    img = soft_blob(img, c, c, size * 0.2, (255, 150, 30), 240, blur=0.3)
    img = soft_blob(img, c + rng.uniform(-1, 1), c + rng.uniform(-1, 1), size * 0.11, (255, 235, 140), 250, blur=0.35)
    return img


def strip(frames, size):
    """Frames side by side, left to right."""
    sheet = Image.new("RGBA", (size * S * len(frames), size * S), (0, 0, 0, 0))
    for i, f in enumerate(frames):
        sheet.paste(f, (i * size * S, 0))
    return sheet


def fire():  # 4 looping frames of 32x32
    save(strip([flame_frame(dmg, 32, i * 6.283 / 4) for i in range(4)], 32), "fire", (128, 32))


def explosion_frame(rng, i):  # 64x64; 0 flash, 1-3 fireball, 4-7 smoke fading
    import math
    img, c = layer(64, 64), 32
    if i == 0:
        img = soft_blob(img, c, c, 14, (255, 255, 230), 255, blur=0.35)
        return soft_blob(img, c, c, 7, (255, 255, 255), 255, blur=0.2)
    grow = min(i, 4) / 4
    smoke_alpha = int(220 * (1 - max(0, i - 4) / 4))  # fades over the last frames
    for k in range(10):  # smoke ring, growing
        a = k / 10 * 6.283 + rng.uniform(-0.3, 0.3)
        rr = 10 + 14 * grow + rng.uniform(-2, 2)
        img = soft_blob(img, c + math.cos(a) * rr, c + math.sin(a) * rr, 7 + 5 * grow, (55, 50, 48), max(0, smoke_alpha - rng.randint(0, 40)))
    if i <= 4:  # fireball, shrinking into the smoke
        fire_r = 10 + 8 * grow if i < 4 else 9
        img = soft_blob(img, c, c, fire_r, (235, 90, 25), 240, blur=0.3)
        img = soft_blob(img, c, c, fire_r * 0.6, (255, 190, 60), 250, blur=0.3)
        if i <= 2:
            img = soft_blob(img, c, c, fire_r * 0.3, (255, 250, 210), 255, blur=0.3)
    else:  # dark smoke core with embers
        img = soft_blob(img, c, c, 16, (40, 36, 34), smoke_alpha)
        d = ImageDraw.Draw(img)
        for _ in range(8 - i):
            x, y = c + rng.uniform(-12, 12), c + rng.uniform(-12, 12)
            d.ellipse([(x - 0.7) * S, (y - 0.7) * S, (x + 0.7) * S, (y + 0.7) * S], fill=(255, 140, 40, smoke_alpha))
    return img


def explosion():  # 8 frames of 64x64, played once
    save(strip([explosion_frame(dmg, i) for i in range(8)], 64), "explosion", (512, 64))


CHAR, ASH, RUST = (32, 30, 29), (70, 67, 64), (120, 62, 34)


def charred(img, w, h, n):
    """Rust patches and ash on a burnt body."""
    for _ in range(n):
        img = soft_blob(img, dmg.uniform(w * 0.2, w * 0.8), dmg.uniform(h * 0.1, h * 0.9), dmg.uniform(2, 4.5),
                        dmg.choice([RUST, ASH, (95, 50, 30)]), dmg.randint(90, 170), blur=0.35)
    return img


def rims(d, spots, w, h):
    """Bare wheel rims: grey rings, no tyre."""
    for x, y in spots:
        d.rounded_rectangle([x * S, y * S, (x + w) * S, (y + h) * S], S, outline=(120, 120, 118), width=S)
        d.line([((x + w / 2) * S, (y + 1) * S), ((x + w / 2) * S, (y + h - 1) * S)], fill=(95, 95, 92), width=max(1, S // 2))


def wreck_car():  # 32x64, same outline as car()
    img = layer(32, 64)
    d = ImageDraw.Draw(img)
    rims(d, [(3, 12), (25, 12), (3, 44), (25, 44)], 4, 10)
    r(d, (5, 3, 27, 61), 6, fill=CHAR, outline=(15, 15, 15), width=1)
    r(d, (8, 17, 24, 23), 2, fill=(10, 10, 10))  # windscreen gone
    r(d, (8, 23, 24, 44), 2, fill=ASH)  # roof
    r(d, (8, 44, 24, 49), 2, fill=(10, 10, 10))  # rear window gone
    img = charred(img, 32, 64, 10)
    save(img, "wreck_car", (32, 64))


def wreck_truck():  # 40x96: cab in front, cargo frame behind
    img = layer(40, 96)
    d = ImageDraw.Draw(img)
    rims(d, [(2, 14), (34, 14), (2, 66), (34, 66), (2, 80), (34, 80)], 4, 10)
    r(d, (5, 3, 35, 28), 5, fill=CHAR, outline=(15, 15, 15), width=1)  # cab
    r(d, (8, 15, 32, 22), 2, fill=(10, 10, 10))  # windscreen gone
    r(d, (4, 30, 36, 93), 2, fill=(45, 42, 40), outline=(15, 15, 15), width=1)  # cargo box, burnt through
    for y in range(36, 90, 8):  # bare ribs where the canvas burnt away
        d.line([(6 * S, y * S), (34 * S, y * S)], fill=(25, 23, 22), width=S)
    img = charred(img, 40, 96, 16)
    save(img, "wreck_truck", (40, 96))


def wreck_motorbike():  # 16x40: frame and two bare rims
    img = layer(16, 40)
    d = ImageDraw.Draw(img)
    rims(d, [(6, 2), (6, 28)], 4, 10)
    r(d, (5, 12, 11, 30), 2, fill=CHAR, outline=(15, 15, 15), width=1)  # frame and tank
    d.line([(2 * S, 9 * S), (14 * S, 9 * S)], fill=(60, 58, 55), width=S)  # bent handlebar
    img = charred(img, 16, 40, 4)
    save(img, "wreck_motorbike", (16, 40))


def scorch():  # 64x64 burn mark on the ground, left under a wreck
    img = layer(64, 64)
    for _ in range(14):
        img = soft_blob(img, 32 + dmg.uniform(-12, 12), 32 + dmg.uniform(-14, 14), dmg.uniform(7, 13), (12, 11, 10), dmg.randint(60, 110), blur=0.5)
    img = soft_blob(img, 32, 32, 16, (8, 8, 8), 170, blur=0.45)
    save(img, "scorch", (64, 64))


car_damage()
fire()
explosion()
wreck_car()
wreck_truck()
wreck_motorbike()
scorch()

if len(sys.argv) > 2:  # optional contact sheet for eyeballing
    files = sorted(OUT.glob("*.png"))
    sheet = Image.new("RGBA", (len(files) * (T + 4), T), (255, 0, 255, 255))
    for i, f in enumerate(files):
        sheet.paste(im := Image.open(f), (i * (T + 4), 0), im)
    sheet.save(sys.argv[2])

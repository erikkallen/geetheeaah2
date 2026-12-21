"""Generate simple top-down textures into assets/textures.

Sprites face up (north): cars 32x64, people 32x32. Tiles are 128x128 and seamless.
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

if len(sys.argv) > 2:  # optional contact sheet for eyeballing
    files = sorted(OUT.glob("*.png"))
    sheet = Image.new("RGBA", (len(files) * (T + 4), T), (255, 0, 255, 255))
    for i, f in enumerate(files):
        sheet.paste(im := Image.open(f), (i * (T + 4), 0), im)
    sheet.save(sys.argv[2])

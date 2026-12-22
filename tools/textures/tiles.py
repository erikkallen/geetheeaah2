"""Texture group: tiles. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403

# --- tiles (T x T, no supersampling so they stay seamless) ---

grass = noise_tile((72, 172, 104, 255), 8, 8000)
px = grass.load()
for _ in range(400):  # blades
    x, y = random.randrange(T), random.randrange(T)
    px[x, y] = px[x, (y + 1) % T] = (40, 136, 90, 255)
tuft = random.Random(80)
for _ in range(26):  # tufts of 4 px, for the 8-bit look
    x, y = tuft.randrange(1, 31) * 4, tuft.randrange(1, 31) * 4
    for dx, dy in ((0, 0), (4, -4), (-4, -4))[: tuft.randint(1, 3)]:
        ImageDraw.Draw(grass).rectangle([x + dx, y + dy, x + dx + 3, y + dy + 3], fill=GRASS if dx else LEAF)
grass.save(OUT / "grass.png")

water = noise_tile(TURQUOISE + (255,), 6, 4000)
d = ImageDraw.Draw(water)
for _ in range(14):  # wave highlights, wrap horizontally
    x, y = random.randrange(T), random.randrange(T)
    for o in (0, -T):
        x, y = x // 4 * 4, y // 4 * 4
        d.rectangle([x + o, y, x + o + 15, y + 3], fill=AQUA if _ % 3 == 0 else (60, 204, 212))
water.save(OUT / "water.png")

sidewalk = noise_tile(PAVING + (255,), 6, 4000)
d = ImageDraw.Draw(sidewalk)
for i in range(0, T, 32):  # 32px slabs; seam on top/left edge only so tiling stays even
    d.line([(0, i), (T - 1, i)], fill=(150, 130, 144, 255), width=2)
    d.line([(i, 0), (i, T - 1)], fill=(150, 130, 144, 255), width=2)
sidewalk.save(OUT / "sidewalk.png")

road = noise_tile(ASPHALT + (255,), 6, 5000)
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
                tp[x, y] = CREAM + (255,) if curb else rp[x, y]
    if len(conn) <= 2:
        for k in conn:  # dashes 8 on / 8 off from centre to edge; T % 16 == 0 keeps them aligned across tiles
            dx, dy = DIRS[k]
            for i in range(C):
                if i % 16 < 8:
                    x = C + dx * i - (dx < 0)
                    y = C + dy * i - (dy < 0)
                    for w in (-1, 0):  # yellow, as on American roads
                        tp[x + (w if dy else 0), y + (w if dx else 0)] = YELLOW + (255,)
    return tile


for mask in range(1, 16):
    conn = "".join(k for i, k in enumerate("nesw") if mask >> i & 1)
    road_tile(conn).save(OUT / f"road_{conn}.png")

cross = road_tile("ns")  # zebra crossing on a north-south road (pedestrians walk east-west)
d = ImageDraw.Draw(cross)
cross.paste(road.crop((40, C - 24, 88, C + 24)), (40, C - 24))  # no centre line under it
for x in range(LO + 4, HI - 4, 16):
    d.rectangle([x, C - 20, x + 7, C + 19], fill=LINE)
cross.save(OUT / "crosswalk_ns.png")
cross.rotate(90).save(OUT / "crosswalk_ew.png")

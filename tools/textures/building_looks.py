"""Texture group: building looks (more walls, roofs with a border). Run through ../gen_textures.py.

Walls (T x T, image top up): wall_plaster, wall_plaster_blue, wall_glass, wall_brick_dark,
wall_stone (upper floors or whole buildings), wall_shop_red/_green/_blue (ground-floor shop
fronts), wall_house_yellow(_door).
Roofs (seamless tops): roof_tar, roof_gravel, roof_slate. Every roof X also gets X_edge (a
border along its north side) and X_corner (north and east); the ones with rows running east-west
(tiles, slate, metal) also X_edge_e (east side), so gen_map.py only has to mirror them, never turn
them. Flat roofs get a raised parapet, pitched and metal roofs an eave.
"""
from _base import *  # noqa: F401,F403
from areas import house
from buildings import bricks, pane  # noqa: E402

rng = random.Random(89)


def noise(base, var, n, size=(T, T)):  # like _base.noise_tile, on this group's own sequence
    img = Image.new("RGBA", size, base)
    px = img.load()
    for _ in range(n):
        d = rng.randint(-var, var)
        px[rng.randrange(size[0]), rng.randrange(size[1])] = tuple(max(0, min(255, v + d)) for v in base[:3]) + (255,)
    return img


def shade(c, f):
    return tuple(max(0, min(255, int(v * f))) for v in c[:3]) + (255,)


FRAME = WHITE


def floor_line(d, base):
    d.rectangle([0, T - 4, T - 1, T - 1], fill=shade(base, 0.6))


# --- walls ---
def plaster(name, base, shutter):  # smooth render, two tall windows with shutters and sills
    img = noise(base + (255,), 4, 2500)
    d = ImageDraw.Draw(img)
    d.rectangle([0, 4, T - 1, 7], fill=shutter)
    for x in (20, 80):
        pane(d, x, 28, 28, 56)
        for sx in (x - 16, x + 32):
            d.rectangle([sx, 24, sx + 11, 87], fill=shutter)
            for y in range(28, 84, 8):  # louvres
                d.rectangle([sx, y, sx + 11, y + 3], fill=shade(shutter, 0.75))
        d.rectangle([x - 8, 88, x + 35, 91], fill=shade(base, 0.8))  # sill
    floor_line(d, base)
    img.save(OUT / f"{name}.png")


plaster("wall_plaster", CREAM, TURQUOISE)
plaster("wall_plaster_blue", MINT, NEON_PINK)

img = Image.new("RGBA", (T, T), NAVY + (255,))  # office glass: a sunset mirrored in panes between dark mullions
d = ImageDraw.Draw(img)
SUNSET = (VIOLET, PURPLE, HOT_PINK, NEON_PINK, CORAL, ORANGE, YELLOW)
for x in range(0, T, 32):
    for i, y in enumerate(range(8, 80, 4)):  # 4 px bands, each next colour a few bands lower
        d.rectangle([x + 4, y, x + 27, y + 3], fill=SUNSET[min(i * len(SUNSET) // 18, len(SUNSET) - 1)])
    d.rectangle([x + 4, 88, x + 27, 119], fill=PANE_LOW)
    d.rectangle([x + 4, 88, x + 27, 95], fill=PANE)
    d.polygon([(x + 8, 32), (x + 8, 20), (x + 16, 12), (x + 24, 12)], fill=LILAC)  # glint
d.rectangle([0, 80, T - 1, 87], fill=SILVER)  # floor slab
floor_line(d, SLATE)
img.save(OUT / "wall_glass.png")

base = (124, 48, 88)  # plum brick, three narrow windows with cream lintels and sills
img = noise(base + (255,), 8, 3000)
d = ImageDraw.Draw(img)
bricks(d, UMBER)
for x in (12, 52, 92):
    pane(d, x, 32, 20, 48, frame=PINK, bars=False)
    d.rectangle([x, 52, x + 19, 55], fill=PINK)
    d.rectangle([x - 8, 20, x + 27, 27], fill=CREAM)
    d.rectangle([x - 8, 84, x + 27, 87], fill=CREAM)
floor_line(d, base)
img.save(OUT / "wall_brick_dark.png")

base = LILAC  # lilac render with deco pilasters, two arched windows
img = noise(base + (255,), 5, 3000)
d = ImageDraw.Draw(img)
for x in (0, 60, 120):  # fluted pilasters
    d.rectangle([x, 0, x + 7, T - 1], fill=WHITE)
    d.rectangle([x + 4, 12, x + 7, T - 1], fill=PURPLE)
for x in (20, 80):
    d.ellipse([x - 4, 20, x + 31, 60], fill=WHITE)
    d.rectangle([x - 4, 40, x + 31, 92], fill=WHITE)
    d.ellipse([x, 24, x + 27, 56], fill=PANE)
    d.rectangle([x, 40, x + 27, 88], fill=PANE)
    d.rectangle([x, 64, x + 27, 88], fill=PANE_LOW)
    d.rectangle([x + 12, 24, x + 15, 88], fill=WHITE)
floor_line(d, base)
img.save(OUT / "wall_stone.png")


def shop(name, awning, neon):  # a neon sign and a striped awning over a display window full of goods
    img = Image.new("RGBA", (T, T), INK + (255,))
    d = ImageDraw.Draw(img)
    x = 16
    for i, w in enumerate((12, 8, 12, 4, 12, 8, 12)):  # neon lettering, roughly
        d.rectangle([x, 4, x + w - 1, 11], fill=neon)
        if w > 8:
            d.rectangle([x + 4, 8, x + w - 5, 11], fill=INK)
        x += w + 4
    for i, x in enumerate(range(0, T, 16)):  # the awning, stripes and a scalloped hem
        c = awning if i % 2 == 0 else WHITE
        d.rectangle([x, 16, x + 15, 32], fill=c)
        d.ellipse([x, 24, x + 15, 39], fill=c)
    d.rectangle([4, 44, T - 5, 107], fill=PANE_LOW)  # the window, lit from inside
    d.rectangle([4, 44, T - 5, 47], fill=neon)
    for y in (76, 104):  # shelves with goods
        d.rectangle([4, y, T - 5, y + 3], fill=PURPLE)
        x = 8
        while x < T - 16:
            w, h = rng.choice((8, 8, 12)), rng.choice((8, 12, 16, 20))
            d.rectangle([x, y - h, x + w - 1, y - 1], fill=rng.choice((NEON_PINK, CYAN, YELLOW, MINT, CORAL, LILAC)))
            x += w + 4
    d.rectangle([0, 112, T - 1, T - 1], fill=awning)  # kick plate
    d.rectangle([0, 116, T - 1, 119], fill=WHITE)
    floor_line(d, awning)
    img.save(OUT / f"{name}.png")


shop("wall_shop_red", HOT_PINK, TUBE_CYAN)
shop("wall_shop_green", TURQUOISE, TUBE_PINK)
shop("wall_shop_blue", PURPLE, TUBE_YELLOW)


house("wall_house_yellow", LEMON, NEON_PINK)
house("wall_house_yellow_door", LEMON, NEON_PINK, door=True)

# --- roofs ---
tar = noise(SLATE + (255,), 6, 6000)  # tar membrane with seams and patches
d = ImageDraw.Draw(tar)
for y in (0, 64):
    d.line([(0, y), (T - 1, y)], fill=ASPHALT, width=4)
for _ in range(3):
    x, y = rng.randrange(16, 100), rng.randrange(16, 100)
    d.rectangle([x, y, x + rng.randrange(10, 24), y + rng.randrange(8, 16)], fill=(122, 118, 138))
tar.save(OUT / "roof_tar.png")

gravel = noise(SHELL + (255,), 12, 12000)  # light pebbles
gravel.save(OUT / "roof_gravel.png")

slate = Image.new("RGBA", (T, T), TEAL + (255,))  # slate tiles, rows running east-west
d = ImageDraw.Draw(slate)
for row, y in enumerate(range(0, T, 16)):
    for x in range((row % 2) * 8, T + 16, 16):
        d.rectangle([x - 8, y, x + 7, y + 15], fill=shade((20, 140, 158), rng.uniform(0.85, 1.12)))
    d.line([(0, y + 13), (T - 1, y + 13)], fill=(8, 84, 108), width=4)
slate.save(OUT / "roof_slate.png")


def eave(img, sides, colour):  # the roof's overhang: a darker fascia board along the edge
    d = ImageDraw.Draw(img)
    for s in sides:
        d.rectangle({"n": [0, 0, T - 1, 5], "e": [T - 6, 0, T - 1, T - 1]}[s], fill=colour)
        d.line({"n": [(0, 6), (T - 1, 6)], "e": [(T - 7, 0), (T - 7, T - 1)]}[s], fill=shade(colour, 0.6), width=2)
    return img


def shadowed(img, sides):  # the parapet's shadow: the roof just inside it a bit darker
    px = img.load()
    for s in sides:
        for a in range(T):
            for b in range(9, 13):
                x, y = (a, b) if s == "n" else (T - 1 - b, a)
                px[x, y] = shade(px[x, y], 0.7)
    return img


for name in ("roof", "roof_tar", "roof_gravel"):  # flat roofs: parapet
    base = Image.open(OUT / f"{name}.png").convert("RGBA")
    for suffix, sides in (("edge", "n"), ("corner", "ne")):
        img = shadowed(base.copy(), sides)
        d = ImageDraw.Draw(img)
        for s in sides:
            d.rectangle({"n": [0, 0, T - 1, 8], "e": [T - 9, 0, T - 1, T - 1]}[s], fill=PINK)
            d.line({"n": [(0, 8), (T - 1, 8)], "e": [(T - 9, 0), (T - 9, T - 1)]}[s], fill=(196, 92, 130), width=2)
            d.line({"n": [(0, 0), (T - 1, 0)], "e": [(T - 1, 0), (T - 1, T - 1)]}[s], fill=WHITE, width=2)
        img.save(OUT / f"{name}_{suffix}.png")

for name, colour in (("roof_tiles", (152, 52, 60, 255)), ("roof_slate", NIGHT), ("roof_metal", SLATE)):
    base = Image.open(OUT / f"{name}.png").convert("RGBA")
    for suffix, sides in (("edge", "n"), ("edge_e", "e"), ("corner", "ne")):
        eave(base.copy(), sides, colour).save(OUT / f"{name}_{suffix}.png")

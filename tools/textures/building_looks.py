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


FRAME, GLASS, GLINT = (235, 235, 230, 255), (70, 100, 130, 255), (150, 180, 210, 255)


def window(d, x, y, w, h, frame=FRAME, glass=GLASS, bars=True):
    d.rectangle([x - 2, y - 2, x + w + 1, y + h + 1], fill=frame)
    d.rectangle([x, y, x + w - 1, y + h - 1], fill=glass)
    if bars:
        d.line([(x + w // 2, y), (x + w // 2, y + h - 1)], fill=frame, width=2)
    d.line([(x + 4, y + 4), (x + 10, y + 4)], fill=GLINT, width=2)


def floor_line(d, base):
    d.line([(0, T - 1), (T - 1, T - 1)], fill=shade(base, 0.6), width=3)


# --- walls ---
def plaster(name, base, shutter):  # smooth render, two tall windows with shutters and sills
    img = noise(base, 5, 2500)
    d = ImageDraw.Draw(img)
    for x in (22, 78):
        window(d, x, 26, 28, 56)
        d.line([(x, 54), (x + 27, 54)], fill=FRAME, width=2)
        d.rectangle([x - 11, 24, x - 4, 84], fill=shutter)
        d.rectangle([x + 31, 24, x + 38, 84], fill=shutter)
        for y in range(28, 82, 6):  # louvres
            d.line([(x - 10, y), (x - 5, y)], fill=shade(shutter, 0.75))
            d.line([(x + 32, y), (x + 37, y)], fill=shade(shutter, 0.75))
        d.rectangle([x - 4, 85, x + 31, 89], fill=shade(base, 0.85))  # sill
    floor_line(d, base)
    img.save(OUT / f"{name}.png")


plaster("wall_plaster", (225, 205, 160, 255), (70, 110, 70, 255))
plaster("wall_plaster_blue", (175, 195, 210, 255), (240, 240, 235, 255))

img = Image.new("RGBA", (T, T), (40, 50, 60, 255))  # office glass: panes between dark mullions
d = ImageDraw.Draw(img)
for y, h in ((8, 72), (88, 32)):
    for x in range(0, T, 32):
        g = rng.uniform(0.9, 1.1)
        d.rectangle([x + 3, y, x + 29, y + h], fill=shade((60, 110, 140), g))
        d.polygon([(x + 3, y + h), (x + 29, y + h - 20), (x + 29, y + h)], fill=shade((60, 110, 140), g * 0.85))  # sky reflection
        d.line([(x + 6, y + 4), (x + 14, y + 4)], fill=GLINT, width=2)
d.rectangle([0, 80, T - 1, 86], fill=(150, 160, 170, 255))  # floor slab
floor_line(d, (110, 120, 130, 255))
img.save(OUT / "wall_glass.png")

base = (110, 65, 50, 255)  # dark brick, three narrow windows with white lintels and sills
img = noise(base, 12, 3000)
d = ImageDraw.Draw(img)
for row, y in enumerate(range(0, T, 8)):
    d.line([(0, y), (T - 1, y)], fill=shade(base, 0.7))
    for x in range((row % 2) * 8, T, 16):
        d.line([(x, y), (x, y + 7)], fill=shade(base, 0.7))
for x in (12, 54, 96):
    window(d, x, 30, 20, 50, bars=False)
    d.line([(x, 55), (x + 19, 55)], fill=FRAME, width=2)
    d.rectangle([x - 4, 22, x + 23, 27], fill=(225, 220, 205, 255))
    d.rectangle([x - 4, 82, x + 23, 86], fill=(225, 220, 205, 255))
floor_line(d, base)
img.save(OUT / "wall_brick_dark.png")

base = (165, 160, 150, 255)  # stone blocks, two arched windows
img = noise(base, 10, 3000)
d = ImageDraw.Draw(img)
for row, y in enumerate(range(0, T, 16)):
    d.line([(0, y), (T - 1, y)], fill=shade(base, 0.78))
    for x in range((row % 2) * 16, T, 32):
        d.line([(x, y), (x, y + 15)], fill=shade(base, 0.78))
for x in (20, 76):
    d.ellipse([x - 4, 20, x + 35, 56], fill=shade(base, 1.12))
    d.rectangle([x - 4, 38, x + 35, 92], fill=shade(base, 1.12))
    d.ellipse([x, 24, x + 31, 52], fill=GLASS)
    d.rectangle([x, 38, x + 31, 88], fill=GLASS)
    d.line([(x + 16, 24), (x + 16, 88)], fill=FRAME, width=2)
    d.line([(x + 6, 40), (x + 12, 40)], fill=GLINT, width=2)
floor_line(d, base)
img.save(OUT / "wall_stone.png")


def shop(name, awning):  # a striped awning over a display window full of goods, a kick plate under it
    img = Image.new("RGBA", (T, T), (55, 55, 60, 255))
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, T - 1, 13], fill=shade(awning, 0.7))  # sign band
    for x in range(4, T, 24):
        d.rectangle([x, 4, x + 14, 9], fill=(240, 235, 215, 255))  # lettering, roughly
    for i, x in enumerate(range(0, T, 16)):  # the awning, stripes and a scalloped hem
        c = awning if i % 2 == 0 else (240, 240, 235, 255)
        d.rectangle([x, 14, x + 15, 32], fill=c)
        d.ellipse([x, 26, x + 15, 40], fill=c)
    d.rectangle([4, 44, T - 5, 110], fill=(90, 120, 140, 255))  # the window
    for y in (76, 104):  # shelves with goods
        d.line([(4, y), (T - 5, y)], fill=(150, 130, 100, 255), width=3)
        x = 8
        while x < T - 14:
            w, h = rng.randrange(5, 12), rng.randrange(8, 20)
            d.rectangle([x, y - 1 - h, x + w, y - 2], fill=(rng.randrange(80, 240), rng.randrange(80, 240), rng.randrange(80, 240), 255))
            x += w + rng.randrange(2, 6)
    d.polygon([(10, 48), (30, 48), (14, 72), (8, 72)], fill=(150, 185, 210, 255))  # reflection
    d.rectangle([0, 40, 3, 111], fill=(40, 40, 45, 255))
    d.rectangle([T - 4, 40, T - 1, 111], fill=(40, 40, 45, 255))
    d.rectangle([0, 111, T - 1, T - 1], fill=(120, 115, 110, 255))  # kick plate
    floor_line(d, (120, 115, 110, 255))
    img.save(OUT / f"{name}.png")


shop("wall_shop_red", (190, 45, 40, 255))
shop("wall_shop_green", (45, 130, 70, 255))
shop("wall_shop_blue", (40, 85, 160, 255))


def house(name, base, door=False):  # siding, like the area group's houses
    img = noise(base, 6, 2000)
    d = ImageDraw.Draw(img)
    for y in range(0, T, 10):
        d.line([(0, y), (T - 1, y)], fill=shade(base, 0.88))
    floor_line(d, base)
    for x in ((16,) if door else (16, 76)):
        d.rectangle([x - 3, 34, x + 38, 78], fill=(250, 250, 245, 255))
        d.rectangle([x, 37, x + 35, 75], fill=GLASS)
        d.line([(x + 17, 37), (x + 17, 75)], fill=(250, 250, 245, 255), width=2)
        d.line([(x, 56), (x + 35, 56)], fill=(250, 250, 245, 255), width=2)
        d.rectangle([x - 6, 30, x - 1, 82], fill=(70, 95, 120, 255))  # shutters
        d.rectangle([x + 36, 30, x + 41, 82], fill=(70, 95, 120, 255))
    if door:
        d.rectangle([76, 56, 108, T - 1], fill=(40, 70, 110, 255), outline=(250, 250, 245, 255), width=3)
        d.rectangle([82, 64, 102, 80], fill=GLASS)
        d.ellipse([100, 98, 104, 102], fill=(220, 190, 80, 255))
    img.save(OUT / f"{name}.png")


house("wall_house_yellow", (235, 210, 120, 255))
house("wall_house_yellow_door", (235, 210, 120, 255), door=True)

# --- roofs ---
tar = noise((62, 62, 66, 255), 10, 6000)  # tar membrane with seams and patches
d = ImageDraw.Draw(tar)
for y in (0, 64):
    d.line([(0, y), (T - 1, y)], fill=(48, 48, 52, 255), width=2)
for _ in range(3):
    x, y = rng.randrange(16, 100), rng.randrange(16, 100)
    d.rectangle([x, y, x + rng.randrange(10, 24), y + rng.randrange(8, 16)], fill=(74, 74, 78, 255))
tar.save(OUT / "roof_tar.png")

gravel = noise((165, 150, 125, 255), 26, 12000)  # light pebbles
gravel.save(OUT / "roof_gravel.png")

slate = Image.new("RGBA", (T, T), (60, 65, 75, 255))  # slate tiles, rows running east-west
d = ImageDraw.Draw(slate)
for row, y in enumerate(range(0, T, 16)):
    for x in range((row % 2) * 8, T + 16, 16):
        d.rectangle([x - 8, y, x + 6, y + 14], fill=shade((75, 82, 95), rng.uniform(0.85, 1.12)))
    d.line([(0, y + 15), (T - 1, y + 15)], fill=(40, 44, 52, 255), width=2)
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
            d.rectangle({"n": [0, 0, T - 1, 8], "e": [T - 9, 0, T - 1, T - 1]}[s], fill=(185, 180, 170, 255))
            d.line({"n": [(0, 8), (T - 1, 8)], "e": [(T - 9, 0), (T - 9, T - 1)]}[s], fill=(125, 120, 112, 255), width=2)
            d.line({"n": [(0, 0), (T - 1, 0)], "e": [(T - 1, 0), (T - 1, T - 1)]}[s], fill=(215, 210, 200, 255), width=2)
        img.save(OUT / f"{name}_{suffix}.png")

for name, colour in (("roof_tiles", (95, 45, 35, 255)), ("roof_slate", (35, 38, 45, 255)), ("roof_metal", (100, 105, 110, 255))):
    base = Image.open(OUT / f"{name}.png").convert("RGBA")
    for suffix, sides in (("edge", "n"), ("edge_e", "e"), ("corner", "ne")):
        eave(base.copy(), sides, colour).save(OUT / f"{name}_{suffix}.png")

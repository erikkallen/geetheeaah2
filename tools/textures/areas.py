"""Texture group: areas (suburbs, farms, industry, bridges). Run through ../gen_textures.py.

Tiles (128x128, seamless tops; walls with the image top up):
dirt, field_crops, field_wheat, concrete, metal_plate, roof_tiles, roof_metal,
wall_metal, wall_container_red/_blue/_green, wall_barn, wall_barn_door,
wall_house, wall_house_door, wall_house_blue, wall_house_blue_door.
Sprites: fence (picket fence, one cell long), railing (bridge and walkway rail, one cell long),
crane (gantry crane seen from above, 2 x 6 cells), hay_bale.
"""
from _base import *  # noqa: F401,F403

from buildings import pane  # noqa: E402

rng = random.Random(53)


def noise(base, var, n, size=(T, T)):  # like _base.noise_tile, on this group's own sequence
    img = Image.new("RGBA", size, base)
    px = img.load()
    for _ in range(n):
        d = rng.randint(-var, var)
        px[rng.randrange(size[0]), rng.randrange(size[1])] = tuple(max(0, min(255, v + d)) for v in base[:3]) + (255,)
    return img


def shade(c, f):
    return tuple(max(0, min(255, int(v * f))) for v in c[:3]) + (255,)


# --- ground ---
dirt = noise((196, 140, 108, 255), 10, 9000)
d = ImageDraw.Draw(dirt)
for _ in range(14):  # pebbles and ruts
    x, y = rng.randrange(T), rng.randrange(T)
    d.ellipse([x, y, x + rng.randrange(2, 5), y + rng.randrange(2, 4)], fill=(160, 106, 84, 255))
dirt.save(OUT / "dirt.png")


def field(name, soil, crop, tip):  # rows of crops running north-south, 8 rows a cell
    img = noise(soil, 16, 6000)
    d = ImageDraw.Draw(img)
    for x in range(0, T, 16):
        d.rectangle([x + 4, 0, x + 15, T - 1], fill=crop)
        for y in range(0, T, 4):  # leaves along the row (wrap round, so the tile stays seamless)
            ox = rng.randrange(-2, 3)
            d.ellipse([x + 6 + ox, y, x + 13 + ox, y + 3], fill=shade(crop, rng.uniform(0.8, 1.15)))
            if rng.random() < 0.15:
                d.point((x + 9 + ox, y + 1), fill=tip)
    img.save(OUT / f"{name}.png")


field("field_crops", (136, 82, 68, 255), GREEN, LEAF)
field("field_wheat", (186, 128, 92, 255), YELLOW, LEMON)

concrete = noise(SILVER + (255,), 6, 7000)  # yard slabs with joints and stains
d = ImageDraw.Draw(concrete)
d.line([(0, 0), (T - 1, 0)], fill=(118, 118, 114, 255), width=2)
d.line([(0, 0), (0, T - 1)], fill=(118, 118, 114, 255), width=2)
for _ in range(2):
    x, y, rad = rng.randrange(30, 98), rng.randrange(30, 98), rng.randrange(5, 12)
    d.ellipse([x - rad, y - rad * 0.6, x + rad, y + rad * 0.6], fill=(120, 118, 112, 255))
concrete.save(OUT / "concrete.png")

plate = Image.new("RGBA", (T, T), (128, 132, 138, 255))  # diamond tread plate
d = ImageDraw.Draw(plate)
for y in range(0, T, 16):
    for x in range(0, T, 16):
        ox = 8 if y // 16 % 2 else 0
        cx, cy = x + ox + 4, y + 8
        d.line([(cx - 3, cy + 3), (cx + 3, cy - 3)], fill=(175, 180, 186, 255), width=2)
        d.line([(cx - 2, cy + 4), (cx + 4, cy - 2)], fill=(90, 94, 100, 255), width=1)
d.rectangle([0, 0, T - 1, T - 1], outline=(96, 100, 106, 255), width=2)
plate.save(OUT / "metal_plate.png")

tiles = Image.new("RGBA", (T, T), (190, 70, 70, 255))  # clay roof tiles, rows running east-west
d = ImageDraw.Draw(tiles)
for row, y in enumerate(range(0, T, 16)):
    for x in range((row % 2) * 8, T + 16, 16):
        c = shade((240, 112, 92), rng.uniform(0.85, 1.1))
        d.rounded_rectangle([x - 8, y, x + 7, y + 15], 5, fill=c)
        d.line([(x - 8, y + 13), (x + 7, y + 13)], fill=(180, 60, 66, 255), width=4)
tiles.save(OUT / "roof_tiles.png")


def corrugated(base, ridge=8, vertical=True, size=(T, T)):  # ribs of light and shade
    img = noise(base, 6, 2000, size)
    d = ImageDraw.Draw(img)
    for k in range(0, size[0] if vertical else size[1], ridge):
        for j, f in enumerate((1.18, 1.08, 0.92, 0.8)):
            if vertical:
                d.line([(k + j * ridge // 4, 0), (k + j * ridge // 4, size[1] - 1)], fill=shade(base, f), width=ridge // 4)
            else:
                d.line([(0, k + j * ridge // 4), (size[0] - 1, k + j * ridge // 4)], fill=shade(base, f), width=ridge // 4)
    return img, d


roof, d = corrugated((150, 196, 204, 255), ridge=16, vertical=False)  # metal sheet roof, ribs east-west
roof.save(OUT / "roof_metal.png")

wall, d = corrugated((160, 150, 196, 255), ridge=16)  # warehouse cladding
d.line([(0, T - 1), (T - 1, T - 1)], fill=PLUM, width=4)
d.rectangle([0, 4, T - 1, 11], fill=NEON_PINK)  # eaves rail
wall.save(OUT / "wall_metal.png")

for name, col in (("red", CORAL + (255,)), ("blue", BLUE + (255,)), ("green", (20, 150, 150, 255))):
    img, d = corrugated(col, ridge=16)
    d.rectangle([0, 0, T - 1, T - 1], outline=shade(col, 0.6), width=4)  # frame
    d.rectangle([4, 4, T - 5, 9], fill=shade(col, 0.75))
    for x in (30, 98):  # door bars
        d.line([(x, 12), (x, T - 8)], fill=(200, 200, 200, 255), width=2)
    img.save(OUT / f"wall_container_{name}.png")


def planks(base):  # vertical boards
    img = noise(base, 10, 3000)
    d = ImageDraw.Draw(img)
    for x in range(0, T, 16):
        d.line([(x + 1, 0), (x + 1, T - 1)], fill=shade(base, 0.6), width=4)
    return img, d


barn, d = planks((200, 44, 60, 255))
d.line([(0, T - 1), (T - 1, T - 1)], fill=(80, 30, 20, 255), width=3)
barn.save(OUT / "wall_barn.png")
barn, d = planks((200, 44, 60, 255))
d.rectangle([14, 16, T - 15, T - 1], fill=MAROON, outline=(235, 230, 220, 255), width=5)  # big door
d.line([(19, 21), (T - 20, T - 6)], fill=(235, 230, 220, 255), width=5)  # the white cross
d.line([(T - 20, 21), (19, T - 6)], fill=(235, 230, 220, 255), width=5)
barn.save(OUT / "wall_barn_door.png")


def house(name, base, trim, door=False):  # pastel siding with a window or two, a door on the front
    img = noise(base + (255,), 4, 2000)
    d = ImageDraw.Draw(img)
    for y in range(0, T, 16):
        d.rectangle([0, y, T - 1, y + 3], fill=shade(base, 0.88))
    d.rectangle([0, T - 4, T - 1, T - 1], fill=shade(base, 0.6))
    for x in ((20,) if door else (20, 80)):
        pane(d, x, 36, 28, 40)
        d.rectangle([x, 56, x + 27, 59], fill=WHITE)
        for sx in (x - 12, x + 32):  # shutters
            d.rectangle([sx, 32, sx + 7, 83], fill=trim)
    if door:
        d.rectangle([76, 56, 111, T - 1], fill=WHITE)
        d.rectangle([80, 60, 107, T - 1], fill=trim)
        d.rectangle([84, 64, 103, 79], fill=AQUA)
        d.rectangle([100, 96, 103, 103], fill=YELLOW)
    img.save(OUT / f"{name}.png")


house("wall_house", BLUSH, TURQUOISE)
house("wall_house_door", BLUSH, TURQUOISE, door=True)
house("wall_house_blue", AQUA, CORAL)
house("wall_house_blue_door", AQUA, CORAL, door=True)


# --- sprites (128 px a cell, facing north) ---
def sprite(w, h):
    img = Image.new("RGBA", (w * S, h * S), (0, 0, 0, 0))
    return img, ImageDraw.Draw(img)


img, d = sprite(128, 16)  # picket fence: a rail with posts, along x
r(d, (0, 6, 128, 10), fill=(235, 232, 220, 255))
for x in range(2, 128, 10):
    r(d, (x, 3, x + 6, 13), 1, fill=(245, 242, 232, 255), outline=(150, 145, 135, 255), width=S)
save(img, "fence", (128, 16))

img, d = sprite(128, 12)  # steel railing: two rails and posts
r(d, (0, 2, 128, 5), fill=(150, 155, 160, 255))
r(d, (0, 7, 128, 10), fill=(120, 125, 130, 255))
for x in (0, 62, 124):
    r(d, (x, 0, x + 4, 12), 1, fill=(70, 75, 80, 255))
save(img, "railing", (128, 12))

img, d = sprite(256, 768)  # gantry crane from above: two yellow legs-beams, a trolley in the middle
YEL, DARK = (230, 180, 30, 255), (60, 55, 40, 255)
for x in (8, 216):  # the long girders
    r(d, (x, 0, x + 32, 768), 3, fill=YEL, outline=DARK, width=2 * S)
    for y in range(16, 768, 48):
        d.line([((x + 2) * S, y * S), ((x + 30) * S, (y + 32) * S)], fill=shade(YEL, 0.7), width=2 * S)
for y in (40, 700):  # cross beams with the cab on one
    r(d, (8, y, 248, y + 28), 3, fill=shade(YEL, 0.9), outline=DARK, width=2 * S)
r(d, (100, 330, 156, 420), 4, fill=(200, 60, 40, 255), outline=DARK, width=2 * S)  # trolley
r(d, (112, 352, 144, 398), 2, fill=(40, 55, 75, 255))  # its cab window
d.line([(128 * S, 420 * S), (128 * S, 470 * S)], fill=DARK, width=3 * S)  # the hook cable
save(img, "crane", (256, 768))

img, d = sprite(64, 64)  # round hay bale from above
d.ellipse([4 * S, 4 * S, 60 * S, 60 * S], fill=(205, 170, 90, 255), outline=(150, 115, 55, 255), width=2 * S)
for k in range(10, 30, 6):
    d.ellipse([(32 - k) * S, (32 - k) * S, (32 + k) * S, (32 + k) * S], outline=(175, 140, 70, 255), width=S)
save(img, "hay_bale", (64, 64))

"""Texture group: garage. Run through ../gen_textures.py (groups run in a fixed order).

garage_floor: the top tile of garage cells (concrete, oil stains, a yellow hazard border).
wall_garage_door: a wall face with a closed roller shutter, for the bays either side of the open one.
"""
from _base import *  # noqa: F401,F403

rng = random.Random(41)


def noise(base, var, n):  # like _base.noise_tile, but on this group's own random sequence
    img = Image.new("RGBA", (T, T), base)
    px = img.load()
    for _ in range(n):
        d = rng.randint(-var, var)
        px[rng.randrange(T), rng.randrange(T)] = tuple(max(0, min(255, v + d)) for v in base[:3]) + (255,)
    return img


YELLOW, BLACK = (230, 190, 40, 255), (35, 35, 35, 255)


def hazard(img, box):  # yellow and black diagonal stripes filling box
    x0, y0, x1, y1 = box
    w, h = x1 - x0 + 1, y1 - y0 + 1
    stripes = Image.new("RGBA", (w, h), YELLOW)
    sd = ImageDraw.Draw(stripes)
    for k in range(-h, w + h, 12):
        sd.polygon([(k, h), (k + 6, h), (k + 6 + h, 0), (k + h, 0)], fill=BLACK)
    img.paste(stripes, (x0, y0))


floor = noise((150, 150, 148, 255), 10, 5000)
d = ImageDraw.Draw(floor)
for _ in range(3):  # oil stains
    x, y, r = rng.randrange(30, 98), rng.randrange(30, 98), rng.randrange(6, 14)
    d.ellipse([x - r, y - r * 0.7, x + r, y + r * 0.7], fill=(70, 68, 66, 255))
    d.ellipse([x - r * 0.5, y - r * 0.35, x + r * 0.5, y + r * 0.35], fill=(50, 48, 47, 255))
border = Image.new("RGBA", (T, T))
hazard(border, (0, 0, T - 1, T - 1))
mask = Image.new("L", (T, T), 0)
ImageDraw.Draw(mask).rectangle([0, 0, T - 1, T - 1], outline=255, width=6)
floor.paste(border, (0, 0), mask)
floor.save(OUT / "garage_floor.png")

door = noise((196, 186, 166, 255), 8, 3000)  # the concrete wall colour
d = ImageDraw.Draw(door)
d.line([(0, T - 1), (T - 1, T - 1)], fill=(118, 112, 100, 255), width=3)  # floor line
d.rectangle([10, 20, T - 11, T - 1], fill=(60, 60, 64, 255))  # door frame
for y in range(24, T - 1, 7):  # shutter slats
    d.rectangle([14, y, T - 15, y + 5], fill=(150, 155, 160, 255))
    d.line([(14, y + 5), (T - 15, y + 5)], fill=(105, 110, 115, 255))
d.rectangle([10, 10, T - 11, 20], fill=(80, 80, 85, 255))  # shutter box
hazard(door, (4, 20, 9, T - 2))
hazard(door, (T - 10, 20, T - 5, T - 2))
d.rectangle([56, T - 14, 71, T - 10], fill=(60, 60, 64, 255))  # handle
door.save(OUT / "wall_garage_door.png")

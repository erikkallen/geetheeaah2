"""Texture group: New York's vehicles (level 2). Run through ../gen_textures.py.

Big, square 70s cars in worn colours, 36 px wide where the first city's are 32: ny_cab, ny_sedan_brown,
_green, _blue, ny_wagon, ny_police_car, ny_van, ny_ambulance (36x72), ny_limo (36x96), ny_truck (a
garbage truck, 40x96), ny_muscle (32x64), ny_motorbike (16x40), and a burnt-out ny_wreck_* of each
shape. The shapes laid under them are in src/shapes.rs; the lamps in assets/defs/ny_vehicles.json.
Own random sequence, so it changes no other group's images.
"""
import numpy as np
from PIL import ImageFilter

from _base import *  # noqa: F401,F403

rng = random.Random(1977)


def shade(c, f):
    return tuple(min(255, int(v * f)) for v in c)


def poly(d, points, fill):
    d.polygon([(x * S, y * S) for x, y in points], fill=fill)


def shell(w, h, body, axles, bumper=SILVER):
    """Wheels, the square body (4 px in from the sides), chrome bumpers and square lamps."""
    img, d = canvas(w, h)
    for wx in (2, w - 6):
        for y in axles:
            r(d, (wx, y - 5, wx + 4, y + 5), 1, fill=TYRE)
    r(d, (4, 1, w - 4, h - 1), 2, fill=body, outline=shade(body, 0.62), width=S)
    for y in (0, h - 3):
        r(d, (5, y, w - 5, y + 3), 1, fill=bumper)
    lamps(d, w, h)
    return img, d


def lamps(d, w, h):
    for x in (6, w - 11):
        r(d, (x, 3, x + 5, 6), fill=LAMP)
        r(d, (x, h - 7, x + 5, h - 3), fill=RED)


def glass(d, y0, y1, back0, back1, w=36, roof=None):
    """Windscreen with a glint, roof, rear window."""
    r(d, (8, y0, w - 8, y1), 1, fill=INK)
    poly(d, ((10, y1 - 1), (15, y0 + 1), (18, y0 + 1), (13, y1 - 1)), SKY)
    if roof:
        r(d, (8, y1, w - 8, back0), 1, fill=roof)
    r(d, (8, back0, w - 8, back1), 1, fill=INK)


def seams(d, body, front, back=None, w=36):
    """The gaps round the bonnet and the boot."""
    dark = shade(body, 0.7)
    for x in (8, w - 10):
        r(d, (x, 8, x + 2, front), fill=dark)
        if back:
            r(d, (x, back, x + 2, back + 8), fill=dark)


def sedan(name, body, roof, rust=(), primer=None):
    img, d = shell(36, 72, body, (16, 54))
    r(d, (12, 8, 24, 20), fill=shade(body, 1.2))  # long flat bonnet
    seams(d, body, 20, 57)
    glass(d, 20, 28, 48, 56, roof=roof)
    if primer:  # a wing off another car, never painted
        r(d, primer, fill=SLATE)
    for x, y, n in rust:  # rust along the sills and round a dent
        r(d, (x, y, x + 4, y + n), fill=TAN if body == BRICK else BRICK)
        r(d, (x, y + n - 4, x + 4, y + n), fill=UMBER)
    save(img, name, (36, 72))


def checks(d, x, y0, y1):
    for i, y in enumerate(range(y0, y1, 4)):
        r(d, (x, y, x + 4, y + 4), fill=WHITE if i % 2 else INK)


sedan("ny_sedan_brown", BRICK, UMBER, rust=((4, 24, 8), (28, 60, 8), (20, 60, 4)))
sedan("ny_sedan_green", PALM, SHELL, rust=((28, 20, 12), (4, 56, 8), (12, 12, 4)), primer=(24, 8, 32, 20))
sedan("ny_sedan_blue", NAVY, STEEL, rust=((4, 44, 12), (28, 8, 8)), primer=(4, 57, 12, 64))
sedan("ny_cab", YELLOW, YELLOW)

# the checker cab: a band of checks down both sides, its number on the boot
img = Image.open(OUT / "ny_cab.png").resize((36 * S, 72 * S), Image.NEAREST)
d = ImageDraw.Draw(img)
for x in (4, 28):
    checks(d, x, 24, 56)
r(d, (12, 60, 24, 64), fill=INK)
for x in (12, 20):  # dents, hammered out by hand
    r(d, (x, 12, x + 4, 16), fill=ORANGE)
save(img, "ny_cab", (36, 72))

# the station wagon: planks down the sides, a rack on its long roof
img, d = shell(36, 72, MAROON, (16, 54))
r(d, (12, 8, 24, 20), fill=shade(MAROON, 1.25))
seams(d, MAROON, 20)
glass(d, 20, 28, 64, 69, roof=TAN)
for x in (4, 28):
    r(d, (x, 20, x + 4, 64), fill=TAN)
    for y in (32, 48):
        r(d, (x, y, x + 4, y + 2), fill=BRICK)
for x in (9, 25):
    r(d, (x, 31, x + 2, 62), fill=SILVER)
for y in (32, 44, 56):
    r(d, (9, y, 27, y + 2), fill=UMBER)
r(d, (4, 12, 8, 20), fill=UMBER)
lamps(d, 36, 72)
save(img, "ny_wagon", (36, 72))

# the police car: sky blue, with a white roof, white doors and a light bar
img, d = shell(36, 72, SKY, (16, 54))
r(d, (12, 8, 24, 20), fill=shade(SKY, 1.1))
seams(d, SKY, 20, 57)
for x in (4, 28):  # the doors, a dark stripe along them
    r(d, (x, 24, x + 4, 52), fill=WHITE)
r(d, (12, 60, 24, 64), fill=WHITE)
glass(d, 20, 28, 48, 56, roof=WHITE)
r(d, (9, 36, 18, 40), 1, fill=RED)
r(d, (18, 36, 27, 40), 1, fill=BLUE)
save(img, "ny_police_car", (36, 72))

# the delivery van: once white, tagged from end to end
img, d = shell(36, 72, SHELL, (15, 57), bumper=SLATE)
r(d, (8, 9, 28, 16), 1, fill=INK)
poly(d, ((10, 15), (14, 10), (17, 10), (13, 15)), SKY)
r(d, (8, 17, 28, 18), fill=JOINT)


def tag(d, points, colour, edge):
    """A fat stroke of spray paint with an outline."""
    p = [(x * S, y * S) for x, y in points]
    for c, wide in ((edge, 6), (colour, 4)):
        d.line(p, fill=c, width=wide * S, joint="curve")


tag(d, ((10, 28), (10, 40), (16, 40), (16, 28), (22, 28), (22, 40)), NEON_PINK, INK)
tag(d, ((26, 44), (14, 44), (14, 50), (26, 50), (26, 58), (12, 58)), TURQUOISE, INK)
r(d, (24, 32, 28, 40), fill=YELLOW)
r(d, (8, 48, 12, 52), fill=YELLOW)
for x, bands in ((4, (HOT_PINK, None, TURQUOISE, YELLOW, None, PURPLE)), (28, (None, PURPLE, LEAF, None, HOT_PINK, YELLOW))):
    for i, c in enumerate(bands):
        if c:
            r(d, (x, 28 + i * 6, x + 4, 34 + i * 6), fill=c)
lamps(d, 36, 72)
save(img, "ny_van", (36, 72))

# the ambulance: a white van with orange bands and a blue star on the roof
img, d = shell(36, 72, WHITE, (17, 57))
r(d, (4, 4, 32, 8), fill=ORANGE)
r(d, (8, 9, 28, 16), 1, fill=INK)
r(d, (9, 17, 18, 21), 1, fill=RED)
r(d, (18, 17, 27, 21), 1, fill=BLUE)
for x in (4, 28):
    r(d, (x, 24, x + 4, 64), fill=ORANGE)
star = canvas(36, 72)[0]
for turn in (0, 60, 120):
    arm = canvas(36, 72)[0]
    r(ImageDraw.Draw(arm), (15.5, 34, 20.5, 54), fill=BLUE)
    star.alpha_composite(arm.rotate(turn, Image.BICUBIC, center=(18 * S, 44 * S)))
img.alpha_composite(star)
r(d, (12, 60, 24, 68), 1, fill=SILVER)
lamps(d, 36, 72)
save(img, "ny_ambulance", (36, 72))


# the limousine: black, chrome down the sides, a television aerial on the boot
def limo(name, body, roof, chrome):
    img, d = shell(36, 96, body, (16, 78), bumper=chrome)
    r(d, (12, 8, 24, 20), fill=shade(body, 1.5))
    glass(d, 20, 28, 72, 80, roof=roof)
    r(d, (12, 36, 24, 48), fill=INK)  # the sun roof
    for x in (5, 29):
        r(d, (x, 8, x + 2, 88), fill=chrome)
    r(d, (17, 4, 19, 20), fill=chrome)
    r(d, (12, 85, 24, 87), fill=chrome)
    save(img, name, (36, 96))


limo("ny_limo", NIGHT, ASPHALT, SILVER)


# the garbage truck: a white cab, a ribbed body, bags in the hopper at the back
def garbage_truck(name, cab, box, hopper):
    img, d = canvas(40, 96)
    for wx in (2, 34):
        for y in (14.5, 64, 78):
            r(d, (wx, y - 5, wx + 4, y + 5), 1, fill=TYRE)
    r(d, (4, 2, 36, 26), 2, fill=cab, outline=shade(cab, 0.7), width=S)
    r(d, (8, 8, 32, 14), 1, fill=INK)
    poly(d, ((11, 13), (15, 9), (18, 9), (14, 13)), SKY)
    r(d, (12, 18, 28, 22), fill=ORANGE)
    r(d, (3, 28, 37, 78), 1, fill=box, outline=shade(box, 0.7), width=S)
    for y in range(32, 76, 8):
        r(d, (5, y, 35, y + 2), fill=shade(box, 0.8))
    for x in (4, 32):
        r(d, (x, 28, x + 4, 78), fill=hopper)
    r(d, (12, 48, 28, 60), fill=WHITE)  # the city's badge
    r(d, (16, 52, 24, 56), fill=hopper)
    r(d, (4, 78, 36, 95), 1, fill=hopper)
    r(d, (8, 80, 32, 90), fill=INK)
    for x, y in ((13, 85), (20, 84), (27, 86)):
        d.ellipse([(x - 4) * S, (y - 4) * S, (x + 4) * S, (y + 4) * S], fill=NIGHT, outline=SLATE, width=S)
    for x in (7, 28):
        r(d, (x, 2, x + 5, 5), fill=LAMP)
        r(d, (x, 91, x + 5, 95), fill=RED)
    save(img, name, (40, 96))


garbage_truck("ny_truck", WHITE, SILVER, PALM)


# the muscle car: a long bonnet with a scoop, black stripes nose to tail, a fastback
def muscle(name, body, stripe):
    img, d = shell(32, 64, body, (14, 50), bumper=INK)
    for x in (10, 18):
        r(d, (x, 6, x + 4, 57), fill=stripe)
    r(d, (12, 10, 20, 16), 1, fill=SLATE)
    r(d, (8, 24, 24, 31), 1, fill=INK)
    poly(d, ((10, 30), (15, 25), (18, 25), (13, 30)), SKY)
    r(d, (8, 42, 24, 55), 1, fill=INK)
    for y in (45, 49, 53):
        r(d, (9, y, 23, y + 1), fill=SLATE)
    lamps(d, 32, 64)
    r(d, (5, 60, 27, 62), fill=stripe)
    r(d, (6, 57, 11, 60), fill=RED)
    r(d, (21, 57, 26, 60), fill=RED)
    save(img, name, (32, 64))


muscle("ny_muscle", ORANGE, INK)

# the chopper, on the first city's motorbike shape: maroon tank, tan seat, chrome pipes
img, d = canvas(16, 40)
for y in (1, 29):
    r(d, (6, y, 10, y + 10), 2, fill=TYRE)
r(d, (4, 16, 12, 30), 1, fill=SILVER)  # engine and pipes
r(d, (0, 9, 16, 11), 1, fill=SILVER)
for x in (0, 13):
    r(d, (x, 9, x + 3, 11), 1, fill=INK)
d.ellipse([4 * S, 11 * S, 12 * S, 21 * S], fill=MAROON, outline=shade(MAROON, 0.6))
r(d, (7, 12, 9, 20), fill=ORANGE)
r(d, (5, 20, 11, 31), 2, fill=BRICK)
d.ellipse([6 * S, 3 * S, 10 * S, 6 * S], fill=LAMP)
r(d, (6, 31, 10, 34), fill=RED)
save(img, "ny_motorbike", (16, 40))


def burn(like, name):
    """A vehicle burnt out: soot over everything, the glass gone, rust and ash."""
    img = Image.open(OUT / f"{like}.png").convert("RGBA")
    a = np.asarray(img, float).copy()
    a[..., :3] = np.array(INK) * 0.5 + a[..., :3].mean(-1, keepdims=True) / 255 * np.array((92, 84, 84))
    img = Image.fromarray(a.clip(0, 255).astype(np.uint8), "RGBA")
    w, h = img.size
    soot = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(soot)
    for _ in range(w * h // 170):
        x, y, n = rng.uniform(4, w - 4), rng.uniform(4, h - 4), rng.uniform(2, 4)
        d.ellipse([x - n, y - n, x + n, y + n], fill=rng.choice((BRICK, UMBER, ASPHALT)) + (170,))
    out = Image.alpha_composite(img, soot.filter(ImageFilter.GaussianBlur(1)))
    out.putalpha(img.getchannel("A"))
    out.save(OUT / f"{name}.png")


for like, kind in (("ny_sedan_green", "sedan"), ("ny_police_car", "police"), ("ny_wagon", "wagon"), ("ny_van", "van"),
                   ("ny_ambulance", "ambulance"), ("ny_limo", "limo"), ("ny_truck", "truck"), ("ny_muscle", "muscle")):
    burn(like, f"ny_wreck_{kind}")

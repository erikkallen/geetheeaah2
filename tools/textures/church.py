"""Texture group: churches (tools/gen_map.py). Run through ../gen_textures.py.

Atlas tiles (T x T; walls: image top up; roofs: seen from above, for a ridge running north-south):
wall_church: white stucco with an arched stained-glass window; wall_church_plain: only the stucco
(the gables); wall_church_tower: the belfry, a bell in an arch; roof_church: pink tiles, the eave
on the left; roof_church_ridge: the same on both sides of the ridge; roof_church_cross: the top of
the tower with a neon cross, to be found by from above, at night too.
church (T x T, seen from above): the mat inside the door, a map object: where saving goes.
Own random sequence, so it changes no other group's images.
"""
from _base import *  # noqa: F401,F403

rng = random.Random(107)


def stucco():
    img = Image.new("RGBA", (T, T), WHITE)
    px = img.load()
    for _ in range(2500):
        v = rng.randint(-10, 0)
        px[rng.randrange(T), rng.randrange(T)] = tuple(c + v for c in WHITE) + (255,)
    return img, ImageDraw.Draw(img)


def arch(d, x0, y0, x1, y1, fill):  # a round-topped opening
    d.ellipse([x0, y0, x1, y0 + (x1 - x0)], fill=fill)
    d.rectangle([x0, y0 + (x1 - x0) // 2, x1, y1], fill=fill)


def wall_foot(d):
    d.rectangle([0, 116, T - 1, T - 1], fill=PINK)
    d.rectangle([0, 124, T - 1, T - 1], fill=ROSE)


img, d = stucco()
img.save(OUT / "wall_church_plain.png")

img, d = stucco()
arch(d, 36, 12, 91, 107, HOT_PINK)
arch(d, 40, 16, 87, 103, PANE)
for box, c in (((40, 64, 51, 83), YELLOW), ((76, 64, 87, 83), YELLOW), ((40, 84, 51, 103), HOT_PINK), ((76, 84, 87, 103), HOT_PINK),
               ((56, 36, 71, 51), YELLOW), ((56, 84, 71, 103), PURPLE)):  # stained glass between the lit panes
    d.rectangle(box, fill=c)
for x in (52, 72):  # the leads
    d.rectangle([x, 20, x + 3, 103], fill=INK)
for y in (32, 60, 80):
    d.rectangle([40, y, 87, y + 3], fill=INK)
wall_foot(d)
img.save(OUT / "wall_church.png")

img, d = stucco()
d.rectangle([0, 0, T - 1, 7], fill=PINK)
arch(d, 28, 16, 99, 111, PINK)
arch(d, 36, 24, 91, 111, PLUM)
d.rectangle([60, 28, 67, 43], fill=INK)  # the bell
d.ellipse([48, 40, 79, 71], fill=YELLOW)
d.polygon([(48, 56), (79, 56), (87, 84), (40, 84)], fill=YELLOW)
d.rectangle([36, 84, 91, 91], fill=ORANGE)
d.ellipse([56, 88, 71, 103], fill=INK)
img.save(OUT / "wall_church_tower.png")


def courses(d, x0, x1, step):  # rows of tiles from x0 to x1 (the rows run north-south)
    for i, x in enumerate(range(x0, x1, step)):
        for y in range(-8, T, 16):
            y += 8 * (i % 2)
            d.rectangle([x, y, x + abs(step) - 1, y + 15], fill=(PINK, BLUSH, PINK, ROSE)[rng.choice((0, 0, 1, 2, 3))])
            d.rectangle([x, y, x + abs(step) - 1, y + 3], fill=ROSE)
        d.rectangle([x, 0, x + 3, T - 1], fill=ROSE)


img = Image.new("RGBA", (T, T), PINK)
d = ImageDraw.Draw(img)
courses(d, 0, T, 16)
d.rectangle([0, 0, 7, T - 1], fill=WHITE)  # the eave
d.rectangle([8, 0, 11, T - 1], fill=PLUM)
img.save(OUT / "roof_church.png")

img = Image.new("RGBA", (T, T), PINK)
d = ImageDraw.Draw(img)
courses(d, 0, T, 16)
half = img.crop((0, 0, T // 2, T))
img.paste(half.transpose(Image.FLIP_LEFT_RIGHT), (T // 2, 0))
d.rectangle([52, 0, 75, T - 1], fill=PLUM)
d.rectangle([56, 0, 71, T - 1], fill=BLUSH)
img.save(OUT / "roof_church_ridge.png")

img, d = stucco()
d.rectangle([0, 0, T - 1, T - 1], outline=PINK, width=12)
d.rectangle([12, 12, T - 13, T - 13], outline=ROSE, width=4)
for grow, c in ((8, PLUM), (0, TUBE_PINK)):
    d.rectangle([56 - grow, 24 - grow, 71 + grow, 103 + grow], fill=c)
    d.rectangle([36 - grow, 44 - grow, 91 + grow, 59 + grow], fill=c)
d.rectangle([56, 24, 71, 103], fill=TUBE_PINK)
img.save(OUT / "roof_church_cross.png")

img, d = canvas(T, T)  # a round mat like the shops' signs
d.ellipse([8 * S, 8 * S, (T - 8) * S, (T - 8) * S], fill=INK)
d.ellipse([14 * S, 14 * S, (T - 14) * S, (T - 14) * S], fill=VIOLET)
r(d, (56, 28, 72, 100), fill=YELLOW)
r(d, (38, 44, 90, 60), fill=YELLOW)
save(img, "church", (T, T))

"""Texture group: shops (hospital, gun shop, clothes shop). Run through ../gen_textures.py.

Walls (T x T, image top up, atlas tiles): wall_hospital, wall_gunshop, wall_clothes, the ground
floor of each shop's building.
Floor signs (T x T, seen from above, map objects lying in the shop's room): shop_hospital,
shop_guns, shop_clothes. Stand on one to open the shop's menu (src/shops.rs).
Own random sequence, so it changes no other group's images.
"""
from _base import *  # noqa: F401,F403

rng = random.Random(53)


def noise(base, var, n):  # like _base.noise_tile, on this group's own sequence
    img = Image.new("RGBA", (T, T), base)
    px = img.load()
    for _ in range(n):
        d = rng.randint(-var, var)
        px[rng.randrange(T), rng.randrange(T)] = tuple(max(0, min(255, v + d)) for v in base[:3]) + (255,)
    return img


def shade(c, f):
    return tuple(max(0, min(255, int(v * f))) for v in c[:3]) + (255,)


RED, WHITE, DARK = (200, 35, 35, 255), (240, 240, 236, 255), (40, 40, 45, 255)


def cross(d, cx, cy, arm, w, fill):
    d.rectangle([cx - w, cy - arm, cx + w, cy + arm], fill=fill)
    d.rectangle([cx - arm, cy - w, cx + arm, cy + w], fill=fill)


def gun(d, x, y, k, fill):  # a pistol seen from the side, k pixels per unit
    d.rectangle([x, y, x + 9 * k, y + 2 * k], fill=fill)  # slide
    d.polygon([(x + 5 * k, y + 2 * k), (x + 8 * k, y + 2 * k), (x + 9 * k, y + 6 * k), (x + 6 * k, y + 6 * k)], fill=fill)  # grip


def shirt(d, cx, cy, k, fill):  # a T-shirt, k pixels per unit
    d.polygon([(cx - 2 * k, cy - 4 * k), (cx - 5 * k, cy - 2 * k), (cx - 4 * k, cy), (cx - 3 * k, cy - k), (cx - 3 * k, cy + 4 * k),
               (cx + 3 * k, cy + 4 * k), (cx + 3 * k, cy - k), (cx + 4 * k, cy), (cx + 5 * k, cy - 2 * k), (cx + 2 * k, cy - 4 * k)], fill=fill)


def front(base, sign, glass):  # a ground floor: sign band, a big window, a kick plate
    img = noise(base, 6, 2500)
    d = ImageDraw.Draw(img)
    d.rectangle([0, 6, T - 1, 30], fill=sign)
    d.rectangle([10, 40, T - 11, 108], fill=DARK)
    d.rectangle([13, 43, T - 14, 105], fill=glass)
    d.polygon([(18, 47), (38, 47), (22, 72), (16, 72)], fill=shade(glass, 1.4))  # reflection
    d.rectangle([0, 32, T - 1, 35], fill=TUBE_CYAN)  # a neon tube under the sign
    d.rectangle([0, 112, T - 1, T - 1], fill=shade(base, 0.7))
    d.line([(0, T - 1), (T - 1, T - 1)], fill=shade(base, 0.5), width=3)
    return img, d


img, d = front(MINT + (255,), WHITE, PANE)  # hospital: white, red cross on the sign
d.rectangle([0, 6, T - 1, 30], outline=RED, width=2)
cross(d, 64, 18, 9, 3, RED)
cross(d, 64, 74, 18, 6, (230, 230, 230, 255))  # a white cross on the window
img.save(OUT / "wall_hospital.png")

img, d = front(VIOLET + (255,), INK, PANE_LOW)  # gun shop: dark, barred window
gun(d, 46, 8, 4, TUBE_PINK)
gun(d, 52, 60, 4, (150, 150, 155, 255))
for x in range(20, T - 14, 12):
    d.line([(x, 43), (x, 105)], fill=(25, 25, 28, 255), width=3)
img.save(OUT / "wall_gunshop.png")

img, d = front(PINK + (255,), HOT_PINK, PANE)  # clothes: pink, shirts in the window
for i in range(4):
    d.rectangle([28 + i * 22, 8, 38 + i * 22, 13], fill=WHITE)  # lettering, roughly
for i, c in enumerate((TURQUOISE, HOT_PINK, YELLOW)):
    shirt(d, 34 + i * 30, 76, 4, c)
for i, c in enumerate((CYAN, YELLOW, VIOLET, WHITE) * 4):  # a Memphis zigzag along the bottom
    x = i * 8
    d.polygon([(x, 124), (x + 4, 114), (x + 8, 124)], fill=c)
img.save(OUT / "wall_clothes.png")


def sign(name, ring, draw):  # a round mat on the floor with the shop's mark
    img, d = canvas(T, T)
    d.ellipse([8 * S, 8 * S, (T - 8) * S, (T - 8) * S], fill=DARK)
    d.ellipse([14 * S, 14 * S, (T - 14) * S, (T - 14) * S], fill=ring)
    draw(d)
    save(img, name, (T, T))


sign("shop_hospital", WHITE, lambda d: cross(d, 64 * S, 64 * S, 34 * S, 12 * S, RED))
sign("shop_guns", NEON_PINK, lambda d: gun(d, 28 * S, 40 * S, 8 * S, DARK))
sign("shop_clothes", PINK, lambda d: shirt(d, 64 * S, 64 * S, 9 * S, TURQUOISE))

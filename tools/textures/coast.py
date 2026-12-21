"""Texture group: coast. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403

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

"""Texture group: coast. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403

# --- coast and marina (appended last so earlier textures keep their noise) ---
sand = noise_tile(SAND + (255,), 8, 6000)
sd, dune = ImageDraw.Draw(sand), random.Random(81)
for _ in range(18):  # shell grit, 4 px
    x, y = dune.randrange(32) * 4, dune.randrange(32) * 4
    sd.rectangle([x, y, x + 3, y + 3], fill=dune.choice((SHELL, LEMON, (232, 196, 140))))
sand.save(OUT / "sand.png")

planks = noise_tile((196, 140, 112, 255), 8, 5000)  # boards run north-south; seams wrap so it tiles
d = ImageDraw.Draw(planks)
for i, x in enumerate(range(0, T, 16)):
    d.rectangle([x, 0, x + 2, T - 1], fill=BRICK)
    y = (i * 37) % T  # staggered board ends
    d.line([(x, y), (x + 15, y)], fill=BRICK, width=2)
    for nx in (x + 4, x + 11):  # nails
        planks.putpixel((nx, (y + 3) % T), (110, 66, 60, 255))
planks.save(OUT / "planks.png")


def boat(name, hull, deck, sail=False):  # 40x96, bow up
    img, d = canvas(40, 96)
    bow = [(20, 2), (32, 22), (35, 40), (35, 88), (31, 94), (9, 94), (5, 88), (5, 40), (8, 22)]
    d.polygon([(x * S, y * S) for x, y in bow], fill=hull, outline=tuple(int(c * 0.6) for c in hull))
    d.polygon([(x * S, y * S) for x, y in ((20, 8), (29, 24), (31, 40), (31, 86), (9, 86), (9, 40), (11, 24))], fill=deck)
    if sail:
        d.line([(20 * S, 20 * S), (20 * S, 80 * S)], fill=(90, 90, 95), width=2 * S)  # boom
        d.polygon([(20 * S, 22 * S), (31 * S, 70 * S), (20 * S, 78 * S)], fill=CORAL, outline=WHITE)
        d.ellipse([18 * S, 34 * S, 22 * S, 38 * S], fill=(70, 70, 75))  # mast
    else:
        r(d, (11, 40, 29, 60), 3, fill=(235, 235, 235), outline=(170, 170, 170), width=1)  # cabin
        r(d, (13, 42, 27, 48), 2, fill=GLASS)
        r(d, (14, 88, 26, 95), 1, fill=(40, 40, 45))  # outboard motor
    save(img, name, (40, 96))


boat("boat_motor", WHITE, NEON_PINK)
boat("boat_motor_blue", TEAL, CREAM)
boat("boat_sail", WHITE, TAN, sail=True)

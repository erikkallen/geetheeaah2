"""Texture group: cars. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403


# --- cars (32x64, facing up): boxy 80s saloons. The body is 24 px wide on x 4..27, so its edges,
# windows and stripes fall on the 4 px grid of the 8-bit look ---
def car(name, body, roof, stripe):
    img, d = canvas(32, 64)
    dark, light = (tuple(min(255, int(c * f)) for c in body) for f in (0.62, 1.18))
    for wx in (2, 26):  # wheels
        for wy in (11, 43):
            r(d, (wx, wy, wx + 4, wy + 10), 1, fill=TYRE)
    r(d, (4, 2, 28, 62), 3, fill=body, outline=dark, width=S)
    r(d, (8, 4, 24, 16), 1, fill=light)  # flat bonnet
    r(d, (8, 51, 24, 58), 1, fill=light)  # boot
    for x in (5, 25):  # side stripe
        r(d, (x, 8, x + 2, 56), fill=stripe)
    r(d, (8, 16, 24, 24), 1, fill=INK)  # windscreen
    d.polygon([(v[0] * S, v[1] * S) for v in ((10, 23), (15, 17), (18, 17), (13, 23))], fill=SKY)  # glint
    r(d, (8, 24, 24, 44), 1, fill=roof)
    r(d, (8, 44, 24, 51), 1, fill=INK)  # rear window, with louvres
    for y in (46, 48):
        r(d, (9, y, 23, y + 1), fill=SLATE)
    r(d, (5, 1, 27, 3), 1, fill=NIGHT)  # black plastic bumpers
    r(d, (5, 61, 27, 63), 1, fill=NIGHT)
    for x in (6, 21):  # square lights
        r(d, (x, 3, x + 5, 6), fill=LAMP)
        r(d, (x, 57, x + 5, 61), fill=RED)
    save(img, name, (32, 64))


car("car_red", RED, CREAM, WHITE)
car("car_blue", BLUE, SKY, CYAN)
car("car_yellow", YELLOW, YELLOW, INK)  # taxi-ish
car("car_white", WHITE, WHITE, NEON_PINK)
car("car_black", NIGHT, ASPHALT, HOT_PINK)

"""Texture group: the gangsters' cars, one per city. Run through ../gen_textures.py.

car_lowrider (36x80), Miami's: long and violet, gold trim, flames on the bonnet, a white roof and the
spare wheel in a white and gold ring on the boot. ny_brougham (40x80), New York's: as wide as a truck,
black, chrome grille, a dark red vinyl roof with a slit of a rear window. And their wrecks. Their
shapes are in src/shapes.rs, the lamps in assets/defs/gangster_cars.json.
Own random sequence, so it changes no other group's images.
"""
import ny_cars
from ny_cars import burn, glass, lamps, poly, shade, shell

from _base import *  # noqa: F401,F403

ny_cars.rng = random.Random(1986)  # burn()'s soot


def ring(d, x, y, rad, fill):
    d.ellipse([(x - rad) * S, (y - rad) * S, (x + rad) * S, (y + rad) * S], fill=fill)


img, d = shell(36, 80, VIOLET, (16, 62), bumper=YELLOW)
for x in (6, 28):  # gold down the sides
    r(d, (x, 24, x + 2, 72), fill=YELLOW)
for c, back in ((HOT_PINK, 0), (YELLOW, 6)):  # flames from the grille
    poly(d, ((8, 7), (28, 7), (28, 19 - back), (23, 11 - back / 4), (18, 23 - back), (13, 11 - back / 4), (8, 19 - back)), c)
glass(d, 24, 32, 50, 57, roof=WHITE)
r(d, (13, 36, 23, 44), 1, fill=INK)  # the sun roof
ring(d, 18, 67, 7, WHITE)
ring(d, 18, 67, 4.5, YELLOW)
ring(d, 18, 67, 2, VIOLET)
lamps(d, 36, 80)
save(img, "car_lowrider", (36, 80))

img, d = shell(40, 80, INK, (16, 62))
r(d, (10, 8, 30, 21), 1, fill=NIGHT)  # the bonnet
r(d, (13, 0, 27, 6), 1, fill=SILVER)  # grille, and the chrome up from it
r(d, (18, 6, 22, 21), fill=SILVER)
for x in (6, 32):
    r(d, (x, 8, x + 2, 72), fill=SILVER)
glass(d, 22, 30, 54, 61, w=40, roof=NIGHT)
r(d, (8, 38, 32, 61), 1, fill=MAROON)  # vinyl, seams across it
for y in (42, 48):
    r(d, (8, y, 32, y + 2), fill=shade(MAROON, 0.7))
r(d, (14, 55, 26, 59), 1, fill=INK)  # nobody looks in
r(d, (10, 64, 30, 73), 1, fill=NIGHT)
lamps(d, 40, 80)
save(img, "ny_brougham", (40, 80))

burn("car_lowrider", "wreck_lowrider")
burn("ny_brougham", "ny_wreck_brougham")

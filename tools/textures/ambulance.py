"""Texture group: ambulance. A white van (36x72, facing up) with a red cross on the roof, red
stripes along the sides and red and blue roof lights. Run through ../gen_textures.py.
Its own random sequence, so it changes no other group's images.
"""
import random

from _base import *  # noqa: F401,F403

rng = random.Random(911)  # ponytail: nothing here is random yet; the seed is the group's own
WHITE, RED, BLUE = (240, 240, 236), (210, 30, 30), (40, 90, 235)

img, d = canvas(36, 72)
for wx in (3, 29):  # wheels
    for wy in (12, 52):
        r(d, (wx, wy, wx + 4, wy + 10), 1, fill=TYRE)
r(d, (5, 2, 31, 70), 5, fill=WHITE, outline=(150, 150, 150), width=S)  # body
r(d, (8, 9, 28, 16), 2, fill=GLASS)  # windshield
r(d, (5, 30, 7, 62), fill=RED)  # stripes along the sides
r(d, (29, 30, 31, 62), fill=RED)
r(d, (9, 17, 18, 21), 1, fill=RED)  # roof lights: red...
r(d, (18, 17, 27, 21), 1, fill=BLUE)  # ...and blue
r(d, (16, 30, 20, 50), fill=RED)  # the red cross on the roof
r(d, (8, 38, 28, 42), fill=RED)
r(d, (10, 64, 26, 69), 1, fill=(200, 200, 196))  # rear doors
lights(d, (7, 25), 3, 68)
save(img, "ambulance", (36, 72))

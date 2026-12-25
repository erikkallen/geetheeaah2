"""Texture group: the stripes on a stunt ramp (128x256, its top end up). Run through
../gen_textures.py. No randomness.
"""
from _base import *  # noqa: F401,F403

img, d = canvas(T, 2 * T)
for i in range(4):  # arrows up the ramp
    y = 24 + i * 60
    d.polygon([(x * S, (y + dy) * S) for x, dy in ((64, 0), (108, 34), (108, 56), (64, 22), (20, 56), (20, 34))], fill=(PINK, YELLOW)[i % 2])
for x in (0, T - 8):
    r(d, (x, 0, x + 8, 2 * T), fill=YELLOW)
r(d, (0, 0, T, 8), fill=YELLOW)
save(img, "stunt_ramp", (T, 2 * T))

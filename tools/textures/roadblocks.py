"""Texture group: the police's road block barrier (src/roadblocks.rs). Run through ../gen_textures.py.

roadblock_barrier.png, 64x32: a striped board across, on two feet, a lamp in the middle; shapes.rs
stands it up. No randomness.
"""
from _base import *  # noqa: F401,F403

W, H = 64, 32
img, d = canvas(W, H)
for x in (4, 52):  # feet
    r(d, (x, 0, x + 8, H), 1, fill=SLATE)
d.rectangle([0, 6 * S, W * S, 26 * S], fill=WHITE)
for x in range(-20, W, 24):  # slanting stripes
    d.polygon([(p * S, q * S) for p, q in ((x + 20, 6), (x + 32, 6), (x + 12, 26), (x, 26))], fill=RED)
r(d, (28, 12, 36, 20), 2, fill=ORANGE)  # the lamp, off
save(img, "roadblock_barrier", (W, H))

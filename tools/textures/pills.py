"""Texture group: the stamina pill pickup (64x64, on the ground, with the pickups' yellow glow).
Run through ../gen_textures.py. Its own random sequence, so it changes no other group's images.
"""
import random

from _base import *  # noqa: F401,F403
from pickups import pickup

rng = random.Random(4101)
DARK = (35, 37, 40)


def pill(d):
    # a capsule lying on the diagonal: red half and white half, a shine along the top, and a
    # second, smaller one beside it
    for (cx, cy, half, w), tilt in (((27, 30, 15, 8), 1), ((45, 45, 8, 5), -1)):
        dx, dy = half * 0.7, half * 0.7 * tilt
        a, b = (cx - dx, cy + dy), (cx + dx, cy - dy)
        d.line([(a[0] * S, a[1] * S), (b[0] * S, b[1] * S)], fill=DARK, width=(w + 2) * S)
        for (x, y) in (a, b):
            d.ellipse([(x - w / 2 - 1) * S, (y - w / 2 - 1) * S, (x + w / 2 + 1) * S, (y + w / 2 + 1) * S], fill=DARK)
        for (x, y), col in ((a, (210, 40, 45)), (b, (245, 245, 240))):
            d.line([(x * S, y * S), (cx * S, cy * S)], fill=col, width=w * S)
            d.ellipse([(x - w / 2) * S, (y - w / 2) * S, (x + w / 2) * S, (y + w / 2) * S], fill=col)
        # shine: a short light streak, placed a little differently on each pill
        o = rng.uniform(-0.15, 0.15)
        s0, s1 = (cx - dx * (0.5 + o), cy + dy * (0.5 + o)), (cx + dx * (0.2 - o), cy - dy * (0.2 - o))
        d.line([(s0[0] * S, (s0[1] - w / 4) * S), (s1[0] * S, (s1[1] - w / 4) * S)], fill=(255, 255, 255, 170), width=max(1, w // 3) * S)


pickup(pill, "pill")

"""Texture group: street_jobs (src/street_jobs.rs). Run through ../gen_textures.py.

Signs on the ground, seen from above, T x T with nothing around the disc: race_start (a chequered
flag), rampage_start (a skull) and checkpoint (a chequered ring, open in the middle).
"""
from _base import *  # noqa: F401,F403


def disc(d, inset, fill):
    d.ellipse([inset * S, inset * S, (T - inset) * S, (T - inset) * S], fill=fill)


img, d = canvas(T, T)
disc(d, 2, INK)
disc(d, 6, YELLOW)
disc(d, 14, INK)
r(d, (36, 28, 43, 104), fill=SILVER)  # the pole
for i in range(5):
    for j in range(4):
        y = 28 + j * 12 + (0, 4, 4, 0, 0)[i]  # it waves
        r(d, (44 + i * 10, y, 53 + i * 10, y + 11), fill=WHITE if (i + j) % 2 else NIGHT)
save(img, "race_start", (T, T))

img, d = canvas(T, T)
disc(d, 2, INK)
disc(d, 6, RED)
disc(d, 14, INK)
d.ellipse([34 * S, 24 * S, 94 * S, 82 * S], fill=WHITE)
r(d, (46, 74, 82, 102), fill=WHITE)
for x in (42, 70):
    d.ellipse([x * S, 46 * S, (x + 17) * S, 64 * S], fill=INK)
d.polygon([(64 * S, 64 * S), (58 * S, 74 * S), (70 * S, 74 * S)], fill=INK)
for x in (52, 62, 72):
    r(d, (x, 86, x + 4, 102), fill=INK)
save(img, "rampage_start", (T, T))

img, d = canvas(T, T)
for k in range(24):
    for ring, (a, b) in enumerate(((4, 14), (14, 24))):
        d.arc([a * S, a * S, (T - a) * S, (T - a) * S], k * 15, k * 15 + 15, fill=YELLOW if (k + ring) % 2 else INK, width=(b - a) * S)
save(img, "checkpoint", (T, T))

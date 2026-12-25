"""Texture group: oil. Run through ../gen_textures.py (groups run in a fixed order).

oil.png, 64x64: the puddle a burnt-out car leaves, nearly black with a purple and teal sheen.
"""
from _base import *  # noqa: F401,F403

rng = random.Random(1973)

img, d = canvas(64, 64)
blobs = [(32 + rng.uniform(-13, 13), 32 + rng.uniform(-13, 13), rng.uniform(8, 14)) for _ in range(9)]
for grow, col in ((1, (30, 20, 44)), (0.85, (14, 10, 22))):
    for x, y, k in blobs:
        d.ellipse([(x - k * grow) * S, (y - k * grow) * S, (x + k * grow) * S, (y + k * grow) * S], fill=col)
for (x, y, k), col in zip(blobs, (PURPLE, TURQUOISE, PURPLE)):
    d.arc([(x - k * 0.6) * S, (y - k * 0.6) * S, (x + k * 0.6) * S, (y + k * 0.6) * S], 200, 300, fill=col, width=3 * S)
save(img, "oil", (64, 64))

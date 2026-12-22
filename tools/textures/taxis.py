"""Texture group: taxis. The roof sign the yellow cars wear (24x12, lying on the roof, its long
side across the car) and the hand a waiting fare waves (32x32, floating over their head).
Run through ../gen_textures.py. Its own random sequence, so it changes no other group's images.
"""
import random

from _base import *  # noqa: F401,F403

rng = random.Random(5150)  # ponytail: nothing here is random yet; the seed is the group's own
DARK = (30, 30, 34, 255)
YELLOW = (245, 205, 50, 255)
WHITE = (250, 250, 245, 255)
SKIN = (235, 190, 150, 255)

# the roof sign: a light box with a dark rim and a strip of checks along the middle
img, d = canvas(24, 12)
d.rounded_rectangle([1 * S, 1 * S, 23 * S, 11 * S], 2 * S, fill=WHITE, outline=DARK, width=S)
for i in range(5):
    d.rectangle([(3 + i * 4) * S, 4 * S, (5 + i * 4) * S, 8 * S], fill=DARK if i % 2 == 0 else YELLOW)
save(img, "taxi_sign", (24, 12))

# the waving hand: a yellow badge with a raised open hand
img, d = canvas(32, 32)
d.ellipse([1 * S, 1 * S, 31 * S, 31 * S], fill=YELLOW, outline=DARK, width=2 * S)
d.rounded_rectangle([10 * S, 14 * S, 22 * S, 26 * S], 3 * S, fill=SKIN, outline=DARK, width=S)  # palm
for i, top in enumerate((7, 5, 6, 8)):  # fingers
    x = 10 + i * 3
    d.rounded_rectangle([x * S, top * S, (x + 3) * S, 17 * S], S, fill=SKIN, outline=DARK, width=S)
d.rounded_rectangle([5 * S, 15 * S, 11 * S, 19 * S], S, fill=SKIN, outline=DARK, width=S)  # thumb
save(img, "taxi_wave", (32, 32))

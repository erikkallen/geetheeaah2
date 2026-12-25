"""Texture group: the hidden package (64x64, on the ground, like the other pickups). Run through
../gen_textures.py. No randomness.
"""
from _base import *  # noqa: F401,F403
from pickups import pickup

DARK = (35, 37, 40)


def package(d):
    # a parcel in brown paper, tied both ways with pink string, a bow in the middle
    r(d, (12, 14, 52, 50), 2, fill=(178, 128, 82), outline=DARK, width=S)
    r(d, (12, 14, 52, 20), 2, fill=(206, 158, 108))
    r(d, (30, 14, 34, 50), 0, fill=PINK)
    r(d, (12, 30, 52, 34), 0, fill=PINK)
    for x in (20, 32):
        d.ellipse([x * S, 25 * S, (x + 12) * S, 39 * S], outline=PINK, width=4 * S)


pickup(package, "package")

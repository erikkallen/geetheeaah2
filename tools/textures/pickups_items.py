"""Texture group: health, armor and money pickups (64x64, on the ground, like the guns in
pickups.py and with the same yellow glow). Run through ../gen_textures.py. No randomness.
"""
from _base import *  # noqa: F401,F403
from pickups import pickup

DARK = (35, 37, 40)


def health_pack(d):
    # white first-aid box seen from above, red cross on the lid, a handle at the top
    r(d, (20, 13, 44, 17), 1, fill=DARK)  # handle
    r(d, (14, 16, 50, 50), 3, fill=(245, 245, 245), outline=DARK, width=S)
    r(d, (28, 21, 36, 45), 1, fill=(215, 30, 30))
    r(d, (20, 29, 44, 37), 1, fill=(215, 30, 30))


def armor_vest(d):
    # body armour lying flat: shoulders, neck cut-out, a darker front plate
    blue, plate = (60, 95, 160), (35, 60, 110)
    d.polygon([(x * S, y * S) for x, y in ((18, 10), (26, 10), (32, 17), (38, 10), (46, 10), (50, 22), (48, 54), (16, 54), (14, 22))], fill=blue, outline=DARK, width=S)
    r(d, (22, 26, 42, 46), 2, fill=plate)
    for y in (30, 36, 42):  # straps
        d.line([(16 * S, y * S), (22 * S, y * S)], fill=DARK, width=S)
        d.line([(42 * S, y * S), (48 * S, y * S)], fill=DARK, width=S)


def cash(d):
    # a small stack of banknotes with a paper band round the middle
    for dx, dy in ((3, 3), (1, 1), (-1, -1)):
        r(d, (14 + dx, 20 + dy, 50 + dx, 44 + dy), 2, fill=(110, 175, 100), outline=(50, 100, 45), width=S)
    r(d, (17, 21, 47, 41), 1, outline=(70, 130, 65), width=S)
    d.ellipse([26 * S, 24 * S, 38 * S, 38 * S], fill=(70, 130, 65))
    r(d, (29, 18, 35, 46), 0, fill=(235, 225, 190))  # band


pickup(health_pack, "health_pack")
pickup(armor_vest, "armor_vest")
pickup(cash, "cash")

"""Texture group: pickups. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403

# --- pickups (64x64, on the ground; gun points up) ---
METAL, DARK, WOOD = (90, 95, 100), (35, 37, 40), (130, 85, 50)


def pickup(draw, name):
    img, d = canvas(64, 64)
    d.ellipse([4 * S, 4 * S, 60 * S, 60 * S], fill=(255, 220, 60, 70))  # glow so it reads as an item
    draw(d)
    save(img, name, (64, 64))


def pistol(d):
    r(d, (29, 10, 35, 40), 1, fill=METAL, outline=DARK, width=1)  # slide
    r(d, (27, 36, 37, 54), 2, fill=DARK)  # grip
    d.ellipse([30 * S, 36 * S, 38 * S, 44 * S], outline=DARK, width=S)  # trigger guard


def shotgun(d):
    r(d, (30, 4, 34, 34), 1, fill=METAL, outline=DARK, width=1)  # barrel
    r(d, (29, 14, 35, 26), 1, fill=WOOD)  # pump
    r(d, (28, 32, 36, 42), 1, fill=DARK)  # receiver
    d.polygon([(v[0] * S, v[1] * S) for v in ((28, 42), (36, 42), (38, 60), (26, 60))], fill=WOOD)  # stock


def smg(d):
    r(d, (30, 8, 34, 20), 1, fill=METAL)  # barrel
    r(d, (27, 18, 37, 40), 2, fill=DARK, outline=METAL, width=1)
    r(d, (37, 22, 47, 27), 1, fill=DARK)  # side magazine
    r(d, (29, 40, 35, 52), 1, fill=METAL)  # wire stock
    d.line([(26 * S, 52 * S), (38 * S, 52 * S)], fill=METAL, width=2 * S)


def ammo(d):
    r(d, (18, 20, 46, 44), 3, fill=(80, 100, 50), outline=(50, 65, 30), width=1)
    r(d, (22, 28, 42, 36), 1, fill=(220, 190, 70))
    for bx in (25, 30, 35):
        r(d, (bx, 29, bx + 3, 35), 1, fill=(180, 120, 40))


pickup(pistol, "gun_pistol")
pickup(shotgun, "gun_shotgun")
pickup(smg, "gun_smg")
pickup(ammo, "ammo")

"""Texture group: props. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403

# --- map objects (T x T top views, transparent, like tree_top) ---
def obj(draw, name, px=T):
    img, d = canvas(px, px)
    draw(d)
    save(img, name, (px, px))


def phone_booth(d):  # square booth roof: red with a white phone sign, door on the south side
    r(d, (20, 20, 108, 108), 6, fill=(150, 20, 20))
    r(d, (26, 26, 102, 102), 4, fill=(200, 35, 35))
    r(d, (40, 104, 88, 112), 2, fill=GLASS)  # door glass peeks out
    r(d, (44, 54, 84, 74), 4, fill=(245, 245, 245))
    d.arc([50 * S, 50 * S, 78 * S, 68 * S], 200, 340, fill=(200, 35, 35), width=4 * S)  # handset
    for hx in (49, 73):
        r(d, (hx, 60, hx + 6, 66), 2, fill=(200, 35, 35))


def phone_pole(d):  # wall-mounted payphone hood, open on the south side
    d.pieslice([24 * S, 24 * S, 104 * S, 104 * S], 180, 360, fill=(60, 120, 200))
    d.pieslice([34 * S, 34 * S, 94 * S, 94 * S], 180, 360, fill=(80, 150, 230))
    r(d, (50, 50, 78, 64), 3, fill=(50, 50, 55))  # phone unit
    r(d, (54, 53, 74, 58), 1, fill=(160, 200, 160))  # display


def street_light(d):  # post at the centre (= object position), arm reaching north to the lamp head
    d.ellipse([40 * S, 4 * S, 88 * S, 52 * S], fill=(255, 230, 150, 50))  # glow
    d.ellipse([50 * S, 14 * S, 78 * S, 42 * S], fill=(255, 240, 180, 90))
    r(d, (60, 30, 68, 66), 3, fill=(70, 75, 80))  # arm
    r(d, (54, 16, 74, 40), 6, fill=(60, 65, 70), outline=(40, 42, 45), width=1)
    r(d, (58, 20, 70, 36), 4, fill=(255, 240, 180))
    d.ellipse([58 * S, 58 * S, 70 * S, 70 * S], fill=(50, 52, 56))  # post top


def double_light(d):  # two heads on a T-bar over a median
    r(d, (24, 60, 104, 68), 3, fill=(70, 75, 80))
    for hx in (14, 94):
        r(d, (hx, 52, hx + 20, 76), 6, fill=(60, 65, 70), outline=(40, 42, 45), width=1)
        r(d, (hx + 4, 56, hx + 16, 72), 4, fill=(255, 240, 180))
    d.ellipse([58 * S, 58 * S, 70 * S, 70 * S], fill=(50, 52, 56))


obj(phone_booth, "phone_booth")
obj(phone_pole, "phone_pole")
obj(street_light, "street_light")
obj(double_light, "street_light_double")

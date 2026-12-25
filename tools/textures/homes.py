"""Texture group: homes. Run through ../gen_textures.py (groups run in a fixed order).

The round mats in front of a safehouse's door, like the shops' and the church's: home_sale.png
(yellow, a house with a dollar sign) and home.png (turquoise, the house is yours).
"""
from _base import *  # noqa: F401,F403


def mat(name, ground, house, sign):
    img, d = canvas(T, T)
    d.ellipse([8 * S, 8 * S, (T - 8) * S, (T - 8) * S], fill=INK)
    d.ellipse([14 * S, 14 * S, (T - 14) * S, (T - 14) * S], fill=ground)
    d.polygon([(x * S, y * S) for x, y in ((64, 24), (102, 60), (26, 60))], fill=house)  # the roof
    r(d, (36, 60, 92, 96), fill=house)
    sign(d)
    save(img, name, (T, T))


def dollar(d):
    for box in ((60, 48, 68, 94), (52, 54, 76, 60), (52, 54, 58, 72), (52, 68, 76, 74), (70, 70, 76, 88), (52, 82, 76, 88)):
        r(d, box, fill=LEMON)


def door(d):
    r(d, (56, 72, 72, 96), fill=LEMON)


mat("home_sale", YELLOW, PLUM, dollar)
mat("home", TURQUOISE, PLUM, door)

"""Texture group: HUD icons (64x64, drawn at ~32 px on screen). Run through ../gen_textures.py.

Side views, guns point right. Each icon is a light silhouette with darker details; a dark
outline is added around the whole shape afterwards so it reads on the dark HUD panels.
No randomness. Add an icon: write a function drawing it in unscaled 64x64 pixels and call icon().
"""
from PIL import ImageFilter
from _base import *  # noqa: F401,F403

OUTLINE = (20, 20, 24, 255)
OUTLINE_PX = 3  # outline width, unscaled pixels
GUN, GUN_DARK = (215, 220, 228), (120, 125, 135)


def icon(draw, name):
    img, d = canvas(64, 64)
    draw(d)
    # outline: the shape's alpha grown by OUTLINE_PX, filled dark, under the shape
    grown = img.getchannel("A").filter(ImageFilter.MaxFilter(2 * OUTLINE_PX * S + 1))
    out = Image.new("RGBA", img.size, OUTLINE)
    out.putalpha(grown)
    out.alpha_composite(img)
    save(out, name, (64, 64))


def poly(d, pts, **kw):
    d.polygon([(x * S, y * S) for x, y in pts], **kw)


def pistol(d):
    r(d, (10, 18, 54, 28), 2, fill=GUN)  # slide
    poly(d, ((14, 26), (28, 26), (26, 52), (12, 52)), fill=GUN)  # grip
    d.arc([24 * S, 22 * S, 38 * S, 38 * S], 0, 180, fill=GUN, width=3 * S)  # trigger guard
    for x in (40, 44, 48):  # slide serrations
        d.line([(x * S, 20 * S), (x * S, 26 * S)], fill=GUN_DARK, width=S)


def shotgun(d):
    r(d, (22, 24, 59, 29), 1, fill=GUN)  # barrel
    r(d, (34, 30, 50, 35), 2, fill=GUN_DARK, outline=GUN, width=S)  # pump under the barrel
    r(d, (16, 23, 26, 34), 1, fill=GUN)  # receiver
    poly(d, ((5, 30), (17, 26), (17, 35), (6, 42)), fill=GUN)  # stock
    d.arc([16 * S, 30 * S, 26 * S, 40 * S], 0, 180, fill=GUN, width=2 * S)  # trigger guard


def smg(d):
    r(d, (14, 18, 46, 30), 2, fill=GUN)  # body
    r(d, (46, 22, 58, 26), 1, fill=GUN)  # barrel
    r(d, (30, 28, 36, 50), 1, fill=GUN_DARK, outline=GUN, width=S)  # magazine
    poly(d, ((16, 28), (24, 28), (22, 44), (14, 44)), fill=GUN)  # grip
    d.line([(4 * S, 20 * S), (14 * S, 20 * S), (4 * S, 30 * S), (14 * S, 28 * S)], fill=GUN, width=3 * S)  # wire stock


def ammo(d):
    # three cartridges standing up: brass case, copper bullet
    for x in (14, 28, 42):
        r(d, (x, 26, x + 9, 54), 1, fill=(235, 205, 110))
        d.chord([x * S, 12 * S, (x + 9) * S, 32 * S], 180, 360, fill=(230, 150, 90))
        d.line([(x * S, 48 * S), ((x + 9) * S, 48 * S)], fill=(170, 135, 60), width=S)  # rim


def health(d):
    # medical cross
    c = (240, 90, 90)
    r(d, (24, 8, 40, 56), 2, fill=c)
    r(d, (8, 24, 56, 40), 2, fill=c)
    r(d, (26, 10, 30, 22), 1, fill=(255, 180, 180))  # highlight


def armor(d):
    # vest: shoulders, neck cut-out, a plate in front
    c = (130, 170, 235)
    poly(d, ((14, 8), (24, 8), (32, 16), (40, 8), (50, 8), (54, 20), (52, 56), (12, 56), (10, 20)), fill=c)
    r(d, (20, 26, 44, 46), 3, fill=(85, 120, 190))  # plate
    d.line([(32 * S, 18 * S), (32 * S, 56 * S)], fill=(85, 120, 190), width=S)  # zip


def money(d):
    # banknote with a coin in the middle
    r(d, (4, 16, 60, 48), 3, fill=(140, 215, 130))
    r(d, (8, 20, 56, 44), 2, outline=(80, 150, 75), width=S)
    d.ellipse([24 * S, 22 * S, 40 * S, 42 * S], fill=(80, 150, 75))
    d.line([(32 * S, 25 * S), (32 * S, 39 * S)], fill=(140, 215, 130), width=2 * S)  # a "1"


def fist(d):
    # a clenched fist from the front: four knuckles over a palm, the thumb across
    c, dark = (235, 190, 150), (170, 120, 90)
    r(d, (14, 22, 50, 52), 6, fill=c)  # palm
    for x in (14, 23, 32, 41):  # fingers
        r(d, (x, 12, x + 9, 30), 4, fill=c, outline=dark, width=S)
    r(d, (14, 32, 40, 40), 4, fill=c, outline=dark, width=S)  # thumb


icon(pistol, "icon_pistol")
icon(shotgun, "icon_shotgun")
icon(smg, "icon_smg")
icon(ammo, "icon_ammo")
icon(health, "icon_health")
icon(armor, "icon_armor")
icon(money, "icon_money")
icon(fist, "icon_fist")

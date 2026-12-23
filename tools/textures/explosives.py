"""Texture group: missile launcher, grenade and petrol bomb. Run through ../gen_textures.py.

For each: gun_<name>.png to pick up and icon_<name>.png on the HUD (as pickups.py and
hud_icons.py draw them); rocket.png, grenade.png and molotov.png in the air (the last two in hand
as well) and held_launcher.png. All 64x64, pointing up. No randomness.
"""
from _base import *  # noqa: F401,F403
from hud_icons import GUN, GUN_DARK, icon, poly
from pickups import pickup


def sprite(draw, name):
    img, d = canvas(64, 64)
    draw(d)
    save(img, name, (64, 64))


def launcher(d):
    r(d, (24, 4, 40, 60), 2, fill=PALM, outline=INK, width=S)  # tube
    r(d, (28, 4, 32, 60), fill=GREEN)  # light along it
    r(d, (22, 4, 42, 12), 2, fill=SLATE)  # muzzle
    r(d, (22, 52, 42, 60), 2, fill=SLATE)
    r(d, (16, 24, 24, 36), 1, fill=INK)  # sight
    r(d, (24, 40, 40, 44), fill=YELLOW)


def rocket(d):
    poly(d, ((20, 44), (28, 34), (36, 34), (44, 44), (44, 52), (20, 52)), fill=RED)  # fins
    r(d, (26, 16, 38, 50), 1, fill=CREAM)
    poly(d, ((26, 18), (32, 4), (38, 18)), fill=RED)
    poly(d, ((26, 50), (38, 50), (32, 63)), fill=YELLOW)  # flame


def grenade(d):
    d.ellipse([12 * S, 20 * S, 52 * S, 62 * S], fill=GREEN, outline=INK, width=2 * S)
    for y in (32, 44):  # grooves
        d.line([(16 * S, y * S), (48 * S, y * S)], fill=PALM, width=4 * S)
    d.line([(32 * S, 24 * S), (32 * S, 58 * S)], fill=PALM, width=4 * S)
    r(d, (24, 8, 40, 22), 2, fill=SILVER)
    poly(d, ((40, 8), (56, 20), (52, 28), (38, 16)), fill=SILVER)  # lever
    d.ellipse([8 * S, 4 * S, 24 * S, 20 * S], outline=YELLOW, width=4 * S)  # pin


def molotov(d):
    r(d, (20, 28, 44, 62), 5, fill=ORANGE, outline=UMBER, width=2 * S)  # bottle
    r(d, (24, 32, 28, 56), fill=LEMON)
    r(d, (28, 16, 36, 30), 1, fill=ORANGE)  # neck
    r(d, (26, 12, 38, 20), 1, fill=WHITE)  # rag
    poly(d, ((24, 14), (32, 0), (40, 14)), fill=RED)  # burning
    poly(d, ((28, 14), (32, 4), (36, 14)), fill=YELLOW)


def launcher_icon(d):
    r(d, (4, 20, 52, 32), 2, fill=GUN)  # tube
    r(d, (4, 18, 12, 34), 2, fill=GUN_DARK)
    poly(d, ((52, 20), (61, 26), (52, 32)), fill=RED)  # the rocket's nose
    r(d, (26, 32, 32, 48), 1, fill=GUN)  # grips
    r(d, (38, 32, 44, 44), 1, fill=GUN_DARK)
    r(d, (24, 12, 36, 18), 1, fill=GUN_DARK)  # sight


for name, draw, small in (("launcher", launcher, launcher_icon), ("grenade", grenade, grenade), ("molotov", molotov, molotov)):
    pickup(draw, f"gun_{name}")
    icon(small, f"icon_{name}")
sprite(launcher, "held_launcher")
sprite(rocket, "rocket")
sprite(grenade, "grenade")
sprite(molotov, "molotov")

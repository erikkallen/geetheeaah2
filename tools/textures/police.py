"""Texture group: police. Run through ../gen_textures.py (groups run in a fixed order).

No random numbers: the police car is drawn the same every time.
"""
from _base import *  # noqa: F401,F403


# --- police car (32x64, facing up): white doors and roof, black bonnet and boot, light bar ---
def police_car(name):
    img, d = canvas(32, 64)
    for wx in (3, 25):  # wheels
        for wy in (12, 44):
            r(d, (wx, wy, wx + 4, wy + 10), 1, fill=TYRE)
    r(d, (5, 3, 27, 61), 6, fill=(30, 30, 35), outline=(10, 10, 12), width=S)  # black body
    r(d, (5, 17, 27, 49), 2, fill=(235, 235, 235))  # white doors
    r(d, (8, 17, 24, 23), 2, fill=GLASS)  # windshield
    r(d, (8, 23, 24, 44), 2, fill=(245, 245, 245))  # roof
    r(d, (8, 44, 24, 49), 2, fill=GLASS)  # rear window
    r(d, (9, 30, 16, 34), 1, fill=(220, 30, 30))  # light bar: red...
    r(d, (16, 30, 23, 34), 1, fill=(40, 90, 235))  # ...and blue
    lights(d, (7, 21), 4, 58)
    save(img, name, (32, 64))


police_car("police_car")


# --- police officer on foot: navy uniform and cap, like the pedestrians in people.py ---
# officer.png, officer_walk.png (4 frames), officer_dead.png; officer_down.png (punched) as in
# melee.py. Both modules have already run by now (they come earlier in GROUPS, or are imported
# here first): only their functions are reused, with their own random streams.
from people import person  # noqa: E402
from melee import down  # noqa: E402

NAVY, OFFICER_HAIR, OFFICER_SKIN = (35, 45, 95), (40, 30, 20), (225, 185, 145)
person("officer", NAVY, OFFICER_HAIR, skin=OFFICER_SKIN, cap=(25, 30, 60))
down("officer", NAVY, OFFICER_HAIR, OFFICER_SKIN)

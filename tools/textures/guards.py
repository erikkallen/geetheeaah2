"""Texture group: armed guards and the people they guard (src/guards.rs). Run through ../gen_textures.py.

guard: a near-black suit with a white shirt, slicked-back black hair and sunglasses.
mobster (the target): a cream suit and a cream hat with a dark band. <name>_walk (128x32),
_down, _beaten and _dead (48x48): the poses of people.py and melee.py. No random numbers of its own but the stars
and drops of melee.py.
"""
import melee
from _base import *  # noqa: F401,F403
from people import WALK, dead, person_frame

LOOKS = {"guard": (INK, INK, (214, 164, 124), None), "mobster": (CREAM, UMBER, (214, 164, 124), CREAM)}


def dress(img, i, name):
    """The details that tell them from people in the street, on walk frame `i` (32 px each)."""
    d = ImageDraw.Draw(img)
    x = 32 * i
    if name == "guard":  # facing up: glasses across the face
        d.rectangle([x + 12, 11, x + 19, 12], fill=NIGHT)
        d.rectangle([x + 8, 12, x + 11, 15], fill=WHITE)  # the lapels show at the shoulders
        d.rectangle([x + 20, 12, x + 23, 15], fill=WHITE)
    else:  # the hat: a brim, a dark band round the crown, a crease along it
        big, b = canvas(32, 32)
        b.ellipse([9 * S, 8 * S, 23 * S, 22 * S], fill=CREAM, outline=TAN, width=S)
        b.ellipse([11 * S, 10 * S, 21 * S, 20 * S], fill=NIGHT)
        b.ellipse([12 * S, 11 * S, 20 * S, 18 * S], fill=WHITE)
        b.rectangle([15.5 * S, 11 * S, 16.5 * S, 17 * S], fill=TAN)
        img.alpha_composite(big.resize((32, 32), Image.LANCZOS), (x, 0))


# melee.py draws from its group's random sequence: lend it another, so groups after this one
# get the same numbers with or without it
theirs, melee.rng = melee.rng, random.Random(1987)
for name, (suit, hair, skin, hat) in LOOKS.items():
    sheet = Image.new("RGBA", (32 * len(WALK), 32), (0, 0, 0, 0))
    for i, step in enumerate(WALK):
        sheet.paste(person_frame(suit, hair, skin, None, step), (32 * i, 0))
        dress(sheet, i, name)
    sheet.save(OUT / f"{name}_walk.png")
    melee.down(name, suit, hair, skin)
    melee.beaten(name, suit, hair, skin)
    dead(name, suit, hair, skin, hat)
melee.rng = theirs

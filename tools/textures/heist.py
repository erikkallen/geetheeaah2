"""Texture group: Doyle's bank heist (assets/missions/doyle_*.luau). Run through ../gen_textures.py.

robber: a violet jumpsuit, black gloves and a black ski mask with a slit for the eyes, in the poses of
people.py and melee.py (robber_walk 128x32, _down, _beaten and _dead 48x48). money_bag.png, 64x64: a
sack of money, on their backs. bank_sign.png, 128x128: a board that says BANK $. src/shapes.rs
gives the last two their shape. No random numbers of its own but the stars and drops of melee.py.
"""
import melee
from _base import *  # noqa: F401,F403
from people import WALK, dead, person_frame
from police_station import LETTERS, text

theirs, melee.rng = melee.rng, random.Random(1985)  # as guards.py: melee.py's own sequence stays as it is
sheet = Image.new("RGBA", (32 * len(WALK), 32), (0, 0, 0, 0))
for i, step in enumerate(WALK):
    sheet.paste(person_frame(VIOLET, INK, INK, None, step), (32 * i, 0))
    ImageDraw.Draw(sheet).rectangle([32 * i + 12, 12, 32 * i + 19, 13], fill=SKIN)  # facing up: the eyes
sheet.save(OUT / "robber_walk.png")
melee.down("robber", VIOLET, INK, INK)
melee.beaten("robber", VIOLET, INK, INK)
dead("robber", VIOLET, INK, INK, None)
melee.rng = theirs

img, d = canvas(64, 64)
d.ellipse([4 * S, 4 * S, 60 * S, 60 * S], fill=SAND, outline=TAN, width=2 * S)
r(d, (24, 4, 40, 12), 2, fill=BRICK)  # tied up
r(d, (20, 24, 44, 48), 2, fill=GREEN)
r(d, (28, 28, 36, 44), 0, fill=LEMON)
save(img, "money_bag", (64, 64))

LETTERS.update({"B": ("##.", "#.#", "##.", "#.#", "##."), "K": ("#.#", "#.#", "##.", "#.#", "#.#"), "$": (".##", "##.", ".#.", ".##", "##.")})
img = Image.new("RGBA", (T, T), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rectangle([4, 44, 123, 79], fill=YELLOW)
d.rectangle([8, 48, 119, 75], fill=NIGHT)
text(d, "BANK", 16, 52, 4, WHITE)
d.rectangle([84, 48, 119, 75], fill=GREEN)
text(d, "$", 96, 52, 4, LEMON)
img.save(OUT / "bank_sign.png")

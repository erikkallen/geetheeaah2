"""Texture group: the player's parts, tinted in the game from the look picked on the character
screen (src/character.rs). Run through ../gen_textures.py. Draws no random numbers.

player_parts_<body>.png (128x256): the player's walk cycle (4 frames of 32x32, as
<name>_walk.png in people.py) once per row of 32 px, one part per row, in drawing order. Each
part is drawn whole (also where a later part covers it) in grey: the brightness is the shade,
the game multiplies it by the part's colour and lays the rows over each other.
"""
from _base import *  # noqa: F401,F403
WALK = (0, 1, 0, -1)  # the walk cycle of people.py

# rows, in drawing order: shoes, sleeves, hands, body, head, hair, cap, visor
PARTS = ["shoes", "sleeves", "hands", "body", "head", "hair", "cap", "visor"]
# half the width of the body (people.py: 8); the arms sit beside it
BODIES = {"slim": 6, "regular": 8, "broad": 10}
WHITE = (255, 255, 255)


def grey(f):
    return tuple(int(255 * f) for _ in range(3))


def frame(part, half, step):
    """One part of one frame (32x32), geometry as people.person_frame."""
    img, d = canvas(32, 32)
    if part == "shoes":
        for fx, sgn in ((11, -1), (17, 1)):
            fy = 15 + sgn * step * 5
            d.ellipse([fx * S, fy * S, (fx + 4) * S, (fy + 6) * S], fill=WHITE)
    for ax, sgn in ((16 - half - 2, 1), (16 + half - 2, -1)):
        ay = sgn * step * 2
        if part == "sleeves":
            d.ellipse([ax * S, (13 + ay) * S, (ax + 4) * S, (21 + ay) * S], fill=WHITE)
        if part == "hands":
            d.ellipse([ax * S, (9 + ay) * S, (ax + 4) * S, (13 + ay) * S], fill=WHITE)
    if part == "body":
        d.ellipse([(16 - half) * S, 12 * S, (16 + half) * S, 22 * S], fill=WHITE, outline=grey(0.6), width=S)
    if part == "head":
        d.ellipse([11 * S, 10 * S, 21 * S, 20 * S], fill=WHITE)
    if part == "hair":
        d.chord([11 * S, 10 * S, 21 * S, 20 * S], 0, 180, fill=WHITE)
    if part == "cap":
        d.ellipse([11 * S, 10 * S, 21 * S, 20 * S], fill=WHITE)
    if part == "visor":
        d.ellipse([13 * S, 7 * S, 19 * S, 13 * S], fill=grey(0.7))
    return img.resize((32, 32), Image.LANCZOS)


for body, half in BODIES.items():
    sheet = Image.new("RGBA", (32 * len(WALK), 32 * len(PARTS)), (0, 0, 0, 0))
    for row, part in enumerate(PARTS):
        for i, step in enumerate(WALK):
            sheet.paste(frame(part, half, step), (32 * i, 32 * row))
    sheet.save(OUT / f"player_parts_{body}.png")

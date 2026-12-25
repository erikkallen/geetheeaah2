"""Texture group: Candy, Lola's singer. Run through ../gen_textures.py.

candy_walk (128x32), candy_down, candy_dead, candy_beaten (48x48): the poses of people.py and
melee.py in a red dress full of gold sequins, with big blonde hair. A story character, not one
of the random pedestrians. The sequins have their own random sequence.
"""
from _base import *  # noqa: F401,F403
from melee import beaten, down
from people import WALK, dead, person_frame

DRESS, HAIR, TAN_SKIN = RED, LEMON, (240, 196, 160)
rng = random.Random(1986)


def glam(img, heads, hair):
    """Sequins on the dress and hair standing out around each head (boxes in px)."""
    for y in range(img.height):  # only on the dress's own red, so not on skin, blood or shoes
        for x in range(img.width):
            c = img.getpixel((x, y))
            if c[3] > 200 and c[0] > 190 and c[1] < 70 and c[2] < 80 and rng.random() < 0.3:
                img.putpixel((x, y), rng.choice((YELLOW, LEMON, ROSE)) + (255,))
    big, d = canvas(*img.size)
    for hx0, hy0, hx1, hy1 in heads:
        x0, y0, x1, y1 = hair(hx0, hy0, hx1, hy1)
        d.ellipse([x0 * S, y0 * S, x1 * S, y1 * S], fill=HAIR, outline=ORANGE, width=S)
        d.ellipse([hx0 * S, hy0 * S, hx1 * S, hy1 * S], fill=(0, 0, 0, 0))  # the head itself stays
    return Image.alpha_composite(img, big.resize(img.size, Image.LANCZOS))


sheet = Image.new("RGBA", (32 * len(WALK), 32), (0, 0, 0, 0))
for i, step in enumerate(WALK):
    sheet.paste(person_frame(DRESS, HAIR, TAN_SKIN, None, step), (32 * i, 0))
glam(sheet, [(32 * i + 11, 10, 32 * i + 21, 20) for i in range(len(WALK))], lambda x0, y0, x1, y1: (x0 - 2, y0, x1 + 2, y1 + 2)).save(OUT / "candy_walk.png")

down("candy", DRESS, HAIR, TAN_SKIN)
beaten("candy", DRESS, HAIR, TAN_SKIN)
dead("candy", DRESS, HAIR, TAN_SKIN, None)
for pose, head in (("down", (19, 8, 29, 17)), ("beaten", (20, 8, 30, 17)), ("dead", (27, 7, 37, 16)), ("shot", (17, 8, 27, 17))):
    f = OUT / f"candy_{pose}.png"
    glam(Image.open(f), [head], lambda x0, y0, x1, y1: (x0 - 3, y0 - 3, x1 + 3, y1 + 1)).save(f)

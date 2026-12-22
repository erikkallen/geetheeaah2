"""Shared helpers and settings for the texture groups (see ../gen_textures.py).

Sprites face up (north): cars 32x64, trucks 40x96, motorbikes 16x40, people 32x32 (dead 48x48), pickups and blood 64x64.
Tiles and map objects (trees, lamps, phones) are 128x128; tiles are seamless.
Usage: python3 tools/gen_textures.py [--8bit] [out_dir] [preview.png]
"""
import random, sys
from pathlib import Path
from PIL import Image, ImageDraw
from _palette import *  # noqa: F401,F403  (the colours by name)

OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent.parent.parent / "assets/textures"  # the repo's assets/textures
OUT.mkdir(parents=True, exist_ok=True)
S = 4  # supersample factor for smooth edges
random.seed(7)


def save(img, name, size):
    img.resize(size, Image.LANCZOS).save(OUT / f"{name}.png")


def canvas(w, h):
    img = Image.new("RGBA", (w * S, h * S), (0, 0, 0, 0))
    return img, ImageDraw.Draw(img)


def noise_tile(base, var, n):
    img = Image.new("RGBA", (T, T), base)
    px = img.load()
    for _ in range(n):
        d = random.randint(-var, var)
        px[random.randrange(T), random.randrange(T)] = tuple(max(0, min(255, v + d)) for v in base[:3]) + (255,)
    return img



# tile size, sidewalk margin on road tiles. Scale: cars are 32px wide, a lane is 48px,
# a road tile is 16px sidewalk + 96px road + 16px sidewalk.
T, M = 128, 16
LINE = (235, 235, 235, 255)

GLASS, TYRE = (40, 55, 75), (25, 25, 25)


def r(d, box, rad=0, **kw):  # rounded rect in unscaled pixels
    d.rounded_rectangle([v * S for v in box], rad * S, **kw)


def lights(d, xs, front, back, w=4):
    for hx in xs:
        r(d, (hx, front, hx + w, front + 2), 1, fill=LAMP)
        r(d, (hx, back, hx + w, back + 1), fill=RED)

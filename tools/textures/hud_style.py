"""Texture group: parts of the HUD's styles (src/style.rs). Run through ../gen_textures.py.

White, tinted by the game. hud_star, hud_star_off: a wanted star with light around it, and one
that isn't lit, 64x64. hud_checker: a cab's checkers in two rows of 8 px, fading to the right,
512x16. No randomness.
"""
import math

from PIL import ImageFilter
from _base import *  # noqa: F401,F403

N = 64


def star_points(radius):
    c = N * S / 2
    return [(c + radius * S * k * math.sin(i * math.pi / 5), c - radius * S * k * math.cos(i * math.pi / 5)) for i in range(10) for k in [1 if i % 2 == 0 else 0.45]]


def star(name, lit):
    img, d = canvas(N, N)
    clear = Image.new("RGBA", img.size, (*WHITE, 0))
    img.paste(clear)
    d = ImageDraw.Draw(img)
    if lit:
        d.polygon(star_points(19), fill=(*WHITE, 255))
        halo = img.getchannel("A").filter(ImageFilter.GaussianBlur(5 * S)).point(lambda a: int(a * 0.75))
        out = clear.copy()
        out.putalpha(halo)
        out.alpha_composite(img)
        img = out
    else:
        d.polygon(star_points(19), fill=(*WHITE, 255))
    save(img, name, (N, N))


def checker():
    a = np.zeros((16, 512, 4), np.uint8)
    y, x = np.mgrid[0:16, 0:512]
    a[..., :3] = WHITE
    a[..., 3] = np.where((x // 8 + y // 8) % 2 == 0, 255, 0) * (1 - ((x // 8 * 8 - 200) / 312).clip(0, 1))
    Image.fromarray(a, "RGBA").save(OUT / "hud_checker.png")


star("hud_star", True)
star("hud_star_off", False)
checker()

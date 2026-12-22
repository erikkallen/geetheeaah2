"""Texture group: crash. Run through ../gen_textures.py (groups run in a fixed order).

What a car leaves when it knocks things over: litter from a trash can, a water puddle and a
water spray (4 frames, like fire.png) from a hydrant. The flames are fire.png, scaled.
"""
import math
from _base import *  # noqa: F401,F403
from PIL import ImageFilter  # noqa: E402

rng = random.Random(5151)  # own sequence: never touches the shared one


def litter():  # 64x64: bits of paper, cans and a torn bag spread around the middle
    img, d = canvas(64, 64)
    for _ in range(26):
        a, k = rng.uniform(0, 2 * math.pi), rng.uniform(4, 28)
        x, y = 32 + math.cos(a) * k, 32 + math.sin(a) * k
        col = rng.choice([(230, 230, 220), (200, 60, 50), (240, 200, 60), (120, 160, 210), (90, 70, 50), (60, 130, 70)])
        w, h = rng.uniform(1.5, 4), rng.uniform(1, 3)
        r(d, (x - w, y - h, x + w, y + h), 1, fill=col + (255,))
    for _ in range(3):  # black bag scraps
        x, y = 32 + rng.uniform(-14, 14), 32 + rng.uniform(-14, 14)
        r(d, (x - 5, y - 3, x + 5, y + 3), 2, fill=(25, 25, 28, 255))
    save(img, "litter", (64, 64))


def puddle():  # 64x64: a flat, irregular pool of water with a light rim and a highlight
    img, d = canvas(64, 64)
    for _ in range(9):
        x, y, k = 32 + rng.uniform(-12, 12), 32 + rng.uniform(-10, 10), rng.uniform(8, 15)
        d.ellipse([(x - k) * S, (y - k * 0.8) * S, (x + k) * S, (y + k * 0.8) * S], fill=(70, 110, 150, 210))
    img = img.filter(ImageFilter.GaussianBlur(S))
    d = ImageDraw.Draw(img)
    for _ in range(4):  # highlights
        x, y = 32 + rng.uniform(-12, 8), 32 + rng.uniform(-10, 6)
        d.ellipse([x * S, y * S, (x + 6) * S, (y + 2) * S], fill=(170, 200, 230, 220))
    save(img, "puddle", (64, 64))


def spray_frame(phase):  # 32x32: water drops flying out from the middle
    img, d = canvas(32, 32)
    for i in range(18):
        a = i / 18 * 2 * math.pi + phase + rng.uniform(-0.2, 0.2)
        k = rng.uniform(3, 14)
        x, y = 16 + math.cos(a) * k, 16 + math.sin(a) * k
        rad = rng.uniform(1, 2.2)
        d.ellipse([(x - rad) * S, (y - rad) * S, (x + rad) * S, (y + rad) * S], fill=(200, 225, 245, 230))
    d.ellipse([12 * S, 12 * S, 20 * S, 20 * S], fill=(235, 245, 255, 240))
    return img


def water_spray():  # 4 looping frames of 32x32, side by side
    sheet = Image.new("RGBA", (128 * S, 32 * S), (0, 0, 0, 0))
    for i in range(4):
        sheet.paste(spray_frame(i * math.pi / 8), (i * 32 * S, 0))
    save(sheet, "water_spray", (128, 32))


litter()
puddle()
water_spray()

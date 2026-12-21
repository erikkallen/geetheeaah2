"""Texture group: weapons. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403
from PIL import ImageFilter  # noqa: E402

# --- shooting effects: muzzle flash (32x32, points up) and bullet tracer (8x64, stretched) ---
# Own random generator, so the other groups' images stay byte-identical.
rng = random.Random(1911)


def muzzle_flash():
    img, d = canvas(32, 32)
    # a few flame spikes fanning out forward (up), round glow at the barrel (bottom centre)
    for _ in range(7):
        tip = (16 + rng.uniform(-9, 9), rng.uniform(2, 10))
        base = [(13 * S, 26 * S), (19 * S, 26 * S)]
        d.polygon(base + [(tip[0] * S, tip[1] * S)], fill=(255, 190, 60, 220))
    d.ellipse([9 * S, 15 * S, 23 * S, 31 * S], fill=(255, 230, 120, 240))
    d.ellipse([12 * S, 19 * S, 20 * S, 28 * S], fill=(255, 255, 230, 255))
    img = img.filter(ImageFilter.GaussianBlur(S * 0.6))
    save(img, "muzzle_flash", (32, 32))


def tracer():
    img, d = canvas(8, 64)
    # bright core with a soft yellow edge, fading out towards the back (bottom)
    for y in range(64):
        a = int(255 * (1 - y / 64) ** 0.7)
        d.rectangle([2 * S, y * S, 6 * S, (y + 1) * S], fill=(255, 220, 120, a // 2))
        d.rectangle([3 * S, y * S, 5 * S, (y + 1) * S], fill=(255, 255, 230, a))
    save(img, "tracer", (8, 64))


muzzle_flash()
tracer()

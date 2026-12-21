"""Texture group: cars. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403

# --- cars (32x64, facing up) ---
def car(name, body, roof=None):
    w, h = 32 * S, 64 * S
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    dark = tuple(int(c * 0.6) for c in body)
    roof = roof or tuple(min(255, int(c * 1.1)) for c in body)
    for wx in (3 * S, 25 * S):  # wheels
        for wy in (12 * S, 44 * S):
            d.rounded_rectangle([wx, wy, wx + 4 * S, wy + 10 * S], S, fill=(25, 25, 25))
    d.rounded_rectangle([5 * S, 3 * S, 27 * S, 61 * S], 6 * S, fill=body, outline=dark, width=S)
    d.rounded_rectangle([8 * S, 17 * S, 24 * S, 23 * S], 2 * S, fill=(40, 55, 75))  # windshield
    d.rounded_rectangle([8 * S, 23 * S, 24 * S, 44 * S], 2 * S, fill=roof)
    d.rounded_rectangle([8 * S, 44 * S, 24 * S, 49 * S], 2 * S, fill=(40, 55, 75))  # rear window
    for hx in (7 * S, 21 * S):
        d.ellipse([hx, 4 * S, hx + 4 * S, 6 * S], fill=(255, 245, 190))  # headlights
        d.rectangle([hx, 58 * S, hx + 4 * S, 59 * S], fill=(200, 30, 30))  # taillights
    save(img, name, (32, 64))


car("car_red", (200, 40, 40))
car("car_blue", (40, 80, 190))
car("car_yellow", (230, 190, 40))  # taxi-ish
car("car_white", (230, 230, 230))
car("car_black", (45, 45, 50), roof=(70, 70, 78))

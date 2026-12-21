"""Texture group: vehicles. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403

def truck(name, cab, box):  # 40x96: cab in front, cargo box behind
    img, d = canvas(40, 96)
    for wx in (2, 34):
        for wy in (10, 58, 72, 84):
            r(d, (wx, wy, wx + 4, wy + 9), 1, fill=TYRE)
    r(d, (5, 2, 35, 26), 5, fill=cab, outline=tuple(int(c * 0.6) for c in cab), width=1)
    r(d, (8, 6, 32, 12), 2, fill=GLASS)
    r(d, (3, 28, 37, 94), 1, fill=box, outline=tuple(int(c * 0.7) for c in box), width=1)
    for y in range(34, 92, 8):  # roof ribs
        d.line([(5 * S, y * S), (35 * S, y * S)], fill=tuple(int(c * 0.85) for c in box), width=S)
    lights(d, (7, 29), 2, 93)
    save(img, name, (40, 96))


def sports(name, body):  # 32x64: low, wide, long bonnet, racing stripes
    img, d = canvas(32, 64)
    for wx in (2, 26):
        for wy in (10, 44):
            r(d, (wx, wy, wx + 4, wy + 11), 1, fill=TYRE)
    d.polygon([(v[0] * S, v[1] * S) for v in ((10, 2), (22, 2), (28, 12), (28, 58), (24, 62), (8, 62), (4, 58), (4, 12))],
              fill=body, outline=tuple(int(c * 0.6) for c in body))
    r(d, (8, 24, 24, 32), 3, fill=GLASS)
    r(d, (9, 32, 23, 44), 2, fill=tuple(int(c * 0.8) for c in body))
    r(d, (9, 44, 23, 48), 1, fill=GLASS)
    for sx in (13, 17):  # stripes
        d.rectangle([sx * S, 2 * S, (sx + 2) * S, 24 * S], fill=(240, 240, 240))
        d.rectangle([sx * S, 48 * S, (sx + 2) * S, 62 * S], fill=(240, 240, 240))
    r(d, (6, 59, 26, 61), fill=(30, 30, 30))  # spoiler
    lights(d, (6, 22), 3, 57)
    save(img, name, (32, 64))


def old_car(name, body):  # 32x64: round fenders, chrome bumpers, split windshield
    img, d = canvas(32, 64)
    for wx in (2, 26):
        for wy in (12, 44):
            r(d, (wx, wy, wx + 4, wy + 9), 2, fill=TYRE)
    for fy in (8, 40):  # fenders bulge over the wheels
        d.ellipse([3 * S, fy * S, 29 * S, (fy + 18) * S], fill=body)
    r(d, (6, 3, 26, 61), 8, fill=body, outline=tuple(int(c * 0.6) for c in body), width=S)
    r(d, (8, 20, 15, 26), 2, fill=GLASS)
    r(d, (17, 20, 24, 26), 2, fill=GLASS)
    r(d, (8, 26, 24, 42), 4, fill=tuple(min(255, int(c * 1.15)) for c in body))
    r(d, (9, 42, 23, 46), 2, fill=GLASS)
    for y in (1, 61):
        r(d, (5, y, 27, y + 2), 1, fill=(205, 210, 215))  # chrome bumpers
    for hx in (7, 21):
        d.ellipse([hx * S, 4 * S, (hx + 4) * S, 8 * S], fill=(255, 245, 190))
    save(img, name, (32, 64))


def motorbike(name, body):  # 16x40: two wheels in line, tank, seat, handlebar
    img, d = canvas(16, 40)
    r(d, (6, 1, 10, 11), 2, fill=TYRE)
    r(d, (6, 29, 10, 39), 2, fill=TYRE)
    d.line([(1 * S, 10 * S), (15 * S, 10 * S)], fill=(60, 60, 60), width=2 * S)  # handlebar
    for gx in (0, 13):
        r(d, (gx, 9, gx + 3, 11), 1, fill=(20, 20, 20))
    d.ellipse([4 * S, 11 * S, 12 * S, 21 * S], fill=body, outline=tuple(int(c * 0.6) for c in body))  # tank
    r(d, (5, 20, 11, 31), 2, fill=(30, 28, 28))  # seat
    d.ellipse([6 * S, 3 * S, 10 * S, 6 * S], fill=(255, 245, 190))
    r(d, (6, 32, 10, 33), fill=(200, 30, 30))
    save(img, name, (16, 40))


truck("truck_cargo", (230, 230, 230), (190, 120, 50))
truck("truck_blue", (40, 80, 190), (200, 200, 205))
sports("car_sport", (220, 30, 30))
sports("car_sport_yellow", (240, 200, 20))
old_car("car_old", (120, 170, 160))
old_car("car_old_cream", (225, 210, 170))
motorbike("motorbike", (30, 30, 35))
motorbike("motorbike_red", (200, 40, 40))

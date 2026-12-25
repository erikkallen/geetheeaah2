"""Texture group: people. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403

# --- people (32x32, facing up) ---
def person_frame(shirt, hair, skin, cap, step):
    """One frame; step -1..1 moves the left foot forward/back, right foot and arms opposite."""
    w = 32 * S
    img = Image.new("RGBA", (w, w), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    for fx, sgn in ((11, -1), (17, 1)):  # shoes, under the body
        fy = 15 + sgn * step * 5
        d.ellipse([fx * S, fy * S, (fx + 4) * S, (fy + 6) * S], fill=(35, 30, 30))
    for ax, sgn in ((6, 1), (22, -1)):  # arms swing against the feet
        ay = sgn * step * 2
        d.ellipse([ax * S, (13 + ay) * S, (ax + 4) * S, (21 + ay) * S], fill=shirt)
        d.ellipse([ax * S, (9 + ay) * S, (ax + 4) * S, (13 + ay) * S], fill=skin)
    d.ellipse([8 * S, 12 * S, 24 * S, 22 * S], fill=shirt, outline=tuple(int(c * 0.6) for c in shirt), width=S)
    d.ellipse([11 * S, 10 * S, 21 * S, 20 * S], fill=skin)  # head
    d.chord([11 * S, 10 * S, 21 * S, 20 * S], 0, 180, fill=hair)  # hair on back half
    if cap:
        d.ellipse([11 * S, 10 * S, 21 * S, 20 * S], fill=cap)
        d.ellipse([13 * S, 7 * S, 19 * S, 13 * S], fill=tuple(int(c * 0.7) for c in cap))  # visor
    return img.resize((32, 32), Image.LANCZOS)


WALK = (0, 1, 0, -1)  # frame order of the walk cycle: pass, left forward, pass, right forward


def person(name, shirt, hair, skin=(230, 190, 150), cap=None):
    """<name>.png = idle frame; <name>_walk.png = 4 frames of 32x32 side by side (128x32)."""
    person_frame(shirt, hair, skin, cap, 0).save(OUT / f"{name}.png")
    sheet = Image.new("RGBA", (32 * len(WALK), 32), (0, 0, 0, 0))
    for i, step in enumerate(WALK):
        sheet.paste(person_frame(shirt, hair, skin, cap, step), (32 * i, 0))
    sheet.save(OUT / f"{name}_walk.png")
    dead(name, shirt, hair, skin, cap)


BLOOD, BLOOD_DARK = (130, 10, 12), (85, 5, 8)


def blood_pool(d, rng, cx, cy, r, scale=S):
    """Irregular splat of overlapping blobs around (cx, cy), radius ~r; dark rim, wet centre."""
    blobs = [(cx + rng.uniform(-r, r) * 0.6, cy + rng.uniform(-r, r) * 0.6, r * rng.uniform(0.35, 0.6)) for _ in range(9)]
    blobs += [(cx + rng.uniform(-r, r), cy + rng.uniform(-r, r), r * rng.uniform(0.06, 0.12)) for _ in range(7)]  # droplets
    for grow, col in ((1, BLOOD_DARK), (0.8, BLOOD)):
        for x, y, br in blobs:
            br *= grow
            d.ellipse([(x - br) * scale, (y - br) * scale, (x + br) * scale, (y + br) * scale], fill=col)
    x, y, br = blobs[0]
    d.ellipse([(x - br * 0.3) * scale, (y - br * 0.4) * scale, x * scale, (y - br * 0.1) * scale], fill=(175, 40, 40))  # shine


def dead(name, shirt, hair, skin, cap):
    """<name>_dead.png (48x48): run over and splayed flat on a blood pool, a tyre print across."""
    rng = random.Random(name)  # own stream: doesn't shift the tiles' noise
    img, d = canvas(48, 48)
    blood_pool(d, rng, 24, 25, 15)
    dark = tuple(int(c * 0.6) for c in shirt)
    limbs = ((16, 18, 5, 10), (32, 18, 43, 13), (19, 30, 12, 43), (29, 30, 38, 41))  # arms out, legs apart
    for i, (x0, y0, x1, y1) in enumerate(limbs):
        d.line([(x0 * S, y0 * S), (x1 * S, y1 * S)], fill=shirt if i < 2 else (50, 50, 70), width=4 * S)
        hx, hy = x1, y1
        d.ellipse([(hx - 2) * S, (hy - 2) * S, (hx + 2) * S, (hy + 2) * S], fill=skin if i < 2 else (35, 30, 30))
    d.ellipse([13 * S, 17 * S, 35 * S, 31 * S], fill=shirt, outline=dark, width=S)  # torso, flattened wide
    d.ellipse([27 * S, 7 * S, 37 * S, 16 * S], fill=skin)  # head lolled to the side
    d.chord([27 * S, 7 * S, 37 * S, 16 * S], 200, 20, fill=cap or hair)
    for y in range(4, 46, 4):  # bloody tyre print across the body
        d.rectangle([(9 + y // 6) * S, y * S, (16 + y // 6) * S, (y + 2) * S], fill=(70, 4, 6, 190))
    save(img, f"{name}_dead", (48, 48))
    if name != "player":  # who wakes up in hospital
        shot(name, shirt, hair, skin, cap)


def shot(name, shirt, hair, skin, cap):
    """<name>_shot.png (48x48): fallen on their back, a hand on the wound, blood running out from under them."""
    rng = random.Random(name + " shot")
    img, d = canvas(48, 48)
    blood_pool(d, rng, 29, 26, 10)
    dark = tuple(int(c * 0.6) for c in shirt)

    def limb(x0, y0, x1, y1, col, end):
        d.line([(x0 * S, y0 * S), (x1 * S, y1 * S)], fill=col, width=4 * S)
        d.ellipse([(x1 - 2) * S, (y1 - 2) * S, (x1 + 2) * S, (y1 + 2) * S], fill=end)

    limb(18, 20, 8, 15, shirt, skin)
    limb(21, 30, 17, 43, (50, 50, 70), (35, 30, 30))
    limb(27, 30, 35, 40, (50, 50, 70), (35, 30, 30))
    d.ellipse([16 * S, 17 * S, 32 * S, 31 * S], fill=shirt, outline=dark, width=S)
    for x, y, k in ((25, 24, 4), (20, 22, 2.5)):  # the holes, blood soaking the shirt around them
        d.ellipse([(x - k) * S, (y - k) * S, (x + k) * S, (y + k) * S], fill=BLOOD)
        d.ellipse([(x - 1) * S, (y - 1) * S, (x + 1) * S, (y + 1) * S], fill=(40, 2, 6))
    limb(30, 20, 26, 25, shirt, skin)
    d.ellipse([17 * S, 8 * S, 27 * S, 17 * S], fill=skin)
    d.chord([17 * S, 8 * S, 27 * S, 17 * S], 180, 360, fill=cap or hair)
    save(img, f"{name}_shot", (48, 48))


person("player", (30, 160, 90), (40, 30, 20), cap=(220, 60, 40))
person("person_1", TURQUOISE, (50, 35, 20))
person("person_2", NEON_PINK, (230, 200, 90), skin=(245, 210, 180))
person("person_3", YELLOW, (20, 20, 20), skin=(150, 100, 70))
person("person_4", WHITE, (110, 60, 30), skin=(200, 150, 110))
person("person_5", PURPLE, (200, 200, 200), skin=(235, 195, 160))

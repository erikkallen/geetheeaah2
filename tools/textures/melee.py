"""Texture group: punching. Run through ../gen_textures.py (groups run in a fixed order).

Per pedestrian look (48x48, like <look>_dead.png): <look>_down.png, knocked down and dazed, and
<look>_beaten.png, beaten to death: bruised and curled up, a little blood, no tyre print.
"""
from _base import *  # noqa: F401,F403

rng = random.Random(1313)  # own stream: doesn't shift any other group's images

# the looks from people.py: name, shirt, hair, skin
LOOKS = [
    ("person_1", (60, 90, 200), (50, 35, 20), (230, 190, 150)),
    ("person_2", (200, 70, 140), (230, 200, 90), (245, 210, 180)),
    ("person_3", (240, 160, 40), (20, 20, 20), (150, 100, 70)),
    ("person_4", (120, 120, 120), (110, 60, 30), (200, 150, 110)),
    ("person_5", (150, 50, 50), (200, 200, 200), (235, 195, 160)),
]
TROUSERS, SHOES = (50, 50, 70), (35, 30, 30)
BRUISE = (110, 60, 120, 200)


def limb(d, x0, y0, x1, y1, col, end):
    d.line([(x0 * S, y0 * S), (x1 * S, y1 * S)], fill=col, width=4 * S)
    d.ellipse([(x1 - 2) * S, (y1 - 2) * S, (x1 + 2) * S, (y1 + 2) * S], fill=end)


def body(d, shirt, hair, skin, limbs, head):
    """Lying on the back: limbs (arms first), torso, head at `head` (top-left corner)."""
    for i, (x0, y0, x1, y1) in enumerate(limbs):
        limb(d, x0, y0, x1, y1, shirt if i < 2 else TROUSERS, skin if i < 2 else SHOES)
    d.ellipse([16 * S, 17 * S, 32 * S, 31 * S], fill=shirt, outline=tuple(int(c * 0.6) for c in shirt), width=S)
    hx, hy = head
    d.ellipse([hx * S, hy * S, (hx + 10) * S, (hy + 9) * S], fill=skin)
    d.chord([hx * S, hy * S, (hx + 10) * S, (hy + 9) * S], 180, 360, fill=hair)


def down(name, shirt, hair, skin):
    """Flat on the back, arms and legs loose, dizzy stars over the head."""
    img, d = canvas(48, 48)
    body(d, shirt, hair, skin, ((18, 20, 10, 26), (30, 20, 38, 26), (21, 30, 19, 42), (27, 30, 30, 42)), (19, 8))
    for a in range(3):  # little yellow stars circling the head
        x, y = 17 + a * 6 + rng.uniform(-1, 1), 4 + (a % 2) * 2
        d.regular_polygon(((x * S, y * S), 2 * S), 5, fill=(255, 225, 60))
    save(img, f"{name}_down", (48, 48))


def beaten(name, shirt, hair, skin):
    """Curled on the side, bruises on the face and arms, a few drops of blood by the head."""
    img, d = canvas(48, 48)
    for _ in range(5):  # drops by the head
        x, y, r = 28 + rng.uniform(-4, 6), 12 + rng.uniform(-4, 4), rng.uniform(0.8, 1.8)
        d.ellipse([(x - r) * S, (y - r) * S, (x + r) * S, (y + r) * S], fill=(120, 10, 12))
    # knees pulled up, arms around the head
    body(d, shirt, hair, skin, ((18, 20, 22, 12), (30, 20, 27, 11), (20, 30, 28, 36), (28, 30, 34, 37)), (20, 8))
    for x, y in ((22, 11), (27, 14), (19, 24)):  # bruises
        d.ellipse([x * S, y * S, (x + 3) * S, (y + 2) * S], fill=BRUISE)
    for x in (22, 26):  # eyes shut: x
        d.line([(x * S, 12 * S), ((x + 2) * S, 14 * S)], fill=(40, 20, 20), width=S)
        d.line([(x * S, 14 * S), ((x + 2) * S, 12 * S)], fill=(40, 20, 20), width=S)
    save(img, f"{name}_beaten", (48, 48))


for look in LOOKS:
    down(*look)
    beaten(*look)

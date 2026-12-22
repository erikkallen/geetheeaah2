"""Texture group: more of Miami. Run through ../gen_textures.py.

Walls (T x T, atlas tiles): wall_deco_aqua, wall_deco_lemon, wall_hotel, wall_memphis (upper
floors); wall_arcade, wall_video, wall_diner, wall_mural (ground floors).
Cars: car_pink, car_teal, car_wagon, car_sport_white, car_sport_teal, car_old_lilac.
People: person_6 to person_9, with all their poses. Beach (seen from above): umbrella_pink,
umbrella_cyan, beach_towel, beach_towel_blue, surfboard.
Own random sequence, so it changes no other group's images.
"""
import math
from _base import *  # noqa: F401,F403
from areas import noise
from buildings import pane, wall
from cars import car
from melee import beaten, down
from people import person
from police_station import LETTERS, text
from vehicles import old_car, sports

rng = random.Random(1984)
LETTERS.update({
    "A": ("###", "#.#", "###", "#.#", "#.#"), "R": ("##.", "#.#", "##.", "#.#", "#.#"), "D": ("##.", "#.#", "#.#", "#.#", "##."),
    "V": ("#.#", "#.#", "#.#", "#.#", ".#."), "N": ("###", "#.#", "#.#", "#.#", "#.#"), "H": ("#.#", "#.#", "###", "#.#", "#.#"),
    "T": ("###", ".#.", ".#.", ".#.", ".#.")})

# --- upper floors ---
wall("wall_deco_aqua", AQUA, 5, stripe=NEON_PINK, brow=CORAL)
wall("wall_deco_lemon", LEMON, 5, stripe=PURPLE, brow=TURQUOISE)

img = noise(WHITE + (255,), 3, 2000)  # beach hotel: portholes, a balcony rail, a neon tube each floor
d = ImageDraw.Draw(img)
d.rectangle([0, 4, T - 1, 7], fill=TUBE_PINK)
d.rectangle([0, 12, T - 1, 15], fill=TUBE_CYAN)
for x in (8, 52, 96):
    d.ellipse([x, 32, x + 23, 55], fill=HOT_PINK)
    d.ellipse([x + 4, 36, x + 19, 51], fill=PANE)
    d.rectangle([x + 8, 40, x + 11, 43], fill=AQUA)
d.rectangle([0, 76, T - 1, 79], fill=TURQUOISE)  # balcony: rail, bars and slab
for x in range(0, T, 16):
    d.rectangle([x, 80, x + 3, 103], fill=TURQUOISE)
d.rectangle([0, 104, T - 1, 111], fill=PINK)
d.rectangle([0, T - 4, T - 1, T - 1], fill=PLUM)
img.save(OUT / "wall_hotel.png")

img = noise(CREAM + (255,), 3, 2000)  # Memphis: big windows in loud frames, shapes strewn between
d = ImageDraw.Draw(img)
for i in range(8):  # a zigzag at the top
    d.polygon([(i * 16, 12), (i * 16 + 8, 4), (i * 16 + 16, 12), (i * 16 + 16, 16), (i * 16 + 8, 8), (i * 16, 16)], fill=VIOLET)
for x, frame in ((16, HOT_PINK), (76, TURQUOISE)):
    pane(d, x, 32, 36, 44, frame=frame)
for i, (x, y) in enumerate(((4, 92), (36, 100), (60, 88), (92, 100), (116, 92), (60, 36), (60, 60))):
    c = (NEON_PINK, YELLOW, TURQUOISE, PURPLE, CORAL)[i % 5]
    if i % 3 == 0:
        d.ellipse([x, y, x + 11, y + 11], fill=c)
    elif i % 3 == 1:
        d.polygon([(x, y + 12), (x + 6, y), (x + 12, y + 12)], fill=c)
    else:
        d.rectangle([x, y, x + 7, y + 7], fill=c)
d.rectangle([0, T - 4, T - 1, T - 1], fill=PLUM)
img.save(OUT / "wall_memphis.png")


# --- ground floors ---
def neon_front(word, base, sign, tube):
    """A dark sign with the name in neon, a window for the caller to fill, a striped kick plate."""
    img = Image.new("RGBA", (T, T), base + (255,))
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, T - 1, 31], fill=INK)
    d.rectangle([0, 32, T - 1, 35], fill=tube)
    text(d, word, (64 - (len(word) * 4 - 1) * 2 + 3) // 4 * 4, 8, 4, sign)
    d.rectangle([8, 44, T - 9, 107], fill=NIGHT)
    d.rectangle([0, 116, T - 1, 119], fill=tube)
    d.rectangle([0, T - 4, T - 1, T - 1], fill=INK)
    return img, d


img, d = neon_front("ARCADE", VIOLET, TUBE_PINK, TUBE_CYAN)
for i, c in enumerate((TURQUOISE, HOT_PINK, YELLOW)):  # a row of cabinets, screens lit
    x = 16 + i * 36
    d.rectangle([x, 52, x + 23, 107], fill=c)
    d.rectangle([x + 4, 60, x + 19, 75], fill=PANE_LOW)
    d.rectangle([x + 8, 64, x + 11, 67], fill=LEMON)
    d.rectangle([x + 12, 68, x + 15, 71], fill=CYAN)
    d.rectangle([x, 80, x + 23, 83], fill=INK)
    d.rectangle([x + 4, 52, x + 19, 55], fill=WHITE)
img.save(OUT / "wall_arcade.png")

img, d = neon_front("VIDEO", TURQUOISE, TUBE_YELLOW, TUBE_PINK)
for y in (48, 68, 88):  # shelves of tapes
    for x in range(12, T - 16, 8):
        d.rectangle([x, y, x + 7, y + 15], fill=rng.choice((HOT_PINK, BLUE, YELLOW, PURPLE, CORAL, MINT)))
        d.rectangle([x + 4, y + 4, x + 7, y + 7], fill=WHITE)
    d.rectangle([8, y + 16, T - 9, y + 19], fill=INK)
img.save(OUT / "wall_video.png")

img, d = neon_front("DINER", SILVER, TUBE_CYAN, TUBE_PINK)
d.rectangle([8, 44, T - 9, 107], fill=CREAM)
for x in range(8, T - 8, 16):  # checkered floor, red stools at a chrome counter
    d.rectangle([x, 100, x + 7, 107], fill=INK)
for x in range(16, T - 20, 24):
    d.rectangle([x, 84, x + 11, 87], fill=RED)
    d.rectangle([x + 4, 88, x + 7, 99], fill=STEEL)
d.rectangle([8, 72, T - 9, 79], fill=TURQUOISE)
for x in (28, 64, 100):  # lamps
    d.rectangle([x, 44, x + 3, 51], fill=INK)
    d.rectangle([x - 4, 52, x + 7, 55], fill=ORANGE)
for x in (40, 84):  # window posts
    d.rectangle([x, 44, x + 3, 107], fill=WHITE)
img.save(OUT / "wall_diner.png")

img = Image.new("RGBA", (T, T), VIOLET + (255,))  # a painted sunset over the sea
d = ImageDraw.Draw(img)
for i, c in enumerate((VIOLET, PURPLE, HOT_PINK, NEON_PINK, CORAL, ORANGE)):
    d.rectangle([0, i * 14 // 4 * 4, T - 1, 88], fill=c)
d.ellipse([36, 28, 91, 83], fill=YELLOW)
for y in (56, 68, 78):  # the sun's slits
    d.rectangle([36, y // 4 * 4, 91, y // 4 * 4 + 3], fill=CORAL)
d.rectangle([0, 84, T - 1, T - 1], fill=TEAL)
for i, y in enumerate(range(88, 116, 8)):  # its glitter on the water
    d.rectangle([44 + i * 4, y, 83 - i * 4, y + 3], fill=LEMON)
for x, y, h in ((12, 48, 76), (108, 60, 64)):  # palms in silhouette
    d.rectangle([x, y, x + 3, y + h], fill=INK)
    for dx, dy in ((-8, 0), (-12, 4), (4, 0), (8, 0), (12, 4), (-4, -4), (4, -4), (-12, 8), (12, 8), (0, -4)):
        d.rectangle([x + dx, y + dy, x + dx + 3, y + dy + 3], fill=INK)
d.rectangle([0, T - 4, T - 1, T - 1], fill=INK)
img.save(OUT / "wall_mural.png")

# --- cars ---
car("car_pink", PINK, WHITE, HOT_PINK)
car("car_teal", TEAL, TURQUOISE, YELLOW)
car("car_wagon", TAN, CREAM, BRICK)
sports("car_sport_white", WHITE, TURQUOISE)
sports("car_sport_teal", TURQUOISE, WHITE)
old_car("car_old_lilac", LILAC)

# --- people: the same poses as the others ---
for name, shirt, hair, skin in (
        ("person_6", MINT, (30, 22, 24), (120, 78, 60)), ("person_7", CORAL, (150, 70, 40), (240, 200, 170)),
        ("person_8", LILAC, (250, 220, 130), (225, 170, 130)), ("person_9", HOT_PINK, (26, 20, 40), (176, 120, 86))):
    person(name, shirt, hair, skin=skin)
    down(name, shirt, hair, skin)
    beaten(name, shirt, hair, skin)


# --- the beach ---
def umbrella(name, a, b):
    img, d = canvas(64, 64)
    for k in range(8):
        d.pieslice([2 * S, 2 * S, 62 * S, 62 * S], k * 45, k * 45 + 45, fill=a if k % 2 else b)
    d.ellipse([28 * S, 28 * S, 36 * S, 36 * S], fill=YELLOW)
    save(img, name, (64, 64))


def towel(name, base, stripe):
    img, d = canvas(32, 64)
    r(d, (0, 0, 32, 64), 1, fill=base)
    for y in range(4, 64, 16):
        r(d, (0, y, 32, y + 4), fill=stripe)
    r(d, (8, 0, 24, 4), fill=WHITE)
    save(img, name, (32, 64))


umbrella("umbrella_pink", NEON_PINK, WHITE)
umbrella("umbrella_cyan", TURQUOISE, LEMON)
towel("beach_towel", CORAL, YELLOW)
towel("beach_towel_blue", BLUE, CYAN)
img, d = canvas(16, 64)
d.ellipse([0, 0, 16 * S, 64 * S], fill=YELLOW)
r(d, (0, 24, 16, 28), fill=HOT_PINK)
r(d, (0, 32, 16, 36), fill=TURQUOISE)
d.line([(8 * S, 3 * S), (8 * S, 61 * S)], fill=WHITE, width=S)
save(img, "surfboard", (16, 64))

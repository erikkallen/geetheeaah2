"""Texture group: New York in the 80s (tools/newyork.py builds it). Run through
../gen_textures.py. Soot, brick and boards: the drab end of the palette, neon only where it hurts.

Walls (T x T, image top up): wall_tenement (brick, a fire escape), wall_tenement_dark (sooty
brick, blinds and a broken pane), wall_brownstone, wall_soot (blackened stone offices), wall_burnt
(a burnt-out floor); ground floors: wall_boarded, wall_graffiti, wall_shutters, wall_deli,
wall_liquor, wall_pawn, wall_peep; wall_chapel, wall_chapel_tower (a stone church).
Roofs: roof_ny, roof_ny_grey with their _edge and _corner. Ground: sidewalk_worn, lot_rubble,
quay_stone, grass_dead, water_harbour. Objects from above: trash_bags, burn_barrel,
subway_entrance, tree_bare, fence_chain, manhole, crates, ferry_dock; ferry (its deck, 96 x 224).
From "New York as level 2" on, below: roads (asphalt, cobbles, bridge), more ground, walls, fronts, neon
adverts, roofs, and the objects of assets/defs/newyork.json; its list is in tools/newyork.py (ATLAS).
Own random sequence, so it changes no other group's images.
"""
import math
from _base import *  # noqa: F401,F403
from police_station import LETTERS, text

rng = random.Random(1977)
LETTERS.update({
    "Q": ("###", "#.#", "#.#", "###", ".##"), "U": ("#.#", "#.#", "#.#", "#.#", "###"), "W": ("#.#", "#.#", "###", "###", "#.#"),
    "S": ("###", "#..", "###", "..#", "###"), "B": ("##.", "#.#", "##.", "#.#", "##."), "G": ("###", "#..", "#.#", "#.#", "###"),
    "Y": ("#.#", "#.#", "###", ".#.", ".#."), "K": ("#.#", "#.#", "##.", "#.#", "#.#")})


def speckle(base, var, n, size=(T, T)):
    img = Image.new("RGBA", size, base)
    px = img.load()
    for _ in range(n):
        v = rng.randint(-var, var)
        px[rng.randrange(size[0]), rng.randrange(size[1])] = tuple(max(0, min(255, c + v)) for c in base[:3]) + (255,)
    return img, ImageDraw.Draw(img)


def rect(d, x, y, w, h, fill):
    d.rectangle([x, y, x + w - 1, y + h - 1], fill=fill)


def bricks(base, joint, odd):  # courses of 8 px, a few bricks another shade
    img, d = speckle(base, 6, 2500)
    for row, y in enumerate(range(0, T, 8)):
        rect(d, 0, y + 7, T, 1, joint)
        for x in range(-8 * (row % 2), T, 16):
            if rng.random() < 0.16:
                rect(d, x, y, 15, 7, odd)
            rect(d, x + 15, y, 1, 7, joint)
    return img, d


def soot(d, x, y, w, colour, drips=3):  # dirt run down from a sill
    for _ in range(drips):
        rect(d, x + rng.randrange(0, w - 3, 4), y, 4, rng.choice((8, 12, 16)), colour)


def window(d, x, y, w, h, frame, glass=PANE, sill=True):
    rect(d, x, y, w, h, frame)
    rect(d, x + 4, y + 4, w - 8, h - 8, glass)
    rect(d, x + 4, y + h // 2 - 2, w - 8, 4, frame)
    if sill:
        rect(d, x - 4, y + h, w + 8, 4, SLATE)


# --- upper floors ---
img, d = bricks(MAROON, UMBER, BRICK)
for x, glass in ((12, PANE), (52, NIGHT), (92, PANE_LOW)):
    window(d, x, 24, 24, 48, SHELL, glass)
soot(d, 52, 76, 24, UMBER)
rect(d, 0, 80, T, 4, INK)  # the fire escape: a landing with bars, a ladder down to the next
for x in range(0, T, 12):
    rect(d, x, 84, 4, 16, INK)
rect(d, 0, 100, T, 8, NIGHT)
for y in range(0, T, 12):
    rect(d, 80, y, 12, 4, INK)
rect(d, 76, 0, 4, 80, INK)
rect(d, 92, 0, 4, 80, INK)
img.save(OUT / "wall_tenement.png")

img, d = bricks(UMBER, INK, NIGHT)
for i, (x, y) in enumerate(((12, 16), (72, 16))):
    window(d, x, y, 40, 60, SLATE, (NIGHT, PANE)[i])
rect(d, 76, 20, 32, 16, TAN)  # a crooked blind
rect(d, 88, 36, 20, 4, TAN)
d.polygon([(16, 20), (32, 20), (24, 36)], fill=STEEL)  # what's left of the glass
d.polygon([(47, 71), (47, 56), (36, 71)], fill=STEEL)
soot(d, 12, 80, 40, INK, 4)
soot(d, 72, 80, 40, INK, 4)
rect(d, 0, 120, T, 8, NIGHT)
img.save(OUT / "wall_tenement_dark.png")

img, d = speckle(BRICK, 6, 3000)  # brownstone: tall windows under heavy lintels, a cornice
rect(d, 0, 0, T, 8, UMBER)
for x in range(4, T, 16):
    rect(d, x, 8, 8, 4, UMBER)
for x, glass in ((20, PANE), (76, NIGHT)):
    rect(d, x - 4, 20, 40, 8, UMBER)
    window(d, x, 28, 32, 64, UMBER, glass)
soot(d, 20, 96, 32, UMBER)
rect(d, 0, 120, T, 8, UMBER)
img.save(OUT / "wall_brownstone.png")

img, d = speckle(SLATE, 7, 3000)  # offices gone black: few lights still on
for x in range(0, T, 32):
    rect(d, x, 0, 8, T, ASPHALT)
    for y, lit in ((12, 0.2), (72, 0.2)):
        rect(d, x + 12, y, 16, 44, PANE if rng.random() < lit else NIGHT)
        rect(d, x + 12, y + 20, 16, 4, ASPHALT)
        soot(d, x + 12, y + 44, 16, ASPHALT, 2)
rect(d, 0, 0, T, 4, NIGHT)
img.save(OUT / "wall_soot.png")

img, d = bricks(UMBER, INK, NIGHT)  # burnt out: black holes, soot licking up, one boarded
for x in (12, 76):
    d.polygon([(x - 8, 0), (x + 48, 0), (x + 40, 28), (x, 28)], fill=INK)
    rect(d, x, 24, 40, 60, INK)
rect(d, 76, 28, 40, 12, TAN)
rect(d, 76, 44, 40, 12, BRICK)
rect(d, 80, 60, 36, 12, TAN)
d.polygon([(12, 83), (28, 83), (16, 60)], fill=UMBER)
rect(d, 0, 120, T, 8, INK)
img.save(OUT / "wall_burnt.png")

# --- ground floors ---
TAGS = (HOT_PINK, TURQUOISE, YELLOW, SILVER, GREEN, PURPLE)


def tag(d, x, y, w, colour, edge=INK):  # a fat scrawl: a zigzag with a darker edge
    pts = [(x + i * w // 6, y + (0 if i % 2 else 20) + rng.randrange(-4, 5, 4)) for i in range(7)]
    d.line(pts, fill=edge, width=14, joint="curve")
    d.line(pts, fill=colour, width=8, joint="curve")


img, d = bricks(BRICK, UMBER, MAROON)
rect(d, 0, 112, T, 16, UMBER)
tag(d, 8, 20, 72, HOT_PINK)
tag(d, 48, 52, 76, TURQUOISE)
tag(d, 4, 80, 60, YELLOW)
tag(d, 84, 84, 36, SILVER)
img.save(OUT / "wall_graffiti.png")

img, d = bricks(UMBER, INK, NIGHT)  # a shop given up: boards over the window, a torn poster
rect(d, 0, 0, T, 20, NIGHT)
rect(d, 0, 20, T, 4, INK)
for i, y in enumerate(range(28, 108, 12)):
    rect(d, 8 + (i % 3) * 4, y, 104 - (i % 2) * 8, 10, (TAN, BRICK, TAN, UMBER)[i % 4])
for x in (20, 100):
    for y in range(32, 108, 12):
        rect(d, x, y, 4, 4, INK)
rect(d, 36, 44, 28, 36, SHELL)
rect(d, 40, 48, 20, 12, RED)
rect(d, 40, 64, 12, 4, INK)
tag(d, 72, 72, 44, PURPLE)
rect(d, 0, 112, T, 16, INK)
img.save(OUT / "wall_boarded.png")


def front(base):  # a shop front: sign board, frame, foot
    img, d = speckle(base, 5, 2000)
    rect(d, 0, 0, T, 32, INK)
    rect(d, 0, 112, T, 16, NIGHT)
    return img, d


def word(d, w, fill, y=4, k=4):
    text(d, w, (T - (len(w) * 4 - 1) * k) // 2 // 4 * 4, y, k, fill)


img, d = front(ASPHALT)  # steel shutters, pulled down and painted over
for x in (4, 68):
    rect(d, x, 36, 56, 76, STEEL)
    for y in range(36, 112, 8):
        rect(d, x, y, 56, 4, SLATE)
tag(d, 8, 60, 48, GREEN)
tag(d, 72, 76, 48, HOT_PINK)
rect(d, 8, 8, 112, 16, UMBER)
rect(d, 20, 12, 40, 8, BRICK)
img.save(OUT / "wall_shutters.png")


def goods(d, y, colours, h=12):
    for x in range(12, 116, 12):
        rect(d, x, y + rng.choice((0, 4)), 8, h, rng.choice(colours))


img, d = front(UMBER)
word(d, "DELI", YELLOW)
rect(d, 0, 28, T, 8, GREEN)
for x in range(0, T, 16):
    rect(d, x, 28, 8, 8, SHELL)
rect(d, 8, 40, 76, 68, PANE)
goods(d, 60, (RED, YELLOW, ORANGE, GREEN))
rect(d, 8, 76, 76, 4, UMBER)
goods(d, 84, (RED, ORANGE, SHELL, GREEN))
rect(d, 88, 40, 32, 72, NIGHT)  # the door
rect(d, 92, 44, 24, 44, PANE_LOW)
img.save(OUT / "wall_deli.png")

img, d = front(NIGHT)
word(d, "LIQUOR", TUBE_PINK)
rect(d, 8, 36, 112, 72, SLATE)
rect(d, 12, 40, 104, 64, PANE_LOW)
for y in (48, 76):
    for x in range(16, 112, 12):  # bottles
        c = rng.choice((GREEN, BRICK, ORANGE, PALM))
        rect(d, x, y + 8, 8, 16, c)
        rect(d, x + 2, y, 4, 8, c)
    rect(d, 12, y + 24, 104, 4, UMBER)
for x in range(12, 116, 16):  # bars
    rect(d, x, 40, 4, 64, INK)
img.save(OUT / "wall_liquor.png")

img, d = front(PLUM)
word(d, "PAWN", TUBE_YELLOW)
for x in (12, 100):  # the three balls
    for bx, by in ((x, 36), (x + 8, 36), (x + 4, 44)):
        d.ellipse([bx, by, bx + 7, by + 7], fill=YELLOW)
rect(d, 8, 56, 112, 52, SLATE)
rect(d, 12, 60, 104, 44, PANE_LOW)
rect(d, 20, 80, 24, 20, INK)  # a television, a guitar, a watch
rect(d, 24, 84, 16, 12, STEEL)
d.ellipse([56, 84, 75, 103], fill=ORANGE)
rect(d, 64, 64, 4, 24, UMBER)
d.ellipse([92, 80, 107, 95], outline=YELLOW, width=4)
for y in range(64, 104, 12):  # the grille
    rect(d, 12, y, 104, 2, INK)
img.save(OUT / "wall_pawn.png")

img, d = front(INK)  # Times Square on a bad night: a cinema's bulbs and tubes
rect(d, 0, 0, T, 40, MAROON)
for x in range(4, T, 12):
    for y in (0, 36):
        rect(d, x, y, 4, 4, TUBE_YELLOW)
word(d, "SHOW", TUBE_PINK, 8, 4)
for x, c in ((4, RED), (92, PURPLE)):
    rect(d, x, 48, 32, 56, c)
    rect(d, x + 4, 52, 24, 32, INK)
    d.ellipse([x + 8, 56, x + 23, 71], fill=SKIN)
    rect(d, x + 4, 88, 24, 4, SHELL)
rect(d, 44, 48, 40, 64, NIGHT)
rect(d, 48, 52, 32, 60, PLUM)
rect(d, 40, 44, 4, 68, TUBE_CYAN)
rect(d, 84, 44, 4, 68, TUBE_CYAN)
img.save(OUT / "wall_peep.png")

img, d = speckle(SLATE, 8, 3000)  # the stone church
for row, y in enumerate(range(0, T, 16)):
    rect(d, 0, y + 14, T, 2, ASPHALT)
    for x in range(16 * (row % 2), T, 32):
        rect(d, x, y, 2, 14, ASPHALT)
tower = img.copy()
d.polygon([(40, 56), (64, 16), (88, 56)], fill=INK)
rect(d, 40, 56, 48, 52, INK)
d.polygon([(46, 56), (64, 26), (82, 56)], fill=PANE)
rect(d, 46, 56, 36, 48, PANE)
for x, y, c in ((46, 60, MAROON), (70, 60, PURPLE), (46, 84, GREEN), (70, 84, MAROON), (58, 44, YELLOW)):
    rect(d, x, y, 12, 16, c)
rect(d, 62, 28, 4, 76, INK)
rect(d, 46, 78, 36, 4, INK)
soot(d, 40, 108, 48, ASPHALT, 5)
img.save(OUT / "wall_chapel.png")
d = ImageDraw.Draw(tower)
d.polygon([(32, 56), (64, 12), (96, 56)], fill=INK)
rect(d, 32, 56, 64, 56, INK)
d.polygon([(52, 48), (76, 48), (84, 80), (44, 80)], fill=BRICK)  # a dull bell
rect(d, 44, 80, 40, 8, UMBER)
rect(d, 60, 88, 8, 8, STEEL)
for y in (64, 96):
    rect(d, 32, y, 64, 4, ASPHALT)
tower.save(OUT / "wall_chapel_tower.png")

# --- the ground ---


def slabs(base, joint, size=32):
    img, d = speckle(base, 7, 3500)
    for v in range(0, T, size):
        rect(d, v, 0, 2, T, joint)
        rect(d, 0, v, T, 2, joint)
    return img, d


img, d = slabs(STEEL, SLATE)  # cracked, stained, gum everywhere
for x, y in ((64, 32), (0, 96)):
    rect(d, x + 2, y + 2, 30, 30, (128, 126, 144, 255))
for pts in (((8, 4), (20, 20), (16, 30)), ((70, 66), (84, 78), (80, 90), (92, 94)), ((100, 4), (110, 14), (124, 16))):
    d.line(pts, fill=ASPHALT, width=3)
for _ in range(14):
    rect(d, rng.randrange(4, 120, 4), rng.randrange(4, 120, 4), 4, 4, SLATE)
img.save(OUT / "sidewalk_worn.png")

img, d = speckle(UMBER, 10, 5000)  # a lot where a building stood: broken brick and weeds
for _ in range(46):
    rect(d, rng.randrange(0, 124, 4), rng.randrange(0, 124, 4), rng.choice((4, 8, 8)), 4, rng.choice((BRICK, BRICK, MAROON, SLATE, STEEL, NIGHT)))
for _ in range(8):
    x, y = rng.randrange(4, 116, 4), rng.randrange(4, 116, 4)
    rect(d, x, y, 4, 8, PALM)
    rect(d, x + 4, y + 4, 4, 4, GREEN)
img.save(OUT / "lot_rubble.png")

img, d = slabs(SLATE, ASPHALT, 64)
rect(d, 0, 60, T, 4, ASPHALT)
soot(d, 0, 2, T, ASPHALT, 6)
img.save(OUT / "quay_stone.png")

img, d = speckle((66, 64, 52, 255), 8, 4000)  # what's left of the grass
for _ in range(26):
    x, y = rng.randrange(4, 120, 4), rng.randrange(4, 120, 4)
    rect(d, x, y, 4, 8, rng.choice((PALM, PALM, UMBER, TAN)))
for _ in range(5):
    rect(d, rng.randrange(0, 104, 4), rng.randrange(0, 112, 4), rng.choice((12, 20)), 8, UMBER)
img.save(OUT / "grass_dead.png")

img, d = speckle(ASPHALT, 5, 4000)  # the harbour: oily, hardly a glint
for _ in range(12):
    x, y = rng.randrange(0, T, 4), rng.randrange(0, T, 4)
    for o in (0, -T):
        rect(d, x + o, y, 16, 4, NIGHT if _ % 3 else SLATE)
img.save(OUT / "water_harbour.png")

for name, base, odd in (("roof_ny", NIGHT, ASPHALT), ("roof_ny_grey", SLATE, ASPHALT)):  # patched tar paper, a soot-black parapet
    img, d = speckle(base, 6, 4000)
    for y in range(0, T, 32):
        rect(d, 0, y, T, 2, odd)
    for _ in range(3):
        rect(d, rng.randrange(8, 88, 4), rng.randrange(8, 96, 4), rng.choice((20, 28)), 16, odd)
    img.save(OUT / f"{name}.png")
    for suffix, sides in (("edge", "n"), ("corner", "ne")):
        edge = img.copy()
        d = ImageDraw.Draw(edge)
        for side in sides:
            x, y, w, h = {"n": (0, 0, T, 8), "e": (T - 8, 0, 8, T)}[side]
            rect(d, x, y, w, h, STEEL)
            rect(d, *{"n": (0, 8, T, 4), "e": (T - 12, 0, 4, T)}[side], INK)
        edge.save(OUT / f"{name}_{suffix}.png")

# --- objects, from straight above ---


def obj(name, w=T, h=T):
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    return img, ImageDraw.Draw(img), lambda: img.save(OUT / f"{name}.png")


img, d, done = obj("trash_bags")
for x, y, s, c in ((8, 40, 60, INK), (56, 16, 56, NIGHT), (52, 64, 64, INK)):
    d.ellipse([x, y, x + s, y + s], fill=c)
    d.arc([x + 8, y + 8, x + s - 8, y + s - 8], 190, 280, fill=SLATE, width=6)
    rect(d, x + s // 2 - 4, y + s // 2 - 4, 8, 8, SLATE)  # the knot
done()

img, d, done = obj("burn_barrel")
d.ellipse([12, 12, 115, 115], fill=UMBER)
d.ellipse([12, 12, 115, 115], outline=BRICK, width=8)
d.ellipse([28, 28, 99, 99], fill=INK)
d.polygon([(36, 76), (48, 40), (60, 60), (72, 32), (92, 76), (64, 96)], fill=ORANGE)
d.polygon([(48, 76), (60, 56), (68, 68), (76, 56), (80, 76), (64, 88)], fill=LEMON)
done()

img, d, done = obj("subway_entrance", 96, 192)  # steps going down south to north, a rail round three sides
rect(d, 0, 0, 96, 192, PALM)
rect(d, 8, 8, 80, 184, INK)
for i, y in enumerate(range(176, 24, -16)):
    c = tuple(int(v * (1 - i * 0.1)) for v in STEEL)
    rect(d, 8, y, 80, 12, c)
for x in (0, 88):
    d.ellipse([x, 176, x + 7, 183], fill=LEAF)
done()

img, d, done = obj("tree_bare")  # not a leaf left


def branch(x, y, a, length, w):
    x1, y1 = x + math.cos(a) * length, y + math.sin(a) * length
    d.line([(x, y), (x1, y1)], fill=UMBER if w > 5 else BRICK, width=w)
    if w > 4:
        for turn in (-0.55, 0.5):
            branch(x1, y1, a + turn + rng.uniform(-0.2, 0.2), length * 0.62, w - 2 if w > 6 else 4)


for k in range(6):
    branch(64, 64, k * math.pi / 3 + rng.uniform(-0.2, 0.2), 26, 9)
d.ellipse([54, 54, 73, 73], fill=UMBER)
done()

img, d, done = obj("fence_chain", T, 16)
rect(d, 0, 4, T, 8, STEEL)
for x in range(0, T, 8):
    rect(d, x, 4 + x // 8 % 2 * 4, 4, 4, SILVER)
for x in (0, 60, 120):
    rect(d, x, 0, 8, 16, SLATE)
done()

img, d, done = obj("manhole")
d.ellipse([16, 16, 111, 111], fill=INK)
d.ellipse([24, 24, 103, 103], fill=SLATE)
for y in range(36, 96, 16):
    rect(d, 40, y, 48, 8, NIGHT)
done()

img, d, done = obj("crates", T, 96)
for x, y, c in ((4, 8, TAN), (52, 20, BRICK), (92, 4, TAN)):
    rect(d, x, y, 36 if x < 92 else 32, 64, UMBER)
    for yy in range(y + 4, y + 60, 12):
        rect(d, x + 4, yy, 28 if x < 92 else 24, 8, c)
done()

img, d, done = obj("ferry_dock")  # the sign on the pier: a ferry, bow towards the water
d.ellipse([4, 4, 123, 123], fill=INK)
d.ellipse([10, 10, 117, 117], fill=NAVY)
d.polygon([(64, 16), (84, 40), (84, 100), (44, 100), (44, 40)], fill=ORANGE)
d.polygon([(64, 24), (78, 42), (78, 94), (50, 94), (50, 42)], fill=SHELL)
rect(d, 56, 52, 16, 28, NAVY)
done()

# the ferry: orange with a car deck through it from end to end, bow and stern the same
img, d, done = obj("ferry", 96, 224)
hull = [(28, 0), (67, 0), (95, 36), (95, 187), (67, 223), (28, 223), (0, 187), (0, 36)]
d.polygon(hull, fill=ORANGE)
d.polygon([(30, 4), (65, 4), (91, 38), (91, 185), (65, 219), (30, 219), (4, 185), (4, 38)], fill=SLATE)
for x in (4, 72):  # the cabins down both sides: roofs, benches, a stripe
    rect(d, x, 44, 20, 136, SHELL)
    rect(d, x, 44, 20, 8, ORANGE)
    rect(d, x, 172, 20, 8, ORANGE)
    for y in range(64, 168, 24):
        rect(d, x + 4, y, 12, 12, SILVER)
for y in range(8, 216, 24):  # lane dashes on the deck
    rect(d, 46, y, 4, 12, YELLOW)
done()

# ================= New York as level 2: everything its atlas needs of its own =================
rng = random.Random(1978)
LETTERS.update({
    "F": ("###", "#..", "##.", "#..", "#.."), "J": ("..#", "..#", "..#", "#.#", "###"), "M": ("#.#", "###", "###", "#.#", "#.#"),
    "N": ("##.", "#.#", "#.#", "#.#", "#.#"), "X": ("#.#", "#.#", ".#.", "#.#", "#.#"), "Z": ("###", "..#", ".#.", "#..", "###")})
sidewalk = Image.open(OUT / "sidewalk_worn.png")


def save_tile(img, name):
    img.save(OUT / f"{name}.png")


# --- roads: patched asphalt with a worn double yellow line; cobbles; the bridges' steel grating ---
def asphalt():
    img, d = speckle(ASPHALT, 9, 6000)
    for _ in range(3):  # tar over old cuts
        x, y = rng.randrange(20, 92, 4), rng.randrange(0, 100, 4)
        rect(d, x, y, rng.choice((8, 12, 24)), rng.choice((12, 20, 28)), rng.choice((NIGHT, (58, 53, 75))))
    return img


def cobbles():
    img, d = speckle(NIGHT, 5, 2000)
    for row, y in enumerate(range(0, T, 8)):
        for x in range(-8 * (row % 2), T, 16):
            rect(d, x, y, 14, 6, rng.choice((SLATE, SLATE, ASPHALT, (84, 78, 98), STEEL if rng.random() < 0.15 else SLATE)))
    return img


LO, HI = M, T - M - 1  # the road between its kerbs, as tiles.py draws the city's


def road(surface, conn, lines=True, kerb=STEEL):
    img = sidewalk.copy()
    on = lambda x, y: (LO <= x <= HI or x < LO and "w" in conn or x > HI and "e" in conn) and LO <= y <= HI or LO <= x <= HI and (y < LO and "n" in conn or y > HI and "s" in conn)
    to, frm = img.load(), surface.load()
    for y in range(T):
        for x in range(T):
            if on(x, y):
                edge = [k for k in range(1, 8) for dx, dy in ((0, 1), (0, -1), (1, 0), (-1, 0)) if 0 <= x + dx * k < T and 0 <= y + dy * k < T and not on(x + dx * k, y + dy * k)]
                near = min(edge, default=9)
                to[x, y] = kerb if near <= 3 else NIGHT if near <= 7 else frm[x, y]  # a stone kerb, dirt in the gutter
    if not lines or len(conn) > 2:
        return img
    d = ImageDraw.Draw(img)
    for off in (-8, 4):  # a double line, along the road and round its corner
        a = 64 + off
        for k in conn:
            for i in range(0, 64, 4):
                if rng.random() < 0.86:  # worn away here and there
                    y = i if k in "nw" else T - 4 - i
                    rect(d, *((a, y) if k in "ns" else (y, a)), 4, 4, YELLOW)
    if set(conn) == {"n", "e"}:  # join the two lines at the corner
        rect(d, 56, 56, 16, 16, frm[64, 100])
        rect(d, 56, 56, 4, 16, YELLOW)
        rect(d, 56, 68, 16, 4, YELLOW)
        rect(d, 68, 56, 4, 4, YELLOW)
    return img


def zebra(img, frm, white):
    d = ImageDraw.Draw(img)
    img.paste(frm.crop((40, 36, 88, 92)), (40, 36))
    for x in range(LO + 8, HI - 8, 16):
        for y in range(40, 88, 4):
            if rng.random() < 0.9:
                rect(d, x, y, 8, 4, white)
    return img


for name, surface, lines in (("ny_road", asphalt, True), ("ny_cobble", cobbles, False)):
    for conn in ("ns", "ne", "nes", "nesw", "n"):
        save_tile(road(surface(), conn, lines), f"{name}_{conn}")
    frm = surface()
    save_tile(zebra(road(frm, "ns", lines), frm, SILVER), f"{name}_cross")
save_tile(asphalt(), "ny_road")

img = road(asphalt(), "ns")  # dug up and closed again, a steel plate over the last hole
d = ImageDraw.Draw(img)
rect(d, 24, 16, 28, 44, NIGHT)
rect(d, 76, 60, 32, 48, INK)
rect(d, 80, 64, 24, 40, SLATE)
for x, y in ((80, 64), (100, 64), (80, 100), (100, 100)):
    rect(d, x, y, 4, 4, SILVER)
save_tile(img, "ny_road_ns_patched")

img = road(asphalt(), "ns")  # potholes, one with water in it, and cracks
d = ImageDraw.Draw(img)
for pts in (((24, 0), (36, 24), (28, 52), (40, 76)), ((104, 128), (92, 100), (100, 80)), ((40, 76), (52, 84))):
    d.line(pts, fill=INK, width=4)
for x, y, w, h, c in ((28, 72, 24, 16, INK), (32, 76, 16, 8, SLATE), (84, 28, 20, 16, INK), (88, 32, 12, 8, NIGHT)):
    d.ellipse([x, y, x + w - 1, y + h - 1], fill=c)
save_tile(img, "ny_road_ns_potholes")

img, d = speckle(ASPHALT, 4, 2000)  # the bridge: steel grating between two footways of boards
for y in range(0, T, 8):
    rect(d, 16, y, 96, 4, SLATE)
for x in range(16, 112, 16):
    rect(d, x, 0, 4, T, NIGHT)
for x in (56, 68):
    rect(d, x, 0, 4, T, YELLOW)
for x in (0, 116):
    rect(d, x, 0, 12, T, BRICK)
    for y in range(0, T, 16):
        rect(d, x, y, 12, 4, UMBER)
for x in (12, 112):
    rect(d, x, 0, 4, T, INK)
save_tile(img, "ny_bridge_ns")

# --- more ground ---
img, d = speckle(BRICK, 8, 3000)  # weathered pier boards
for x in range(0, T, 16):
    rect(d, x, 0, 16, T, rng.choice((BRICK, (112, 92, 92), (124, 100, 96), UMBER if rng.random() < 0.3 else BRICK)))
    rect(d, x, 0, 4, T, UMBER)
    y = rng.randrange(0, T, 4)
    rect(d, x + 4, y, 12, 4, UMBER)
    rect(d, x + 8, (y + 12) % 124, 4, 4, INK)
save_tile(img, "ny_boards")

img, d = speckle(SLATE, 7, 3500)  # the yards: stained concrete
for v in (0, 64):
    rect(d, v, 0, 4, T, ASPHALT)
    rect(d, 0, v, T, 4, ASPHALT)
d.ellipse([76, 80, 107, 99], fill=(88, 84, 106))  # an old oil stain
d.line([(8, 40), (24, 48), (36, 36), (56, 44)], fill=ASPHALT, width=4)
save_tile(img, "ny_concrete")

img, d = speckle(ASPHALT, 6, 2500)  # steel deck plates with rivets, rust at the seams
for y in (0, 64):
    rect(d, 0, y, T, 4, INK)
    for x in range(8, T, 20):
        rect(d, x, y + 8, 4, 4, STEEL)
        rect(d, x, y + 56, 4, 4, SLATE)
rect(d, 0, 0, 4, T, INK)
for x, y in ((24, 4), (92, 68), (60, 52)):
    rect(d, x, y, 16, 8, BRICK)
save_tile(img, "ny_steel")

img, d = speckle(ASPHALT, 6, 3000)  # the garage floor: hatched edge, oil
for k in range(-T, T, 32):
    d.polygon([(k, 0), (k + 16, 0), (k + 144, T), (k + 128, T)], fill=YELLOW)
rect(d, 8, 8, 112, 112, SLATE)
d.ellipse([36, 40, 83, 75], fill=NIGHT)
d.ellipse([72, 76, 95, 91], fill=INK)
save_tile(img, "ny_garage_floor")

img, d = speckle((94, 72, 66), 7, 4000)  # the park's trodden paths
for _ in range(34):
    rect(d, rng.randrange(0, 124, 4), rng.randrange(0, 124, 4), rng.choice((4, 4, 8)), 4, rng.choice((UMBER, BRICK, STEEL)))
save_tile(img, "ny_path")

img, d = speckle((54, 70, 58), 9, 5000)  # the park's lawn in autumn: tired green, fallen leaves
for _ in range(30):
    x, y = rng.randrange(0, 124, 4), rng.randrange(0, 120, 4)
    rect(d, x, y, 4, 8, rng.choice((PALM, PALM, GREEN)))
for _ in range(18):
    rect(d, rng.randrange(0, 124, 4), rng.randrange(0, 124, 4), 4, 4, rng.choice((ORANGE, BRICK, TAN, TAN)))
save_tile(img, "ny_lawn")

img, d = speckle(UMBER, 8, 4000)  # mud, with a tyre track through it
for x in (36, 76):
    for y in range(0, T, 8):
        rect(d, x, y, 12, 4, NIGHT)
d.ellipse([88, 20, 119, 43], fill=ASPHALT)
save_tile(img, "ny_mud")


def plaza(wet):  # the neon square's paving: big dark slabs; wet, it throws the signs back
    img, d = speckle(ASPHALT, 6, 3000)
    for x in (0, 64):
        for y in (0, 64):
            rect(d, x + 4, y + 4, 60, 60, SLATE if (x + y) % 128 else (82, 78, 100))
    if wet:
        for x, y, w, h, c in ((12, 24, 44, 28, TUBE_PINK), (68, 72, 52, 32, TUBE_CYAN), (76, 8, 28, 16, TUBE_YELLOW)):
            d.ellipse([x, y, x + w, y + h], fill=NIGHT)
            for k in range(4, h - 4, 8):
                rect(d, x + 8 + k % 16 // 2, y + k, w - 20, 4, c)
    return img


save_tile(plaza(False), "ny_plaza")
save_tile(plaza(True), "ny_plaza_wet")

img, d = speckle(NIGHT, 6, 2500)  # the elevated railway's track, seen between its sleepers
for y in range(0, T, 16):
    rect(d, 20, y + 4, 88, 8, UMBER)
for x in (0, 116):
    rect(d, x, 0, 12, T, SLATE)
    for y in range(0, T, 32):
        rect(d, x + 4, y + 12, 4, 4, STEEL)
for x in (36, 84):
    rect(d, x, 0, 8, T, STEEL)
    rect(d, x + 4, 0, 4, T, SILVER)
rect(d, 104, 0, 4, T, ORANGE)  # the third rail
save_tile(img, "ny_track_ns")

img, d = slabs(SLATE, ASPHALT)  # its platform: the edge to stay behind, on the west side
rect(d, 0, 0, 12, T, YELLOW)
rect(d, 12, 0, 4, T, INK)
save_tile(img, "ny_platform")

img, d = speckle(PALM, 6, 3000)  # half a basketball court, the hoop at the top
rect(d, 0, 0, T, 4, SILVER)
rect(d, 0, 0, 4, T, SILVER)
rect(d, 124, 0, 4, T, SILVER)
rect(d, 44, 0, 40, 56, BRICK)
d.arc([28, 20, 99, 91], 0, 180, fill=SILVER, width=4)
rect(d, 0, 124, T, 4, SILVER)
rect(d, 56, 8, 16, 4, ORANGE)
save_tile(img, "ny_court")

img, d = speckle(NIGHT, 6, 3000)  # a parking structure's deck
for y in (0, 64):
    rect(d, 0, y, 48, 4, SILVER)
    rect(d, 80, y, 48, 4, SILVER)
d.ellipse([16, 24, 39, 43], fill=INK)
save_tile(img, "ny_deck")

# --- walls ---


def grid_wall(base, var, xs, ys, w, h, frame, lit, dark=NIGHT):
    img, d = speckle(base, var, 2500)
    for y in ys:
        for x in xs:
            window(d, x, y, w, h, frame, rng.choice((PANE, PANE_LOW)) if rng.random() < lit else dark, sill=False)
    return img, d


img, d = speckle(NIGHT, 4, 1500)  # black office glass, a few people working late
for y in range(4, T, 40):
    for x in range(4, T, 24):
        rect(d, x, y, 20, 32, PANE if rng.random() < 0.25 else (52, 60, 92) if rng.random() < 0.6 else INK)
    rect(d, 0, y + 32, T, 4, SLATE)
save_tile(img, "ny_wall_office")

img, d = speckle(TAN, 8, 3000)  # a stone tower of the twenties: piers, dark spandrels
for x in range(0, T, 32):
    rect(d, x, 0, 12, T, SHELL if x % 64 else (204, 180, 160))
    rect(d, x + 8, 0, 4, T, BRICK)
    for y in (8, 72):
        rect(d, x + 16, y, 12, 40, PANE if rng.random() < 0.3 else NIGHT)
        rect(d, x + 16, y + 40, 12, 12, BRICK)
        rect(d, x + 20, y + 44, 4, 4, ORANGE)
    soot(d, x, 56, 12, BRICK, 1)
save_tile(img, "ny_wall_deco")

img, d = bricks((150, 116, 96), BRICK, TAN)  # grimy buff brick, air conditioners in the windows
for x, glass in ((8, NIGHT), (52, PANE), (92, NIGHT)):
    window(d, x, 20, 28, 48, UMBER, glass)
    rect(d, x + 4, 48, 20, 16, STEEL)
    for y in (52, 58):
        rect(d, x + 8, y, 12, 2, SLATE)
    soot(d, x, 72, 28, UMBER, 2)
rect(d, 0, 120, T, 8, BRICK)
save_tile(img, "ny_wall_buff")

img, d = grid_wall((112, 100, 104), 6, (8, 40, 72, 104), (12, 76), 16, 28, SLATE, 0.3)  # the projects
rect(d, 0, 56, T, 8, SLATE)
rect(d, 0, 120, T, 8, SLATE)
for x in (28, 92):
    soot(d, x, 64, 8, SLATE, 2)
save_tile(img, "ny_wall_project")

img, d = bricks(BRICK, UMBER, MAROON)  # a tenement behind its fire escape: landing, bars, a ladder across
for x, glass in ((12, PANE_LOW), (88, NIGHT)):
    window(d, x, 16, 28, 56, SHELL, glass)
rect(d, 0, 76, T, 8, INK)
for x in range(0, T, 12):
    rect(d, x, 52, 4, 24, INK)
rect(d, 0, 48, T, 4, INK)
for k in range(12):
    rect(d, 40 + k * 4, 84 + k * 4 - 4, 12, 4, INK)
    rect(d, 40 + k * 4, k * 4, 12, 4, INK)
save_tile(img, "ny_wall_escape")

img, d = speckle(PALM, 5, 1500)  # green glass, the money's side of town
for x in range(0, T, 32):
    for y in range(0, T, 32):
        rect(d, x + 4, y + 4, 24, 24, PANE_LOW if rng.random() < 0.2 else TEAL if rng.random() < 0.35 else (18, 64, 76))
        if rng.random() < 0.3:
            d.polygon([(x + 8, y + 24), (x + 8, y + 16), (x + 16, y + 8), (x + 24, y + 8)], fill=TEAL)
    rect(d, x, 0, 4, T, SLATE)
save_tile(img, "ny_wall_glass")

img, d = bricks(MAROON, UMBER, BRICK)  # an old advert painted on the bricks, nearly gone
rect(d, 8, 16, 112, 80, (164, 126, 112))
text(d, "FLOUR", 24, 28, 4, MAROON)
text(d, "SODA", 32, 64, 4, UMBER)
for _ in range(60):
    rect(d, rng.randrange(8, 116, 4), rng.randrange(16, 92, 4), 8, 4, MAROON)
save_tile(img, "ny_wall_ghost")

img, d = bricks((112, 56, 58), UMBER, BRICK)  # a brick warehouse: arched windows with iron shutters
for x, shut in ((16, True), (76, False)):
    d.ellipse([x, 20, x + 35, 55], fill=TAN)
    rect(d, x, 36, 36, 60, TAN)
    d.ellipse([x + 4, 24, x + 31, 51], fill=PALM if shut else NIGHT)
    rect(d, x + 4, 36, 28, 56, PALM if shut else NIGHT)
    rect(d, x + 16, 24, 4, 68, INK)
    if not shut:
        rect(d, x + 4, 60, 12, 16, PANE_LOW)
rect(d, 0, 120, T, 8, UMBER)
save_tile(img, "ny_wall_warehouse")


def door(d, x, colour):  # a stoop: steps, a door with a light over it
    rect(d, x - 8, 28, 48, 8, UMBER)
    rect(d, x, 36, 32, 64, colour)
    rect(d, x + 4, 40, 24, 12, PANE)
    rect(d, x + 24, 72, 4, 8, YELLOW)
    for k in range(3):
        rect(d, x - 4 - k * 4, 100 + k * 8, 40 + k * 8, 8, (STEEL, TAN, SLATE)[k])


def terrace(name, base, trim, colour):  # a row house, and the one with its front door
    for suffix in ("", "_door"):
        img, d = speckle(base, 7, 3000)
        for y in range(0, T, 16):
            rect(d, 0, y, T, 2, trim)
        rect(d, 0, 0, T, 12, trim)
        for x in range(4, T, 16):
            rect(d, x, 12, 8, 4, trim)
        for x, glass in ((12, PANE), (80, NIGHT)):
            if suffix and x > 60:
                door(d, x, colour)
            else:
                rect(d, x - 4, 24, 40, 8, trim)
                window(d, x, 32, 32, 56, SHELL, glass)
                rect(d, x, 92, 32, 4, trim)
        if not suffix:
            rect(d, 0, 116, T, 12, trim)
        save_tile(img, f"{name}{suffix}")


terrace("ny_brownstone", BRICK, UMBER, PALM)
terrace("ny_brownstone_dark", (96, 62, 62), INK, MAROON)
terrace("ny_rowhouse", (168, 78, 70), MAROON, NAVY)

img, d = speckle(SLATE, 5, 1500)  # corrugated iron, rusting from the bottom
for x in range(0, T, 8):
    rect(d, x, 0, 4, T, STEEL)
for x in range(0, T, 8):
    h = rng.randrange(8, 44, 4)
    rect(d, x, T - h, 8, h, BRICK if x % 16 else UMBER)
rect(d, 0, 0, T, 8, ASPHALT)
save_tile(img, "ny_wall_iron")

for name, col, word_ in (("red", MAROON, "HANSA"), ("blue", (36, 58, 108), "NYSL"), ("green", (32, 84, 76), "CARGO")):  # containers that have been everywhere
    img, d = speckle(col, 5, 1500)
    for x in range(0, T, 16):
        rect(d, x, 0, 4, T, tuple(int(c * 0.7) for c in col))
    for _ in range(9):
        rect(d, rng.randrange(0, 120, 4), rng.randrange(80, 124, 4), 8, 4, BRICK)
    text(d, word_, 28, 44, 4, SILVER)
    d.rectangle([0, 0, T - 1, T - 1], outline=INK, width=4)
    save_tile(img, f"ny_container_{name}")

img, d = speckle((120, 112, 116), 8, 3000)  # the bridge's granite towers
for row, y in enumerate(range(0, T, 32)):
    rect(d, 0, y, T, 4, SLATE)
    for x in range(32 * (row % 2), T, 64):
        rect(d, x, y, 4, 32, SLATE)
soot(d, 8, 4, 100, SLATE, 5)
save_tile(img, "ny_wall_granite")

img, d = speckle(PALM, 4, 1000)  # green girders with cross bracing and rivets
rect(d, 0, 20, T, 88, (24, 42, 52))
for k in range(0, T, 4):
    rect(d, k, 24 + k * 80 // T // 4 * 4, 8, 8, PALM)
    rect(d, 124 - k, 24 + k * 80 // T // 4 * 4, 8, 8, PALM)
for y in (4, 112):
    for x in range(4, T, 16):
        rect(d, x, y + 4, 4, 4, GREEN)
rect(d, 0, 120, T, 8, INK)
save_tile(img, "ny_wall_girder")

img, d = speckle(MAROON, 5, 2000)  # a freighter's side, rust running from the hawseholes
rect(d, 0, 0, T, 20, SHELL)
for x in (24, 88):
    d.ellipse([x, 36, x + 15, 51], fill=INK)
    soot(d, x, 48, 16, BRICK, 3)
rect(d, 0, 72, T, 4, UMBER)
rect(d, 0, 104, T, 24, NIGHT)
save_tile(img, "ny_wall_hull")

img, d = speckle(SLATE, 8, 3000)  # the church's walls without a window
for row, y in enumerate(range(0, T, 16)):
    rect(d, 0, y + 14, T, 2, ASPHALT)
    for x in range(16 * (row % 2), T, 32):
        rect(d, x, y, 2, 14, ASPHALT)
save_tile(img, "ny_chapel_plain")

# --- ground floors with a shop, or what's left of one ---


def shop(name, base, sign, colour, awning=None, board=INK, inside=(RED, YELLOW, ORANGE, SHELL), doorway=88):
    img, d = front(base)
    rect(d, 0, 0, T, 28, board)
    word(d, sign, colour)
    if awning:
        for x in range(0, T, 16):
            rect(d, x, 28, 8, 12, awning)
            rect(d, x + 8, 28, 8, 12, SHELL)
    rect(d, 8, 44, 72, 64, PANE_LOW if awning else PANE)
    for y in (60, 84):
        for x in range(12, 76, 12):
            rect(d, x, y + rng.choice((0, 4)), 8, 12, rng.choice(inside))
        rect(d, 8, y + 16, 72, 4, UMBER)
    rect(d, doorway, 44, 32, 68, INK)
    rect(d, doorway + 4, 48, 24, 36, PANE_LOW)
    save_tile(img, name)


shop("ny_front_pizza", MAROON, "PIZZA", TUBE_YELLOW, awning=RED)
shop("ny_front_records", PLUM, "RECORDS", TUBE_CYAN, inside=(INK, HOT_PINK, INK, YELLOW))
shop("ny_front_coffee", UMBER, "COFFEE", LEMON, awning=GREEN, inside=(SHELL, TAN, BRICK))
shop("ny_front_laundry", SLATE, "LAUNDRY", AQUA, board=NAVY, inside=(SILVER, WHITE, AQUA))
shop("ny_front_loans", (70, 52, 40), "LOANS", YELLOW, board=PALM, inside=(YELLOW, STEEL, ORANGE))
shop("ny_clothes", NAVY, "CLOTHES", TUBE_PINK, inside=(RED, BLUE, PURPLE, YELLOW, GREEN))

img, d = front(INK)  # a bar: no windows to speak of, a tube over the door
word(d, "BAR", TUBE_PINK, 8)
rect(d, 0, 36, T, 76, UMBER)
rect(d, 8, 48, 32, 24, NIGHT)
rect(d, 12, 52, 24, 4, TUBE_CYAN)
rect(d, 12, 60, 16, 4, TUBE_YELLOW)
rect(d, 52, 44, 32, 68, MAROON)
d.ellipse([60, 52, 75, 67], fill=PANE_LOW)
rect(d, 96, 48, 24, 24, NIGHT)
rect(d, 100, 52, 16, 16, TUBE_PINK)
rect(d, 104, 56, 8, 8, NIGHT)
save_tile(img, "ny_front_bar")

img, d = front(SLATE)  # a hotel by the hour
rect(d, 0, 0, T, 40, MAROON)
word(d, "HOTEL", TUBE_PINK, 12)
rect(d, 0, 36, T, 4, YELLOW)
rect(d, 40, 48, 48, 64, INK)
rect(d, 44, 52, 16, 60, PANE)
rect(d, 68, 52, 16, 60, PANE)
for x in (8, 100):
    window(d, x, 52, 20, 40, INK, PANE_LOW)
save_tile(img, "ny_front_hotel")

img, d = front(INK)  # a cinema: bulbs round the canopy, titles in black on white
rect(d, 0, 0, T, 52, RED)
for x in range(4, T, 12):
    for y in (0, 48):
        rect(d, x, y, 4, 4, TUBE_YELLOW)
rect(d, 8, 8, 112, 36, SHELL)
text(d, "CINEMA", 20, 16, 4, INK)
for x in (8, 48, 88):
    rect(d, x, 60, 32, 52, NIGHT)
    rect(d, x + 4, 64, 24, 44, (PANE, MAROON, PANE)[x // 40])
rect(d, 0, 56, T, 4, TUBE_CYAN)
save_tile(img, "ny_front_cinema")

img, d = speckle((92, 84, 96), 5, 2500)  # an office lobby: marble, brass, revolving doors
rect(d, 0, 0, T, 16, INK)
rect(d, 0, 16, T, 4, ORANGE)
for x in (0, 116):
    rect(d, x, 20, 12, 108, SHELL)
rect(d, 20, 28, 88, 84, PANE_LOW)
for x in (40, 60, 84):
    rect(d, x, 28, 4, 84, ORANGE)
rect(d, 20, 60, 88, 4, ORANGE)
rect(d, 0, 112, T, 16, INK)
save_tile(img, "ny_front_lobby")

img, d = bricks((112, 56, 58), UMBER, BRICK)  # a loading dock: roller doors over a concrete ledge
for x in (8, 72):
    rect(d, x, 20, 48, 76, INK)
    for y in range(24, 96 if x == 8 else 60, 8):
        rect(d, x + 4, y, 40, 4, STEEL)
rect(d, 76, 60, 40, 12, PANE_LOW)
rect(d, 0, 96, T, 16, STEEL)
for x in range(0, T, 16):
    rect(d, x, 96, 8, 4, YELLOW)
rect(d, 0, 112, T, 16, SLATE)
save_tile(img, "ny_front_loading")

img, d = speckle(ASPHALT, 5, 1500)  # the closed half of a garage: a roller door, a hand-painted price
rect(d, 8, 8, 112, 120, INK)
for y in range(12, T, 8):
    rect(d, 12, y, 104, 4, STEEL if y % 16 else SLATE)
text(d, "FIX", 44, 48, 4, RED)
rect(d, 0, 0, 8, T, YELLOW)
rect(d, 120, 0, 8, T, YELLOW)
for y in range(0, T, 16):
    rect(d, 0, y, 8, 8, INK)
    rect(d, 120, y, 8, 8, INK)
save_tile(img, "ny_garage_door")

img, d = speckle(SHELL, 6, 2500)  # the bank: columns, its name cut in stone
rect(d, 0, 0, T, 36, (196, 180, 170))
word(d, "BANK", INK, 8)
rect(d, 0, 32, T, 4, STEEL)
rect(d, 0, 36, T, 76, INK)
for x in (4, 36, 76, 108):
    rect(d, x, 36, 16, 76, SHELL)
    rect(d, x + 4, 36, 4, 76, SILVER)
    rect(d, x - 4, 104, 24, 8, SHELL)
for x in (24, 96):
    rect(d, x, 48, 8, 48, PANE)
rect(d, 56, 48, 16, 64, ORANGE)
rect(d, 0, 112, T, 16, STEEL)
save_tile(img, "ny_bank")

img, d = front(INK)  # the club: mirrors, tubes, a crowd's worth of posters
rect(d, 0, 0, T, 40, VIOLET)
word(d, "DISCO", TUBE_CYAN, 12)
for x in range(0, T, 8):
    rect(d, x, 0, 4, 4, TUBE_PINK if x % 16 else TUBE_YELLOW)
    rect(d, x, 36, 4, 4, TUBE_YELLOW if x % 16 else TUBE_PINK)
for x, c in ((8, HOT_PINK), (88, PURPLE)):
    rect(d, x, 48, 32, 56, c)
    d.ellipse([x + 4, 56, x + 27, 79], fill=SILVER)
    for k in (0, 8, 16):
        rect(d, x + 8 + k, 60 + k % 16, 4, 4, INK)
rect(d, 48, 48, 32, 64, PLUM)
rect(d, 44, 44, 4, 68, TUBE_PINK)
rect(d, 80, 44, 4, 68, TUBE_PINK)
save_tile(img, "ny_club")

img, d = speckle(SILVER, 5, 2000)  # the hospital: tiles gone grey, a tired cross
rect(d, 0, 0, T, 28, WHITE)
text(d, "HOSPITAL", 4, 4, 4, RED)
rect(d, 0, 28, T, 4, STEEL)
rect(d, 8, 44, 48, 60, STEEL)
rect(d, 12, 48, 40, 52, PANE)
rect(d, 76, 48, 40, 40, WHITE)
rect(d, 92, 52, 8, 32, RED)
rect(d, 80, 64, 32, 8, RED)
rect(d, 0, 112, T, 16, SLATE)
soot(d, 60, 32, 60, STEEL, 4)
save_tile(img, "ny_hospital")

img, d = bricks((104, 96, 108), ASPHALT, SLATE)  # the precinct: two green lamps
rect(d, 0, 0, T, 28, NAVY)
word(d, "POLICE", WHITE)
for x in (24, 92):
    rect(d, x + 4, 52, 4, 12, INK)
    d.ellipse([x, 36, x + 11, 51], fill=LEAF)
window(d, 8, 68, 36, 36, INK, PANE)
window(d, 84, 68, 36, 36, INK, PANE)
rect(d, 48, 40, 32, 72, NAVY)
rect(d, 52, 48, 24, 24, PANE_LOW)
rect(d, 0, 112, T, 16, NAVY)
save_tile(img, "ny_police")

# --- the neon square's adverts: on walls, and on boards leaning back so they read from above ---


def advert(name, base, sign, colour, draw):
    img = Image.new("RGBA", (T, T), INK)
    d = ImageDraw.Draw(img)
    rect(d, 4, 4, 120, 120, base)
    draw(d)
    text(d, sign, (T - (len(sign) * 4 - 1) * 8) // 2 // 4 * 4, 76, 8, colour) if len(sign) <= 4 else text(d, sign, (T - (len(sign) * 4 - 1) * 4) // 2 // 4 * 4, 92, 4, colour)
    for k in range(0, T, 16):  # bulbs round the edge
        for x, y in ((k, 0), (k, 124), (0, k), (124, k)):
            rect(d, x, y, 4, 4, TUBE_YELLOW)
    save_tile(img, name)


def cola(d):
    d.line([(16, 52), (36, 24), (60, 52), (84, 24), (112, 48)], fill=TUBE_PINK, width=8, joint="curve")
    rect(d, 16, 60, 96, 4, WHITE)


def tv(d):
    rect(d, 28, 16, 72, 48, STEEL)
    for i, c in enumerate((WHITE, YELLOW, TUBE_CYAN, LEAF, TUBE_PINK, RED, BLUE)):
        rect(d, 32 + i * 8, 20, 8, 40, c)
    rect(d, 92, 24, 4, 12, INK)


def show(d):  # a saxophone, more or less
    d.line([(36, 12), (56, 16), (64, 52), (84, 60), (96, 40)], fill=TUBE_YELLOW, width=12, joint="curve")
    d.ellipse([84, 20, 111, 47], fill=TUBE_YELLOW)
    d.ellipse([92, 24, 107, 39], fill=INK)
    for y in (24, 36, 48):
        rect(d, 56, y, 8, 4, TUBE_CYAN)


def smoke(d):
    d.ellipse([36, 12, 91, 67], fill=SKIN)
    rect(d, 28, 12, 72, 16, INK)
    rect(d, 48, 36, 8, 4, INK)
    rect(d, 72, 36, 8, 4, INK)
    rect(d, 64, 52, 36, 4, WHITE)
    rect(d, 100, 52, 4, 4, TUBE_PINK)


advert("ny_ad_cola", MAROON, "COLA", TUBE_CYAN, cola)
advert("ny_ad_tv", NAVY, "TV", TUBE_YELLOW, tv)
advert("ny_ad_show", VIOLET, "JAZZ", TUBE_PINK, show)
advert("ny_ad_smoke", PALM, "SMOKE", TUBE_YELLOW, smoke)

# --- roofs ---


def roof(name, base, odd, parapet, marks):
    img, d = speckle(base, 6, 4000)
    marks(d, odd)
    save_tile(img, name)
    for suffix, sides in (("edge", "n"), ("corner", "ne")):
        edge = img.copy()
        d = ImageDraw.Draw(edge)
        for side in sides:
            rect(d, *{"n": (0, 0, T, 8), "e": (T - 8, 0, 8, T)}[side], parapet)
            rect(d, *{"n": (0, 8, T, 4), "e": (T - 12, 0, 4, T)}[side], INK)
        save_tile(edge, f"{name}_{suffix}")


def seams(d, odd):  # strips of roofing with silver paint worn through
    for y in range(0, T, 32):
        rect(d, 0, y, T, 4, odd)
    for _ in range(4):
        rect(d, rng.randrange(8, 100, 4), rng.randrange(8, 100, 4), rng.choice((12, 24)), rng.choice((8, 12)), odd)


def gravel(d, odd):
    for _ in range(70):
        rect(d, rng.randrange(0, 124, 4), rng.randrange(0, 124, 4), 4, 4, odd)


roof("ny_roof_silver", (124, 122, 136), SLATE, BRICK, seams)
roof("ny_roof_brown", (84, 60, 62), UMBER, TAN, gravel)


def ribs(d, odd):
    for y in range(0, T, 16):
        rect(d, 0, y, T, 4, odd)
        rect(d, 0, y + 4, T, 4, STEEL)
    for _ in range(7):
        rect(d, rng.randrange(0, 100, 4), rng.randrange(0, 112, 16) + 8, rng.choice((12, 24)), 8, BRICK)


roof("ny_roof_iron", SLATE, ASPHALT, UMBER, ribs)
img = Image.open(OUT / "ny_roof_iron.png")
rect(ImageDraw.Draw(img), T - 8, 0, 8, T, UMBER)
save_tile(img, "ny_roof_iron_edge_e")

img, d = speckle(ASPHALT, 5, 2500)  # a helicopter may land here
d.ellipse([8, 8, 119, 119], outline=YELLOW, width=8)
rect(d, 40, 36, 12, 56, SILVER)
rect(d, 76, 36, 12, 56, SILVER)
rect(d, 52, 56, 24, 12, SILVER)
save_tile(img, "ny_helipad")

for name, ridge in (("ny_chapel_roof", False), ("ny_chapel_ridge", True)):  # slates, the eave on the left; both sides of a ridge
    img, d = speckle((52, 58, 78), 5, 2000)
    for i, x in enumerate(range(0, T, 16)):
        rect(d, x, 0, 4, T, INK)
        for y in range(8 * (i % 2), T, 16):
            rect(d, x + 4, y, 12, 4, ASPHALT)
    if ridge:
        rect(d, 56, 0, 16, T, STEEL)
        rect(d, 60, 0, 4, T, SILVER)
    else:
        rect(d, 0, 0, 8, T, STEEL)
    save_tile(img, name)
img, d = speckle(SLATE, 5, 2000)  # the tower's top, its cross to be found by
d.rectangle([0, 0, T - 1, T - 1], outline=STEEL, width=8)
rect(d, 52, 16, 24, 96, INK)
rect(d, 28, 36, 72, 24, INK)
rect(d, 56, 20, 16, 88, TUBE_CYAN)
rect(d, 32, 40, 64, 16, TUBE_CYAN)
save_tile(img, "ny_chapel_cross")

# --- objects, from straight above ---
img, d, done = obj("water_tower")  # a wooden tank under a pointed lid, on iron legs
for x in (8, 112):
    for y in (8, 112):
        rect(d, x, y, 8, 8, INK)
d.ellipse([8, 8, 119, 119], fill=UMBER)
d.ellipse([12, 12, 115, 115], fill=BRICK)
for k in range(12):
    a = k * math.pi / 6
    d.line([(64, 64), (64 + 52 * math.cos(a), 64 + 52 * math.sin(a))], fill=UMBER, width=4)
d.pieslice([12, 12, 115, 115], 180, 270, fill=TAN)
d.ellipse([56, 56, 71, 71], fill=INK)
done()

img, d, done = obj("hot_dog_cart", T, 96)  # the umbrella over a steel cart, two wheels
rect(d, 0, 20, 128, 56, STEEL)
rect(d, 4, 24, 120, 48, SILVER)
rect(d, 92, 32, 24, 32, SLATE)
for y in (36, 48):
    rect(d, 96, y, 16, 4, ORANGE)
for x in (20, 84):
    rect(d, x, 12, 20, 8, INK)
    rect(d, x, 76, 20, 8, INK)
for k in range(8):
    d.pieslice([0, 4, 87, 91], k * 45, k * 45 + 45, fill=(YELLOW, RED)[k % 2])
d.ellipse([40, 44, 47, 51], fill=INK)
done()

img, d, done = obj("news_stand", T, 80)  # a green hut, papers along its counter (image bottom)
rect(d, 0, 0, 128, 60, PALM)
rect(d, 4, 4, 120, 52, GREEN)
for x in range(4, 124, 16):
    rect(d, x, 4, 4, 52, PALM)
rect(d, 0, 60, 128, 20, UMBER)
for i, x in enumerate(range(4, 120, 16)):
    rect(d, x, 64, 12, 12, (SHELL, RED, SHELL, YELLOW, AQUA, SHELL, HOT_PINK, SHELL)[i])
done()

img, d, done = obj("traffic_light")  # a yellow box at the end of an arm over the road (image top), its post in the middle
rect(d, 60, 24, 8, 40, SLATE)
d.ellipse([52, 52, 75, 75], fill=INK)
rect(d, 40, 0, 48, 36, YELLOW)
rect(d, 44, 4, 40, 28, ORANGE)
for x, c in ((44, RED), (60, LEMON), (76, LEAF)):
    rect(d, x, 8, 8, 20, c)
done()

img, d, done = obj("parking_meter", 32, 32)
d.ellipse([2, 2, 29, 29], fill=INK)
d.ellipse([6, 6, 25, 25], fill=STEEL)
rect(d, 10, 8, 12, 8, SHELL)
done()

img, d, done = obj("fire_escape", T, 48)  # iron landings on a wall (image top): bars you see through, the hole for the ladder
rect(d, 0, 0, 128, 4, INK)
rect(d, 0, 44, 128, 4, INK)
for x in range(0, 128, 8):
    if not 72 <= x < 104:
        rect(d, x, 4, 4, 40, NIGHT)
rect(d, 72, 4, 4, 40, INK)
rect(d, 104, 4, 4, 40, INK)
for y in range(8, 44, 12):
    rect(d, 76, y, 28, 4, BRICK)
rect(d, 124, 0, 4, 48, INK)
done()

img, d, done = obj("subway_car", 48, 280)  # a train's roof, painted over by night like the rest of it
rect(d, 0, 0, 48, 280, SLATE)
rect(d, 4, 4, 40, 272, STEEL)
for y in range(16, 268, 48):
    rect(d, 16, y, 16, 24, SLATE)
    for k in range(4, 24, 8):
        rect(d, 20, y + k, 8, 4, INK)
for x in (4, 36):
    for y in range(8, 272, 24):
        rect(d, x, y, 8, 16, rng.choice((HOT_PINK, TURQUOISE, YELLOW, PURPLE, GREEN, RED, STEEL)))
done()

img, d, done = obj("el_pillar", 32, 32)
rect(d, 0, 0, 32, 32, PALM)
rect(d, 4, 4, 24, 24, GREEN)
for x in (4, 24):
    for y in (4, 24):
        rect(d, x, y, 4, 4, LEAF)
done()

img, d, done = obj("bridge_cable", 16, 512)  # one sag between two towers; shapes.rs hangs it
rect(d, 4, 0, 8, 512, SLATE)
rect(d, 4, 0, 4, 512, STEEL)
done()

img, d, done = obj("dock_crane", 256, 640)  # a portal crane: rails either side, a cab, the jib out over the water (image top)
for x in (16, 208):
    rect(d, x, 320, 32, 304, UMBER)
    rect(d, x + 4, 324, 24, 296, BRICK)
for y in (332, 580):
    rect(d, 16, y, 224, 28, UMBER)
    rect(d, 20, y + 4, 216, 20, ORANGE)
for x in (104, 144):  # the jib, a lattice
    rect(d, x, 0, 8, 600, UMBER)
for y in range(0, 600, 32):
    d.line([(108, y), (148, y + 32)], fill=BRICK, width=8)
    rect(d, 104, y, 48, 4, UMBER)
rect(d, 88, 420, 80, 96, BRICK)
rect(d, 96, 428, 64, 80, ORANGE)
rect(d, 104, 428, 48, 20, NIGHT)
rect(d, 112, 16, 32, 32, INK)
done()

img, d, done = obj("park_statue")  # somebody on a horse, green with age, on a stone block
rect(d, 24, 4, 80, 120, STEEL)
rect(d, 28, 8, 72, 112, SILVER)
d.ellipse([52, 28, 75, 103], fill=PALM)
rect(d, 58, 12, 12, 28, PALM)
d.ellipse([54, 48, 73, 71], fill=GREEN)
rect(d, 44, 52, 40, 8, GREEN)
rect(d, 80, 32, 4, 24, LEAF)
done()

img, d, done = obj("harbour_buoy", 64, 64)
d.ellipse([4, 4, 59, 59], fill=MAROON)
d.ellipse([16, 16, 47, 47], fill=RED)
rect(d, 28, 28, 8, 8, LEMON)
done()

# last, so the images above keep their random numbers: the sidewalk where it isn't cracked
img, d = slabs(STEEL, SLATE)
for _ in range(9):
    rect(d, rng.randrange(4, 120, 4), rng.randrange(4, 120, 4), 4, 4, SLATE)
rect(d, 98, 66, 30, 30, (128, 126, 144, 255))
save_tile(img, "ny_sidewalk")

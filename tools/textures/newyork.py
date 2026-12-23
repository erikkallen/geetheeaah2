"""Texture group: New York, downtown, in the 80s (tools/newyork.py builds it). Run through
../gen_textures.py. Soot, brick and boards: the drab end of the palette, neon only where it hurts.

Walls (T x T, image top up): wall_tenement (brick, a fire escape), wall_tenement_dark (sooty
brick, blinds and a broken pane), wall_brownstone, wall_soot (blackened stone offices), wall_burnt
(a burnt-out floor); ground floors: wall_boarded, wall_graffiti, wall_shutters, wall_deli,
wall_liquor, wall_pawn, wall_peep; wall_chapel, wall_chapel_tower (a stone church).
Roofs: roof_ny, roof_ny_grey with their _edge and _corner. Ground: sidewalk_worn, lot_rubble,
quay_stone, grass_dead, water_harbour. Objects from above: trash_bags, burn_barrel,
subway_entrance, tree_bare, fence_chain, manhole, crates, ferry_dock; ferry (its deck, 96 x 224).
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

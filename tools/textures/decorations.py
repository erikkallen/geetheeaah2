"""Texture group: decorations. Run through ../gen_textures.py (groups run in a fixed order).

Rooftop and street clutter seen from straight above, transparent, 128 px wide (the height
follows the object's shape). Presets: assets/defs/decorations.json.
"""
import math
import random
from _base import *  # noqa: F401,F403

rng = random.Random(4242)  # own sequence: never touches the shared one

METAL, METAL_D, METAL_L = (150, 155, 160), (90, 94, 100), (190, 195, 200)
OUTLINE = (40, 42, 46)


def obj(name, draw, w=T, h=T):
    img, d = canvas(w, h)
    draw(d)
    save(img, name, (w, h))


def shade(c, f):
    return tuple(max(0, min(255, int(v * f))) for v in c[:3])


def box(d, b, rad, col, edge=4):  # a raised box: dark rim, lit top face, bright north-west edge
    r(d, b, rad, fill=shade(col, 0.55))
    x0, y0, x1, y1 = b
    r(d, (x0 + 2, y0 + 2, x1 - 2, y1 - 2), max(0, rad - 1), fill=col)
    r(d, (x0 + 2, y0 + 2, x1 - 2, y0 + 2 + edge / 2), 1, fill=shade(col, 1.25))


def circle(d, cx, cy, rad, **kw):
    d.ellipse([(cx - rad) * S, (cy - rad) * S, (cx + rad) * S, (cy + rad) * S], **kw)


def fan(d, cx, cy, rad, blades=5, col=METAL_D):  # round grille with blades
    circle(d, cx, cy, rad, fill=OUTLINE)
    circle(d, cx, cy, rad - 3, fill=(55, 58, 62))
    for i in range(blades):
        a = i * 2 * math.pi / blades
        pts = [(cx, cy)]
        for t in (0, 0.5):
            pts.append((cx + math.cos(a + t) * (rad - 5), cy + math.sin(a + t) * (rad - 5)))
        d.polygon([(x * S, y * S) for x, y in pts], fill=col)
    for k in range(rad - 3, 6, -6):  # concentric guard rings
        circle(d, cx, cy, k, outline=(120, 124, 130), width=S)
    circle(d, cx, cy, 6, fill=METAL_L)


def slats(d, x0, y0, x1, y1, step=6, col=METAL_D):
    for y in range(y0, y1, step):
        r(d, (x0, y, x1, y + 2), fill=col)


# --- rooftops ---
def aircon_unit(d):  # square condenser: big fan on top, vents along one side
    box(d, (6, 6, 122, 122), 6, METAL)
    fan(d, 64, 56, 42)
    slats(d, 16, 104, 112, 118, 4)


def aircon_large(d):  # long twin-fan unit
    box(d, (4, 4, 124, 76), 5, (165, 170, 172))
    fan(d, 36, 40, 28)
    fan(d, 92, 40, 28)


def aircon_small(d):  # beige box with slats and a small fan
    box(d, (8, 8, 120, 88), 5, (205, 195, 165))
    slats(d, 18, 20, 60, 78, 6, (150, 140, 115))
    fan(d, 88, 48, 26, 4)


def roof_vent(d):  # mushroom cap over a pipe
    circle(d, 64, 64, 58, fill=shade(METAL, 0.55))
    circle(d, 64, 64, 54, fill=METAL)
    for k in (44, 32, 20):
        circle(d, 64, 64, k, outline=METAL_D, width=2 * S)
    circle(d, 54, 54, 14, fill=METAL_L)
    circle(d, 64, 64, 8, fill=METAL_D)


def roof_fan(d):  # square curb, round housing, turbine blades
    box(d, (6, 6, 122, 122), 4, (120, 125, 130))
    circle(d, 64, 64, 54, fill=OUTLINE)
    circle(d, 64, 64, 50, fill=METAL)
    for i in range(12):
        a = i * math.pi / 6
        x, y = 64 + math.cos(a) * 46, 64 + math.sin(a) * 46
        d.line([(64 * S, 64 * S), (x * S, y * S)], fill=METAL_D, width=3 * S)
    circle(d, 64, 64, 12, fill=METAL_L, outline=METAL_D, width=S)


def water_tank(d):  # wooden tank with a conical plank roof, iron hoops, a hatch
    circle(d, 64, 64, 62, fill=(70, 45, 28))
    circle(d, 64, 64, 58, fill=(150, 105, 65))
    for i in range(24):  # roof planks
        a = i * math.pi / 12
        d.line([(64 * S, 64 * S), ((64 + math.cos(a) * 58) * S, (64 + math.sin(a) * 58) * S)], fill=(115, 78, 48), width=S)
    for k in (58, 40):
        circle(d, 64, 64, k, outline=(60, 60, 62), width=2 * S)
    r(d, (48, 18, 66, 32), 2, fill=(90, 62, 40), outline=(50, 34, 22), width=1)  # hatch
    circle(d, 64, 64, 7, fill=(80, 82, 86))  # finial
    for sx, sy in ((-1, -1), (1, -1), (-1, 1), (1, 1)):  # legs peek out
        r(d, (64 + sx * 52 - 3, 64 + sy * 52 - 3, 64 + sx * 52 + 3, 64 + sy * 52 + 3), 1, fill=(60, 60, 62))


def antenna(d):  # TV aerial: boom with crossed elements on a mast (at the centre)
    d.line([(64 * S, 10 * S), (64 * S, 118 * S)], fill=(50, 52, 56), width=6 * S)
    for i, y in enumerate(range(18, 112, 13)):
        half = 16 + i * 6
        d.line([((64 - half) * S, y * S), ((64 + half) * S, y * S)], fill=(70, 74, 80), width=5 * S)
    circle(d, 64, 64, 6, fill=(45, 47, 50))


def satellite_dish(d):  # dish facing south, arm to the feed
    d.ellipse([16 * S, 10 * S, 112 * S, 106 * S], fill=(170, 172, 175))
    d.ellipse([20 * S, 14 * S, 108 * S, 102 * S], fill=(225, 227, 230))
    d.ellipse([30 * S, 22 * S, 70 * S, 54 * S], fill=(245, 246, 248))
    d.line([(64 * S, 58 * S), (64 * S, 118 * S)], fill=(80, 82, 86), width=3 * S)
    r(d, (56, 112, 72, 124), 2, fill=(60, 62, 66))
    circle(d, 64, 58, 5, fill=(90, 92, 96))


def skylight(d):  # metal frame, four glass panes with a sky glint
    box(d, (4, 4, 92, 124), 4, (130, 135, 140))
    for gx, gy in ((12, 12), (50, 12), (12, 66), (50, 66)):
        r(d, (gx, gy, gx + 30, gy + 46), 2, fill=(70, 110, 150))
        d.polygon([((gx + 4) * S, (gy + 40) * S), ((gx + 24) * S, (gy + 4) * S), ((gx + 28) * S, (gy + 4) * S), ((gx + 8) * S, (gy + 40) * S)], fill=(170, 205, 230))


def roof_hatch(d):  # raised steel hatch, hinges north, handle south
    box(d, (6, 6, 122, 122), 4, (110, 114, 118))
    r(d, (16, 16, 112, 112), 3, fill=(125, 130, 134), outline=(80, 84, 88), width=S)
    for i in range(24, 108, 10):  # tread plate
        d.line([(16 * S, i * S), (112 * S, (i - 8) * S)], fill=(115, 120, 124), width=S)
    for hx in (30, 86):
        r(d, (hx, 10, hx + 12, 20), 2, fill=(70, 72, 76))
    r(d, (52, 102, 76, 110), 3, fill=(200, 170, 40))


# --- streets ---
def trash_can(d):  # round green bin, domed lid with a handle
    circle(d, 64, 64, 60, fill=(30, 60, 35))
    circle(d, 64, 64, 55, fill=(55, 105, 60))
    circle(d, 64, 64, 40, fill=(70, 130, 75))
    circle(d, 54, 54, 16, fill=(95, 160, 100))
    r(d, (48, 58, 80, 70), 4, fill=(35, 40, 40))


def trash_can_full(d):  # no lid: black bags poking out, litter around
    for _ in range(14):  # litter
        a, k = rng.uniform(0, 2 * math.pi), rng.uniform(46, 58)
        x, y = 64 + math.cos(a) * k, 64 + math.sin(a) * k
        col = rng.choice([(230, 230, 220), (200, 60, 50), (240, 200, 60), (120, 160, 210)])
        r(d, (x - 4, y - 3, x + 4, y + 3), 1, fill=col)
    circle(d, 64, 64, 46, fill=(30, 60, 35))
    circle(d, 64, 64, 41, fill=(45, 90, 50))
    for cx, cy, k in ((52, 54, 22), (78, 58, 20), (62, 78, 21)):  # bags
        circle(d, cx, cy, k, fill=(25, 25, 28))
        circle(d, cx - k / 3, cy - k / 3, k / 3, fill=(70, 72, 78))
    for _ in range(6):  # paper on top
        x, y = rng.uniform(44, 84), rng.uniform(44, 84)
        r(d, (x - 5, y - 3, x + 5, y + 3), 1, fill=(235, 232, 220))


def dumpster(d):  # two lids, side lifting pockets, rust
    box(d, (4, 6, 124, 74), 3, (40, 95, 60))
    for x0 in (8, 66):
        r(d, (x0, 10, x0 + 54, 70), 2, fill=(30, 75, 45))
        for y in range(18, 66, 10):
            d.line([((x0 + 4) * S, y * S), ((x0 + 50) * S, y * S)], fill=(25, 60, 38), width=S)
    for _ in range(10):
        x, y = rng.uniform(10, 118), rng.uniform(10, 70)
        circle(d, x, y, rng.uniform(1.5, 4), fill=(120, 70, 35))
    for x in (2, 120):
        r(d, (x, 26, x + 6, 54), 1, fill=(55, 58, 62))


def mailbox(d):  # blue box with a rounded hood, the slot on the south side
    r(d, (6, 6, 122, 106), 10, fill=(20, 40, 90))
    r(d, (10, 10, 118, 102), 8, fill=(40, 75, 160))
    r(d, (14, 14, 114, 40), 6, fill=(70, 110, 200))  # light on the curved top
    r(d, (30, 92, 98, 100), 2, fill=(15, 20, 35))  # slot
    r(d, (44, 56, 84, 74), 3, fill=(235, 235, 240))  # label
    r(d, (48, 62, 80, 66), 1, fill=(40, 75, 160))


def bench(d):  # wooden slats on iron end frames, back rest along the north edge
    for x in (4, 112):
        r(d, (x, 2, x + 12, 46), 3, fill=(35, 37, 40))
    for i, y in enumerate((6, 16, 26, 36)):
        col = (150, 100, 55) if i else (120, 80, 45)
        r(d, (8, y, 120, y + 7), 2, fill=col)
        d.line([(10 * S, (y + 2) * S), (118 * S, (y + 2) * S)], fill=(175, 125, 75), width=S)


def hydrant(d):  # red cap, side nozzles and the big front nozzle
    r(d, (6, 50, 122, 78), 8, fill=(140, 20, 20))
    r(d, (50, 70, 78, 122), 8, fill=(140, 20, 20))
    circle(d, 64, 64, 44, fill=(130, 18, 18))
    circle(d, 64, 64, 38, fill=(205, 35, 30))
    circle(d, 56, 56, 14, fill=(240, 90, 80))
    circle(d, 64, 64, 10, fill=(200, 190, 60))  # pentagon nut, brass


def bollard(d):  # steel post, yellow reflective band
    circle(d, 64, 64, 60, fill=(50, 52, 56))
    circle(d, 64, 64, 54, fill=(240, 200, 30))
    circle(d, 64, 64, 40, fill=(140, 144, 150))
    circle(d, 54, 54, 16, fill=(200, 204, 210))


def newspaper_box(d):  # yellow box, window and coin unit on top, opening south
    box(d, (6, 6, 122, 106), 4, (225, 180, 40))
    r(d, (18, 18, 110, 56), 3, fill=(60, 80, 100))
    d.line([(28 * S, 48 * S), (48 * S, 24 * S)], fill=(170, 190, 210), width=2 * S)
    r(d, (78, 64, 104, 90), 3, fill=(70, 70, 74))  # coin unit
    r(d, (86, 70, 96, 74), 1, fill=(20, 20, 22))
    r(d, (18, 64, 68, 90), 2, fill=(240, 240, 235))  # the paper's name plate
    for y in (70, 78):
        r(d, (22, y, 62, y + 3), fill=(60, 60, 60))


def bus_shelter(d):  # roof: dark frame, smoked glass panels, a sign at one end
    r(d, (2, 2, 126, 54), 3, fill=(45, 50, 55))
    for x in range(8, 104, 24):
        r(d, (x, 8, x + 20, 48), 1, fill=(95, 125, 140, 230))
        d.line([((x + 4) * S, 44 * S), ((x + 14) * S, 12 * S)], fill=(160, 190, 205), width=S)
    r(d, (106, 8, 122, 48), 2, fill=(230, 230, 230))  # stop sign panel
    circle(d, 114, 28, 6, fill=(30, 110, 200))
    r(d, (2, 50, 126, 54), 1, fill=(30, 34, 38))  # gutter


def planter(d, rnd=False):  # concrete planter full of shrubs and a few flowers
    if rnd:
        circle(d, 64, 64, 62, fill=(120, 118, 112))
        circle(d, 64, 64, 54, fill=(85, 60, 40))
    else:
        r(d, (2, 2, 126, 126), 6, fill=(120, 118, 112))
        r(d, (12, 12, 116, 116), 3, fill=(85, 60, 40))
    for _ in range(12):
        a, k = rng.uniform(0, 2 * math.pi), rng.uniform(0, 34)
        x, y, s = 64 + math.cos(a) * k, 64 + math.sin(a) * k, rng.uniform(16, 24)
        circle(d, x, y, s, fill=(50, 110, 45))
        circle(d, x - s / 3, y - s / 3, s / 2, fill=(80, 150, 65))
    for _ in range(8):
        a, k = rng.uniform(0, 2 * math.pi), rng.uniform(0, 40)
        col = rng.choice([(230, 60, 80), (250, 210, 60), (240, 240, 240), (200, 120, 220)])
        circle(d, 64 + math.cos(a) * k, 64 + math.sin(a) * k, 4, fill=col)


obj("aircon_unit", aircon_unit)
obj("aircon_large", aircon_large, h=80)
obj("aircon_small", aircon_small, h=96)
obj("roof_vent", roof_vent)
obj("roof_fan", roof_fan)
obj("water_tank", water_tank)
obj("antenna", antenna)
obj("satellite_dish", satellite_dish)
obj("skylight", skylight, w=96)
obj("roof_hatch", roof_hatch)
obj("trash_can", trash_can)
obj("trash_can_full", trash_can_full)
obj("dumpster", dumpster, h=80)
obj("mailbox", mailbox, h=112)
obj("bench", bench, h=48)
obj("hydrant", hydrant)
obj("bollard", bollard)
obj("newspaper_box", newspaper_box, h=112)
obj("bus_shelter", bus_shelter, h=56)
obj("planter", planter)
obj("planter_round", lambda d: planter(d, True))

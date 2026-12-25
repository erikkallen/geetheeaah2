"""Texture group: New Yorkers (level 2). Run through ../gen_textures.py.

ny_person_1 to _10 (winter coats, punks, businesspeople, tracksuits, a gang in violet and yellow), ny_officer,
and the missions' ny_boss, ny_fixer, ny_dealer and ny_detective, in the poses of people.py and melee.py:
<name>_walk (128x32), _down, _beaten and _dead (48x48), and the idle <name>.png of the street's people.

Two things stick out of the flat sprite. src/shapes.rs gives everyone a mohawk and a briefcase in the
colour at MOHAWK and CASE of the walk sheet, which is see-through (so not there) for everyone else.
No random numbers of its own but the stars and drops of melee.py.
"""
import melee
from _base import *  # noqa: F401,F403
from people import WALK, dead, person_frame

MOHAWK, CASE = (0, 12), (28, 12)  # 4x4 px at the edges of the walk sheet's first frame

PALE, FAIR, OLIVE, BROWN, DARK = (245, 210, 180), (230, 190, 150), (200, 150, 110), (150, 100, 70), (110, 72, 56)

# name: (coat, hair, skin, details); see `standing` and `lying`
LOOKS = {
    "ny_person_1": (TAN, UMBER, FAIR, {"beanie": MAROON, "pompom": WHITE, "scarf": MAROON}),
    "ny_person_2": (NAVY, INK, DARK, {"beanie": CREAM, "pompom": RED, "puffer": BLUE}),
    "ny_person_3": (INK, INK, PALE, {"mohawk": NEON_PINK, "studs": SILVER}),
    "ny_person_4": (PALM, UMBER, FAIR, {"mohawk": LEAF, "studs": YELLOW}),
    "ny_person_5": (SLATE, STEEL, PALE, {"shirt": WHITE, "tie": MAROON, "case": BRICK}),
    "ny_person_6": (SHELL, MAROON, BROWN, {"shirt": INK, "case": INK, "bob": UMBER}),
    "ny_person_7": (BLUE, INK, BROWN, {"stripes": WHITE, "beanie": WHITE}),
    "ny_person_8": (RED, INK, DARK, {"stripes": WHITE, "bob": INK, "headband": WHITE}),
    "ny_person_9": (VIOLET, INK, OLIVE, {"back": YELLOW, "bandana": YELLOW}),
    "ny_person_10": (VIOLET, ORANGE, PALE, {"back": YELLOW, "headband": YELLOW}),
    "ny_officer": (NAVY, UMBER, FAIR, {"peaked": NIGHT, "badge": YELLOW}),
    "ny_boss": (BRICK, STEEL, FAIR, {"fur": SAND, "shirt": SAND, "glasses": INK}),
    "ny_fixer": (INK, UMBER, OLIVE, {"shirt": WHITE, "glasses": INK, "studs": STEEL}),
    "ny_dealer": (GREEN, INK, BROWN, {"fur": INK, "beanie": RED, "case": SILVER}),
    "ny_detective": (SAND, UMBER, PALE, {"shirt": WHITE, "tie": NAVY, "brim": TAN, "band": UMBER}),
}


def oval(d, cx, cy, rx, ry, fill, **kw):
    d.ellipse([(cx - rx) * S, (cy - ry) * S, (cx + rx) * S, (cy + ry) * S], fill=fill, **kw)


def hat(d, x, y, look, hair):
    """What is on a head at (x, y), its face up the image."""
    if c := look.get("bob"):  # big hair, round the back
        oval(d, x, y + 1.5, 6.5, 5.5, c)
        oval(d, x, y - 3, 3.5, 2, look["skin"])
    if c := look.get("headband"):
        r(d, (x - 5, y - 2, x + 5, y), fill=c)
    if c := look.get("bandana"):
        d.chord([(x - 5) * S, (y - 5) * S, (x + 5) * S, (y + 5) * S], -20, 200, fill=c)
        r(d, (x - 2, y + 4, x + 2, y + 7), fill=c)  # its knot
    if c := look.get("beanie"):
        oval(d, x, y + 0.8, 5.2, 4.6, c)
    if c := look.get("pompom"):
        oval(d, x, y + 1, 2, 2, c)
    if c := look.get("brim"):
        oval(d, x, y, 7, 7, c, outline=shade(c, 0.6), width=S)
        oval(d, x, y, 5, 5, look["band"])
        oval(d, x, y - 0.5, 4, 3.8, shade(c, 1.15))
    if c := look.get("peaked"):  # the police cap: a shiny peak, a badge
        oval(d, x, y - 5, 3.6, 3, INK)
        oval(d, x, y, 5.4, 5.2, c)
        r(d, (x - 1, y - 4, x + 1, y - 2), fill=look["badge"])
    if c := look.get("glasses"):
        r(d, (x - 4, y - 4, x + 4, y - 2), fill=c)
    if c := look.get("mohawk"):  # shaved at the sides
        r(d, (x - 1.5, y - 6, x + 1.5, y + 6), 1, fill=c)


def shade(c, f):
    return tuple(min(255, int(v * f)) for v in c)


def standing(sheet, i, step, look, coat, hair, skin):
    """Over frame `i` of the walk sheet, facing up."""
    img, d = canvas(32, 32)
    for x, sgn in ((8, 1), (24, -1)):  # sleeves
        y = sgn * step * 2
        if c := look.get("stripes"):
            r(d, (x - 1, 13 + y, x + 1, 21 + y), fill=c)
        if c := look.get("puffer"):
            for k in (14, 18):
                r(d, (x - 2, k + y, x + 2, k + 2 + y), fill=c)
        if c := look.get("studs"):
            r(d, (x + sgn * 2 - 1, 15, x + sgn * 2 + 1, 19), fill=c)
        if c := look.get("shirt"):
            r(d, (x + (0 if sgn > 0 else -3), 12, x + (3 if sgn > 0 else 0), 15), fill=c)
    if c := look.get("back"):
        d.chord([8 * S, 12 * S, 24 * S, 22 * S], 25, 155, fill=c)
    if c := look.get("fur") or look.get("scarf"):
        oval(d, 16, 15, 7, 6.6, c)
        oval(d, 16, 15, 5, 5, skin)
        d.chord([11 * S, 10 * S, 21 * S, 20 * S], 0, 180, fill=hair)
    hat(d, 16, 15, look, hair)
    if i == 0:
        for key, (x, y) in (("mohawk", MOHAWK), ("case", CASE)):
            if c := look.get(key):
                r(d, (x, y, x + 4, y + 4), fill=c)
    sheet.alpha_composite(img.resize((32, 32), Image.LANCZOS), (32 * i, 0))


def lying(name, pose, head, half, look):
    """Over a pose on the ground (48x48), on their back, the body's middle at (24, 24)."""
    f = OUT / f"{name}_{pose}.png"
    img, d = canvas(48, 48)
    if c := look.get("case"):
        r(d, (36, 30, 46, 38), 1, fill=c, outline=INK, width=S)
    if c := look.get("stripes"):
        for x in (24 - half + 2, 24 + half - 4):
            r(d, (x, 20, x + 2, 29), fill=c)
    if c := look.get("puffer"):
        for y in (20, 25):
            r(d, (24 - half + 2, y, 24 + half - 2, y + 2), fill=c)
    if c := look.get("studs"):
        for x in (24 - half + 2, 24 + half - 4):
            r(d, (x, 19, x + 2, 23), fill=c)
    if c := look.get("shirt"):
        poly = [(20, 17.5), (28, 17.5), (24, 27)]
        d.polygon([(x * S, y * S) for x, y in poly], fill=c)
    if c := look.get("tie"):
        r(d, (23, 18, 25, 26), fill=c)
    if c := look.get("back"):
        r(d, (24 - half + 2, 27, 24 + half - 2, 30), 1, fill=c)
    if c := look.get("fur") or look.get("scarf"):
        r(d, (18, 16, 30, 20), 2, fill=c)
    if c := look.get("badge"):
        r(d, (26, 20, 29, 23), 1, fill=c)
    # a hat drops off behind the head; the rest shows the face
    x, y = head
    if look.get("brim") or look.get("peaked"):
        hat(d, x + 9 if x < 30 else x - 13, y, look, None)
    elif c := look.get("beanie") or look.get("bandana") or look.get("bob"):
        d.chord([(x - 5) * S, (y - 5) * S, (x + 5) * S, (y + 5) * S], 180, 360, fill=c)
    if c := look.get("headband"):
        r(d, (x - 4, y - 2, x + 4, y), fill=c)
    if c := look.get("mohawk"):
        r(d, (x - 2, y - 8, x + 2, y - 1), 1, fill=c)
    base = Image.open(f).convert("RGBA")
    base.alpha_composite(img.resize((48, 48), Image.LANCZOS))
    base.save(f)


theirs, melee.rng = melee.rng, random.Random(1979)  # as guards.py: melee.py's own sequence stays as it is
for name, (coat, hair, skin, look) in LOOKS.items():
    look["skin"] = skin
    bald = skin if "mohawk" in look else hair
    sheet = Image.new("RGBA", (32 * len(WALK), 32), (0, 0, 0, 0))
    for i, step in enumerate(WALK):
        sheet.paste(person_frame(coat, bald, skin, None, step), (32 * i, 0))
        standing(sheet, i, step, look, coat, bald, skin)
    sheet.save(OUT / f"{name}_walk.png")
    if name.startswith("ny_person"):
        sheet.crop((4, 0, 28, 32)).transform((32, 32), Image.EXTENT, (-4, 0, 28, 32)).save(OUT / f"{name}.png")
    melee.down(name, coat, bald, skin)
    dead(name, coat, bald, skin, None)
    lying(name, "down", (24, 12.5), 8, look)
    lying(name, "dead", (32, 11.5), 11, look)
    lying(name, "shot", (22, 12.5), 8, look)
    if name != "ny_officer":  # like the first city's: shot, never beaten to death
        melee.beaten(name, coat, bald, skin)
        lying(name, "beaten", (25, 12.5), 8, look)
melee.rng = theirs

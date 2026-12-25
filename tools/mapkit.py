"""What the map scripts share (tools/gen_map.py: the city, tools/newyork.py: New York): packing an atlas,
the map being built (blocks, objects, cars, parking bays) with what puts things in it, writing and drawing it.
One map per run: the state below is the module's.

Format: see src/map.rs. Keys are (x, level, z); +x is east, +z is south, image top of a top face is north.
"""
import json
import math
import random
import re
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).parent.parent
TEX = ROOT / "assets/textures"
ATLAS_TILES, TILE = 16, 128  # must match map::ATLAS_TILES, map::ATLAS_TILE_PX

# Each tile sits in a SLOT with a GUTTER of copies of its own edge pixels around it: with MSAA the
# GPU samples a little outside a triangle at its edges, and must not pick up the next tile.
GUTTER = 2  # must match map::ATLAS_GUTTER
SLOT = TILE + 2 * GUTTER


def slot_of(i):
    return i % ATLAS_TILES * SLOT, i // ATLAS_TILES * SLOT


IDX = {}  # tile name -> index in the atlas
ROOFS = {}  # roof tile -> whether its rows run east-west (then it is only mirrored, never turned)
roof_tops = {}  # tile() of a roof -> its name


def make_atlas(names, file, roofs, roles=()):
    """Packs assets/textures/<name>.png, in this order (None: an empty slot), into assets/<file>. `roles`:
    more names for an index, where a texture is called something else than the city's."""
    global atlas
    IDX.update({n: i for i, n in enumerate(names) if n}, **dict(roles))
    ROOFS.update(roofs)
    roof_tops.update({tile(IDX[r]): r for r in ROOFS})
    atlas = Image.new("RGBA", (ATLAS_TILES * SLOT,) * 2, (255, 0, 255, 255))
    for i, n in enumerate(names):
        if not n:
            continue
        t = Image.open(TEX / f"{n}.png").convert("RGBA").resize((TILE, TILE))
        padded = Image.new("RGBA", (SLOT, SLOT))
        for gy in (0, 1, 2):  # 3x3: corners, edges and the tile itself
            for gx in (0, 1, 2):
                sx0, sx1 = ((0, 1), (0, TILE), (TILE - 1, TILE))[gx]
                sy0, sy1 = ((0, 1), (0, TILE), (TILE - 1, TILE))[gy]
                w, h = (GUTTER, TILE, GUTTER)[gx], (GUTTER, TILE, GUTTER)[gy]
                padded.paste(t.crop((sx0, sy0, sx1, sy1)).resize((w, h), Image.NEAREST), ((0, GUTTER, GUTTER + TILE)[gx], (0, GUTTER, GUTTER + TILE)[gy]))
        atlas.paste(padded, slot_of(i))
    atlas.save(ROOT / "assets" / file)


def rotated(conn, k):  # rotate a set of directions k quarter turns clockwise
    return {"nesw"["nesw".index(c) + k & 3] for c in conn}


def road_tile(conn):
    """(index, rot) for a road connecting `conn`, built from the canonical tiles by rotation."""
    for canon in ("ns", "ne", "nes", "nesw", "n"):
        for k in range(4):
            if rotated(canon, k) == set(conn):
                return IDX[f"road_{canon}"], k
    raise ValueError(conn)


blocks = {}  # (x, level, z) -> (faces[top,n,e,s,w], collides); corners left out = full box
corners = {}  # (x, level, z) -> top-corner heights (NW, NE, SE, SW) of the blocks that aren't full boxes
surfaces = {}  # (x, level, z) -> "Road" | "Crossing" | "Water" | "Garage"; everything else is plain ground


def tile(index, rot=0, flip=False):
    return f"Some((index: {index}, rot: {rot}, flip: {str(flip).lower()}))"


def ground(x, z, index, rot=0, surface=None):
    blocks[(x, 0, z)] = ([tile(index, rot)] + ["None"] * 4, "true")
    surfaces.pop((x, 0, z), None)
    if index == IDX["water"]:
        surface = "Water"  # you can go in, but you drown
    if surface:
        surfaces[(x, 0, z)] = surface


def lay_road(x, z, conn, crossing=False):
    """A paved road cell joining `conn`; a zebra crossing if asked and the road runs straight
    through. The crossing keeps the road's turn: crosswalk_ns is drawn north-south and turned a
    quarter for an east-west road (dropping that turn drew crossings across east-west roads the
    wrong way round, their curbs cutting the road)."""
    idx, rot = road_tile(conn)
    surface = "Road"
    if crossing and idx == IDX["road_ns"]:
        idx, surface = IDX["crosswalk_ns"], "Crossing"  # pedestrians may cross here
    ground(x, z, idx, rot, surface)


def is_crossing(x, z):
    return surfaces.get((x, 0, z)) == "Crossing"


# objects: free-placed sprites (assets/textures/<sprite>.png), several may share a cell.
objects = []
taken = []  # (x, y, z, footprint radius) of every object, so decorations keep clear of them


def obj(x, z, sprite, w, l=None, angle=None, lift=0.0, radius=0.0, trunk=0.0, y=1.0):
    angle = random.uniform(0, 6.283) if angle is None else angle
    objects.append(f'        (pos: ({x:.3f}, {y:.1f}, {z:.3f}), angle: {angle:.3f}, sprite: "{sprite}", '
                   f'size: ({w:.3f}, {l or w:.3f}), lift: {lift:.2f}, radius: {radius:.2f}, trunk: {trunk:.3f}),')
    taken.append((x, y, z, radius or max(w, l or w) / 2))


top = lambda x, z: blocks.get((x, 0, z), ([None],))[0][0]
POST, PI = 0.06, math.pi
cars = []

BAY = (0.34, 0.8)  # width, length; must match parking::BAY_SIZE
CURB = 0.3  # bay centre this far from the cell centre towards the road
bays = []
bay_spots = []  # (x, z, angle) of each bay, so decorations stay off them

DECOR = json.loads((ROOT / "assets/defs/decorations.json").read_text())["objects"]
SIDES = {"n": (0, -1), "e": (1, 0), "s": (0, 1), "w": (-1, 0)}
FACE = {"n": PI, "e": -PI / 2, "s": 0.0, "w": PI / 2}  # angle that turns a sprite's front (image bottom) that way
door_front = set()  # sidewalk cells in front of a doorway
WALKABLE = set()  # ground tiles that decorations may stand on


def decor_size(name):
    d = DECOR[name]
    im = Image.open(TEX / f"{d['sprite']}.png")
    return d["size"], d["size"] * im.height / im.width  # stretched to the image like the editor does


def footprint(x, z, name, angle):  # corners of the sprite on the ground
    w, l = decor_size(name)
    c, s_ = math.cos(angle), math.sin(angle)
    return [(x + u * c - v * s_, z + u * s_ + v * c) for u in (-w / 2, w / 2) for v in (-l / 2, l / 2)]


def in_bay(px, pz, margin=0.03):
    for bx_, bz_, a in bay_spots:
        hx, hz = (BAY[1] / 2, BAY[0] / 2) if a else (BAY[0] / 2, BAY[1] / 2)
        if abs(px - bx_) <= hx + margin and abs(pz - bz_) <= hz + margin:
            return True
    return False


def ground_ok(px, pz):
    cx, cz = math.floor(px), math.floor(pz)
    return (top(cx, cz) in WALKABLE and (cx, 0, cz) not in surfaces and (cx, 1, cz) not in blocks
            and (cx, cz) not in door_front and not in_bay(px, pz))


def roof_ok(px, pz, lvl, edge=0.3):  # on the roof and `edge` away from its edges (and from the room's hole)
    return all((math.floor(px + a), lvl, math.floor(pz + b)) in blocks and (math.floor(px + a), lvl + 1, math.floor(pz + b)) not in blocks
               for a in (-edge, 0, edge) for b in (-edge, 0, edge))


decor_count = {}


def decorate(x, z, name, angle, y=1.0, gap=0.04):
    """Place preset `name` if its footprint is on free ground (or roof) and clear of other objects."""
    w, l = decor_size(name)
    d = DECOR[name]
    fp = d.get("radius") or max(w, l) / 2
    corners = footprint(x, z, name, angle) + [(x, z)]
    if y == 1.0 and not all(ground_ok(px, pz) for px, pz in corners):
        return False
    if y > 1.0 and not all(roof_ok(px, pz, round(y) - 1) for px, pz in corners):
        return False
    if any(abs(ty - y) < 0.5 and math.hypot(tx - x, tz - z) < fp + tf + gap for tx, ty, tz, tf in taken):
        return False
    obj(x, z, d["sprite"], w, l, angle=angle, lift=d.get("lift", 0.0), radius=d.get("radius", 0.0), trunk=d.get("trunk", 0.0), y=y)
    decor_count[name] = decor_count.get(name, 0) + 1
    return True


def box(x, z, levels, top, wall, lvl0=1, faces=None):
    """A solid stack of blocks from level lvl0 up; `faces` overrides walls: {(level, side): name}."""
    for lvl in range(lvl0, lvl0 + levels):
        f = [tile(IDX[top])] + [tile(IDX[wall])] * 4
        for side in "nesw":
            if faces and (lvl, side) in faces:
                f["nesw".index(side) + 1] = tile(IDX[faces[(lvl, side)]])
        blocks[(x, lvl, z)] = (f, "true")


def ramp(x, z, lvl, rising):  # one level up over one cell, towards `rising`
    box(x, z, 1, "metal_plate", "concrete", lvl)
    corners[(x, lvl, z)] = {"n": (8, 8, 0, 0), "e": (0, 8, 8, 0), "s": (0, 0, 8, 8), "w": (8, 0, 0, 8)}[rising]


def stunt_ramps(level):
    """The stunt jumps of assets/defs/jumps.json (src/jumps.rs): two cells long, one high. What stood on them
    and in their lane, five cells before and eight after, goes, but not the street lights in the run-up (cars pass those)."""
    for x, z, rising in json.loads((ROOT / "assets/defs/jumps.json").read_text())["jumps"]["ramps"][level]:
        dx, dz = SIDES[rising]
        on = [(x + dx * k, z + dz * k) for k in range(-5, 10)]
        gone = [i for i, (tx, ty, tz, _) in enumerate(taken) if ty < 1.5 and (math.floor(tx), math.floor(tz)) in on
                and ("street_light" not in objects[i] or (math.floor(tx), math.floor(tz)) in on[4:7])]
        for i in reversed(gone):
            del objects[i], taken[i]
        for k, (low, high) in enumerate(((0, 4), (4, 8))):
            cx, cz = on[5 + k]
            assert (cx, 1, cz) not in blocks and (cx, 0, cz) in blocks and (cx, 0, cz) not in surfaces, f"no room for a ramp at {(cx, cz)}"
            box(cx, cz, 1, "metal_plate", "concrete")
            corners[(cx, 1, cz)] = {"n": (high, high, low, low), "e": (low, high, high, low), "s": (low, low, high, high), "w": (high, low, low, high)}[rising]


def edge_obj(x, z, side, sprite, w, l, y=1.0, lift=0.0, out=None):
    """A strip one cell long (fence, railing) along side `side` of cell (x, z), just inside it, that blocks
    cars and people (map.rs `Object::ends`); with `out`, posts that far past the cell's edge do instead.
    Without it the posts are here too, for what is placed later to keep clear of; `write_map` drops them."""
    dx, dz = SIDES[side]
    inset = 0.5 - l / 2
    obj(x + 0.5 + dx * inset, z + 0.5 + dz * inset, sprite, w, l, angle=0.0 if dz else PI / 2, lift=lift, y=y)
    n = len(objects)
    barrier(x, z, side, sprite, y, -l / 2 if out is None else out)
    if out is None:
        objects[n - 1] += f"#strip {l / 2:.4f}"
        objects[n:] = [o + "#post" for o in objects[n:]]


def church(x0, z0, side):
    """3 cells wide and 4 deep from (x0, z0), its door on `side` ("n" or "s"): a gable roof, a tower with a
    cross over the door, and behind that a room with the mat for saving (assets/defs/churches.json)."""
    rows = range(z0, z0 + 4) if side == "n" else range(z0 + 3, z0 - 1, -1)  # from the door to the back
    mid, door, room, front = x0 + 1, rows[0], rows[1], rows[0] + SIDES[side][1]
    site = {(x, z) for x in range(x0, x0 + 3) for z in rows}
    ground(mid, front, IDX["sidewalk"])
    ground(mid, door, IDX["planks"])
    ground(mid, room, IDX["planks"])
    for x, z in sorted(site):
        if (x, z) not in ((mid, door), (mid, room)):
            box(x, z, 1, "wall_church_plain", "wall_church")
        if x == mid:
            box(x, z, 1, "roof_church_ridge", "wall_church_plain", 2)
        else:  # the roof slopes up to the middle, a gable at either end
            slope = [tile(IDX["roof_church"], flip=x > mid)] + ["None"] * 4
            for z_, face in ((z0, "n"), (z0 + 3, "s")):
                if z == z_:
                    slope["nesw".index(face) + 1] = tile(IDX["wall_church_plain"])
            blocks[(x, 2, z)] = (slope, "true")
            corners[(x, 2, z)] = (0, 8, 8, 0) if x < mid else (8, 0, 0, 8)
    box(mid, door, 2, "roof_church_cross", "wall_church_tower", 2, faces={(2, s): "wall_church" for s in "nesw"})
    obj(mid + 0.5, room + 0.5, "church", 0.4, angle=0.0, lift=0.02)


POST_R = 0.2  # radius of a barrier post: posts a third of a cell apart leave no gap a car or a person gets through


def barrier(x, z, side, sprite, y, out):
    """Invisible posts (size 0: nothing drawn; an object's circle is all that collides, see
    map.rs) along side `side` of cell (x, z), `out` cells past its edge."""
    dx, dz = SIDES[side]
    for u in (-1 / 3, 0.0, 1 / 3):
        px, pz = x + 0.5 + dx * (0.5 + out) + abs(dz) * u, z + 0.5 + dz * (0.5 + out) + abs(dx) * u
        obj(px, pz, sprite, 0.0, angle=0.0, radius=POST_R, y=y)


MID = {"n": (0.5, 0), "e": (1, 0.5), "s": (0.5, 1), "w": (0, 0.5)}


def shown(sides, rot, flip):
    """The sides of a face that show the texture's `sides`, under map::tile_uv's flip and rotation."""
    def tex_side(face_side):
        u, v = MID[face_side]
        u = 1 - u if flip else u
        for _ in range(rot):
            u, v = v, 1 - u
        return next(k for k, m in MID.items() if m == (u, v))
    return {s for s in "nesw" if tex_side(s) in sides}


def border_tile(roof, open_sides):
    variants = [("edge", "n"), ("corner", "ne")] + [("edge_e", "e")] * ROOFS[roof]
    for suffix, sides in variants:
        for rot in (0, 2) if ROOFS[roof] else range(4):
            for flip in (False, True):
                if shown(set(sides), rot, flip) == open_sides:
                    return tile(IDX[f"{roof}_{suffix}"], rot, flip)
    raise AssertionError(f"no {roof} border for open sides {sorted(open_sides)}")


assert shown({"n"}, 1, False) == {"e"} and shown({"e"}, 0, True) == {"w"} and shown({"n", "e"}, 2, True) == {"s", "e"}


def border_roofs():
    n = 0
    for (x, lvl, z), (faces, collides) in list(blocks.items()):
        if lvl == 0 or faces[0] not in roof_tops or (x, lvl + 1, z) in blocks:
            continue
        open_sides = {d for d, (dx, dz) in SIDES.items() if (x + dx, lvl, z + dz) not in blocks}
        if open_sides:
            assert len(open_sides) < 3 and open_sides not in ({"n", "s"}, {"e", "w"}), f"the roof at {(x, lvl, z)} is one cell wide"
            blocks[(x, lvl, z)] = ([border_tile(roof_tops[faces[0]], open_sides)] + list(faces[1:]), collides)
            n += 1
    print(f"{n} roof cells with a border")


def write_map(name, compact=False):
    """`compact`: leaves out what map.rs fills in by itself (no turn, no mirroring, solid, the last faces not
    drawn): loading takes as long as the file is big. The city's file says it all."""
    lines = ["(", "    blocks: {"]
    for (x, y, z), (faces, collides) in sorted(blocks.items()):
        walk = f", surface: {surfaces[(x, y, z)]}" if (x, y, z) in surfaces else ""
        shape = f"corners: {corners[(x, y, z)]}, " if (x, y, z) in corners else ""
        lines.append(f"        ({x}, {y}, {z}): ({shape}faces: ({', '.join(faces)}), collides: {collides}{walk}),")
    solid = [re.sub(r"radius: [\d.]+(.*)#strip ([\d.]+)$", r"radius: \2\1", o) for o in objects if not o.endswith("#post")]
    lines += ["    },", "    cars: ["] + cars + ["    ],", "    objects: ["] + solid + ["    ],", "    parking: ["] + bays + ["    ],", ")", ""]
    # most of a map test is reading this file: leave out spaces and the objects' zeros (map.rs's defaults)
    text = "\n".join(re.sub(r", (lift|radius|trunk|angle): 0\.0+(?=[,)])", "", l) if "lift: " in l else l for l in lines)
    text = re.sub(r"(?m)^ +", "", text).replace(", ", ",").replace(": ", ":")
    if compact:
        text = text.replace(",rot:0", "").replace(",flip:false", "").replace(",collides:true", "")
        text = "#![enable(implicit_some)]\n" + re.sub(r"Some\((\([^()]*\))\)", r"\1", re.sub(r"(,None)+\)", ")", text))
    (ROOT / "assets" / name).write_text(text)


def preview(file, x0, z0, w, h):  # top-down (ground, roofs, objects, cars), 16 px per cell
    cell = 16
    p = Image.new("RGBA", (w * cell, h * cell), (20, 170, 184, 255))  # the open sea, like the game's clear colour
    tops = {}
    for (x, y, z), (faces, _) in blocks.items():
        if faces[0] != "None" and y >= tops.get((x, z), (-1,))[0]:
            tops[(x, z)] = (y, faces[0])
    for (x, z), (y, face) in tops.items():
        idx, rot = (int(v.split(":")[1]) for v in face[7:-2].split(",")[:2])
        sx, sy = slot_of(idx)
        im = atlas.crop((sx + GUTTER, sy + GUTTER, sx + GUTTER + TILE, sy + GUTTER + TILE))
        im = im.rotate(-90 * rot).resize((cell, cell))
        if "flip: true" in face:
            im = im.transpose(Image.FLIP_LEFT_RIGHT)
        if y:  # lighten roofs a bit by height so buildings read in the preview
            im = Image.blend(im, Image.new("RGBA", im.size, (255, 255, 255, 255)), 0.06 * y)
        p.paste(im, ((x - x0) * cell, (z - z0) * cell))
    for line in objects + cars:
        x, z = (float(v) for v in re.search(r"pos: \(([-\d.]+), [-\d.]+, ([-\d.]+)\)", line).groups())
        angle = float(re.search(r"angle: ([-\d.]+)", line).group(1))
        name = re.search(r'sprite: "(\w+)"', line).group(1)
        if "size: (0.000, 0.000)" in line:
            continue  # a barrier post: nothing to draw
        im = Image.open(TEX / f"{name}.png")
        if m := re.search(r"size: \(([\d.]+), ([\d.]+)\)", line):
            sw, sl = float(m.group(1)), float(m.group(2))
        else:  # cars: 128 sprite px per cell
            sw, sl = im.width / 128, im.height / 128
        im = im.resize((max(1, round(sw * cell)), max(1, round(sl * cell)))).rotate(-math.degrees(angle), expand=True)
        p.alpha_composite(im, (round((x - x0) * cell - im.width / 2), round((z - z0) * cell - im.height / 2)))
    p.save(file)

"""Make the 8-bit look: a pixelated copy of every texture and of the tile atlas.

    python3 tools/pixelate.py          (or: python3 tools/gen_textures.py --8bit)
    python3 tools/pixelate.py pill     (only these new textures, with the set's own palette)

assets/textures/*.png -> assets/textures_8bit/*.png, assets/tiles.png -> assets/tiles_8bit.png.
Each image is averaged down in BLOCK x BLOCK pixel blocks, mapped to one fixed 32-colour
palette (picked from all textures) with light ordered (Bayer) dithering on the map tiles, alpha cut to on/off, and scaled back up
nearest-neighbour: same size as the original, so the game swaps them in place (src/graphics.rs)
and the atlas keeps its slot layout and gutters (tools/gen_map.py, map::tile_uv).

--new: only the textures and atlas slots that have no 8-bit version yet, in the colours the
existing 8-bit set already uses, so every existing 8-bit image stays exactly as it is.
"""
import sys
from pathlib import Path
import numpy as np
from PIL import Image

ROOT = Path(__file__).parent.parent
SRC, DST = ROOT / "assets/textures", ROOT / "assets/textures_8bit"
ATLAS_TILES, TILE, GUTTER = 16, 128, 2  # as in tools/gen_map.py
SLOT = TILE + 2 * GUTTER

# block size in source pixels: 4 for everything in the world (tiles and sprites share 128 px per
# cell, so one 8-bit pixel is the same size everywhere); HUD icons 2, to stay readable
BLOCK, ICON_BLOCK = 4, 2
LINE = 36  # how far (luminance, 0..255) a pixel must stand out of its block to keep its colour
DITHER = 10  # ordered dithering strength, in 0..255 colour steps; only on the map tiles
COLOURS, SURFACE_COLOURS = 32, 8
NEW = "--new" in sys.argv
MAGENTA = (255, 0, 255)


def kmeans(px, n):
    """n colours for the pixels px: median cut, then refined with a few rounds of k-means."""
    q = Image.fromarray(px.reshape(1, -1, 3).astype(np.uint8), "RGB").quantize(n, method=Image.Quantize.MEDIANCUT)
    pal = np.array(q.getpalette()[: 3 * n], float).reshape(-1, 3)
    for _ in range(15):
        near = ((px[:, None, :] - pal) ** 2).sum(-1).argmin(-1)
        for k in range(n):
            if (near == k).any():
                pal[k] = px[near == k].mean(0)
    return pal.round()


def game_palette():
    """COLOURS colours from all the textures, fixed for the whole set: SURFACE_COLOURS for the
    big surfaces (road, pavement, grass, water: by area, from the tile atlas), the rest with each
    colour in use counting once however much area it covers, so the bright reds and whites of
    small things get colours too."""
    samples = []
    for f in sorted(SRC.glob("*.png")):
        a = np.asarray(Image.open(f).convert("RGBA")).reshape(-1, 4)
        samples.append(a[a[:, 3] >= 128, :3])
    unique = np.unique(np.concatenate(samples) // 8 * 8 + 4, axis=0).astype(float)
    tiles = np.asarray(Image.open(ROOT / "assets/tiles.png").convert("RGB"))[::2, ::2].reshape(-1, 3)
    tiles = tiles[~(tiles == (255, 0, 255)).all(-1)].astype(float)
    return np.concatenate([kmeans(tiles, SURFACE_COLOURS), kmeans(unique, COLOURS - SURFACE_COLOURS)])


def used_palette():
    """The colours the existing 8-bit textures and atlas are drawn in (for --new)."""
    images = [Image.open(f) for f in sorted(DST.glob("*.png"))] + [Image.open(ROOT / "assets/tiles_8bit.png")]
    px = np.concatenate([np.asarray(im.convert("RGBA")).reshape(-1, 4) for im in images])
    px = px[px[:, 3] == 255, :3]
    return np.unique(px[~(px == MAGENTA).all(-1)], axis=0).astype(float)


PALETTE = used_palette() if NEW else game_palette()
BAYER = np.array([[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]) / 16 - 0.5


def pixelate(img, block, dither=0):
    a = np.asarray(img.convert("RGBA"), float)
    h, w = a.shape[0] // block, a.shape[1] // block
    b = a[: h * block, : w * block].reshape(h, block, w, block, 4)
    alpha = b[..., 3:].mean((1, 3))
    # colour averaged over the visible pixels only, so edges don't go dark
    weight = b[..., 3:] + 1e-6
    rgb = (b[..., :3] * weight).sum((1, 3)) / weight.sum((1, 3))
    # thin lines (outlines, plank and mortar joints, lane marks) would average away: a block
    # crossed by one (at least `block` visible pixels far off its average, on the same side)
    # takes the line's colour instead
    flat = b.transpose(0, 2, 1, 3, 4).reshape(h, w, -1, 4)
    dev = (flat[..., :3] - rgb[:, :, None]) @ np.array([0.3, 0.6, 0.1])
    dev = np.where(flat[..., 3] >= 128, dev, 0)
    dark, light = dev < -LINE, dev > LINE
    nd, nl = dark.sum(-1), light.sum(-1)
    # the line is the thinner side, if both are there: a light dash on dark road, a dark joint
    # between light planks; a tie goes to the side further off
    use_light = (nl >= block) & ((nd < block) | (nl < nd) | ((nl == nd) & (dev.max(-1) > -dev.min(-1))))
    side = np.where(use_light[..., None], light, dark)
    line = side.sum(-1) >= block
    line_rgb = (flat[..., :3] * side[..., None]).sum(2) / np.maximum(side.sum(-1), 1)[..., None]
    rgb = np.where(line[..., None], line_rgb, rgb)
    rgb += dither * np.tile(BAYER, (h // 4 + 1, w // 4 + 1))[:h, :w, None]
    nearest = ((rgb[:, :, None, :] - PALETTE) ** 2).sum(-1).argmin(-1)
    out = np.concatenate([PALETTE[nearest], np.where(alpha >= 128, 255, 0)], -1).astype(np.uint8)
    small = Image.fromarray(out, "RGBA")
    return small.resize((w * block, h * block), Image.NEAREST)


def atlas():
    src = np.asarray(Image.open(ROOT / "assets/tiles.png").convert("RGBA")).copy()
    old = np.asarray(Image.open(ROOT / "assets/tiles_8bit.png").convert("RGBA")) if NEW else None
    for i in range(ATLAS_TILES * ATLAS_TILES):
        x, y = i % ATLAS_TILES * SLOT, i // ATLAS_TILES * SLOT
        tile = src[y + GUTTER : y + GUTTER + TILE, x + GUTTER : x + GUTTER + TILE]
        if (tile[..., :3] == MAGENTA).all():  # empty slot
            continue
        if NEW and not (old[y + GUTTER : y + GUTTER + TILE, x + GUTTER : x + GUTTER + TILE, :3] == MAGENTA).all():
            src[y : y + SLOT, x : x + SLOT] = old[y : y + SLOT, x : x + SLOT]  # keeps its 8-bit version
            continue
        px = np.asarray(pixelate(Image.fromarray(tile), BLOCK, DITHER))
        # gutters: copies of the tile's own edge pixels, as gen_map.py makes them
        src[y : y + SLOT, x : x + SLOT] = np.pad(px, ((GUTTER, GUTTER), (GUTTER, GUTTER), (0, 0)), mode="edge")
    Image.fromarray(src, "RGBA").save(ROOT / "assets/tiles_8bit.png")


def main():
    DST.mkdir(exist_ok=True)
    for f in sorted(SRC.glob("*.png")):
        if NEW and (DST / f.name).exists():
            continue
        img = Image.open(f)
        pixelate(img, ICON_BLOCK if f.name.startswith("icon_") else BLOCK).save(DST / f.name)
    atlas()


def selfcheck():
    img = Image.new("RGBA", (8, 8), (0, 0, 0, 0))
    img.paste((250, 250, 250, 255), (0, 0, 4, 8))
    px = np.asarray(pixelate(img, 4))
    assert px.shape == (8, 8, 4)
    assert (px[:, :4, 3] == 255).all() and (px[:, 4:, 3] == 0).all()
    assert {tuple(c) for c in px[:, :4, :3].reshape(-1, 3)} <= {tuple(c) for c in PALETTE.astype(np.uint8)}


def existing_palette():
    """The colours the 8-bit set already uses. A new texture pixelated with these fits the set
    without changing any other file (game_palette() would shift with every new texture)."""
    cols = set()
    for f in DST.glob("*.png"):
        a = np.asarray(Image.open(f).convert("RGBA")).reshape(-1, 4)
        cols |= {tuple(int(v) for v in c) for c in a[a[:, 3] > 0, :3]}
    return np.array(sorted(cols), float)


def only(names):
    global PALETTE
    PALETTE = existing_palette()
    for name in names:
        f = SRC / f"{name}.png"
        pixelate(Image.open(f), ICON_BLOCK if f.name.startswith("icon_") else BLOCK).save(DST / f.name)


if __name__ == "__main__" and len(sys.argv) > 1 and not NEW:
    only(sys.argv[1:])
elif __name__ == "__main__":
    selfcheck()
    main()
    print(f"8-bit textures in {DST.relative_to(ROOT)}, atlas assets/tiles_8bit.png", file=sys.stderr)

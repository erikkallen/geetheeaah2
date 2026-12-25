"""Texture group: moving water. Run through ../gen_textures.py.

waves.png and waves_harbour.png (New York's, oily): 4 x 4 looping frames, each 256x256 = 2 x 2
cells, seamless. waves_foam.png, waves_harbour_foam.png: 16 frames of 128x32 below each other, the
land along the top edge. src/water.rs plays them. Everything goes round a whole number of times
per loop, so the last frame runs into the first. In blocks of 4 px.
"""
from _base import *  # noqa: F401,F403

FRAMES, SIZE, B = 16, 256, 4  # B: a block
ROUND = 2 * np.pi


def mix(a, b, k):
    return tuple(int(x + (y - x) * k) for x, y in zip(a, b))


def swell(rng):  # long low waves: (cells of the frame across, down), where they start, how strong
    ways = [(1, 2), (2, 1), (3, -1), (-1, 3), (2, 3), (4, -2), (-3, 2)]
    parts = [(kx, ky, rng.uniform(0, ROUND), 1.6 / (abs(kx) + abs(ky))) for kx, ky in ways]
    y, x = np.mgrid[0:SIZE // B, 0:SIZE // B] * B / SIZE * ROUND
    return lambda t: sum(a * np.sin(kx * x + ky * y + at - ROUND * t) for kx, ky, at, a in parts)


def waves(name, base, low, high, glints, count, seed):
    rng = random.Random(seed)
    height = swell(rng)
    dashes = [(rng.randrange(SIZE // B), rng.randrange(SIZE // B), rng.random(), rng.choice((3, 4, 5)), glints[i % len(glints)]) for i in range(count)]
    sheet = np.zeros((SIZE * 4, SIZE * 4, 3), np.uint8)
    for f in range(FRAMES):
        h = height(f / FRAMES)
        img = np.zeros(h.shape + (3,), np.uint8)
        img[:] = base
        img[h > 0.75] = high
        img[h < -0.75] = low
        for x, y, start, long, colour in dashes:  # a glint grows, drifts along and is gone for a while
            life = (f / FRAMES + start) % 1 / 0.7
            if life < 1:
                n = round(long * np.sin(np.pi * life) ** 0.5)
                at = x + round(life * 4) - n // 2
                img[y, [(at + i) % len(img) for i in range(n)]] = colour
        big = img.repeat(B, 0).repeat(B, 1)
        r, c = divmod(f, 4)
        sheet[r * SIZE : (r + 1) * SIZE, c * SIZE : (c + 1) * SIZE] = big
    Image.fromarray(sheet, "RGB").save(OUT / f"{name}.png")


def foam(name, light, dim, reach, seed):
    """Lapping at the shore: comes in and draws back, its edge uneven; seamless along the shore."""
    rng = random.Random(seed)
    x = np.arange(T // B) * B / T * ROUND
    ways = [(k, rng.uniform(0, ROUND), rng.uniform(0.5, 1)) for k in (1, 2, 3, 5)]
    sheet = np.zeros((FRAMES * 32, T, 4), np.uint8)
    for f in range(FRAMES):
        t = ROUND * f / FRAMES
        edge = sum(a * np.sin(k * x + at + (t if k % 2 else -t)) for k, at, a in ways) / 2.5
        out = reach * (0.62 + 0.22 * np.sin(t) + 0.3 * edge)  # blocks from the shore
        img = np.zeros((8, T // B, 4), np.uint8)
        for col, o in enumerate(out):
            o = int(round(np.clip(o, 0, 7)))
            img[:max(o - 2, 0), col] = dim + (255,) if (col + f // 4) % 5 else (0, 0, 0, 0)
            img[max(o - 1, 0) : o + 1, col] = light + (255,)
        sheet[f * 32 : (f + 1) * 32] = img.repeat(B, 0).repeat(B, 1)
    Image.fromarray(sheet, "RGBA").save(OUT / f"{name}.png")


waves("waves", TURQUOISE, mix(TURQUOISE, TEAL, 0.3), mix(TURQUOISE, (60, 204, 212), 0.45), (AQUA, (60, 204, 212), (60, 204, 212)), 60, 1)
foam("waves_foam", WHITE, AQUA, 5, 2)
waves("waves_harbour", ASPHALT, mix(ASPHALT, NIGHT, 0.22), mix(ASPHALT, SLATE, 0.14), (SLATE, SLATE, STEEL), 44, 3)
foam("waves_harbour_foam", STEEL, SLATE, 3, 4)

"""Texture group: flames. Run through ../gen_textures.py.

fire.png: FRAMES looping frames of 64x64 side by side, licking up the screen: hard-edged tongues,
one inside the other from red to pale yellow, and sparks flying off. src/damage.rs plays it. No
randomness: every wobble is a whole number of rounds per loop, so the last frame runs into the first.
"""
from _base import *  # noqa: F401,F403

FRAMES, SIZE = 8, 64
ROUND = 2 * np.pi
# tongues: middle (x), half width, height, sway, rounds per loop, where in the round it starts
TONGUES = [(32, 15, 47, 4, 1, 0.0), (20, 10, 33, 3, 1, 0.38), (44, 10, 36, 3, 1, 0.7), (12, 7, 19, 2, 2, 0.2), (52, 7, 20, 2, 2, 0.55)]
# colour, how much of the full flame it fills, how far its foot is up from the flame's
LAYERS = [(MAROON, 1.0, 0), (RED, 0.9, 1), (ORANGE, 0.74, 2), (YELLOW, 0.52, 4), (LEMON, 0.3, 6)]
FOOT = 56  # the row the flame stands on
# sparks: x, rounds up per loop, where in the round it starts
SPARKS = [(24, 0.1), (41, 0.45), (33, 0.8)]


def frame(t):  # t: 0..1 round the loop
    img = np.zeros((SIZE, SIZE, 4), np.uint8)
    y, x = np.mgrid[0:SIZE, 0:SIZE] + 0.5
    for colour, share, up in LAYERS:
        inside = np.zeros((SIZE, SIZE), bool)
        for mid, half, high, sway, rounds, start in TONGUES:
            a = ROUND * (rounds * t + start)
            foot = FOOT - up - ((mid - 32) / 20) ** 2 * 6  # a round foot
            h = high * share * (1 + 0.2 * np.sin(a))
            w = half * share ** 0.7
            v = ((foot - y) / h).clip(-1, 1)  # 0 at the foot, 1 at the tip
            bend = sway * v.clip(0) * np.sin(ROUND * (rounds * t + start) - v * 3.5)
            edge = np.where(v > 0, w * (1 - v) ** 0.8 * (1 + 0.55 * v), w * np.sqrt((1 - ((y - foot) / 6).clip(0, 1) ** 2)))
            inside |= (np.abs(x - 32 - (mid - 32) * share ** 0.6 - bend) < edge) & (y > foot - h) & (y < foot + 6 * share)
        img[inside] = colour + (255,)
    for sx, start in SPARKS:
        rise = (t + start) % 1
        cx, cy, half = sx + 5 * np.sin(ROUND * (rise + start)), 26 - 24 * rise, 2 if rise < 0.6 else 1
        img[(np.abs(x - cx) < half) & (np.abs(y - cy) < half)] = (ORANGE if rise < 0.6 else RED) + (255,)
    return img


Image.fromarray(np.concatenate([frame(i / FRAMES) for i in range(FRAMES)], axis=1), "RGBA").save(OUT / "fire.png")

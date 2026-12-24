"""Texture group: weather. Run through ../gen_textures.py (groups run in a fixed order).

snow.png: the snow lying on the ground (src/weather.rs), 4 x 4 cells of it, seamless; thin in
places, so what is under it shows.
"""
from _base import *  # noqa: F401,F403

SIZE, CELLS = 512, 4


def waves(gen, step):
    """Smooth seamless noise, 0..1: random values every `step` pixels, blended."""
    k = SIZE // step
    grid = gen.random((k, k))
    at = np.arange(SIZE) / step
    i, f = at.astype(int), at % 1
    f = f * f * (3 - 2 * f)
    rows = grid[i % k] * (1 - f)[:, None] + grid[(i + 1) % k] * f[:, None]
    return rows[:, i % k] * (1 - f) + rows[:, (i + 1) % k] * f


def snow():
    gen = np.random.default_rng(1983)  # own sequence: never touches the shared one
    deep = 0.5 * waves(gen, 64) + 0.3 * waves(gen, 32) + 0.2 * waves(gen, 8)
    alpha = ((deep - 0.30) / 0.16).clip(0, 1)
    shade = ((0.6 * waves(gen, 32) + 0.4 * waves(gen, 8) - 0.28) / 0.12).clip(0, 1)[..., None]  # dips, in shadow
    colour = np.array(WHITE) * shade + np.array(SILVER) * (1 - shade)
    Image.fromarray(np.concatenate([colour, alpha[..., None] * 255], -1).round().astype(np.uint8), "RGBA").save(OUT / "snow.png")


snow()

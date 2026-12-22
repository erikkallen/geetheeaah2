"""The game's colours: 80s Miami. One palette for both looks.

Draw new textures with these names. grade() (run over every texture by ../gen_textures.py) pulls
whatever else a group draws towards them, and the 8-bit set (../pixelate.py) uses exactly these.
"""
import numpy as np

INK, NIGHT, ASPHALT, SLATE = (26, 20, 40), (46, 40, 64), (68, 64, 86), (98, 94, 116)
STEEL, SILVER, PAVING, JOINT = (138, 136, 154), (184, 182, 194), (206, 188, 188), (180, 160, 168)
SHELL, CREAM, WHITE = (226, 208, 192), (250, 236, 212), (255, 252, 246)
PLUM, HOT_PINK, NEON_PINK, PINK, BLUSH = (112, 28, 84), (212, 36, 120), (255, 88, 168), (248, 156, 178), (255, 206, 204)
MAROON, RED, ROSE, CORAL = (132, 22, 40), (222, 36, 44), (206, 82, 80), (246, 118, 96)
ORANGE, YELLOW, LEMON = (240, 148, 56), (255, 206, 64), (255, 234, 152)
PALM, GREEN, GRASS, LEAF, MINT = (22, 82, 76), (34, 128, 88), (62, 160, 100), (84, 184, 108), (166, 228, 196)
TEAL, TURQUOISE, CYAN, AQUA = (0, 108, 138), (20, 170, 184), (72, 232, 232), (172, 226, 232)
NAVY, BLUE, SKY = (30, 38, 104), (44, 88, 214), (108, 164, 238)
VIOLET, PURPLE, LILAC = (88, 48, 144), (160, 106, 210), (206, 182, 232)
UMBER, BRICK, TAN, SKIN, SAND = (76, 44, 50), (136, 82, 68), (186, 128, 92), (232, 184, 150), (244, 216, 168)

# colours with a meaning in the game. PANE and PANE_LOW: window glass, TUBE_*: neon tubes; walls glow
# where they have them at night (src/daynight.rs), so use them for nothing else. LAMP: headlights.
PANE, PANE_LOW = (44, 156, 210), (24, 92, 164)
TUBE_PINK, TUBE_CYAN, TUBE_YELLOW = (255, 56, 188), (88, 244, 255), (255, 232, 84)
LAMP = (255, 245, 190)

PALETTE = np.array([v for k, v in list(globals().items()) if k.isupper() and isinstance(v, tuple)], float)


def lab(rgb):
    """sRGB 0..255 to CIE Lab, where distance is about how different two colours look."""
    c = np.asarray(rgb, float).clip(0, 255) / 255
    c = np.where(c > 0.04045, ((c + 0.055) / 1.055) ** 2.4, c / 12.92)
    xyz = c @ np.array([[0.4339, 0.2126, 0.0177], [0.3762, 0.7152, 0.1095], [0.1899, 0.0722, 0.8729]])
    f = np.where(xyz > 0.008856, np.cbrt(xyz), 7.787 * xyz + 16 / 116)
    return np.stack([116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])], -1)


PALETTE_LAB = lab(PALETTE)


def distances(rgb):
    """Squared Lab distance of each colour (n, 3) to each palette colour: (n, colours)."""
    return ((lab(rgb)[:, None] - PALETTE_LAB) ** 2).sum(-1)


def grade(pixels, strength=0.8, softness=6.0):
    """Pull the colours of an RGBA array most of the way to the palette. The pull blends between
    neighbouring palette colours, so shading and smooth edges stay smooth."""
    flat = pixels.reshape(-1, 4)
    colours, where = np.unique(flat[:, :3], axis=0, return_inverse=True)
    dist = distances(colours)
    weight = np.exp(-(dist - dist.min(1, keepdims=True)) / (2 * softness**2))
    target = weight @ PALETTE / weight.sum(1, keepdims=True)
    out = flat.copy()
    out[:, :3] = (colours + strength * (target - colours)).round()[where.reshape(-1)]
    return out.reshape(pixels.shape)

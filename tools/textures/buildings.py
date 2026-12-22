"""Texture group: buildings. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403

# --- building faces (T x T, one per block level; image top is up) ---
def pane(d, x, y, w, h, frame=WHITE, bars=True):
    """A window: turquoise glass, darker below, a slanted glint, in a 4 px frame."""
    d.rectangle([x - 4, y - 4, x + w + 3, y + h + 3], fill=frame)
    d.rectangle([x, y, x + w - 1, y + h - 1], fill=PANE)
    d.rectangle([x, y + h * 5 // 8 // 4 * 4, x + w - 1, y + h - 1], fill=PANE_LOW)
    d.polygon([(x, y + 12), (x, y + 4), (x + 4, y), (x + 12, y)], fill=AQUA)
    if bars:
        d.rectangle([x + w // 2 - 2, y, x + w // 2 + 1, y + h - 1], fill=frame)  # w = 28, 36...: the bar is on the 4 px grid


def bricks(d, mortar):
    """Bricks of 32x16 with 4 px joints, which the 8-bit look keeps as one pixel."""
    for row, y in enumerate(range(0, T, 16)):
        d.rectangle([0, y, T - 1, y + 3], fill=mortar)
        for x in range((row % 2) * 16, T, 32):
            d.rectangle([x, y, x + 3, y + 15], fill=mortar)


def wall(name, base, var, door=False, brick=None, stripe=TURQUOISE, brow=HOT_PINK):
    img = noise_tile(base + (255,), var, 3000)
    d = ImageDraw.Draw(img)
    if brick:
        bricks(d, brick)
    else:  # art deco: a stripe under the roof line and speed lines at the windows
        d.rectangle([0, 4, T - 1, 7], fill=stripe)
        for y in (108, 116):
            d.rectangle([0, y, T - 1, y + 3], fill=WHITE)
    d.rectangle([0, T - 4, T - 1, T - 1], fill=PLUM)  # floor line
    for x, y in [(20, 24), (80, 24)] if door else [(20, 24), (80, 24), (20, 72), (80, 72)]:
        pane(d, x, y, 28, 28)
        d.rectangle([x - 8, y - 8, x + 35, y - 5], fill=WHITE if brick else brow)  # the "eyebrow" over it
    if door:
        d.rectangle([44, 68, 83, T - 1], fill=WHITE)
        d.rectangle([48, 72, 79, T - 1], fill=TEAL)
        d.rectangle([56, 80, 71, 95], fill=AQUA)
        d.rectangle([72, 100, 75, 107], fill=YELLOW)
    img.save(OUT / f"{name}.png")


wall("wall_concrete", PINK, 6)
wall("wall_concrete_door", PINK, 6, door=True)
wall("wall_brick", CORAL, 8, brick=ROSE)
wall("wall_brick_door", CORAL, 8, door=True, brick=ROSE)

roof = noise_tile(SILVER + (255,), 10, 9000)  # flat gravel roof, seamless
roof.save(OUT / "roof.png")

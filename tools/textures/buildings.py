"""Texture group: buildings. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403

# --- building faces (T x T, one per block level; image top is up) ---
def wall(name, base, var, door=False, bricks=False):
    img = noise_tile(base, var, 3000)
    d = ImageDraw.Draw(img)
    if bricks:
        mortar = tuple(int(c * 0.75) for c in base[:3])
        for row, y in enumerate(range(0, T, 8)):
            d.line([(0, y), (T - 1, y)], fill=mortar)
            for x in range((row % 2) * 8, T, 16):
                d.line([(x, y), (x, y + 7)], fill=mortar)
    d.line([(0, T - 1), (T - 1, T - 1)], fill=tuple(int(c * 0.6) for c in base[:3]), width=3)  # floor line
    glass, frame = (70, 100, 130), (235, 235, 230)
    wins = [(20, 24), (76, 24)] if door else [(20, 24), (76, 24), (20, 72), (76, 72)]
    for x, y in wins:
        d.rectangle([x - 2, y - 2, x + 33, y + 33], fill=frame)
        d.rectangle([x, y, x + 31, y + 31], fill=glass)
        d.line([(x + 16, y), (x + 16, y + 31)], fill=frame, width=2)
        d.line([(x + 6, y + 4), (x + 12, y + 4)], fill=(150, 180, 210), width=2)  # glint
    if door:
        d.rectangle([46, 70, 81, T - 1], fill=(90, 60, 40), outline=(60, 40, 25), width=2)
        d.ellipse([72, 98, 76, 102], fill=(220, 190, 80))
    img.save(OUT / f"{name}.png")


wall("wall_concrete", (196, 186, 166, 255), 8)
wall("wall_concrete_door", (196, 186, 166, 255), 8, door=True)
wall("wall_brick", (160, 80, 60, 255), 14, bricks=True)
wall("wall_brick_door", (160, 80, 60, 255), 14, door=True, bricks=True)

roof = noise_tile((110, 110, 115, 255), 18, 9000)  # flat gravel roof, seamless
roof.save(OUT / "roof.png")

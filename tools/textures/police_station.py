"""Texture group: the police station. Run through ../gen_textures.py.

wall_police (T x T, image top up, an atlas tile): the station's ground floor, white with a blue
band, "POLICE" in white on it, a window and a blue-and-white chequered stripe.
shop_police (T x T, seen from above): the floor sign at the front desk (src/shops.rs), a star badge.
Own random sequence, so it changes no other group's images.
"""
import math
from _base import *  # noqa: F401,F403

rng = random.Random(89)

BLUE, WHITE, DARK = (30, 60, 150, 255), (240, 240, 236, 255), (40, 40, 45, 255)
GLASS = (110, 150, 180, 255)
# 3x5 block letters, rows top to bottom
LETTERS = {"P": ("##.", "#.#", "##.", "#..", "#.."), "O": ("###", "#.#", "#.#", "#.#", "###"),
           "L": ("#..", "#..", "#..", "#..", "###"), "I": ("###", ".#.", ".#.", ".#.", "###"),
           "C": ("###", "#..", "#..", "#..", "###"), "E": ("###", "#..", "##.", "#..", "###")}


def text(d, word, x, y, k, fill):  # block letters k pixels per dot, 1 dot apart
    for ch in word:
        for row, line in enumerate(LETTERS[ch]):
            for col, dot in enumerate(line):
                if dot == "#":
                    d.rectangle([x + col * k, y + row * k, x + col * k + k - 1, y + row * k + k - 1], fill=fill)
        x += 4 * k


img = Image.new("RGBA", (T, T), WHITE)
px = img.load()
for _ in range(2500):
    v = rng.randint(-6, 6)
    px[rng.randrange(T), rng.randrange(T)] = tuple(max(0, min(255, c + v)) for c in WHITE[:3]) + (255,)
d = ImageDraw.Draw(img)
d.rectangle([0, 4, T - 1, 32], fill=BLUE)  # the sign band
text(d, "POLICE", 18, 9, 4, WHITE)  # 6 letters of 3 dots + gaps: 23 dots of 4 px, centred
for i in range(0, T, 16):  # chequered stripe under it
    d.rectangle([i, 34, i + 7, 41], fill=BLUE)
    d.rectangle([i + 8, 42, i + 15, 49], fill=BLUE)
d.rectangle([14, 56, T - 15, 106], fill=DARK)  # window
d.rectangle([17, 59, T - 18, 103], fill=GLASS)
d.polygon([(22, 63), (40, 63), (26, 86), (20, 86)], fill=(150, 190, 215, 255))  # reflection
d.rectangle([0, 112, T - 1, T - 1], fill=BLUE)  # kick plate
d.line([(0, T - 1), (T - 1, T - 1)], fill=(20, 35, 90, 255), width=3)
img.save(OUT / "wall_police.png")

img, d = canvas(T, T)  # a round blue mat with a white star badge
d.ellipse([8 * S, 8 * S, (T - 8) * S, (T - 8) * S], fill=DARK)
d.ellipse([14 * S, 14 * S, (T - 14) * S, (T - 14) * S], fill=BLUE)
star = [(64 * S + (36 if i % 2 == 0 else 16) * S * math.sin(i * math.pi / 5), 64 * S - (36 if i % 2 == 0 else 16) * S * math.cos(i * math.pi / 5)) for i in range(10)]
d.polygon(star, fill=WHITE)
d.ellipse([56 * S, 56 * S, 72 * S, 72 * S], fill=(230, 190, 50, 255))
save(img, "shop_police", (T, T))

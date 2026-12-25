"""Texture group: damage. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403

# --- car damage: overlay, fire, explosion, wrecks, scorch mark ---
# Own random generator, so everything above stays byte-identical.
from PIL import ImageFilter  # noqa: E402

dmg = random.Random(42)


def layer(w, h):
    return Image.new("RGBA", (w * S, h * S), (0, 0, 0, 0))


def soft_blob(img, cx, cy, rad, colour, alpha, blur=0.4):
    """Composite a soft round blob (unscaled pixels) onto img."""
    blob = layer(img.width // S, img.height // S)
    ImageDraw.Draw(blob).ellipse([(cx - rad) * S, (cy - rad) * S, (cx + rad) * S, (cy + rad) * S], fill=colour + (alpha,))
    if blur:
        blob = blob.filter(ImageFilter.GaussianBlur(rad * S * blur))
    return Image.alpha_composite(img, blob)


def crack(d, x, y, length, rng, colour=(235, 240, 245, 230)):
    """A crack in glass: a jagged line with a couple of branches."""
    for _ in range(rng.randint(3, 5)):
        ang = rng.uniform(0, 6.283)
        px, py = x, y
        for _ in range(rng.randint(2, 4)):
            ang += rng.uniform(-0.6, 0.6)
            step = length * rng.uniform(0.3, 0.6)
            nx, ny = px + step * __import__("math").cos(ang), py + step * __import__("math").sin(ang)
            d.line([(px * S, py * S), (nx * S, ny * S)], fill=colour, width=max(1, S // 2))
            px, py = nx, ny


def car_damage():  # 32x64 overlay for any car: dents, cracked windscreen, scratches, soot
    img = layer(32, 64)
    for _ in range(9):  # soot smudges, mostly at the front (engine) and the wheel arches
        cx, cy = dmg.choice([(16, 8), (8, 14), (24, 14), (8, 48), (24, 48), (16, 30)])
        img = soft_blob(img, cx + dmg.uniform(-4, 4), cy + dmg.uniform(-4, 4), dmg.uniform(3, 6), (20, 18, 16), dmg.randint(70, 130))
    for _ in range(6):  # dents: a dark crescent with a light rim
        cx, cy, rad = dmg.uniform(7, 25), dmg.uniform(6, 58), dmg.uniform(2, 3.5)
        img = soft_blob(img, cx, cy, rad, (0, 0, 0), 90, blur=0.25)
        img = soft_blob(img, cx - 0.8, cy - 0.8, rad * 0.6, (255, 255, 255), 50, blur=0.3)
    d = ImageDraw.Draw(img)
    crack(d, 13, 20, 5, dmg)  # windscreen (y 17-23)
    crack(d, 20, 46, 3, dmg)  # rear window
    for _ in range(7):  # scratches
        x, y = dmg.uniform(6, 26), dmg.uniform(5, 59)
        dx, dy = dmg.uniform(-6, 6), dmg.uniform(-3, 3)
        d.line([(x * S, y * S), ((x + dx) * S, (y + dy) * S)], fill=(215, 215, 210, 170), width=max(1, S // 2))
    # only on the body: nothing may show on the road beside the car
    body = Image.new("L", img.size, 0)
    ImageDraw.Draw(body).rounded_rectangle([5 * S, 3 * S, 27 * S, 61 * S], 6 * S, fill=255)
    from PIL import ImageChops
    img.putalpha(ImageChops.multiply(img.getchannel("A"), body))
    save(img, "car_damage", (32, 64))


def flame_frame(rng, size, phase):
    """Flames seen from above: yellow-white core, orange, red, dark smoke at the tips."""
    img = layer(size, size)
    c = size / 2
    import math
    for i in range(7):  # smoke tongues around the edge
        a = i / 7 * 6.283 + phase * 0.9 + rng.uniform(-0.3, 0.3)
        rr = size * rng.uniform(0.28, 0.36)
        img = soft_blob(img, c + math.cos(a) * rr, c + math.sin(a) * rr, size * rng.uniform(0.12, 0.17), (40, 35, 32), rng.randint(120, 180))
    for i in range(6):  # flame tongues
        a = i / 6 * 6.283 - phase * 1.3 + rng.uniform(-0.4, 0.4)
        rr = size * rng.uniform(0.12, 0.22)
        img = soft_blob(img, c + math.cos(a) * rr, c + math.sin(a) * rr, size * rng.uniform(0.12, 0.17), (225, 70, 20), 230, blur=0.3)
    img = soft_blob(img, c, c, size * 0.2, (255, 150, 30), 240, blur=0.3)
    img = soft_blob(img, c + rng.uniform(-1, 1), c + rng.uniform(-1, 1), size * 0.11, (255, 235, 140), 250, blur=0.35)
    return img


def strip(frames, size):
    """Frames side by side, left to right."""
    sheet = Image.new("RGBA", (size * S * len(frames), size * S), (0, 0, 0, 0))
    for i, f in enumerate(frames):
        sheet.paste(f, (i * size * S, 0))
    return sheet


def fire():  # flames are a shader now (assets/shaders/flames.wesl); this only draws the same random numbers as ever,
    for i in range(4):  # for the images after it
        flame_frame(dmg, 32, i * 6.283 / 4)


def explosion_frame(rng, i):  # 64x64; 0 flash, 1-3 fireball, 4-7 smoke fading
    import math
    img, c = layer(64, 64), 32
    if i == 0:
        img = soft_blob(img, c, c, 14, (255, 255, 230), 255, blur=0.35)
        return soft_blob(img, c, c, 7, (255, 255, 255), 255, blur=0.2)
    grow = min(i, 4) / 4
    smoke_alpha = int(220 * (1 - max(0, i - 4) / 4))  # fades over the last frames
    for k in range(10):  # smoke ring, growing
        a = k / 10 * 6.283 + rng.uniform(-0.3, 0.3)
        rr = 10 + 14 * grow + rng.uniform(-2, 2)
        img = soft_blob(img, c + math.cos(a) * rr, c + math.sin(a) * rr, 7 + 5 * grow, (55, 50, 48), max(0, smoke_alpha - rng.randint(0, 40)))
    if i <= 4:  # fireball, shrinking into the smoke
        fire_r = 10 + 8 * grow if i < 4 else 9
        img = soft_blob(img, c, c, fire_r, (235, 90, 25), 240, blur=0.3)
        img = soft_blob(img, c, c, fire_r * 0.6, (255, 190, 60), 250, blur=0.3)
        if i <= 2:
            img = soft_blob(img, c, c, fire_r * 0.3, (255, 250, 210), 255, blur=0.3)
    else:  # dark smoke core with embers
        img = soft_blob(img, c, c, 16, (40, 36, 34), smoke_alpha)
        d = ImageDraw.Draw(img)
        for _ in range(8 - i):
            x, y = c + rng.uniform(-12, 12), c + rng.uniform(-12, 12)
            d.ellipse([(x - 0.7) * S, (y - 0.7) * S, (x + 0.7) * S, (y + 0.7) * S], fill=(255, 140, 40, smoke_alpha))
    return img


def explosion():  # 8 frames of 64x64, played once
    save(strip([explosion_frame(dmg, i) for i in range(8)], 64), "explosion", (512, 64))


CHAR, ASH, RUST = (32, 30, 29), (70, 67, 64), (120, 62, 34)


def charred(img, w, h, n):
    """Rust patches and ash on a burnt body."""
    for _ in range(n):
        img = soft_blob(img, dmg.uniform(w * 0.2, w * 0.8), dmg.uniform(h * 0.1, h * 0.9), dmg.uniform(2, 4.5),
                        dmg.choice([RUST, ASH, (95, 50, 30)]), dmg.randint(90, 170), blur=0.35)
    return img


def rims(d, spots, w, h):
    """Bare wheel rims: grey rings, no tyre."""
    for x, y in spots:
        d.rounded_rectangle([x * S, y * S, (x + w) * S, (y + h) * S], S, outline=(120, 120, 118), width=S)
        d.line([((x + w / 2) * S, (y + 1) * S), ((x + w / 2) * S, (y + h - 1) * S)], fill=(95, 95, 92), width=max(1, S // 2))


def wreck_car():  # 32x64, same outline as car()
    img = layer(32, 64)
    d = ImageDraw.Draw(img)
    rims(d, [(3, 12), (25, 12), (3, 44), (25, 44)], 4, 10)
    r(d, (5, 3, 27, 61), 6, fill=CHAR, outline=(15, 15, 15), width=1)
    r(d, (8, 17, 24, 23), 2, fill=(10, 10, 10))  # windscreen gone
    r(d, (8, 23, 24, 44), 2, fill=ASH)  # roof
    r(d, (8, 44, 24, 49), 2, fill=(10, 10, 10))  # rear window gone
    img = charred(img, 32, 64, 10)
    save(img, "wreck_car", (32, 64))


def wreck_truck():  # 40x96: cab in front, cargo frame behind
    img = layer(40, 96)
    d = ImageDraw.Draw(img)
    rims(d, [(2, 14), (34, 14), (2, 66), (34, 66), (2, 80), (34, 80)], 4, 10)
    r(d, (5, 3, 35, 28), 5, fill=CHAR, outline=(15, 15, 15), width=1)  # cab
    r(d, (8, 15, 32, 22), 2, fill=(10, 10, 10))  # windscreen gone
    r(d, (4, 30, 36, 93), 2, fill=(45, 42, 40), outline=(15, 15, 15), width=1)  # cargo box, burnt through
    for y in range(36, 90, 8):  # bare ribs where the canvas burnt away
        d.line([(6 * S, y * S), (34 * S, y * S)], fill=(25, 23, 22), width=S)
    img = charred(img, 40, 96, 16)
    save(img, "wreck_truck", (40, 96))


def wreck_motorbike():  # 16x40: frame and two bare rims
    img = layer(16, 40)
    d = ImageDraw.Draw(img)
    rims(d, [(6, 2), (6, 28)], 4, 10)
    r(d, (5, 12, 11, 30), 2, fill=CHAR, outline=(15, 15, 15), width=1)  # frame and tank
    d.line([(2 * S, 9 * S), (14 * S, 9 * S)], fill=(60, 58, 55), width=S)  # bent handlebar
    img = charred(img, 16, 40, 4)
    save(img, "wreck_motorbike", (16, 40))


def scorch():  # 64x64 burn mark on the ground, left under a wreck
    img = layer(64, 64)
    for _ in range(14):
        img = soft_blob(img, 32 + dmg.uniform(-12, 12), 32 + dmg.uniform(-14, 14), dmg.uniform(7, 13), (12, 11, 10), dmg.randint(60, 110), blur=0.5)
    img = soft_blob(img, 32, 32, 16, (8, 8, 8), 170, blur=0.45)
    save(img, "scorch", (64, 64))


car_damage()
fire()
explosion()
wreck_car()
wreck_truck()
wreck_motorbike()
scorch()

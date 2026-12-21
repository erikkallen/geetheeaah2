"""Texture group: blood. Run through ../gen_textures.py (groups run in a fixed order)."""
from _base import *  # noqa: F401,F403
from people import blood_pool

# --- blood pools (64x64, flat on the ground) ---
for i in range(1, 4):
    img, d = canvas(64, 64)
    blood_pool(d, random.Random(f"blood{i}"), 32, 32, 14 + 4 * i)
    save(img, f"blood_{i}", (64, 64))

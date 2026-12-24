"""Generate the top-down textures into assets/textures, one group module per kind of texture.

Sprites face up (north): cars 32x64, trucks 40x96, motorbikes 16x40, people 32x32 (dead 48x48), pickups and blood 64x64.
Tiles and map objects (trees, lamps, phones) are 128x128; tiles are seamless.
Usage: python3 tools/gen_textures.py [--8bit] [out_dir] [preview.png]
--8bit: afterwards also write the pixelated set, assets/textures_8bit/ and assets/tiles_8bit.png
(tools/pixelate.py, from assets/textures and assets/tiles.png).

Groups live in tools/textures/<group>.py and run in the order of GROUPS. The ones up to "coast"
share one random sequence (seed 7) from before the split, so their order must not change and
they must not draw more random numbers. New groups go at the end and use their own
random.Random(seed): then adding or changing one never changes another group's images.
Colours: tools/textures/_palette.py. Every image is pulled towards them at the end. Make details
at least 4 px wide and on multiples of 4 where you can: one pixel of the 8-bit look is 4 px.
"""
import importlib, sys
from pathlib import Path

EIGHT_BIT = "--8bit" in sys.argv
if EIGHT_BIT:  # before _base reads sys.argv
    sys.argv.remove("--8bit")
sys.path.insert(0, str(Path(__file__).parent / "textures"))
GROUPS = ["tiles", "buildings", "cars", "people", "trees", "vehicles", "props", "pickups", "blood", "coast", "damage", "police", "weapons", "hud_icons", "melee", "decorations", "pickups_items", "garage", "crash", "areas", "pills", "character", "building_looks", "shops", "taxis", "ambulance", "police_station", "miami", "church", "candy", "explosives", "guards", "roadblocks", "water", "heist", "newyork", "ny_cars", "ny_people", "weather", "hud_style"]

for group in GROUPS:
    importlib.import_module(group)

from _base import OUT, T, Image, grade, np  # noqa: E402

for f in sorted(OUT.glob("*.png")):  # one palette for everything, whatever a group drew with
    if not f.name.startswith("player"):  # greys the game tints itself, and the default look they add up to
        Image.fromarray(grade(np.asarray(Image.open(f).convert("RGBA"))), "RGBA").save(f)

if len(sys.argv) > 2:  # optional contact sheet for eyeballing
    files = sorted(OUT.glob("*.png"))
    sheet = Image.new("RGBA", (len(files) * (T + 4), T), (255, 0, 255, 255))
    for i, f in enumerate(files):
        sheet.paste(im := Image.open(f), (i * (T + 4), 0), im)
    sheet.save(sys.argv[2])

if EIGHT_BIT:
    sys.path.insert(0, str(Path(__file__).parent))
    import pixelate  # noqa: E402

    pixelate.selfcheck()
    pixelate.main()

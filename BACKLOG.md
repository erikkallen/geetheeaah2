# Backlog

Features waiting for a free agent. Top = next. When an agent finishes, the next item here is
handed to a new agent in its own worktree; it then moves to "In progress" with its branch.

Write each item as one line or a few: what it should do, and anything it must or mustn't
touch. An item that depends on unfinished work says so ("after feat/police").

## To do

- `feat/carjacking` (after `fix/start-position`, which owns `player.rs`): taking a car with a driver in it throws the driver out.
  - Flag: a `Driver` component on cars that have someone at the wheel: every AI-driven car, and parked cars only if the map says so (`CarSpawn.driver`, `#[serde(default)]`, settable in the editor). Police cars have one too.
  - Pressing E at an occupied car plays a short carjacking. The player steps to the driver's door. The driver is pulled out and lands on the ground beside the car, reusing the knocked-down state from punching (`Down`, the `_down` sprite). They get up after a moment and flee, or, if it's a police car, they fight back or call for backup. Then the player gets in.
  - The game's controls are blocked during that half second or so. The jacked driver becomes a normal pedestrian, and it counts as `CrimeKind::CarTheft` (plus Assault for the throw-out).
  - Check: a scenario that jacks an AI car. The driver ends up outside as a pedestrian that later runs, and the player drives the car.


- `feat/8bit` (no dependencies; touches every texture group's output only): an 8-bit look, switchable with the normal look.
  - Texture tool: `python3 tools/gen_textures.py --8bit` also writes a pixelated set to `assets/textures_8bit/` (and an 8-bit `tiles_8bit.png` atlas, keeping the atlas gutters). Per image: scale down hard (tiles 128 px → 16-32 px, sprites by the same factor), reduce to a small fixed palette (about 32 colours; optional ordered dithering; transparency stays on/off), then either keep the small image (the game draws textures nearest-neighbour) or scale it back up nearest-neighbour. Try both; pick what looks best in the game.
  - Game: a graphics setting for which set to load (normal / 8-bit), switchable while playing with a key (F8) and in the editor with a checkbox; textures reload without restarting. One place resolves texture paths (`textures/` or `textures_8bit/`), so features don't care.
  - Later, if wanted: render the frame at low resolution and scale it up (pixelates the 3D walls and shadows too).
  - Check: a scenario that takes a screenshot in each mode.

## In progress

- `feat/test-maps`: small test levels and spawn control for scenarios; `punching` and `busted` made reliable with them.
- `feat/garage`: drive into a garage for repairs and upgrades (menu, money, per-car upgrades).
- `feat/parking-ai`: AI drivers now and then pull into a free parking bay and out again.
- `feat/police-on-foot`: officers get out of their cars near the player, chase on foot, arrest (busted) and, at higher wanted levels, shoot.

## Done

- `fix/start-position`: play starts outdoors on the sidewalk in front of a doorway, facing the street; same respawn point (merge after `2da7899`).
- `feat/pickups`: health, armor, guns, ammo and money; dead pedestrians drop money; HUD armor and money rows; stars hidden at wanted 0 (`cd34c9e`).
- `feat/decorations-map`: the generator places 92 rooftop and 185 street decorations (`d42d4d8`).
- `feat/traffic-lanes`: lane-following AI traffic, on the road ~99% of the time; `traffic-long` scenario (`5e7e2e4`).
- `fix/editor-objects`: Objects is its own editor mode (Tab / 3) with named presets grouped by defs file and a search box.
- `feat/decorations`: 21 rooftop and street decorations with editor presets (`c45a543`).
- `feat/parking`: parking bays (generator, editor tool 5, painted outlines), parked cars stand in them (`9fcbb68`).
- `feat/hud-icons`: icons for guns, ammo, health, armor, money in the HUD (`51af2d6`).
- `feat/punching`: punch pedestrians down; 3-5 punches kill, with their own death sprite (`451fa53`).
- Restructure for parallel work (`a255776`).
- `feat/hud`: health, wanted stars, weapon and ammo, speed, WASTED and BUSTED (`daf5247`).
- `feat/pedestrian-panic`: pedestrians flee from shots, explosions and deaths (`3336061`).
- `feat/police`: wanted level, police cars that chase, busted (`700ef88`).
- `feat/shooting`: gun and ammo pickups, firing with Left Ctrl, bullets hurt people and cars (`2eace67`).

## Known issues (small, for whoever passes by)

- `SCENARIO=busted` failed once in six runs; `punching` failed 2 of 3 on main (a passing car hits the test pedestrian): being fixed in `feat/test-maps`.
- The weapon stays after respawning (wanted reset on death: in `feat/police-on-foot`).
- Player deaths don't scare pedestrians: `Died` carries no position.
- Bullets pass through tree trunks and lamp posts.
- gen_map.py: phone booths go on the door side of a block, not the opposite side its comment says (`OPPOSITE[d]`).
- police.rs: busting a player who stands against a building wall is unreliable: a police car creeping in to stop beside you counts as wedged and keeps backing up (head-on), or its nose bounces off the wall corner (at an angle). Makes `busted` fail about half the time (also before the start-position change).

# Backlog

Features waiting for a free agent. Top = next. When an agent finishes, the next item here is
handed to a new agent in its own worktree; it then moves to "In progress" with its branch.

Write each item as one line or a few: what it should do, and anything it must or mustn't
touch. An item that depends on unfinished work says so ("after feat/police").

## To do

- `feat/pickups` (after `feat/hud-icons`): items lying around to pick up by walking over them, as map objects placed in the editor and by the map generator. Health (heals), armor (a new `Armor` that takes damage before `Health`, shown in the HUD), and more guns and ammo. Pickups come back after a while. Move the gun pickup code from `weapons.rs` into a general `pickups.rs`; new textures in their own group; item data in `assets/defs/pickups.json`.
  - Money: dead pedestrians drop money (random amount, as a pickup at the body, which stays a while). The player picks it up by walking over it; the total is a `Money` resource and the HUD shows it.

- `feat/parking` (no dependencies): parking spaces as map data: marked bays beside the roads, painted on the ground (a tile or object with lines), placed in the editor and by the map generator. Parked cars spawn in bays instead of loose on the sidewalk, and AI drivers can pull in and out of them now and then.
- `feat/garage` (after `feat/pickups`, which brings money): a garage to repair and upgrade cars.
  - Where: a building with a garage door, marked in the map as a special area (a block surface or flag, e.g. `Surface::Garage`, placed in the editor). Driving into it stops the car and opens a menu (bevy_ui, keyboard-driven).
  - Menu: repair (back to full health, removes dents and fire), and upgrades such as engine (speed and acceleration), brakes, grip, armour (more health, less crash damage), and a respray (new colour, which also lowers the wanted level). Each costs money.
  - Runtime car properties: what changes during play lives on the car as its own component, for example `CarUpgrades { engine, brakes, grip, armour, paint }`. The base numbers stay in `assets/defs`, and the effective handling and damage are base plus upgrades, worked out in one place so driving and damage don't need to know about upgrades. This stays on the car entity for as long as the car exists. A save game (later) stores it per car.
  - Prices and upgrade steps live in `assets/defs/garage.json`.

- `feat/8bit` (no dependencies; touches every texture group's output only): an 8-bit look, switchable with the normal look.
  - Texture tool: `python3 tools/gen_textures.py --8bit` also writes a pixelated set to `assets/textures_8bit/` (and an 8-bit `tiles_8bit.png` atlas, keeping the atlas gutters). Per image: scale down hard (tiles 128 px → 16-32 px, sprites by the same factor), reduce to a small fixed palette (about 32 colours; optional ordered dithering; transparency stays on/off), then either keep the small image (the game draws textures nearest-neighbour) or scale it back up nearest-neighbour. Try both; pick what looks best in the game.
  - Game: a graphics setting for which set to load (normal / 8-bit), switchable while playing with a key (F8) and in the editor with a checkbox; textures reload without restarting. One place resolves texture paths (`textures/` or `textures_8bit/`), so features don't care.
  - Later, if wanted: render the frame at low resolution and scale it up (pixelates the 3D walls and shadows too).
  - Check: a scenario that takes a screenshot in each mode.

## In progress

- `feat/traffic-lanes`: lane-following traffic AI.
- `feat/hud-icons`: HUD icons for guns, ammo, health, armor (textures, and shown in the HUD).
- `fix/start-position`: play starts outdoors in front of a building, facing the street.
- `feat/punching`: punch pedestrians (not cars). They fall and get up after a while; 3-5 punches kill them, with a beaten-to-death sprite different from being run over.

## Done

- Restructure for parallel work (`a255776`).
- `feat/hud`: health, wanted stars, weapon and ammo, speed, WASTED and BUSTED (`daf5247`).
- `feat/pedestrian-panic`: pedestrians flee from shots, explosions and deaths (`3336061`).
- `feat/police`: wanted level, police cars that chase, busted (`700ef88`).
- `feat/shooting`: gun and ammo pickups, firing with Left Ctrl, bullets hurt people and cars (`2eace67`).

## Known issues (small, for whoever passes by)

- `SCENARIO=busted` failed once in six runs on main (not busted within 40 s).
- The wanted level stays after dying; the weapon stays after respawning.
- Player deaths don't scare pedestrians: `Died` carries no position.
- Bullets pass through tree trunks and lamp posts.

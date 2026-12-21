# Backlog

Features waiting for a free agent. Top = next. When an agent finishes, the next item here is
handed to a new agent in its own worktree; it then moves to "In progress" with its branch.

Write each item as one line or a few: what it should do, and anything it must or mustn't
touch. An item that depends on unfinished work says so ("after feat/police").

## To do

- `feat/pickups` (after `feat/hud-icons`): items lying around to pick up by walking over them, as map objects placed in the editor and by the map generator. Health (heals), armor (a new `Armor` that takes damage before `Health`, shown in the HUD), and more guns and ammo. Pickups come back after a while. Move the gun pickup code from `weapons.rs` into a general `pickups.rs`; new textures in their own group; item data in `assets/defs/pickups.json`.
  - Money: dead pedestrians drop money (random amount, as a pickup at the body, which stays a while). The player picks it up by walking over it; the total is a `Money` resource and the HUD shows it.

## In progress

- `feat/traffic-lanes`: lane-following traffic AI.
- `feat/hud-icons`: HUD icons for guns, ammo, health, armor (textures, and shown in the HUD).
- `feat/punching`: punch pedestrians (not cars). They fall and get up after a while; 3-5 punches kill them, with a beaten-to-death sprite different from being run over.

## Done

- `fix/start-position`: play starts outdoors on the sidewalk in front of a building's doorway, facing the street.
- Restructure for parallel work (`a255776`).
- `feat/hud`: health, wanted stars, weapon and ammo, speed, WASTED and BUSTED (`daf5247`).
- `feat/pedestrian-panic`: pedestrians flee from shots, explosions and deaths (`3336061`).
- `feat/police`: wanted level, police cars that chase, busted (`700ef88`).
- `feat/shooting`: gun and ammo pickups, firing with Left Ctrl, bullets hurt people and cars (`2eace67`).

## Known issues (small, for whoever passes by)

- `SCENARIO=busted` is flaky (not busted within 40 s): once in six runs on main in a window, 2 of 4 on `tools/scenario.sh` (headless weston), with the same code and spot.
- The wanted level stays after dying; the weapon stays after respawning.
- Player deaths don't scare pedestrians: `Died` carries no position.
- Bullets pass through tree trunks and lamp posts.
- Police on foot can't always bust you when you stand against a building wall (e.g. in front of a doorway): approaching head-on they creep in so slowly that `chase` takes them for wedged and backs them up; at an angle their nose keeps bouncing off the wall corner. So `SCENARIO=police`/`busted` keep standing on the sidewalk nearest the editor focus (as before), not at the start spot in front of a doorway, where busted failed nearly every run. (A tried fix, not counting a car within 1 cell as wedged, only fixed the head-on case.)

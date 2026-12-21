# Backlog

Features waiting for a free agent. Top = next. When an agent finishes, the next item here is
handed to a new agent in its own worktree; it then moves to "In progress" with its branch.

Write each item as one line or a few: what it should do, and anything it must or mustn't
touch. An item that depends on unfinished work says so ("after feat/police").

## To do

- `feat/pickups` (after `feat/shooting` and `feat/hud`): items lying around to pick up by walking over them, as map objects placed in the editor and by the map generator. Health (heals), armor (a new `Armor` that takes damage before `Health`, shown in the HUD), and more guns and ammo. Pickups come back after a while. Move the gun pickup code from `weapons.rs` into a general `pickups.rs`; new textures in their own group; item data in `assets/defs/pickups.json`.
- `feat/hud-icons` (textures: no dependencies; showing them: after `feat/hud`): HUD icons for items, drawn as clear silhouettes that read at small size. One per gun (pistol, shotgun, SMG), ammo, health, armor, and later items. A new texture group `tools/textures/hud_icons.py` (own random seed), 64x64 with transparent backgrounds. The HUD shows the current weapon's icon next to its ammo count, and health and armor icons by their bars. Icon names come from the item data (`weapons.json` / `pickups.json`), so new items only need a new icon.
- `fix/start-position` (no dependencies): play starts outdoors in front of a building, on the sidewalk by a doorway, facing the street, instead of inside the building nearest the camera. Same for the respawn point. In `player.rs` (`start_spot`); `SCENARIO=smoke` checks that nothing is overhead at the start.

## In progress

- `feat/shooting`: guns, pickups, bullets.
- `feat/police`: wanted level, police cars, busted.
- `feat/hud`: health, wanted stars, weapon and ammo, speed, WASTED.
- `feat/pedestrian-panic`: pedestrians flee from danger.
- `feat/traffic-lanes`: lane-following traffic AI.

## Done

- Restructure for parallel work (`a255776`).

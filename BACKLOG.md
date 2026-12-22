# Backlog

Features waiting for a free agent. Top = next. When an agent finishes, the next item here is
handed to a new agent in its own worktree; it then moves to "In progress" with its branch.

Write each item as one line or a few: what it should do, and anything it must or mustn't
touch. An item that depends on unfinished work says so ("after feat/police").

## To do

- `feat/stamina` (after `fix/speeds`; `player.rs`, `police.rs`, `hud.rs`, `pickups.rs`): officers on foot run as fast as the player walks, so you only get away by running, and running uses stamina: a stamina bar in the HUD that drains while running and refills while walking or standing. A pill pickup gives a burst of stamina (and a texture for it). Pedestrians run slightly slower than the player, so you can catch them to punch.
- `feat/weapon-bar` (after `feat/stamina`, which also changes `player.rs`; `weapons.rs`, `melee.rs`, `hud.rs`): an item bar to swap between fists and the guns you carry (keys 1-9 or the scroll wheel; Q/E to cycle), shown in the HUD with the icons. Fists are always there, so punching is always possible on foot; picking up a gun adds it to the bar instead of replacing the one you hold.

- `feat/missions` (after `feat/weapon-bar`): a mission system, with missions defined in JSON (`assets/missions/*.json`), plus the first missions.
  - Building blocks: a mission is a list of steps. Step kinds: phone call / dialog, go to a place, steal a car (of a class or value), deliver a car to a garage, kill a target (pedestrian, cop, ...), lose the wanted level, reach a place in time. Each step has success and fail conditions (dying = MISSION FAILED, car destroyed, time up), a money reward and unlocks (e.g. better guns in the gun shop). Missions form a chain: completing one makes the next phone ring. Progress is kept for the session (a save game later).
  - Phones: phone booths and phone poles on the map ring when a mission is waiting: a ringing indicator above them, and a marker on the HUD arrow. Walking up to a ringing phone opens the dialog.
  - Dialog: a bevy_ui dialog box with the speaker's name and lines, advanced with Enter or E, which pauses play while open.
  - Guidance: an arrow at the edge of the screen pointing to the current target (car, garage, person), plus an objective line in the HUD.
  - Example chain, from Jake, a loan shark. The player is called Sam for now.
    1. Intro call: Sam owes Jake a favour because of the $500,000 Sam owes him. To pay part of it back, Sam has to steal expensive cars.
    2. Steal a car: the mission picks an expensive car (sports or an upgraded one) and a garage. The arrow guides Sam to the car, then to the garage. Delivering it pays $1,000–2,000, depending on the car.
    3. Kill a cop and get away with it: the wanted level has to drop back to 0 without dying. Dying fails the mission.
  - Check: scenarios that play each example mission through by script, plus a failure case.
- `feat/hospital-gunshop` (after `feat/missions`): a hospital and a gun shop on the map, each with a menu like the garage's (walk in, choose, buy).
  - Hospital: buy health and armour. After WASTED you respawn at the hospital (replacing the start spot) and pay a fee.
  - Gun shop: buy guns and ammo. Better guns unlock by finishing missions.
- `feat/taxis` (after `feat/missions`): taxis in traffic (the yellow cars get a taxi sign), and taxi-fare missions. In a taxi, press a key to start a fare. A pedestrian waves you down; drive them to a destination (arrow) within a time limit; the fare depends on distance and speed.
- `feat/character` (no dependencies; `player.rs`, the player textures): a character select and design screen when play starts: body, skin, hair, clothes colours, and the player's name (default Sam). It can be skipped (a "Skip" button, and always skipped in scenarios). The look is stored as a `PlayerLook` and the player's sprites are generated or tinted from it.
- `feat/clothes-shop` (after `feat/character`): a clothes shop on the map with a menu to change your outfit (the `PlayerLook`). Costs money; a new outfit also lowers the wanted level by a star, like a respray.
- `feat/map-expansion` (after `perf/big-map`): a much bigger island in `tools/gen_map.py`.
  - Areas: the city as now; suburbs (houses with gardens, fences, quiet streets); an industrial area with platforms at different heights, metal walkways and ramps between them, warehouses, containers and cranes; farms (fields, barns, dirt roads, fences).
  - A bridge to a second part of the map. Roads connect every area.
  - Traffic, pedestrians, police, parking, pickups and decorations work everywhere.
- `feat/building-looks` (with or after `feat/map-expansion`; textures and `tools/gen_map.py`):
  - Wall variety: more wall textures (colours, window styles, shop fronts, ground floors that differ from upper floors) so buildings don't all look alike.
  - Roofs: a border or parapet around every roof edge, a few roof types (gravel, tar, tiles for houses), and the 8-bit versions of all of them.

## In progress

- `perf/big-map` (before `feat/map-expansion`): get the game ready for a much bigger map.
  - Rendering: split the map mesh into chunks, so an edit rebuilds only its chunk, and add hidden-face culling. Batch the object sprites, and skip far-away objects.
  - Simulation: look up objects per cell instead of checking every object in `ground_at`. AI only for cars and people near the player (park the rest).
  - Measure frame time on the current map and on a 4× map before and after.
- `feat/police-escape`: police find you only by line of sight, search your last known position, stars blink and drop when unseen (never at 5); fast cars can outrun them; `police` scenario made reliable.
- `feat/parking-ai`: AI drivers now and then pull into a free parking bay and out again; also fixes `traffic-long` on main (cars stopping when police patrols are in the traffic), after merging main into its branch.

## Done

- `feat/crash-damage`: crash damage by hit count (dents at hit 1, small flame at 3-4, big flame at 6, boom 3 s later); cars knock over trash cans (litter) and hydrants (puddle, spray); garage repair resets it (`c324318`).
- `feat/pickups-map`: 33 more pickups on the island (41 in all: health, armour, guns, ammo, cash); every pickup bobs and glows (`pickups.rs`).
- `fix/speeds`: cars about half as fast (car 3.5, police 4.25, motorbike 4.5, sports 5.5 cells/s), walk 0.8, run 1.5, officers on foot 0.8; order guarded by a test (`13c01db`).
- `feat/carjacking`: E at an occupied car pulls the driver out (tumble, knocked down, flees); police crews get out and arrest you (`7cf6eb6`).
- `feat/8bit`: switchable 8-bit look: F8 or the editor checkbox swaps all textures in place; `gen_textures.py --8bit` / `tools/pixelate.py` make the set (`b567731`).
- `feat/test-maps`: test map `plain`, `SpawnSettings`, `spawn_car`/`spawn_pedestrian` helpers; 8 scenarios on the test map; `punching` and `busted` 5/5.
- `feat/garage`: 3 garages on the map; repair, engine, brakes, grip, armour, respray for money; per-car `CarUpgrades` (`a2a126f`).
- Arrow keys (or WASD) move the player and drive; scenarios run as fast as frames can be drawn.
- `feat/police-on-foot`: officers get out, chase on foot, arrest, shoot from 3 stars; 3 patrol cars; crimes only count when a cop sees them; wanted resets after WASTED; busting against walls works.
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

- The weapon stays after respawning.
- Player deaths don't scare pedestrians: `Died` carries no position.
- Bullets pass through tree trunks and lamp posts.
- gen_map.py: phone booths go on the door side of a block, not the opposite side its comment says (`OPPOSITE[d]`).
- The 8-bit set must be regenerated (`python3 tools/gen_textures.py --8bit`) after any texture or atlas change; brick walls lose their brick pattern in 8-bit.
- `crash_damage` in `vehicles.json` / defs and the garage armour's crash factor are unused since crash damage became hit-counted: clean up. Police rams count as crash hits (six rams blow up your car): maybe too harsh.
- Adding textures: `gen_textures.py --8bit` re-derives the palette from all textures, so every 8-bit file changes; pixelate only new images with the existing palette, or regenerate everything on purpose.
- The knock-over check in `vehicles.rs` scans every map object for every moving car each frame; use the per-cell object index (from `perf/big-map`) before the map grows.

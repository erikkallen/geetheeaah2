# Backlog

Features waiting for a free agent. Top = next. When an agent finishes, the next item here is
handed to a new agent in its own worktree; it then moves to "In progress" with its branch.

Write each item as one line or a few: what it should do, and anything it must or mustn't
touch. An item that depends on unfinished work says so ("after feat/police").

## To do

- `fix/traffic-long` (right after `feat/parking-ai` merges; `traffic.rs`, `police.rs` patrols): `traffic-long` fails on main: cars stay on the road (99.9-100%) but in the last minute 4-5 of 22 AI cars stop (18/22, 17/22 moving; needs 90%). Main has 3 police patrol cars driving with `CarAi` that the traffic branch didn't have. Find out which cars stop and why (log per stuck car: patrol or not, waiting at a junction claim, behind what), fix the cause (don't loosen the check), and get `traffic-long` to pass 3/3 on main.
- `fix/speeds` (after the two above): cars and the player move far too fast. Retune walking, running and every vehicle kind (`assets/defs/vehicles.json`, `player.rs`), and the AI cruise speeds to match. Check that the speeds feel right at the play camera's zoom; the scenarios still pass.
- `feat/police-escape` (after `fix/speeds`; `police.rs`, `hud.rs`): you can get away from the police.
  - Police only know where you are when one of them sees you: line of sight from a car or officer (`map::raycast`, about 8 cells; more for a car on the same road). Otherwise they go to your last known position and search around it (search patrol) instead of homing in from anywhere on the map.
  - Cooldown: not seen for 20 s, the HUD stars blink; 10 s more unseen, one star goes. At 5 stars they never stop looking.
  - Outrunning: a fast car (sports car, upgraded engine) can lose a police car (police cars stay below the fastest cars' top speed).
  - Check: scenarios for losing them by hiding (stars blink, then drop), and that at 5 stars they don't.
- `feat/stamina` (after `fix/speeds`; `player.rs`, `police.rs`, `hud.rs`, `pickups.rs`): officers on foot run as fast as the player walks, so you only get away by running, and running uses stamina: a stamina bar in the HUD that drains while running and refills while walking or standing. A pill pickup gives a burst of stamina (and a texture for it). Pedestrians run slightly slower than the player, so you can catch them to punch.
- `feat/weapon-bar` (after `feat/stamina`, which also changes `player.rs`; `weapons.rs`, `melee.rs`, `hud.rs`): an item bar to swap between fists and the guns you carry (keys 1-9 or the scroll wheel; Q/E to cycle), shown in the HUD with the icons. Fists are always there, so punching is always possible on foot; picking up a gun adds it to the bar instead of replacing the one you hold.
- `feat/crash-damage` (`damage.rs`, `vehicles.rs`, `decorations`): cars get hurt by every real bump, counted per hit: the 1st hit shows dents, the 3rd or 4th a small flame, the 6th a big flame, and 3 s later it explodes. Applies to bumps into walls, objects and other cars (light touches below a minimum speed don't count). Knockable by a car (they don't stop it): trash cans and bins (`trash_can`, `trash_can_full`) fall over or fly off and leave litter; hydrants (`hydrant`) break off and leave a water puddle (a flat decal you can walk and drive through, not water you drown in; a short water spray where it stood is a nice extra). Everything else stays solid: bollards, phone booths and phone poles, newspaper boxes, benches, lights, dumpsters.
- `feat/pickups-map` (`tools/gen_map.py`, `pickups.rs`): the generator places pickups on the map (health, armor, guns, ammo, pills, some cash) in sensible spots: parks, alleys, roofs reachable by stairs or ramps. Pickups bob up and down and glow softly so they catch the eye.

## In progress

- `feat/carjacking`: taking an occupied car throws the driver out (knocked down, then flees or fights back).
- `feat/parking-ai`: AI drivers now and then pull into a free parking bay and out again.

## Done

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

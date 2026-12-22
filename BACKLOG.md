# Backlog

Features waiting for a free agent. Top = next. When an agent finishes, the next item here is
handed to a new agent in its own worktree; it then moves to "In progress" with its branch.

Write each item as one line or a few: what it should do, and anything it must or mustn't
touch. An item that depends on unfinished work says so ("after feat/police").

## To do

- `perf/sim-chunks` (after `refactor/simple-traffic`; `traffic.rs`, `vehicles.rs`, `pedestrians.rs`, `police.rs`): simulation chunks, so the cost stays flat however big the map gets. Only cars and pedestrians within a few map chunks (`map::CHUNK`) of the player run AI and physics. Further away they are frozen, or despawned and respawned near the player as they move, keeping traffic and crowd density around the player the same as now. Police chasing you and mission targets always stay active. Parked cars and map objects stay as they are. Check: `perf-big` and the island `perf` log how many cars and pedestrians are active, and play time no longer grows with map size; traffic and pedestrian scenarios still pass.

- `feat/taxis` (after `feat/missions`): taxis in traffic (the yellow cars get a taxi sign), and taxi-fare missions. In a taxi, press a key to start a fare. A pedestrian waves you down; drive them to a destination (arrow) within a time limit; the fare depends on distance and speed.

## In progress

- `test/fast-checks` (started early; skips the traffic and player-walking scenarios, which their own branches change; `src/scenario.rs`, tests in every feature file): every check runs in seconds (see "Tests must take seconds" in AGENTS.md). Go through every scenario in `SCENARIOS`: move what it checks into unit tests or headless `App` tests in `cargo test`, delete the scenario, and keep only those that need the screen (textures, 8bit, HUD/character screen screenshots, decorations drawn, smoke), each a few seconds of game time. Add timing to `tools/scenario.sh` (real seconds per scenario). Target: `cargo test` under 30 s, `tools/scenario.sh all` under a minute. `perf*` stay as measurements.
- `refactor/simple-traffic` (`traffic.rs`, `parking.rs`, the patrol part of `police.rs`, the traffic scenarios): replace the traffic AI with a very simple tile-based one.
  - Lanes: every road tile has two lanes, the right-hand side in each direction. A car drives along its lane's centre line.
  - Junctions: a tile's `flow` (`Block::flow`, 0 = every neighbouring road) gives the exits. Entering a tile with more than one exit, the car picks one at random (straight, left or right; no U-turns) and follows a fixed arc into the new lane.
  - Following: brake for a car ahead in the same lane within a short distance; wait while a car is already in the junction tile. If the car ahead doesn't move for a few seconds (wreck, parked car, player), pass it via the other lane and merge back.
  - No path planning, dodging or parking manoeuvres: AI cars never park; parked cars stay put as decoration (bays stay on the map).
  - Police: patrols follow the lanes like traffic; chasing or searching, they steer straight at the player or the last known spot as now.
  - Checks: `traffic` and `traffic-long` become short and reliable (well under a minute of real time): cars stay in their lane, take every kind of exit, and none stays stopped for long. Drop `parking-ai`. Aim for far less code than the current `traffic.rs` (1,215 lines).
- `fix/player-directions` (`player.rs`): walking goes back from turn-and-walk (A/D turn on the spot, W/S forward/back, `PERSON_TURN`) to moving by direction: W/A/S/D (and the arrows) move up/left/down/right on screen, diagonals too, and the player faces the way they move. Driving stays as it is. Check the scenarios that walk the player by key (punching, police-foot, outrun-foot, catch, weapon-bar, stamina) and update them.
- `fix/dumpster-height` (`assets/defs/decorations.json`, maybe `sprite.rs`): dumpsters stand far too high (`lift` 0.15 with `size` 0.36), so their shadows land far away from them. Put them on the ground at a sensible size, then check the other decorations and objects for the same problem (lift too big for their size, shadow far off).
- `feat/drive-align` (`vehicles.rs`, with `fix/lamp-posts`): when you drive on a road tile and don't steer, the car eases back to the nearest of the four tile directions, but only within about 25 degrees, so a quick tap changes lane and a real turn at a junction isn't undone. Off-road you steer freely. AI cars aren't affected.
- `fix/lamp-posts` (`vehicles.rs`; with `feat/drive-align`): cars don't hit lamp posts (`street_light`, `street_light_double` in `objects.json`): they no longer bump, stop or take crash damage on them. People still walk around them and bullets still stop at them.
- `feat/hospital-gunshop` (after `feat/missions`): a hospital and a gun shop on the map, each with a menu like the garage's (walk in, choose, buy).
  - Hospital: buy health and armour. After WASTED you respawn at the hospital (replacing the start spot) and pay a fee.
  - Gun shop: buy guns and ammo. Better guns unlock by finishing missions.
- `feat/clothes-shop` (after `feat/character`): a clothes shop on the map with a menu to change your outfit (the `PlayerLook`). Costs money; a new outfit also lowers the wanted level by a star, like a respray.

## Done

- `feat/missions`: phones ring when a mission waits; walk up to answer; dialog box (pauses play); objective line, target arrow, MISSION PASSED/FAILED; missions as JSON chains (`assets/missions/jake.json`: intro, steal and deliver a car, kill a cop and lose the police); tested headless in `cargo test`.
- `feat/building-looks`: 13 wall looks (7 city styles, shop fronts on ~60% of city ground floors, 3 house colours), 6 roof types, parapets and eaves on every roof edge; atlas 16x16; city layout unchanged.
- `feat/map-expansion`: a mainland ring around the island (145x145 cells) with farms, suburbs (150 houses) and industry (warehouses, containers, cranes, platforms with ramps and a walkway), 4 bridges; `map-areas` scenario; `src/grid.rs` car grid makes traffic, bumps and walkers near-linear (perf-big 177 -> 17-40 ms).
- `feat/weapon-bar`: fists plus every gun you pick up; 1-9, Z/X or the mouse wheel; HUD bar top right with the ammo of the gun in hand; a fist icon.
- `feat/character`: character screen on the first play of a session (body, skin, hair, shirt, cap, name; Skip = default Sam); the player sprite is tinted from `PlayerLook`.
- `feat/stamina`: stamina bar (12.5 s of running, 10 s to refill), pill pickup (+60), officers on foot as fast as you walk, fleeing pedestrians catchable; `pixelate.py <names>` makes 8-bit files with the existing palette. Pills not yet on the island map.
- `fix/known-issues`: knock check via the object index (`Map::objects_in`), unused `crash_damage` removed, police rams count only from 2.5, weapon dropped on death, bullets stop at trunks and posts.
- `feat/police-escape`: police find you only by line of sight, search your last known spot, stars blink after 20 s unseen and drop 10 s later (never at 5); a fast car can get away; 3 escape scenarios (`76273d5`).
- `perf/big-map`: chunked map mesh, per-cell object index, bounded raycast, shared object meshes; `perf`, `perf-big`, `perf-town` scenarios (island play about 9-10 ms a frame) (`55d7eb5`).
- `feat/parking-ai`: AI drivers pull into free bays and out again; no more jams at dead ends; `traffic-long` passes 3/3 (`a05b13b`).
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

- Builds are slow (about a minute after one change, minutes under load): debug info on, default linker, Bevy linked statically. Try `debug = "line-tables-only"`, lld, and `bevy/dynamic_linking` for dev.
- The editor tile palette shows 256 slots, mostly empty magenta.
- 8-bit beige gravel looks grey-green (no beige in the palette).
- Missions: a cop killed by anyone counts; a delivered car stays in the garage; mission unlocks are stored but nothing reads them yet.
- Pedestrians (fixed 40) are spread thin over the whole map now.
- Fences and bridge railings don't block: you can drive off a bridge into the water.
- The mainland has no garages or shops yet.
- `find_bay` scans every bay on the map; `run_over` and the officer loop are still full scans (not hot spots yet).
- The player's name (`PlayerLook.name`) is not shown anywhere yet. Keys typed into the name on the character screen also reach the game (a Space jumps once after it closes).
- `busted` failed once under load (not busted in 40 s); passed on rerun.
- Pills are not on the island map yet (`sprite: "pill"`, size 0.2), and the pill is not a `PickupKind`, so `pickups-map` does not check it.
- `traffic-long` can exceed `tools/scenario.sh`'s 300 s limit when the machine is busy.
- Player deaths don't scare pedestrians: `Died` carries no position.
- gen_map.py: phone booths go on the door side of a block, not the opposite side its comment says (`OPPOSITE[d]`).
- The 8-bit set must be regenerated (`python3 tools/gen_textures.py --8bit`) after any texture or atlas change; brick walls lose their brick pattern in 8-bit.
- Adding textures: `gen_textures.py --8bit` re-derives the palette from all textures, so every 8-bit file changes; pixelate only new images with the existing palette, or regenerate everything on purpose.

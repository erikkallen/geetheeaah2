# Backlog

Features waiting for a free agent. Top = next. When an agent finishes, the next item here is
handed to a new agent in its own worktree; it then moves to "In progress" with its branch.

Write each item as one line or a few: what it should do, and anything it must or mustn't
touch. An item that depends on unfinished work says so ("after feat/police").

## To do

- `feat/skids-and-tracks` (after `feat/car-anatomy`, which owns `vehicles.rs` and adds the wheel positions; a new `tracks.rs`): proper handbrake skids, and tyre marks.
  - Handbrake (Space, `HANDBRAKE_KEY`; it exists: it lowers grip to `handbrake_grip`): make it a real skid that you can steer: the back wheels lock and slide out, the car slows, and you can swing it round a corner. Drive-align must not work against it: no aligning while the handbrake is held or while the car slides sideways. Tune after the speed halving, so a skid is fun at the new speeds; numbers per vehicle in the defs.
  - Tyre marks: when a wheel slides sideways past a threshold (sharp corner, handbrake skid, hard braking), dark marks are left on the road under the wheels (positions from the car-anatomy wheel parts), as short segments that fade away after a while (e.g. 20 s; in the defs). Only on road, sidewalk and other hard ground; none on grass or water. Cap the number of marks (oldest go first) so long drifts cost nothing.
  - Works for every car, AI traffic too (they rarely slide); marks in the 8-bit look as well.
  - Tests: headless, within the test budget: a handbrake turn rotates the car further than a normal turn at the same speed; skidding leaves marks under the rear wheels, driving straight leaves none; marks fade and disappear; the cap holds.
- `feat/day-night` (after `feat/car-anatomy`): a day and night cycle: the sun moves and its light dims and colours, street lights and building windows light up at night, car headlights and tail lights come on, the HUD shows the time. Cycle length in the defs; a key or editor option to set the time.



## In progress

- `feat/police-station` (`tools/gen_map.py`, `assets/map.ron`, `tiles.png`, `shops.rs` for BUSTED, `police.rs` for dispatch): a police station in the city: its own building look (a blue-and-white front with a sign, 8-bit too), parking bays with police cars in front, a door.
  - BUSTED wakes you outside the police station instead of at the hospital (shops.rs `wake_at_hospital` handles `Busted` today; move that to the station).
  - Patrol cars and officers set out from the station when they are dispatched near it, and patrols that lose you drive back towards it (keep this simple; sim_area still decides what is simulated).
  - Walking in while wanted is a bad idea: officers there see you. Optionally a desk menu to pay off one star for money (like a bribe); keep it to a small menu if done.
  - A map-data test that the station exists, is reachable and has its bays; headless tests for BUSTED waking you there.
- `feat/car-anatomy` (`vehicles.rs`, `alarms.rs`, `defs.rs`, `assets/defs/vehicles.json` and the other vehicle defs, `tools/textures/cars.py`): every vehicle def describes where its parts are on its sprite, and the game uses it.
  - Lights: headlights, tail lights and indicators (and roof lights for police cars and ambulances), as positions relative to the car (length and width), read from where `tools/textures/*.py` draws them (ideally the texture generator writes or checks them, so sprite and defs can't drift apart).
  - Wheels: front and rear axle positions and track width, replacing or deriving `wheelbase`, so the car turns around the right point (rear-axle steering pivots on the real rear axle).
  - Light sprites: small glow quads at the light positions, children of the car, off by default; brake lights glow when braking, indicators can blink.
  - The car alarm blinks only the indicators and headlights (orange), not the whole car (the user's screenshot: the alarm turned the entire taxi orange because it sets the car material's `emissive`).
  - Police and ambulance roof lights flash while chasing or on a job.
  - Ready for day and night: headlights and tail lights can be switched on by `feat/day-night` later.
  - Tests: every vehicle def has its parts inside its sprite; the alarm changes only light sprites, never the car material; turning pivots on the rear axle.
- `feat/sound` (new `audio.rs`, `assets/sounds/`, a generator like `tools/gen_textures.py` or CC0 sounds with their licence noted): sound through `bevy_audio`.
  - Engine (pitch with speed), tyres when drifting, horn, crashes, explosions, gunshots and punches, footsteps, the car alarm, police and ambulance sirens, the phone ringing, dialog and menu clicks, MISSION PASSED / FAILED, WASTED / BUSTED.
  - Sounds come from the place they happen: louder close to the player, quieter far away (spatial audio or simple distance volume), and only in the simulated area.
  - Features send sound messages (an additive `Sound` event in events.rs) so audio.rs plays them; no feature plays audio itself.
  - Volume settings (master, effects; mute with a key), kept with the hints' seen file.
  - Off in tests and scenarios (no audio device on the headless screen); tests check that events ask for the right sounds.

## Done

- `docs/readme`: README brought up to date (islands, missions, shops, side jobs, controls, checks), a new screenshot and a map preview in `docs/`; pushed.
- `feat/ambulance-mission`: in an ambulance, C starts a shift: round n has n injured people at kerbs nearby; pick them up in any order and take them to the hospital before the timer runs out (each crash costs 4 s); pay grows per patient and round. New Lua functions `drop_off`, `crash_costs`, `hospital`, `spawn_patient`, and `wait_pick_up` takes a list. An ambulance hint.
- `feat/tutorial-hints`: 11 first-time hints (start, car, taxi, gun, wanted, busted, wasted, phone, shop menu, stamina, car alarm) in a box at the bottom; texts in `assets/defs/hints.json` with key names from the code's constants; H closes; seen list in `$XDG_DATA_HOME/geetheeaah2/hints_seen.json` (`HINTS_RESET=1` resets); off in tests and scenarios.
- `feat/lua-missions`: missions are Luau scripts (`mlua`, sandboxed) in `assets/missions/`: `<chain>_<n>_<name>.luau` is mission n of a chain (the phone rings for the next), any other script is a side job started with `Missions::start_side`; waits (`dialog`, `wait_steal`, `wait_deliver`, `wait_kill`, `wait_wanted`, `wait_until`, ...) are coroutine yields checked each frame; a script error fails the mission with file and line, never the game. Jake's missions and the taxi fares are scripts; `StepKind` and the JSON missions are gone.
- `feat/ambulances`: a dead pedestrian gets an ambulance after 3 s (at most 2 at once): it comes in at the edge of the simulated area out of view, drives to the body along the lanes (`traffic::Destination`), collects bodies within 3 cells and drives out; a body nobody reaches fades after 60 s; a stolen or wrecked ambulance drops its job; `assets/defs/ambulance.json`.
- `feat/car-alarms`: breaking into a parked car sets off its alarm 30% of the time (orange flashing, 12 s; `assets/defs/alarms.json`); every crime only counts when a cop sees it, also while wanted; an unseen crime sends the nearest patrol within 25 cells to search the scene for 20 s; a car you stole before is free to get back into; carjacking stays a crime when seen.
- `fix/mission-gaps`: `HurtBy` in damage.rs names who hurt a victim (the player for their car and cars they blew up); kill steps count only the player's kills; the delivered car is taken away.
- `fix/sim-area-cars`: cars turn round (K-turn) when every way on leaves the simulated area within a cell.
- `test/speed`: traffic path lookup by binary search (cheaper in the game too), lane test 40 -> 16 s, map tests share one load; the test run 27,925 -> 25,488 M instructions.
- `feat/island-group`: the square mainland ring is replaced by four islands with natural coasts around the city island (farms north, suburbs west and south, industry east), an isthmus and a causeway, four bridges, 8 islets; 156x156 cells. Crossings on the mainland were laid without their turn (the broken road): one `lay_road` now lays every road and crossing. Fences and railings block (invisible barrier posts). Map-data tests for continuous roads, complete junctions, crossings turned to match, reachability, island parts and blocking railings. `python3 tools/gen_map.py <png>` writes a preview.
- `feat/crowds`: 60 pedestrians kept in the simulated area around the player (far ones reused, new ones out of sight; `assets/defs/crowd.json`); `Died` has a position and the player's death scares people; panicking people stay in the area; sim_area tests 24 G -> 1.3 G instructions.
- `fix/player-name-shops`: the player's name in the HUD; keys typed on the character screen no longer reach the game; colour picker in the clothes shop; BUSTED wakes you at the hospital (no police building on the map), free.
- `feat/taxis`: yellow cars carry a taxi sign; C starts and stops taxi duty; a fare waves at a kerb 3-10 road cells away, gets in when you stop beside them, pays `20 + 4 x road cells` plus `2 x seconds left` at the marker; failures: out of time, taxi wrecked, you get out, the fare dies; built on the mission steps and arrow.
- `test/fast-checks`: 29 scenarios became headless tests in `src/checks/` (a shared `Game` harness: MinimalPlugins, every gameplay plugin, maps built in code); 6 screen scenarios left (smoke, hud, decorations, decorations-map, 8bit, character), `tools/scenario.sh all` about 11 s, `cargo test` (157 tests) about 2 s.
- `perf/sim-chunks`: only cars and people within 1 chunk (a 3x3 block, 48x48 cells) of the player are simulated (`Frozen` marker, `src/sim_area.rs`, `assets/defs/sim_area.json`); police while wanted, officers and the mission car always; an invisible edge keeps traffic and walkers in the area; test: 400 cars on a 160x160 map, at most 36 simulated.
- `fix/player-directions`: WASD/arrows walk up/left/down/right on screen (diagonals too), facing the way you walk; driving unchanged.
- `fix/dumpster-height`: 17 street and roof objects lowered (dumpster lift 0.15 -> 0.03) so their shadows sit under them; map regenerated (only lifts changed); a defs test guards it.
- `refactor/simple-traffic`: tile-based traffic AI: two lanes per road cell, random exit at junctions (no U-turns), one car per junction, brake for anything 2.5 cells ahead in the lane, pass a standing obstacle after 3 s (10 s for an AI car); AI cars never park; traffic.rs 1,215 -> 888 lines; traffic scenarios replaced by headless tests.
- `feat/drive-align`: not steering on a road eases the player's car back to the nearest tile direction (within 25 degrees, `align`/`align_angle` in vehicles.json); cars drive past lamp posts (`cars_pass` in objects.json).
- `feat/shops`: hospital (health $100, armour $300; after WASTED you wake up there and pay up to $250), gun shop (pistol, SMG, ammo; shotgun after Jake's third mission), clothes shop (new shirt or cap, -1 star); three city buildings with their own fronts and floor signs; prices in `assets/defs/shops.json`.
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

- Ambulance shift: a crash only shows as the timer dropping; the timer uses straight-line distance to the hospital; not yet played on the islands.
- Lua: the kerb helpers live in taxis.rs but missions.rs uses them; the taxi loop no longer waits 2 s between fares.
- Ambulances: not seen on screen yet; roof lights don't flash and there's no siren; dead officers are never collected; an ambulance on a job is despawned if the player moves away.
- Car alarms: the flashing has not been seen on screen; a cop arriving while the alarm still flashes doesn't make it count; no sound yet.
- A car the player crashes into until it burns isn't credited to them (crashes don't go through `Damage`). `decorations_stand_where_they_should` is at the 1,000 M test limit; map.ron loading (about 650 M) is most of every map test.
- Islands: suburbs are sparse (21 and 19 houses; houses need 3x3 plots), the farms have 2 farmsteads, wide channels show the clear colour instead of water tiles, the ring roads have short jogs; traffic, police and pedestrians not yet watched on the islands.
- A waiting taxi fare is an ordinary pedestrian that the crowd could move (held in place by taxis.rs every frame).
- The `hud` screen scenario passes as soon as the icons load, so its screenshot sometimes has no map or HUD yet.
- Instruction counts of tests with many threads (the `sim_area` tests) still vary by thousands of M between runs.
- Taxis: the taxi sign and the fare HUD have not been seen on screen; AI taxis don't pick up fares; for 2 s between fares the phone can ring.
- 8-bit: brick walls lose their brick pattern. Make 8-bit files only for new images (`tools/pixelate.py --new` or `<names>`), never regenerate the whole set.
- No check left for: a free parking bay existing, pickups bobbing and glowing, the HUD weapon-bar textures themselves.
- Not yet seen on screen: the new traffic AI, walking by direction, drive-align feel (`align` 1.0 per cell, 25 degrees) and lamp posts. Police switching `CarAi` on and off with the wanted level has no test.
- The editor tile palette shows 256 slots, mostly empty magenta.
- 8-bit beige gravel looks grey-green (no beige in the palette).
- `find_bay` scans every bay on the map; `run_over` and the officer loop are still full scans (not hot spots yet).

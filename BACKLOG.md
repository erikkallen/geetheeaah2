# Backlog

Features waiting for a free agent. Top = next. When an agent finishes, the next item here is
handed to a new agent in its own worktree; it then moves to "In progress" with its branch.

Write each item as one line or a few: what it should do, and anything it must or mustn't
touch. An item that depends on unfinished work says so ("after feat/police").

## To do

- `feat/tutorial-hints` (new `hints.rs`, its own defs/text file): short hints that explain the keys and rules the first time something happens, then never again.
  - A small hint box (bottom of the screen, a few seconds, or until a key is pressed) with the text and the keys, e.g. "Taxi: press C to start taxi duty. Stop next to a waving person to pick them up."
  - First times to cover (at least): play starts (walk WASD/arrows, run Shift, jump Space, E to get into a car); first car (drive, brake, E to get out); first taxi (C, fares); first ambulance (later: its duty key); first gun picked up (fire, weapon bar 1-9, Z/X, mouse wheel); first wanted star (cops must see you, unseen crimes draw patrols, how stars drop); first BUSTED (you lose your weapon and stars, wake up at the hospital); first WASTED (hospital, the fee); first phone ringing (walk up to answer); first shop or garage sign (Up/Down, Enter, Esc); first time stamina runs out; first car alarm.
  - Each hint shows once; which ones were seen is kept in a small file in the user's data folder (so not again next time you play), with a way to reset (e.g. an option or deleting the file). Scenarios and tests never show hints unless they ask to.
  - Hint texts live in a data file, so they are easy to change; key names come from the same constants the code uses, so a hint can't name the wrong key.
  - Hints never pause play or block input (except they may be closed with a key).
  - Tests: headless, within the test budget: a first-time event shows its hint once; a second time shows nothing; a seen-list on disk suppresses it; hints are off in tests by default.
- `feat/ambulance-mission` (after `feat/lua-missions` and `feat/ambulances`): an ambulance side mission, written as a Lua mission script.
  - In an ambulance (stolen or your own), a key starts and stops duty, like taxi duty (C); the objective line and arrow guide you.
  - An injured person lies somewhere nearby (alive, not a body): drive there, stop beside them, they are loaded; take them to the hospital (shops.rs knows it) before the timer runs out. Rough driving (crashes) costs time or hurts the patient.
  - Levels: each round adds one more patient (pick up several before driving to the hospital); the pay grows per patient and level. A wrecked ambulance, getting out, or time running out ends the shift.
  - Tests: headless, within the test budget: one round completed, and each way to fail.


- `docs/readme` (last, once everything above is merged): update README.md (features, controls, the islands, missions in Lua, how to test: `cargo test`, `tools/scenario.sh`, `tools/test-times.sh`), take a new `docs/screenshot.png` (and maybe a map preview from `python3 tools/gen_map.py <png>`), then commit and push `main` to origin (the user asked for the push).

## In progress

- `feat/lua-missions` (after `fix/mission-gaps`, which also changes `missions.rs`): missions as Luau scripts through the `mlua` crate (feature `luau`, built from source), instead of fixed step kinds in JSON.
  - A mission is a script in `assets/missions/*.luau` that reads top to bottom; waiting is a coroutine (`wait_until(...)`, `wait_steal(...)`, `wait_deliver(...)`), resumed by the game each frame.
  - Game functions for scripts: dialog, objective line and arrow target, goto, steal, deliver, kill, lose wanted, timers, reward, unlock, player name, nearest garage/phone, spawn a car or person. Sandboxed: scripts reach only these.
  - Data stays data: dialog text, prices and car values may stay in JSON/tables next to the script.
  - Rewrite Jake's three missions and the taxi fares as scripts; remove the old `StepKind` machinery once nothing uses it.
  - Errors show the script name and line; a broken script fails the mission, not the game.
  - Tests: a headless test runs every mission script to the end with scripted events (within the test budget in AGENTS.md), plus tests for waiting, failure and errors.
- `feat/ambulances` (new `ambulance.rs`, an ambulance vehicle in its own defs file and texture group; after `fix/sim-area-cars`, which changes `traffic.rs`): dead bodies get cleaned up.
  - An ambulance (new vehicle: white with a red cross and roof lights, plus its 8-bit version) is sent for a body in the simulated area: it drives there along the lanes like traffic, stops next to the body, the body is taken away, and the ambulance drives off and leaves the area.
  - One ambulance can collect several bodies close together. A body nobody collects (none can reach it, or it is far from the player) fades away after a while anyway (say 60 s; in the defs).
  - The player can steal an ambulance (like any car). Police and mission targets are left alone.
  - Tests: headless, within the test budget: an ambulance arrives and the body is gone; an unreachable body fades out.
- `feat/car-alarms` (`player.rs`, a new `alarms.rs`, its own defs file): stealing a car doesn't always make you wanted. Today every time you get into a car sends `CrimeKind::CarTheft` (player.rs, near line 346), even for a car you stole before.
  - Parked cars: when you break in, there's a chance (in the defs, e.g. 30%) the car alarm goes off: the car flashes its lights (and a sound once there is audio) for a while. Only an alarm is a crime, and like other crimes it only raises the wanted level when a cop sees it (police.rs `witnessed`). No alarm, or no cop seeing it: no wanted level.
  - Only the first steal counts: a car you have stolen before (a `Stolen` marker) never sends a crime when you get back in, alarm or not.
  - Every crime (car alarm, carjacking, assault, murder, shooting) only counts when a cop sees it, also when you are already wanted. Today, once wanted, every crime counts even unseen and is reported where it happened (police.rs); drop that.
  - Unseen crimes do draw the police: the nearest patrol car (and officers on foot nearby) heads for the crime scene and looks around there for a while, so lingering near it is risky. This doesn't raise the wanted level or tell them where you are; only seeing you does.
  - Tests: headless, within the test budget: no alarm = no crime; alarm with no cop near = not wanted; alarm seen by a cop = wanted 1; getting back into your stolen car = nothing; carjacking seen by a cop = crime, unseen = nothing (also while wanted).

## Done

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

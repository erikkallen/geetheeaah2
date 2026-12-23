# Backlog

Features waiting for a free agent. Top = next. When an agent finishes, the next item here is
handed to a new agent in its own worktree; it then moves to "In progress" with its branch.

Write each item as one line or a few: what it should do, and anything it must or mustn't
touch. An item that depends on unfinished work says so ("after feat/police").

## To do

- `feat/roadblocks` (after `fix/traffic-issues`): **police road blocks from 3 stars**: barriers and police cars across the road ahead of you, which you can knock over or push through but which slow you down; gone when the stars drop.
- `feat/harder-missions` (after `feat/people-get-in` and `fix/map-issues`): **harder missions**: the garage to bring a car to is never on the same block but a good drive away; tighter times and more trouble on the way in Jake's and Lola's missions.
- `feat/bank-heist` (after `feat/roadblocks` and `feat/harder-missions`): **bank heists** as missions: pick up the crew (they get in), drive to the bank, they rob it and come back with the money, then 3 stars at once and road blocks; lose the police and drop everyone off. Needs a bank on the map.
- `feat/hit-missions` (after `feat/harder-missions`): **missions to kill someone**, with armed guards around the target who shoot back.

## In progress

- The known issues below, all of them, split by files (the list is cleaned up as branches merge):
  - `feat/people-get-in`: people picked up walk to the car and get in; menus (look kept, unsaved-map warning), missions and taxi/ambulance job issues, screen scenario timing, README.
  - `fix/sound-issues`: `audio.rs`: screech rule, traffic engines, panning, pausing, menu clicks.
  - `fix/traffic-issues`: `traffic.rs`, `vehicles.rs`, `car_lights.rs`, `police.rs`, `ambulance.rs`, `alarms.rs`, `parking.rs`, `damage.rs`.
  - `fix/map-issues`: `tools/gen_map.py`, map data and its tests.
  - `fix/look-issues`: textures, 8-bit set, `shapes.rs`, `daynight.rs`, `guidance.rs`, the editor palette.

- `feat/big-weapons`: **missile launcher, molotov cocktail and grenades**, hidden in places that are hard to reach (placed on the map after `fix/map-issues`).
- `feat/church-saving` (session "3D sprites for top-down game"): **save at a church**: step on the `church` mat to save, but not during a mission or a side job; "continue" on the title screen; `src/save.rs`. Not merged until the user has played it and says so.
- After `fix/map-issues` (same session, which then owns `tools/gen_map.py`): **New York**, a new area on the same map reached by ferry: downtown in the 80s, run-down and gloomy. Not merged until the user has played it and says so.

## Done

- `feat/3d-rest`: every vehicle, people (walking, riding, lying, dead; the player with their own build), map objects and boats are low-poly 3D shapes with their sprites laid over them (`src/shapes.rs`); car lights are lit lamps with light on the road, street lights real spot lights; `cars-3d`, `riders` and `decorations` show them.
- `feat/3d-cars`: the regular car is a low-poly body with its sprite laid over it from above (`src/shapes.rs`, `"shape": "saloon"` in `vehicles.json`); lights, dents, flames and the taxi sign sit on the body; `cars-3d` screen scenario.
- `feat/title-screen`: the game starts on a title screen (play, choose player, map editor, quit) over the live map; Escape in play opens a pause menu; F5 still switches between play and the editor; `--play` and `--editor` skip the title; the character screen opens from the title (`src/menu.rs`, `AppState::Title`); `menu` screen scenario.
- `feat/mission-phones`: a mission names its phone (`rings_at("harbour")`, names and rough spots in `assets/defs/missions.json`), every chain with a mission waiting rings at once; Jake cyan, Lola pink (`callers` in the same file) on their phone's ring, arrow and dialog name; an arrow per ringing phone; arrows stand beside the player and glide over to the target once it's close; `arrows` screen scenario.
- `feat/churches`: three white churches with a pink gable roof and a neon cross on the tower: a city park (33, 38), the north island (13, -13) and the south island (37, 71); a `church` mat (`assets/defs/churches.json`) in the room behind each door is the spot for saving later, `Map::way_out(mat)` gives the direction out; nothing happens on it yet.
- `feat/brake-lights`: brake lights are a big soft red glow with a white-hot middle, clear by day and night; the handbrake lights them too; they stay on 0.25 s after braking so an AI driver's dab shows; `brake-lights` screen scenario.
- `feat/rotating-pickups`: every pickup (map items, pills, dropped money) turns clockwise, about 4 s a turn (`TURN_SPEED` in `pickups.rs`), on top of the bob and glow; the map keeps its angle, but the editor no longer shows it.
- `fix/car-feel`: AI motorbikes show their rider (a pedestrian look; police an officer); crashes count from 1.0 cells/s (was 0.5), small flame at 4-5 hits, big flame and boom at 8 (was 6), police rams from 1.5; quicker and tighter steering (car steer_speed 8 -> 12, max_steer 0.466 -> 0.52; 0.5 s at top speed turns 55 degrees instead of 47).
- `feat/more-missions`: Lola of the Pink Flamingo, a second chain that takes turns with Jake's on the phone: (1) steal her ex's one white sports car, (2) drive her singer Candy to the club, (3) deliver four packages to marked people, (4) steal Big Sal's ice-cream truck and sell from it; new Lua functions `wait_enter`, `wait_hand_over`, `mark`/`unmark`; a "marked job" hint.
- `fix/slide-around`: the body is a circle that slides round objects (pushed to the edge of their circle), along walls and round corners, in sub-steps so nothing is passed at speed; one shared `common::slide` for the player, pedestrians and officers; the headless harness seeds `Rng`, which fixes a 1% flaky police test.
- `feat/traffic-density`: `keep_traffic` keeps moving AI traffic around the player everywhere (target 24, at most one per 6 road cells; far cars reused, new ones out of view facing in; a weighted mix with more taxis; `assets/defs/traffic.json`); AI cars may steer past the player's full lock and follow the lane tighter: on a test grid, cars stuck over 3 s went from 14 to 7 of 56.
- `feat/miami-look` (another session): a Miami / 80s restyle of every texture with one shared palette for both looks (`tools/textures/_palette.py`), redrawn walls, shops, cars and palms, beach umbrellas, 6 new cars, 9 pedestrian looks, neon glowing in its own colour at night, a turquoise sea through the day.
- `feat/editor-time`: a time-of-day slider, play/pause and dawn/noon/dusk/midnight buttons in the editor panel; N skips an hour in the editor too; the time carries into play and back.
- `fix/island-roads`: the industry warehouse filled its lot's bounding box, burying 14 road cells and leaving 5 blind ends; warehouses, platforms, containers and cranes now stay inside their lot; gen_map.py asserts no road under a building and room to turn at every dead end; the map test checks the same.
- `fix/foot-speeds`: everything on foot 2/3 as fast (run 1.0, walk 0.53, officers = walk, fleeing 0.9), so every vehicle beats a runner (a test reads the defs: max_speed > 1.1 x run); stamina drains 5/s (20 s of running).
- `feat/day-night`: a 12-minute day (`assets/defs/daynight.json`, starts at 11:00, which looks exactly like before); sun, ambient light and sea change through dawn, day, dusk and night (dark blue, playable); the sun turns through the day without moving the noon shadows; at night car lights come on, windows glow (an emissive mask on the map material, 8-bit too) and 249 street lights cast pools of light; the clock in the HUD; N skips an hour, `TIME_OF_DAY=22` sets the start; a "Night falls" hint.
- `feat/skids-and-tracks`: a handbrake skid you can steer (the back locks and swings out, turns 2x, slows 1.2 cells/s^2); tyre marks under the wheels when sliding, cornering hard or braking hard, only on hard ground, dark for 10 s then fading by 20 s, at most 300 (one draw call); drive-align 3.5 per cell within 35 degrees and never during a skid; camera zoom retuned for the halved speeds; `vehicles::Tyres` and `tracks::marking` for sound.
- `feat/sound`: 19 sounds generated by `tools/gen_sounds.py` (stdlib synthesis, ogg via ffmpeg): engine (pitch with speed), tyres, horn (Q), alarm, police and ambulance sirens, phone, crash, explosion, gunshot, punch, steps, knock, door, menu clicks, PASSED/FAILED, WASTED/BUSTED. `audio.rs` only reads existing events and components; volume falls off over 14 cells, at most 12 at once; M mutes, -/= volume, kept in `$XDG_DATA_HOME/geetheeaah2/sound.json`; off in tests and scenarios (`SOUND=1` turns it on).
- `feat/car-anatomy`: every vehicle half as fast (car 1.75, sports 2.75, truck 1.15, police 2.125; taxi and ambulance timers doubled); `parts` in the vehicle defs (lights and axles in sprite pixels, checked against the sprites); cars turn on their rear axle (turning circles kept); `car_lights.rs`: brake lights, indicators, police and ambulance roof lights, the alarm blinks only the lights; `LightsOn` for day and night later.
- `feat/police-station`: a police station in the city (block (6, 3), door onto x = 30; a white front with a blue POLICE sign, two police cars in its bays); BUSTED wakes you outside it (WASTED still at the hospital); new police cars set out from it when it is near; searching cars sometimes head back to it; a desk pays off a star for $500, and the desk officer sees you if you walk in wanted.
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

- Screen scenarios: a screenshot is now and then taken before the world is drawn (seen once in 7 runs of `decorations`: only HUD and clear colour); `wrap_up` in `scenario.rs` accepts any second colour, and the HUD is one.
- Menus: no click sounds; the chosen player look isn't kept between runs; Quit doesn't warn about unsaved map edits; nobody has checked that sound stops while paused.
- A phone's ring looks duller than its arrow and sits a little beside the phone near the edge of the screen.
- Churches: none on the west and east islands (no free plot in the west without removing houses).
- Brake lights: AI cars standing in a queue show none (no pedal pressed at a standstill), nor does stopping with the gas while rolling backwards.
- Bike riders use the standing walk frame, not a seated sprite with legs on the footpegs.
- Lola: nothing reads the `garage:lola` unlock yet; delivery recipients wave like taxi fares; Candy has no look of her own; the club and delivery spots are random kerbs (no club building on the map).
- The city has 15 dead-end road stubs (with room to turn); joining them into loops would change the city layout.
- Day and night: no key to go back in time; see-through buildings get no window glow; the window-tile list and lamp-head positions are copied tables (update them if the atlas or lamp sprites change); street-light pools don't light cars or people.
- audio.rs screeches the tyres on its own rule (over 1.2 cells/s sideways); it should use `tracks::marking`, so sharp corners and hard braking screech too. Tyre marks may look faint (width 0.035, opacity 0.75 in tracks.json).
- Sound: traffic cars have no engine sound; no left/right panning; sound doesn't pause with a dialog.
- AI cars only blink while steering hard, not before a turn. `parts.track` is unused. Lamp children exist for parked cars too.
- Police station: no visible officers inside (the desk officer has no sprite); patrol cars don't drive back to it.
- Ambulance shift: a crash only shows as the timer dropping; the timer uses straight-line distance to the hospital.
- Lua: the kerb helpers live in taxis.rs but missions.rs uses them; the taxi loop no longer waits 2 s between fares.
- Ambulances: dead officers are never collected; an ambulance on a job is despawned if the player moves away.
- Car alarms: a cop arriving while the alarm still flashes doesn't make it count.
- A car the player crashes into until it burns isn't credited to them (crashes don't go through `Damage`). `decorations_stand_where_they_should` is at the 1,000 M test limit; map.ron loading (about 650 M) is most of every map test.
- Islands: suburbs are sparse (21 and 19 houses; houses need 3x3 plots), the farms have 2 farmsteads, wide channels show the clear colour instead of water tiles, the ring roads have short jogs.
- A waiting taxi fare is an ordinary pedestrian that the crowd could move (held in place by taxis.rs every frame).
- The `hud` screen scenario passes as soon as the icons load, so its screenshot sometimes has no map or HUD yet.
- Instruction counts of tests with many threads (the `sim_area` tests) still vary by thousands of M between runs.
- Taxis: AI taxis don't pick up fares (the user: not important, leave it if it's hard); for 2 s between fares the phone can ring.
- 8-bit: brick walls lose their brick pattern. Make 8-bit files only for new images (`tools/pixelate.py --new` or `<names>`), never regenerate the whole set.
- No check left for: a free parking bay existing, pickups bobbing and glowing, the HUD weapon-bar textures themselves.
- Police switching `CarAi` on and off with the wanted level has no test.
- The editor tile palette shows 256 slots, mostly empty magenta.
- 8-bit beige gravel looks grey-green (no beige in the palette).
- `find_bay` scans every bay on the map; `run_over` and the officer loop are still full scans (not hot spots yet).

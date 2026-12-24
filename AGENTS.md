# Working on geetheeaah2 with several people or agents at once

A top-down 2.5D city game in Rust/Bevy 0.20: a block map with an in-game editor (F5 switches between them; `cargo run -- --play` or `--editor` skips the title screen).
The code is split so features can be built in parallel without editing each other's files.

## Layout

- `src/main.rs`: app setup and the list of feature plugins (one line each).
- `src/schedule.rs`: the stages every frame runs through, in order: Input, Ai, Movement, Combat, Damage, Deaths, Effects, Presentation. Also registers the events and shared resources.
- `src/events.rs`: how features talk: `Damage`, `Died`, `Exploded`, `ShotFired`, `Crime`.
- `src/common.rs`: shared components and helpers: `Player`, `Car`, `Pedestrian`, `Health`, `Armor`, `Money`, `Walk`, `Driving`, `Wanted`, `Weapon`, `Rng`, collision helpers.
- Missions: Luau scripts in `assets/missions/` run by `src/script.rs` and `src/missions.rs`. `<chain>_<n>_<name>.luau` is mission n of a chain; any other script is a side job a feature starts with `Missions::start_side`. How to write a mission, every game function, and how to add one: **`docs/missions.md`**. A new Lua function also goes in that document's tables.
- `src/sim_area.rs`: which cars and people are simulated (`Frozen` for those far from the player); systems that move things skip `Frozen`.
- `src/weather.rs`: rain and snow where the level has a `weather::Climate` (numbers: `assets/defs/weather.json`); other features only read `weather::Effects` (grip, hurry, grey). `WEATHER=rain` or `snow` tries it out anywhere.
- `src/grid.rs`: a per-cell grid of points for nearby lookups (cars near a car), built per frame by the systems that need it.
- Features, each a plugin in its own file: `vehicles.rs`, `traffic.rs`, `pedestrians.rs`, `world.rs`, `camera.rs`, `pickups.rs` (items to pick up, money).
- `src/shapes.rs`: 3D shapes for vehicles (`"shape"` in the vehicle def, `extends` inherits it), people (`walker`, `lying`) and map objects (`object`, by sprite name; one not listed there is a flat sprite). The sprite is laid over the shape from above, so a new texture must keep its parts where the shape expects them.
- Map and editor: `map.rs` (blocks, mesh, picking, ground heights), `editor.rs`, `sprite.rs`.
- Data: `assets/defs/*.json`, all merged at startup. One file per feature (`vehicles.json`, `objects.json`, later `weapons.json`); an entry may `extends` another in the same section. The same entry name in two files is an error.
- Textures: `tools/gen_textures.py` runs the groups in `tools/textures/<group>.py`. The 8-bit look (`graphics.rs`, F8) swaps the pixels of every loaded `textures/x.png` and `tiles.png` for those of `textures_8bit/x.png` / `tiles_8bit.png`: keep loading textures by those paths, and after adding or changing a texture or the atlas run `python3 tools/gen_textures.py --8bit` (or `tools/pixelate.py`) so the 8-bit set matches (same file names and sizes).
- Map: `tools/gen_map.py` writes `assets/map.ron` and `assets/tiles.png`, and runs `tools/newyork.py`, which writes `assets/newyork.ron`. One owner at a time.
- New York (`newyork.rs`, reached by `ferry.rs`): on the same map as the city once the game runs, north-east of it; `newyork::there(x, z)` tells which side something is on. Looking up "the" garage, hospital or station? Take the nearest, or the ones on the player's side. `FERRY=1 cargo run` runs the ferry without its mission.

## Rules

1. **New feature = new file.** Write a plugin, put its systems in a stage (`.in_set(Stage::Combat)`) and add one line to `main.rs`. Don't add systems to another feature's plugin.
2. **Talk through events, not calls.** To hurt something, send `Damage`; to react to a death, read `Died`; for the police, send `Crime`. Need a new kind of event? Add it to `events.rs` and register it in `schedule.rs`.
3. **Shared files only grow.** `common.rs`, `events.rs`, `schedule.rs` and `main.rs`: add things, don't rename, move or change existing ones without agreeing first. Keep such edits small and commit them on their own, quickly, so others can rebase onto them.
4. **Health is generic.** Anything that can be hurt has `Health`; damage.rs applies `Damage`; the feature that owns the victim decides what 0 means (pedestrians die, the player respawns, cars burn).
5. **Textures:** a new group goes at the end of `GROUPS` in `tools/gen_textures.py` and uses its own `random.Random(seed)`. The groups up to "coast" share the old random sequence: don't reorder them, and don't make them draw more random numbers. Every existing image must stay byte-identical: compare md5sums before and after. The look is 80s Miami: draw with the colours in `tools/textures/_palette.py` (the generator pulls everything towards them, and the 8-bit set uses exactly these, so changing one repaints the game). Details at least 4 px wide, on multiples of 4, survive the 8-bit look. `PANE*` and `TUBE_*` glow at night on walls (`daynight.rs`): only for window glass and neon.
6. **Data files:** add your own `assets/defs/<feature>.json` rather than editing someone else's.

## Owners right now

Update this list when you start or finish something; one owner per file.

- (nobody): every feature file.
- Shared files (`main.rs`, `common.rs`, `events.rs`, `schedule.rs`, `defs.rs`, `tools/gen_textures.py`): small additions by anyone, per the rules above.

## Branches and checks

**Tests must take seconds, not minutes.** **Test budget, in CPU instructions** (they don't depend on how busy the machine is; `tools/test-times.sh` measures them with `perf`): at most 950 M instructions per test, and the total grows with the game: a new feature may add up to 500 M, a big one (a new map area, a mission chain with its own systems) up to 1,000 M, a fix up to 100 M. The total was 18,000 M on 24 December 2026; past 40,000 M, or once `cargo test` runs longer than 5 s on a quiet machine, trim the old tests first. Not counting the binary's start-up (about 55 M, which `tools/test-times.sh` subtracts per test). `tools/scenario.sh all` stays under 20 s. Load `assets/map.ron` once and share it between tests (a `std::sync::OnceLock` in `src/checks/`; loading costs about 900 M), use tiny maps built in code wherever you can, and step as few frames as the check needs. Report the total from `tools/test-times.sh` before and after your change; a merge that adds more than its share gets sent back. Don't run a simulation to check something you can compute:
1. Pure logic (timers, stamina, lanes, ammo, damage counts, mission steps): a unit test next to the code (`#[cfg(test)]`).
2. Systems working together (chases, busted, traffic moving, crashes): a headless test in `cargo test`, using a Bevy `App` with `MinimalPlugins`, only the plugins needed, a tiny map built in code, a fixed timestep and `app.update()` in a loop. No window, GPU or asset loading. Each test well under a second.
3. A real scenario (`tools/scenario.sh`) only for what needs the screen: textures, the 8-bit look, HUD/UI with a screenshot, things being drawn, plus `smoke`. A few seconds of game time at most; start from the state you want to check (e.g. stamina nearly empty), never wait for it to build up.

- Don't use `git stash`: stashes are shared by every worktree, so another agent's pop can take yours. Commit work in progress on your branch instead.
- Work in your own git worktree on a branch `<type>/<short-name>` (for example `feat/shooting`, `fix/traffic-lanes`); worktree directory = branch name.
- **Small fixes** (a few lines, no new feature): don't make a new worktree, its empty `target/` means recompiling Bevy. Use the permanent one, `../geetheeaah2-worktrees/quick`: if `git status` there is clean and its HEAD is detached (nobody is using it), run `git switch -c fix/<short-name> main`, and `git switch --detach main` once merged, which frees it for the next one. Never delete it or its `target/`. In use? Make a normal worktree. Run the checks below once, after the change.
- Merge into `main` in small pieces and rebase often; shared-file changes first and on their own.
- Before you merge: `cargo build` without warnings, `cargo test`, and `tools/scenario.sh smoke` must PASS (`tools/scenario.sh all` runs the screen scenarios, under a minute together).
- Headless tests: `src/checks/` (one file per area) has the harness, `checks::Game` (its schedules run on one thread, which is much cheaper): `Game::new(map)` is play mode with every gameplay plugin, nothing random spawned, a fixed 1/60 s step, no window, GPU or textures. Maps are built in code (`checks::maps::plain()`, `strip(len)`, `ground(w, d)`, `paint`, `wall`). Then `game.car(sprite, pos, angle, parked)`, `game.pedestrian(pos)`, `game.place(pos)` (the player), `game.drive(Some(car))`, `game.object(preset, pos)` (a pickup or decoration), `game.press`/`release`/`tap(key)`, `game.frames(n)`, `game.seconds(s)`, `game.until(s, |g| done)`, `game.record::<Message>()` and `game.seen::<Message>()`; `game.res`, `get`, `get_mut`, `has`, `all` reach into the world. `Game::build(map, spawn, |app| ...)` adds more plugins (the HUD, the character screen). Set the state you want to check directly (`Wanted`, `Health`, `police::set_unseen`) instead of waiting for it. Checks on the generated map's data (bays, decorations, pickups, areas) are plain tests in `checks/map_data.rs`. Look at the existing files for examples; a feature that needs a private item adds a small `#[cfg(test)]` helper (like `police::test_officer`, `editor::test_editor`).
- Screen scenarios (`tools/scenario.sh <name>...`): run the game on a virtual Wayland screen (headless weston), so no window appears and several agents can test at once; use it instead of plain `SCENARIO=... cargo run`. Each prints PASS/FAIL and the real seconds it took, saves `target/scenario-<name>.png`, exit code 1 on FAIL. Scenarios run as fast as frames can be drawn (game time moves 1/60 s per frame, as at 60 fps); `SCENARIO_REALTIME=1` runs at normal speed. Asset loading is real time: finish as soon as the textures you screenshot are loaded, never after a fixed wait. Kept: `smoke`, `8bit`, `hud`, `decorations`, `decorations-map`, `character`, `menu`, `arrows`, `brake-lights`, `cars-3d`, `newyork`; `perf`, `perf-big` and `perf-town` are measurements (not in `all`). Add a scenario only for what needs the screen; a test map for one goes in `TEST_MAPS` (`assets/maps/test/`, made by `tools/gen_test_maps.py`).
- Unit-test pure logic next to it (`#[cfg(test)]`); `common::tests::car_at` builds a test car.

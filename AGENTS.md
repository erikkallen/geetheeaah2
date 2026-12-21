# Working on geetheeaah2 with several people or agents at once

A top-down 2.5D city game in Rust/Bevy 0.20: a block map with an in-game editor (F5 plays it).
The code is split so features can be built in parallel without editing each other's files.

## Layout

- `src/main.rs`: app setup and the list of feature plugins (one line each).
- `src/schedule.rs`: the stages every frame runs through, in order: Input, Ai, Movement, Combat, Damage, Deaths, Effects, Presentation. Also registers the events and shared resources.
- `src/events.rs`: how features talk: `Damage`, `Died`, `Exploded`, `ShotFired`, `Crime`.
- `src/common.rs`: shared components and helpers: `Player`, `Car`, `Pedestrian`, `Health`, `Armor`, `Money`, `Walk`, `Driving`, `Wanted`, `Weapon`, `Rng`, collision helpers.
- Features, each a plugin in its own file: `player.rs`, `vehicles.rs`, `traffic.rs`, `pedestrians.rs`, `world.rs`, `camera.rs`, `pickups.rs` (items to pick up, money).
- Map and editor: `map.rs` (blocks, mesh, picking, ground heights), `editor.rs`, `sprite.rs`.
- Data: `assets/defs/*.json`, all merged at startup. One file per feature (`vehicles.json`, `objects.json`, later `weapons.json`); an entry may `extends` another in the same section. The same entry name in two files is an error.
- Textures: `tools/gen_textures.py` runs the groups in `tools/textures/<group>.py`.
- Map: `tools/gen_map.py` writes `assets/map.ron` and `assets/tiles.png`. One owner at a time.

## Rules

1. **New feature = new file.** Write a plugin, put its systems in a stage (`.in_set(Stage::Combat)`) and add one line to `main.rs`. Don't add systems to another feature's plugin.
2. **Talk through events, not calls.** To hurt something, send `Damage`; to react to a death, read `Died`; for the police, send `Crime`. Need a new kind of event? Add it to `events.rs` and register it in `schedule.rs`.
3. **Shared files only grow.** `common.rs`, `events.rs`, `schedule.rs` and `main.rs`: add things, don't rename, move or change existing ones without agreeing first. Keep such edits small and commit them on their own, quickly, so others can rebase onto them.
4. **Health is generic.** Anything that can be hurt has `Health`; damage.rs applies `Damage`; the feature that owns the victim decides what 0 means (pedestrians die, the player respawns, cars burn).
5. **Textures:** a new group goes at the end of `GROUPS` in `tools/gen_textures.py` and uses its own `random.Random(seed)`. The groups up to "coast" share the old random sequence: don't reorder them, and don't make them draw more random numbers. Every existing image must stay byte-identical: compare md5sums before and after.
6. **Data files:** add your own `assets/defs/<feature>.json` rather than editing someone else's.

## Owners right now

Update this list when you start or finish something; one owner per file.

- `feat/test-maps`: `scenario.rs`, `pedestrians.rs`, `vehicles.rs`, `assets/maps/test/` (new).
- `feat/garage`: `garage.rs` (new), `damage.rs`, `hud.rs`, `editor.rs`, `assets/defs/garage.json` (new), `tools/textures/garage.py` (new), `tools/gen_map.py`, `assets/map.ron`.
- `feat/parking-ai`: `traffic.rs`, `parking.rs`.
- (nobody): `police.rs`, `player.rs`, `world.rs`, `camera.rs`, `melee.rs`, `weapons.rs`, `pickups.rs`, `map.rs`.
- Shared files (`main.rs`, `common.rs`, `events.rs`, `schedule.rs`, `defs.rs`, `tools/gen_textures.py`): small additions by anyone, per the rules above. `scenario.rs` is owned by `feat/test-maps` right now: others may still add their own scenario at the end of it.

## Branches and checks

- Work in your own git worktree on a branch `<type>/<short-name>` (for example `feat/shooting`, `fix/traffic-lanes`); worktree directory = branch name.
- Merge into `main` in small pieces and rebase often; shared-file changes first and on their own.
- Before you merge: `cargo build` without warnings, `cargo test`, and `tools/scenario.sh smoke` must PASS (`tools/scenario.sh all` runs every scenario). The script runs the game on a virtual Wayland screen (headless weston), so no window appears and several agents can test at once; use it instead of plain `SCENARIO=... cargo run`. Scenarios run as fast as frames can be drawn (no frame cap, game time moves 1/60 s per frame, so the game behaves exactly as at 60 fps); `SCENARIO_REALTIME=1` runs at normal speed, e.g. to rule out a timing difference. Asset loading is still real time: wait for textures to load before a screenshot. Add a scenario for your feature in `src/scenario.rs` (`SCENARIO=<name> cargo run`; prints PASS/FAIL, saves `target/scenario-<name>.png`, exit code 1 on FAIL). See `SCENARIOS` in `src/scenario.rs` for the ones available. A scenario that tests one feature should run on a small test map (`TEST_MAPS` in `src/scenario.rs`; maps in `assets/maps/test/`, made by `tools/gen_test_maps.py`) with nothing random spawned (`common::SpawnSettings`), and place the people and cars it needs with `pedestrians::spawn_pedestrian` and `vehicles::spawn_car`; whole-city checks stay on the island. Finish as soon as the checks pass rather than after a fixed wait.
- Unit-test pure logic next to it (`#[cfg(test)]`); `common::tests::car_at` builds a test car.

# geetheeaah2

A top-down 2.5D city game in Rust and [Bevy](https://bevyengine.org) 0.20, in the spirit of the
early top-down crime games, with an 80s Miami look: walk around a group of islands, take cars,
drive, do jobs and deal with the consequences. Cars, people, boats and street furniture are
low-poly 3D models under a camera that looks straight down. It comes with an in-game map editor;
F5 switches between the map you're editing and playing it.

![The game from above: a park with a pond, a hotel roof by the beach, cars, people and two ringing phones](docs/screenshot.png)

## What's in it

- **A block map with real height.** Boxes with four corner heights for slopes, ramps and hills,
  per-face textures that can be rotated and flipped, and see-through pixels. Rendered in 3D seen
  from above, so buildings lean out as you drive past.
- **Everything on it is 3D too:** vehicles, people (walking, riding, knocked down), trees, lamp
  posts, benches, boats: low-poly shapes with their pixel-art sprites laid over them, casting
  shadows.
- **An in-game editor** to build and paint the map, place objects (trees, street lights,
  decorations, pickups), set road traffic directions and paint parking bays.
- **On foot:** walk, run, jump onto cars, punch people, pick up guns and shoot. You slide round
  posts, bins and corners instead of getting stuck. The building you're in turns see-through.
  Swim near land (Shift is faster, on stamina), but stay out of the dark, deep water: a shark
  circles you there and eats you if you don't turn back.
- **Cars, trucks and motorbikes,** always faster than a runner, each with its own handling:
  rear-axle steering, handbrake skids that leave tyre marks, brake lights and indicators,
  collisions, damage, fire and explosions that leave burnt-out wrecks. In the water a car
  sinks in 3 seconds: get out in time, or drown.
- **An island group:** a city island in the middle (with a bank and a
  nightclub by the marina), with farms, suburbs and an industrial port on
  four islands around it, joined by bridges, an isthmus and a causeway.
- **New York, level 2:** a grey, run-down city from the 80s on a map of its own, with its own
  hospital, gun shop, police station and church. Jake's fourth mission takes you there by ferry;
  from then on it goes back and forth ($50 out, free back). Your money and your look come along;
  cars stay behind, and each city keeps the guns and armour you had there.
  Ten missions of its own from three callers: Moe, who runs a cab company, Odette, who wants
  her club back, and Quill, a detective nobody at the precinct talks to. Moe's phone rings
  by the pier.
- **Weather in New York:** rain and snow come and go every few minutes. Rain darkens the streets
  and makes neon and lit windows shine on them; snow builds up on sidewalks and roofs while the traffic wears it off the
  roads. Both cost grip, and people hurry.
- **Day and night:** a 12-minute day; at night windows and neon glow, street lights shine on
  the road and whatever passes under them, and headlights light up the road ahead.
- **A living city:** AI traffic around you everywhere, in two lanes per road, picking a random way at junctions,
  pedestrians who wander, cross at zebra crossings and flee from danger, and ambulances that
  come for the dead. Only the area around you is simulated, so a bigger map costs no more.
- **Police who need to see you:** a crime only counts when a cop sees it (an unseen one sends a
  patrol to look around). They only find you by sight, so get out of view (or outrun them in a
  fast car) and the stars blink and drop. Breaking into a parked car sometimes sets off its alarm,
  a crime if a cop comes across it.
  Patrols set out from the police station and return there when it's over; BUSTED, you're let go outside it, and its desk takes
  $500 to drop a star (but the officer there sees you walk in).
- **Road blocks** from three stars, ahead of you while you drive: striped barriers across the road,
  with police cars and officers behind them. Smashing through costs a good part of your speed (a
  motorbike most of it, a truck the least); or slow down and go round over the sidewalk.
- **Missions:** Jake, Lola, Ramona and Vince each ring their own phone, with an arrow in their colour. Ramona's
  are hits: the men she wants dead have armed guards, who shoot when they see your gun, when you
  come too close or when they hear a shot. Jobs get harder as you go: a stolen car goes to
  a garage across town, dents cost money, and owners call the police. Vince plans
  bank heists: pick up the crew, wait at the wheel while they rob the bank, and get away from three
  stars and road blocks. Missions are Lua scripts
  ([docs/missions.md](docs/missions.md)). Side jobs: taxi fares and ambulance shifts.
  Stop beside someone who needs a lift and they walk over and get in.
- **Big weapons:** a missile launcher, grenades that bounce before they go off, and petrol bombs
  that leave a fire. They are hidden in places that are hard to reach, some only by jumping from
  the roof of a car. Keep your distance: they hurt you too. Ammo boxes don't refill them.
- **Churches:** white ones with a neon cross; stand on the mat inside to save your game.
- **Shops:** a hospital (health, armour, where you wake up after WASTED), a gun shop (better guns after
  missions), a clothes shop (a new look loses you a star) and garages (repairs, upgrades, resprays;
  half price once Lola's on your side).
- **You:** pick your look and name on the title screen (kept for next time); stamina for running; a weapon bar with your
  fists and every gun you carry; first-time hints explain the keys.
- **A HUD** with your name, health, armour, stamina, money, wanted stars, the weapon bar, the
  mission objective and an arrow to your target.
- **Sound:** 94 sounds, all generated by `tools/gen_sounds.py`: a car, a sports car, a
  truck and a motorbike each have their own engine and horn; every gun its own shot; footsteps go by
  the ground, also in snow. Most sounds have several takes, so they rarely sound the same twice.
  Quieter with distance, from the side they are on. The sea, gulls and crickets in the first city,
  sirens and the subway in New York, and four songs on the car radio, two per city.
- **Traffic lights** in New York: traffic stops for red, ambulances on a call don't.
- **An 8-bit look** (F8) for every texture.

![The islands, from above](docs/map.png)

## Running it

You need Rust (stable) and the [usual Bevy dependencies on Linux](https://github.com/bevyengine/bevy/blob/main/docs/linux_dependencies.md)
(a Vulkan driver, ALSA and udev development files).

```sh
cargo run
```

The game starts on a title screen. To skip it while developing:

```sh
cargo run -- --play      # straight into play, with the player you chose last
cargo run -- --editor    # start in the map editor
```

Release build (Bevy linked statically): `cargo build --release --no-default-features`.

### Ready-made builds

The [releases](https://github.com/erikkallen/geetheeaah2/releases) have builds for Linux, Windows
and macOS (Apple silicon and Intel): unpack and start `geetheeaah2` in the folder. The macOS build
isn't signed by Apple; if macOS refuses to open it, run `xattr -dr com.apple.quarantine <folder>` first.

To make a release: `git tag v0.1.0 && git push origin v0.1.0`; GitHub Actions
(`.github/workflows/release.yml`) builds all three and attaches them.

The first build takes a while: it compiles Bevy, with dependencies fully optimised so the game
runs smoothly in debug builds. Later builds only recompile the game.

## Controls

To save, walk into a church and stand on the mat (not during a mission or side job, or while the
police want you). "Load game" on the title screen goes on from there; "Play" starts over. There is one
save, `$XDG_DATA_HOME/geetheeaah2/save.json` (usually under `~/.local/share`).

Menus (the title screen, and the pause menu that Esc opens in play): ↑ / ↓ (or W / S) and Enter,
or the mouse. Esc closes the pause menu. The title screen has play, load game, choose player, map
editor and quit; the pause menu continue, title screen, map editor and quit.

F5 goes to the map editor, and from the editor into play, starting where the camera looks. The
editor's panel has a button back to the title screen.

Play mode:

| Key | On foot | In a vehicle |
|---|---|---|
| ↑ / ↓ (or W / S) | walk up / down the screen (two keys at once: diagonally; you face the way you walk) | accelerate / brake and reverse |
| ← / → (or A / D) | walk left / right | steer |
| Shift | run | |
| Space | jump | handbrake |
| E | get into the nearest vehicle (pulling its driver out; a police crew gets out and arrests you) | get out |
| Left Ctrl | shoot (with a gun), punch (without) | |
| 1-9, Z / X, mouse wheel | pick a weapon from the bar | |
| C | | start or stop taxi duty (in a taxi) or an ambulance shift (in an ambulance) |
| Q | | horn |
| H | close a hint | close a hint |
| N, Shift+N | an hour ahead, an hour back | an hour ahead, an hour back |
| M, - / = | mute, volume down / up | mute, volume down / up |

Let go of the steering on a road and the car lines up with it again by itself.

Missions: walk up to a ringing phone to answer it; Enter or E reads the next line of a dialog.

F8 (here and in the editor, or the editor's "8-bit" checkbox) switches between the normal look and an 8-bit one.

In a garage (drive onto its floor), a shop or the police desk (walk onto its sign): ↑ / ↓ choose, Enter buys, Esc closes the menu.

Hints show once; start with `HINTS_RESET=1` to see them all again. `TIME_OF_DAY=22` starts at 22:00, `WEATHER=rain` (or `snow`, `dry`) keeps the weather so in any city. Sound settings, your look and the seen hints are kept in `~/.local/share/geetheeaah2/`.

Editor:

| Key | Does |
|---|---|
| WASD, scroll | move and zoom the camera |
| middle drag, Alt + drag | turn and tilt the camera |
| Tab | switch between Build, Objects and Paint |
| 1, 2, 4, 5 | Build tools: place blocks, corners (slopes), traffic directions, parking bays |
| 3 | Objects mode: pick a preset (trees, lights, decorations, pickups; searchable) and click to place |
| Q / E | edit level down / up |
| R / Shift+R | turn the block (Build) or texture (Paint) under the mouse; in the objects and parking tools, the next one you place |
| F | flip the texture |
| T | turn new ramps |
| G | change the surface of the block under the mouse (ground, road, crossing, water) |
| X | textures on / off |
| F8 | normal / 8-bit look |
| N, Shift+N, time slider in the panel | time of day (dawn, noon, dusk, midnight buttons; ▶ runs the clock) |
| left / right click | use the tool / remove or pick |

"Map:" in the editor panel picks the city or New York; Save and Load use that one's file (`assets/map.ron`, `assets/newyork.ron`). Quitting, or picking the other map, with unsaved edits warns you first.

`cargo run -- --editor --level newyork` opens New York at once, `--play --level newyork` starts playing there.

## Project layout

- `src/`: the game. One file per feature (player, vehicles, traffic, pedestrians, damage,
  weapons, police, HUD, ...), each a Bevy plugin; `common.rs`, `events.rs` and `schedule.rs` hold
  what they share. [AGENTS.md](AGENTS.md) explains how it fits together and how to add a feature.
- `assets/defs/*.json`: vehicles, weapons, objects, shops, hints and their numbers, merged at startup.
- `assets/missions/*.luau`: the missions and side jobs, as Lua scripts. How to write one:
  [docs/missions.md](docs/missions.md).
- `assets/defs/levels.json`: the levels (the city, New York) and what makes each its own.
- `assets/map.ron`: the city's map. `tools/gen_map.py` generates the islands (`tools/gen_map.py map.png`
  also draws it from above).
- `assets/textures/`: all images, generated by `tools/gen_textures.py` (groups in
  `tools/textures/`). `tools/gen_textures.py --8bit` (or `tools/pixelate.py`) also makes the
  8-bit look: `assets/textures_8bit/` and `assets/tiles_8bit.png`. For new images, use
  `tools/pixelate.py --new` (or `tools/pixelate.py <names>`), which keeps the existing palette.

## Checks

```sh
cargo test                  # every check that doesn't need a screen: about 1 s
tools/scenario.sh smoke     # the real game on a hidden screen, a few seconds
tools/scenario.sh all       # every screen scenario: about half a minute
tools/test-times.sh         # what each test costs, in CPU instructions (needs perf)
```

Most checks are headless tests: the whole game without a window, on small maps built in code
(`src/checks/`). The few scenarios that need the screen (textures, the 8-bit look, the HUD, the
menus and character screen) play the game by script, print PASS or FAIL with the time taken, and save a
screenshot in `target/`. `tools/scenario.sh` runs them on a headless Wayland screen (needs
`weston`), so no window appears. Tests have a budget, in instructions rather than seconds so a
busy machine doesn't matter; see AGENTS.md.

## Working on it

The code is built so several people or AI agents can work on features at the same time; see
[AGENTS.md](AGENTS.md) for the rules and [BACKLOG.md](BACKLOG.md) for what's planned.

# New York, level 2

New York is a second level: its own full map, art, people and story, not a corner of the first city's map.

## What the player gets

- Jake's last mission in the city takes you to New York by ferry. From then on the ferry goes back and forth:
  board at the pier, a loading screen, and you're at the pier on the other side.
- Your look and your money come along. Guns, armour and cars don't: each city keeps the guns and armour you
  had there, so they're back when you return. In New York you start without any.
- Saving in a church works in both cities; a save knows which city it is in and keeps both cities' guns and missions.
- New York is about as big as the first city (some 155 x 137 cells) with districts of its own: downtown,
  Harlem, a big park, the docks, and Brooklyn across a bridge. The 80s: grey, run-down, crowded, tall.
- Its own ground, walls, roofs and street objects; its own cars (checker cabs, big 70s sedans, delivery vans),
  blue-and-white police cars and uniforms; its own people (winter coats, punks, businesspeople, gangs).
- Its own callers and story on the phones. Jake, Lola, Ramona and Vince stay in the first city.
  Moe rings by the ferry first; after his first job Odette and Quill ring too, and his last one brings the three together
  (`docs/missions.md` lists them all).
- Rain and snow, colder light, its own city sounds.

## How it fits together

`src/levels.rs` has the resource `Level` (which level is loaded, by name) and reads `assets/defs/levels.json`:

| Field | City | New York |
|---|---|---|
| name | `city` | `newyork` |
| `map` | `assets/map.ron` | `assets/newyork.ron` |
| `atlas` | `tiles.png` | `tiles_newyork.png` (and `tiles_newyork_8bit.png`), 16 x 16 tiles like the city's |
| `missions` | `assets/missions` | `assets/missions/newyork` |
| `phones`, `callers` | in `missions.json` | the same sections in `assets/defs/newyork_missions.json` |
| `traffic` | the mix in `traffic.json` | a mix of `ny_*` cars |
| `police_car`, `officer` | `police_car`, `officer` | `ny_police_car`, `ny_officer` (sprites `ny_officer_walk`, `_down`, `_dead`) |
| `ambulance` | `ambulance` | `ny_ambulance` |
| `people` | `person_1` to `person_9` | `ny_person_1` to `ny_person_10` |
| `hud` | `neon` | `meter`: the HUD, boxes and pause menu like a taxi meter (`src/style.rs`) |
| `weather` | none | rain and snow |
| `grey` | 0 | 1: the colder light (`daynight.rs`) |

What New York names and isn't there yet is the city's; without its missions or its phones it has no story.

- One level is loaded at a time. Nothing looks up which side of the water something is on.
- New York's map has its own coordinates, its middle near (24, 24) like the city's.
- Pickups, shops, the station, hospital, church, garages, parking bays: the same object names and surfaces as in the
  city, so the code that finds them works in both.

## Who built what

All of it is in `main`; the files are free for anyone again.

| Branch | What | Owns |
|---|---|---|
| `feat/levels` | loading a level, travelling, saving per level, the editor's level choice | `src/levels.rs`, `src/ferry.rs`, `src/newyork.rs`, `src/save.rs`, `src/editor.rs`, `assets/defs/levels.json` |
| `feat/ny-map` | the map and its ground, walls, roofs and street objects | `tools/newyork.py`, `tools/textures/newyork.py`, `assets/newyork.ron`, the atlas |
| `feat/ny-cast` | cars, police and people | `tools/textures/ny_cars.py`, `ny_people.py`, `assets/defs/ny_vehicles.json` |
| `feat/ny-weather` | rain, snow, light and sounds | `src/weather.rs`, `assets/defs/weather.json`, its sounds |
| `feat/ny-missions` | callers and story | `assets/missions/newyork/`, `assets/defs/newyork_missions.json` |

## Places on the map

Written by `tools/newyork.py`: coordinates are (x, z) on the ground (y = 1) unless it says otherwise. A shop, station,
garage, hospital, bank or club is given by the sidewalk in front of its door; its mat is two cells further in.
Harlem is the north (z -42 to -18), the West Side, the park and the East Side come below it (z -18 to 10), then midtown
(z 10 to 45), downtown (z 45 to 77), the docks in the west (x below -32, z 17 to 56) and Brooklyn in the east (x from 69).

| Phone | (x, z) |
|---|---|
| 125th Street | (18.5, -22.28) |
| Brooklyn | (85.5, 27.72) |
| Brooklyn Heights | (93.5, 57.28) |
| Brooklyn waterfront | (78.5, 68.72) |
| East Side | (28.5, 4.72) |
| Harlem | (-9.3, -34.28) |
| Wall Street | (20.5, 65.72) |
| West Side | (-18.5, -7.28) |
| docks | (-38.5, 37.28) |
| downtown | (-4.5, 59.72) |
| ferry | (4.5, 78.72) |
| midtown | (27.5, 25.72) |
| neon square | (10.5, 25.72) |
| park gate | (-6.5, 9.28) |
| terminal | (18.5, 44.28) |
| the projects | (-20.5, -30.72) |
| under the el | (37.5, -9.28) |

| Place | (x, z) |
|---|---|
| Brooklyn church | (84.5, 59.5) |
| Brooklyn garage | (76.5, 27.5) |
| Brooklyn gun shop | (77.5, 57.5) |
| Brooklyn hospital | (93.5, 43.5) |
| East Side church | (39.5, -11.5) |
| East Side garage | (17.5, 9.5) |
| Harlem church | (7.5, -18.5) |
| Harlem clothes shop | (41.5, -28.5) |
| Harlem garage | (27.5, -34.5) |
| Harlem gun shop | (4.5, -36.5) |
| Harlem hospital | (-7.5, -24.5) |
| Trinity | (5.5, 52.5) |
| cinema | (11.5, 34.5) |
| container yard | (-39.5, 45.5) |
| docks warehouse | (-37.5, 31.6) |
| downtown garage | (27.5, 63.5) |
| downtown gun shop | (-13.5, 59.5) |
| el station, platform | (35.5, 6.5) |
| el station, stairs | (36.5, 9.5) |
| ferry pier | (9, 86) |
| freighter, deck | (-52.5, 32) |
| freighter, gangway | (-48.5, 36) |
| midtown church | (-17.5, 18.5) |
| midtown clothes shop | (21.5, 23.5) |
| midtown garage | (-28.5, 16.5) |
| midtown hospital | (28.5, 16.5) |
| neon square | (11.5, 29.5) |
| park, pond | (-4.5, 7.5) |
| park, statue | (3.5, -7.5) |
| parking deck, top | (-14.5, 35) |
| police station | (17.5, 32.5) |
| steel bridge, middle | (59, 17.5) |
| stone bridge, middle | (59, 58.5) |
| the bank | (14.5, 65.5) |
| the club | (2.5, 32.5) |
| the projects, court | (-27.5, -33) |

The parking deck's top is at y = 3 (a car gets there: ramps from the west side), the el's platform and the low roof next
to it at y = 3 (stairs), the freighter's deck at y = 2 (gangway). Hidden big weapons: a launcher on the island in the East River
(56.5, -33.5) and on the highest containers (-35.5, 41.5) at y = 4 (ramps from the west), grenades on the roof beside the el
station (38.5, 7.5) at y = 3 and on the freighter's bow (-53.5, 28.5) at y = 2, molotovs on the parking deck (-14.5, 35.5) at y = 3 and
on a rotten pier in Brooklyn (67.5, 40.5).

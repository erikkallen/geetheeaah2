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
| `weather` | none | rain and snow |
| `grey` | 0 | 1: the colder light (`daynight.rs`) |

What New York names and isn't there yet is the city's; without its missions or its phones it has no story.

- One level is loaded at a time. Nothing looks up which side of the water something is on.
- New York's map has its own coordinates, its middle near (24, 24) like the city's.
- Pickups, shops, the station, hospital, church, garages, parking bays: the same object names and surfaces as in the
  city, so the code that finds them works in both.

## Who builds what

| Branch | What | Owns |
|---|---|---|
| `feat/levels` | loading a level, travelling, saving per level, the editor's level choice | `src/levels.rs`, `src/ferry.rs`, `src/newyork.rs`, `src/save.rs`, `src/editor.rs`, `assets/defs/levels.json` |
| `feat/ny-map` | the map and its ground, walls, roofs and street objects | `tools/newyork.py`, `tools/textures/newyork.py`, `assets/newyork.ron`, the atlas |
| `feat/ny-cast` | cars, police and people | `tools/textures/ny_cars.py`, `ny_people.py`, `assets/defs/ny_vehicles.json` |
| `feat/ny-weather` | rain, snow, light and sounds | `src/weather.rs`, `assets/defs/weather.json`, its sounds |
| `feat/ny-missions` (once levels and map are in) | callers and story | `assets/missions/newyork/`, `assets/defs/newyork_missions.json` |

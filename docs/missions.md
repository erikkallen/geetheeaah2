# Writing missions in Lua

Missions are [Luau](https://luau.org) scripts (Lua with optional types) in `assets/missions/`.
`src/script.rs` runs them, and `src/missions.rs` carries out the game functions they call. A
script reads top to bottom like a story: a call such as `wait_steal(...)` pauses the script
until the player has done it, and then the next line runs.

## Adding a mission

| What you want | What to do |
|---|---|
| A story mission | Add `assets/missions/<chain>_<n>_<name>.luau`, for example `jake_4_boat.luau`. It is mission *n* of that chain. When the one before it is passed, the phone it names with `rings_at` rings for it (see [Which phone rings](#which-phone-rings)). |
| A new story chain | Use the name of who gives the missions as the chain name: `<chain>_1_<name>.luau`, and [give them a colour](#the-callers-colours). Every chain with a mission waiting rings at the same time, each at its own phone, and the player picks one; only one mission runs at a time. Jake's (`jake_*`), Lola's (`lola_*`), Ramona's (`ramona_*`), Vince's (`vince_*`) and Zeke's (`zeke_*`) chains run side by side. |
| A side job (taxi, ambulance...) | Give the file any other name, for example `taxi.luau`. The feature starts it itself: `missions.start_side("taxi", Some(car))` (see `src/taxis.rs`). |
| A new game function | See [Adding a game function](#adding-a-game-function). |

No Rust change is needed for a new mission or chain. Scripts are loaded at startup.

## Two levels

The first city's scripts are in `assets/missions/`, with their phones and callers in
`assets/defs/missions.json`; New York's in `assets/missions/newyork/`, with
`assets/defs/newyork_missions.json` (the same two sections). Only the level you're in is loaded
(`src/levels.rs`). Phone and chain names may be the same in both; progress is kept per level, what
`unlock` unlocks is shared. Side jobs in `assets/missions/` run in both, unless New York has one of
that name.

The ferry won't take you during a mission, except one that waits for it with `wait_arrive`.

## Which phone rings

A story mission starts with the phone it rings at, before any other game function:

```lua
rings_at("harbour")                     -- or several: rings_at("harbour", "pond")
```

Only the phones it names ring for it and can be answered. The names are in the `"phones"` section
of `assets/defs/missions.json`, each with a spot on the map (x, z): the name belongs to the phone
nearest that spot. So a name keeps working when the map is regenerated and the phones move a bit.
To name another phone, add a line there with its position. `cargo test` checks that every
mission's phones are on the map, within 6 cells (a city block) of their spot, and that no two
chains use the same one.

- **No `rings_at`** (or only unknown names, which also log an error): the mission rings at the free
  phone nearest the player, wherever they go.
- **Not before other missions:** `rings_after("odette_3_freighter", "quill_3_ledger")`, right after
  `rings_at`, keeps the phone quiet until all of those are passed. For another chain's missions: within a
  chain each one waits for the one before it anyway. An unknown name logs an error and is left out.
- **Two missions want the same phone:** it rings for one at a time, by chain name; the other rings
  once that one is out of the way. Missions with a `rings_at` go before those without.

## The callers' colours

Everyone who gives missions has a colour, in the `"callers"` section of
`assets/defs/missions.json`: `"Jake": [72, 232, 232]`. The key is their name as `dialog` shows it,
and their chain has the same name in lower case (`jake_1_intro`). The colour is used for the ring
round their ringing phone, the arrow to it (with their name), the arrow to their missions'
targets, and their name in the dialog. Pick one from `tools/textures/_palette.py`, so it fits both
looks; `cargo test` checks that, and that it is easy to tell from the others. Without an entry it's
yellow. People who only speak in a dialog don't need one.

## The arrows

An arrow stands beside the player and points towards the mission's target (the wait's own place,
or `target(...)`), or to each ringing phone when no mission is on. Once the target is close, the
arrow moves over to it and hovers above. Side jobs have a green arrow.

## The chains so far

| Chain | Missions |
|---|---|
| Jake, who you owe $500,000; his first three teach the game, and nobody else rings before `jake_3_cop` is passed | `jake_1_intro` (the debt), `jake_2_cars` (steal a sports or upgraded car, deliver it across town; $2,000 for a sports car, a tenth off per crash), `jake_3_cop` (he gives a pistol: kill a cop, lose three stars; $4,000, unlocks the shotgun), `jake_4_ferry` (unlocks the ferry; passed as you arrive in New York; $1,000). The city's last: New York has a story of its own |
| Lola, who runs the Pink Flamingo on the beach | `lola_1_convertible` (steal one marked white sports car: one star; deliver it across town, $1,200), `lola_2_singer` (get in her marked pink car, drive Candy to the club in time, $900 + time bonus), `lola_3_packages` (four packages to four people all over the city, one across from the police station: a star; $250 each + time bonus), `lola_4_icecream` (steal Big Sal's marked truck, sell to three customers from it in time, lose two stars, deliver it across town; $4,250, unlocks `"garage:lola"`) |
| Ramona, whose husband Victor Salazar had shot | `ramona_1_bookkeeper` (a bookkeeper with two guards, who runs; $1,500), `ramona_2_brother` (Salazar's brother and three guards, who is driven off; $2,500), `ramona_3_salazar` (Salazar himself, armed, with five guards; $5,000). She gives the gun. |
| Vince, who plans robberies | `vince_1_stickup` (his wagon, his nephew Eddie robs the video store while you wait at the wheel, two stars, take him home; $1,500, $50 off per bump), `vince_2_bank` (a car with four seats, a crew of three, the bank: the alarm goes early, a guard shoots, three stars and a road block; lose them, then the hideout on the west island; $2,000 for each of the three who makes it, $100 off per bump, at least half) |
| Zeke, who takes bets, on the west island | `zeke_1_race` (a street race against three others in Zeke's yellow sports car: $1,500, $1,000 or $500, last is lost; unlocks `"street:race"`), `zeke_2_rampage` (on a skull a few blocks on: eight people in 90 s with a lent SMG; $1,500, unlocks `"street:rampage"`). Their numbers: `story_jobs` in `assets/defs/street_jobs.json`; they play `race.luau` and `rampage.luau` |

New York's, in `assets/missions/newyork/`:

| Chain | Missions |
|---|---|
| Moe, who runs a cab company and is losing it | `moe_1_fare` (a doctor to the hospital in time, who gets seen there: a star; the West Side; $1,000 and a pistol), `moe_2_number_one` (his first cab back from a gang in the projects; $2,200, $100 off per dent), `moe_3_heat` (heating oil to Brooklyn in time, a bump costs 3 s; three men at the door; $2,800), `moe_4_last_stop` (after Odette's and Quill's last: with both of them to the neon square, Krantz and Captain Brandt, four stars, the ferry; $12,000) |
| Odette, who wants her club back (after `moe_1_fare`) | `odette_1_limo` (steal a limousine, with somebody in the back; $2,400, $150 off per dent), `odette_2_bank` (14 s at the vault, three stars and a road block; $5,500), `odette_3_freighter` (Captain Voss and five guards on the freighter; $5,000, unlocks `"gunshop:grenade"`) |
| Quill, a detective nobody at the precinct talks to (after `moe_1_fare`) | `quill_1_tail` (follow a sedan to the docks, not too close and not too far; $1,600), `quill_2_witness` (guard the doctor on the station of the el against three waves, then drive him to Brooklyn; $3,200), `quill_3_ledger` (three parts of a ledger up on roofs and containers, in time; $4,000) |

## An example

```lua
-- jake_2_cars.luau: steal an expensive car and bring it to a garage.
rings_at("harbour")
dialog("Jake", {
    "{name}, a buyer wants something fast.",
    { by = "{name}", text = "Fine." },          -- a line said by someone else
})
objective("Steal an expensive car")
local car, worth = wait_steal({ cars = { sports = 2000 }, upgraded = 1300, per_upgrade = 40 })
objective("Deliver the car to the garage")
local worth, crashes = wait_deliver()           -- a garage a drive away
reward(math.round(worth * math.max(0, 1 - 0.1 * crashes)))
```

One particular car, then a ride (`assets/missions/lola_2_singer.luau`, shortened):

```lua
local k = kerb_near(player_pos(), 3, 8)
local car = spawn_car("car_pink", k.road + vector.normalize(k.at - k.road) * 0.25, k.heading + math.pi / 2)
mark(car)                                       -- a pink ring round it; the arrow follows it
wait_enter(car)                                 -- only this car counts
unmark(car)
stay_in_car("You left Lola's car")
local candy = spawn_person(pickup.at, pickup.heading, true)
if not wait_pick_up(candy, 1.0) then fail("Candy is dead") end
```

Deliveries with a counter (`assets/missions/lola_3_packages.luau`):

```lua
while #people > 0 do
    objective(string.format("Deliver the packages: %d of %d", total - #people, total))
    local i = wait_hand_over(people, 1.0)        -- walk up to one, or stop beside them
    if not i then fail("One of Lola's regulars is dead") end
    table.remove(people, i)
end
```

A hit, with guards (`assets/missions/ramona_2_brother.luau`, shortened). Numbers: `assets/defs/guards.json`:

```lua
give_gun("smg", 120)
local man = spawn_target(k.at, k.heading)       -- white suit; runs when the alarm goes
flee_in(man, spawn_car("car_black", at, angle)) -- to this car; without it: on foot
spawn_guard(k.at + vec(0.8, 0, 0), k.heading, man)
mark(man)
objective("Kill Nando Salazar before he drives off")
if not wait_kill(man) then fail("Nando got away") end
```

A robbery with you at the wheel (`assets/missions/vince_1_stickup.luau`, shortened):

```lua
wait_stop(store, 1.0)
local eddie = let_out(store)[1]                 -- out on that side, and he stays with the script
set_look(eddie, "robber")
walk_to(eddie, { store, inside })               -- to the kerb, then through the door
wait_seconds(10)
carry(eddie, "money_bag")
walk_to(eddie, store, true)                     -- back to the kerb, running
wanted(2)
if not wait_pick_up(eddie, 1.5) then fail("Eddie is dead") end
```

A side job that loops, like `assets/missions/taxi.luau`:

```lua
local d = defs("taxis").taxis                   -- numbers from assets/defs/taxis.json
stay_in_car("You left the taxi")
while true do
    local pickup = kerb_near(player_pos(), 3, 10)
    local fare = spawn_person(pickup.at, pickup.heading, true)
    objective("Pick up the fare")
    if not wait_pick_up(fare, 1) then fail("The fare is dead") end
    -- ...drive them somewhere, then:
    reward(100)
    passed()                                    -- MISSION PASSED now; the loop goes on
end
```

## Game functions

Positions are Luau vectors: `vec(x, y, z)`, where `y` is the height (1.0 is street level) and
`x`, `z` are map cells (+0.5 is the middle of a cell). Cars and people are handles returned by
`spawn_car`, `spawn_person` and `wait_steal`.

### Waits (the script pauses until it is done)

| Function | Done when | Returns |
|---|---|---|
| `dialog(speaker, lines)` | the player has read every line (Enter/E). Each line is a string said by `speaker`, or `{ by = "...", text = "..." }`. `{name}` becomes the player's name. Play is paused while it's open. | |
| `wait_goto(pos, radius)` | the player (on foot or driving) is within `radius` (default 1) of `pos` | |
| `wait_steal{ cars = { kind = value }, upgraded = v, per_upgrade = n }` | the player drives a car of one of those kinds (vehicle kinds from `assets/defs`), or any car with garage upgrades if `upgraded` is given (worth `upgraded` + `per_upgrade` per upgrade level). It becomes the **mission car**. | `car, worth` |
| `wait_deliver(garage)` | the mission car stops in that garage (a position). Leave it out for a random garage a drive away: at least `FAR_GARAGE` (`src/kerbs.rs`, 24) road cells from the player, or the farthest one if none is. The garage takes the car and the player gets out. | `worth, crashes`: what the car was worth, and the crashes it has had (0 again after a repair) |
| `wait_kill(kind, count)` | the **player** has killed `count` (default 1) of `kind`: `"cop"`, `"pedestrian"`, `"anyone"`, or `"car"` for a vehicle wrecked. Kills by others don't count, and with a gun from `lend_gun` neither do those made while driving. | how many: several can die in the same frame, so it can be more than `count` |
| `wait_kill(person, escape)` | that one person (a handle) is dead, whoever or whatever did it, or got away: on the run (`spawn_target`) and further than `escape` cells from the player (default and at most 15) | `true`: dead, `false`: got away |
| `wait_wanted(level)` | the wanted level is at most `level` (`wait_wanted(0)`: lose the police) | |
| `wait_stop(pos, radius)` | the mission car has stopped within `radius` (default 1) of `pos` | |
| `wait_enter(car)` | the player drives this car (a handle from `spawn_car`), and no other. It becomes the **mission car** at once: wrecked before you get there fails the mission. Call `stay_in_car` after it, not before. | |
| `wait_hand_over(person or list, radius)` | the player is on foot within `radius` (default 1) of `person`, or of any one in a list, or has stopped beside them in any car. They stop waiting (and waving), their mark goes, and they walk off. | which one: `1` for a single person, the list index for a list; `nil` if one of them died first |
| `wait_arrive(level)` | the ferry nears `level` (`"newyork"`). The mission must end right after it: the other level has its own missions. MISSION PASSED shows once the player is ashore. | |
| `wait_pick_up(person or list, radius)` | the mission car has stopped within `radius` of `person`, or of any one in a list of people, and they got in (taken off the street) | which one: `1` for a single person, the list index for a list; `nil` if one of them died first |
| `wait_frame()` | the next frame | the frame's seconds |
| `wait_seconds(s)` | `s` game seconds have passed | |
| `wait_until(fn)` | `fn()` returns true (checked once a frame) | |

### At once (the script goes on)

| Function | Does |
|---|---|
| `rings_at(name, ...)` | names the phone(s) a story mission rings at, see [Which phone rings](#which-phone-rings). Must be the script's first game function: it is read before the mission starts. |
| `rings_after(mission, ...)` | the phone stays quiet until these missions are passed, see [Which phone rings](#which-phone-rings). Right after `rings_at`; it is read before the mission starts too. |
| `objective(text)` | the objective line at the bottom of the screen (`""` clears it). For a counter, format it in: `objective(string.format("Deliver the packages: %d of %d", done, total))`; with a `timer` the time left follows it. |
| `target(pos or handle or nil)` | where the [arrow](#the-arrows) points: a place, a car or person it follows, or nothing |
| `timer(seconds or nil)` | starts the countdown shown with the objective; at 0 the mission fails "Out of time". `nil` stops it. |
| `time_left()` | seconds left on the timer, or nil |
| `reward(money)` | pays the player |
| `unlock(name)` | unlocks something, e.g. `"gunshop:shotgun"` (shops.rs reads `Missions::unlocked`). `"garage:lola"` (Lola's last mission): garages at half price (garage.rs). `"ferry"`: the ferry between the levels runs (ferry.rs). `"street:race"` and `"street:rampage"` (Zeke's missions): the signs of the street races and of the rampages are there, in both cities (street_jobs.rs). |
| `wanted(level)` | raises the wanted level to `level` (if it's lower), as if the police were told where the player is. At 2 stars or less a respray at any garage loses them; from 3 on the police shoot. |
| `road_block()` | from 3 stars the next road block (`src/roadblocks.rs`) comes as soon as there's a place for it ahead of the player's car |
| `mark(handle)` | a pulsing pink ring on the ground round a car or person, until `unmark`, until it's gone or dead, or until the mission ends. Mark the one that counts when others look the same. The first mark shows the "A marked job" hint. |
| `unmark(handle or nil)` | takes the marks off that car or person; `nil`: every mark |
| `fail(reason)` | MISSION FAILED with `reason`; the script ends |
| `passed(line)` | MISSION PASSED now (with `line`, or the money earned since the last one); the script goes on (for side jobs that loop) |
| `stay_in_car(reason)` | from now on, getting out of the mission car fails the mission with `reason` |
| `let_out(towards)` | the passengers get out beside the mission car and go their way. With a place, `towards`: on that side of the car, and they stand there until `walk_to` or `wait_pick_up`. Returns a list of their handles. |
| `walk_to(person, place or list, run)` | sends someone from `let_out(place)` or `spawn_person` to a place, or past each place of a list in turn (straight, through anything in the way: go through a door by way of the kerb in front of it). They stay there. With `run = true` they hurry. `wait_pick_up` waits until they are there; then they get in. |
| `position(handle)` | where that car or person is, or nil: gone, dead or a wreck |
| `set_look(person, look)` | another look for someone on the street: `"candy"`, `"guard"`, `"mobster"`, `"robber"` (a ski mask) or `"person_1"` to `"person_9"`; in New York `"ny_person_1"` to `"ny_person_10"` (9 and 10 are the gang in violet jackets), `"ny_boss"` (fur coat), `"ny_fixer"` (leather jacket), `"ny_dealer"` and `"ny_detective"` (raincoat and hat) |
| `carry(person, object)` | puts a map object (a name from the defs, with a square image) on their back, e.g. `"money_bag"`; it goes when they get in |
| `spawn_object(name, pos, angle)` | puts up a map object (a name from the defs, with a square image) until the mission ends, e.g. `"bank_sign"`. Only to look at: nothing bumps into it. Returns its handle, for `mark`, `target` and `remove`. |
| `remove(object)` | takes away what `spawn_object` put up: it's picked up |
| `crashes()` | the mission car's crashes so far (0 again after a repair): compare with the count at the start of a drive |
| `drop_off()` | the passengers leave the car without being spawned (into the hospital); returns how many |
| `crash_costs(seconds)` | from now on each crash of the mission car (damage.rs counts them) takes `seconds` off the timer; `0` or nil: off |
| `hospital()` | the road cell centre by the hospital sign (where an ambulance stops), or nil on a map without a hospital |
| `player_name()` | the name from the character screen (default "Sam") |
| `player_pos()` | where the player (or their car) is |
| `nearest_garage()`, `nearest_phone()` | the nearest one's position, or nil. Don't have a car delivered to the nearest garage: it may be on the same block. |
| `kerb_near(from, min, max)` | a kerb (sidewalk next to a road) between `min` and `max` road cells from the road nearest `from` (within 4 cells): `{ at, road, heading, cells }`, or nil. `at` is where a person stands, `road` the road cell's centre, `heading` faces the road. A car parked at the side of that road: `spawn_car(sprite, k.road + vector.normalize(k.at - k.road) * 0.25, k.heading + math.pi / 2)`. |
| `road_cells(from, to)` | how many road cells it is from the road nearest `from` to the one nearest `to` (within 4 cells), or nil. `to` can be a list of places: the length of a route past all of them, each time to the nearest one left. For timers, see [Timers](#timers). |
| `spawn_car(sprite, pos, angle)` | a parked car (sprite from the vehicle defs, e.g. `"car_red"`), without an alarm; returns its handle |
| `drive_to(car, pos)` | someone drives that car (from `spawn_car`) over the roads to the road nearest `pos`, by the rules of the traffic, and waits there. Follow it with `position(car)`. When the mission ends it becomes ordinary traffic. |
| `drive_to(car, places, pace)` | a rival in a race: past each place of the list in turn without stopping, at `pace` (cells/s, at most its top speed), through red lights and past slower cars. Stuck for long where the player can't see it, it's put down further on (`src/races.rs`). |
| `pace(car, speed)` | another pace for a car sent with `drive_to` |
| `to_go(car)` | road cells left until it is where `drive_to` sent it (past every place), 0 once it was there, or nil: a wreck, gone, or no one drives it |
| `line_up(pos, heading, seconds)` | puts the mission car at `pos` (in the left lane), clears the other cars off the road there, and holds it still for so many seconds, counted down big on the screen (`src/races.rs`) |
| `street_job()` | the entry of the street race or rampage that was started, from `assets/defs/street_jobs.json` (`src/street_jobs.rs`), with the key to give up in `give_up`. `race.luau` and `rampage.luau` only ask it when a mission didn't hand them an entry (`script`) |
| `spawn_person(pos, heading, waving, look)` | a pedestrian; `waving = true` keeps them standing and waving (a fare); `look`: as `set_look`, or nil for a random one. Returns its handle. |
| `spawn_guard(pos, heading, boss)` | an armed guard (dark suit) at the free spot nearest `pos`. With a `boss` (a person's handle) they stay with them, else at that spot. The alarm goes when they see the player with a gun in hand, or very close, hear the player shoot or an explosion, or when one of them or the boss is hurt; it reaches everyone with the same boss and guards nearby. Then they shoot, and come after the player a little. Dead, they drop their gun. Returns their handle. They stop, and go once out of view, when the mission ends. See `src/guards.rs`. |
| `alarm(guard)` | the alarm goes for that guard (and who is with them) now, wherever the player is |
| `spawn_target(pos, heading, armed)` | someone to kill (white suit and hat), who stands there until the alarm goes: then they run from the player, or with `armed = true` they stay and shoot, and take more bullets. Returns their handle. |
| `flee_in(target, car)` | when the alarm goes, that (unarmed) target runs to `car` (from `spawn_car`), whose driver takes them away over the roads. Arrow and mark go along. With the car on fire or its driver pulled out they get out and run; a car that blows up kills them; if they can't get to it they run off on foot. |
| `give_gun(kind, ammo)` | gives the player a gun (`assets/defs/weapons.json`), or its ammo if they have it; `ammo` default: that of a pickup |
| `lend_gun(kind, ammo)` | puts the player's own guns aside and gives them just this one. Once the mission is over, however it ended, their own are back as they were, with any others they found meanwhile. |
| `spawn_patient(pos, heading)` | an injured person lying at `pos` (alive, not a body); they get up once no mission is on. Returns its handle. |
| `defs(name)` | `assets/defs/<name>.json` as a table, to keep numbers out of the script |
| `script(name)` | another script of the level as a function, to play inside this one: `script("race")(entry)` is a street race with an entry of your own instead of a sign's (`zeke_1_race`), and returns what that script returns |

A script can also `return "text"` at its end: that becomes the MISSION PASSED line. Otherwise
the banner shows the money earned.

### Timers

Work the time out from the route, not from a guess. The numbers are in
`assets/defs/mission_timers.json` (`base` seconds + `per_cell` for each road cell):

```lua
local clock = defs("mission_timers").mission_timers.lola_2_singer
timer(clock.base + clock.per_cell * road_cells(player_pos(), { club }))
```

Corners included, a decent driver averages about 0.7 of a vehicle's top speed: 1.2 cells/s in a car,
1.9 in a sports car, 0.8 in a truck. Add about 3 s per stop, and give 1.15 to 1.6 times the total for
the slowest vehicle meant for it. `cargo test map_data` checks that on the real map:

| Mission | From, to | Road cells | Needed | Given |
|---|---|---|---|---|
| `lola_2_singer` | the west side to the club | 30 | 27 s | 40 s |
| `lola_3_packages` | the hospital, past all four | 60 | 76 s (15 s to find a car) | 95 s |
| `lola_4_icecream` | the gun shop, past all three | 46 | 66 s (truck) | 84 s |
| `vince_1_stickup` | the diner to the video store | 18 | 18 s | 26 s |
| `vince_2_bank` | the last of the crew to the bank | 12 to 18 | 16 to 23 s (old car) | 22 to 29 s |

## When a mission fails

The game fails a running mission by itself, with MISSION FAILED and a reason:

- the player dies (WASTED) or is busted;
- the mission car is destroyed (after `wait_steal` or `wait_enter`, until it is delivered);
- the timer runs out (`timer`);
- the player gets out of the mission car after `stay_in_car`;
- the script calls `fail(reason)`;
- the script has an error. The log shows `script error: <file>.luau:<line>: <message>` and the banner says "Script error". The game never crashes on a script.

A failed story mission rings again at its phone. A failed side job just ends; the feature that
started it decides what happens next.

## What a script can't do

Scripts run sandboxed: no `io`, `os`, `require` or `loadstring`, and the built-in libraries are
read-only. A script that runs more than 200,000 steps without waiting (an endless loop with no
`wait_...` in it) is stopped with a script error. Globals don't leak from one run to the next.

## Testing a mission

Missions are tested headless, in `cargo test`, within the test budget in AGENTS.md. Look at
`missions::app_tests` in `src/missions.rs`:

- `Game::new(...)` builds a small map in code and loads the scripts you give it. Use your real
  file's source, or a short script for one function.
- `side(&mut game, "name", frames)` runs a side job until it ends, and returns the banner.
- `game.answer(KeyCode::Enter)` answers a dialog; `game.walk_to(pos)` moves the player.
- Send messages such as `Died` or `Busted` to test the failures.

Place the player and cars close to where things happen instead of driving across a map, and fold
checks into one test where you can: each test has a start-up cost.

## Adding a game function

1. Add its name to `CALLS` in `src/script.rs` (under "waits" if the script should pause).
2. Add one arm to `Ctx::call` in `src/missions.rs`. A function that answers at once returns
   `ret(value)` or `none()`. A wait returns `wait(Wait::...)`, and you add that `Wait` variant
   and the check for it in `advance()`, which decides each frame whether it is done.
3. Bad arguments: return `Err(mlua::Error::runtime("..."))`. The script gets the error at its
   own line.
4. Add it to the tables above, and test it in `missions::app_tests`.

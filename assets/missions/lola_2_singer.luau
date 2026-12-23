-- A ride for Lola's singer: get in Lola's own pink car (marked), pick Candy up and drive her to
-- the Pink Flamingo, by the marina (CLUB in tools/gen_map.py). Getting out, wrecking the car or Candy dying fails it; every crash costs seconds.
rings_at("west side")

local CLUB = vec(41.8, 1, 21.5) -- the kerb in front of the club's door

local function kerb(min, max)
    while true do
        local k = kerb_near(player_pos(), min, max)
        if k then
            return k
        end
        wait_seconds(1)
    end
end

local clock = defs("mission_timers").mission_timers.lola_2_singer

dialog("Lola", {
    "{name}, my singer Candy is stuck at her hotel and the show starts at ten.",
    "Take my pink car, it's parked around the corner from you. Pick her up, bring her to the Flamingo, by the marina.",
    "She's late already, so step on it. But gently, sugar: she bruises like a peach, and every bump is a minute in front of the mirror.",
})

local k = kerb(3, 8)
local car = spawn_car("car_pink", k.road + vector.normalize(k.at - k.road) * 0.25, k.heading + math.pi / 2)
mark(car)
objective("Get in Lola's pink car")
wait_enter(car)
unmark(car)
stay_in_car("You left Lola's car")

local pickup = kerb(10, 18)
local candy = spawn_person(pickup.at, pickup.heading, true, "candy")
mark(candy)
objective("Pick up Candy")
if not wait_pick_up(candy, 1.0) then
    fail("Candy is dead")
end
dialog("Candy", {
    "Finally! Do you know how long I've been standing here in these heels?",
    { by = "{name}", text = "Lola sent me." },
    "Lola sends everybody. Just drive, and no bumps. I've got a high note to hit.",
})

-- a map without the club: any kerb
local club = kerb_near(CLUB, 0, 0) and CLUB or kerb(12, 24).at
timer(clock.base + clock.per_cell * road_cells(player_pos(), { club }))
crash_costs(5) -- "no bumps"
objective("Take Candy to the club")
wait_stop(club, 1.0)
local bonus = math.round(10 * time_left())
timer(nil)
let_out()
dialog("Candy", { "Not bad, driver. Tell Lola I said you can stay." })
reward(900 + bonus)

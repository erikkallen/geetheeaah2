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

dialog("Lola", {
    "{name}, my singer Candy is stuck at her hotel and the show starts at ten.",
    "Take my pink car, it's parked around the corner from you. Pick her up, bring her to the Flamingo, by the marina.",
    "Gently, sugar. She bruises like a peach, and so does my car.",
})

local k = kerb(3, 8)
local car = spawn_car("car_pink", k.road + vector.normalize(k.at - k.road) * 0.25, k.heading + math.pi / 2)
mark(car)
objective("Get in Lola's pink car")
wait_enter(car)
unmark(car)
stay_in_car("You left Lola's car")

local pickup = kerb(6, 12)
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

local club, cells = CLUB, 0
if kerb_near(CLUB, 0, 0) then
    local way = CLUB - player_pos()
    cells = math.abs(way.x) + math.abs(way.z) -- the streets are a grid
else -- a map without the club: any kerb
    local k = kerb(12, 24)
    club, cells = k.at, k.cells
end
timer(25 + 1.5 * cells)
crash_costs(5) -- "no bumps"
objective("Take Candy to the club")
wait_stop(club, 1.0)
local bonus = math.round(10 * time_left())
timer(nil)
let_out()
dialog("Candy", { "Not bad, driver. Tell Lola I said you can stay." })
reward(600 + bonus)

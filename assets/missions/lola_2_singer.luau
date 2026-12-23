-- A ride for Lola's singer: get in Lola's own pink car (marked), pick Candy up and drive her to
-- the club. Getting out, wrecking the car or Candy dying fails it; every crash costs seconds.
rings_at("west side")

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
    "Take my pink car, it's parked around the corner from you. Pick her up, bring her to the club's back door.",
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

local club = kerb(12, 24)
timer(25 + 1.5 * club.cells)
crash_costs(5) -- "no bumps"
objective("Take Candy to the club")
wait_stop(club.at, 1.0)
local bonus = math.round(10 * time_left())
timer(nil)
let_out()
dialog("Candy", { "Not bad, driver. Tell Lola I said you can stay." })
reward(600 + bonus)

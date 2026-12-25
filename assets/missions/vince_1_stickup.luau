-- Vince calls: his nephew Eddie robs the video store, you're at the wheel. The bank job in small:
-- pick him up, stop in front, wait, two stars, lose them, drop him off. Out of the car, a wreck or
-- a dead Eddie fails it; every bump costs money.
rings_at("marina")
rings_after("jake_3_cop")

local DINER = vec(19.2, 1, 21.5) -- the kerb in front of the diner
local STORE = vec(31.2, 1, 27.5) -- in front of the video store; its door is east of it
local HOME = vec(17.8, 1, 39.5) -- the west side, across the street from the hospital

local function kerb(min, max)
    while true do
        local k = kerb_near(player_pos(), min, max)
        if k then
            return k
        end
        wait_seconds(1)
    end
end

local clock = defs("mission_timers").mission_timers.vince_1_stickup

dialog("Vince", {
    "{name}? Vince. I plan things, other people carry them out. Word is you do good work for Jake, and that you drive.",
    "My nephew Eddie is going to rob the video store, before it closes. My wagon's around the corner from you, with a ring round it.",
    "Pick him up at the diner and stop right in front of the store. He goes in, you stay at the wheel. You never leave the wheel.",
    { by = "{name}", text = "And the cops?" },
    "Two stars, tops. Shake them, then take the boy home. $1,500, and every bump after the job is fifty off. It's my wagon.",
})

local k = kerb(3, 8)
local car = spawn_car("car_wagon", k.road + vector.normalize(k.at - k.road) * 0.25, k.heading + math.pi / 2)
mark(car)
objective("Get in Vince's wagon")
wait_enter(car)
unmark(car)
stay_in_car("You left the wheel")

-- a map without the store: any kerbs
local real = kerb_near(STORE, 0, 0) ~= nil
local from = real and { at = DINER, heading = -math.pi / 2 } or kerb(6, 14)
local eddie = spawn_person(from.at, from.heading, true, "person_7")
mark(eddie)
objective("Pick up Eddie at the diner")
if not wait_pick_up(eddie, 1.0) then
    fail("Eddie is dead")
end

local store, inside = STORE, STORE + vec(2.3, 0, 0)
if not real then
    local s = kerb(6, 14)
    store, inside = s.at, s.at + vector.normalize(s.at - s.road) * 1.2
end
timer(clock.base + clock.per_cell * road_cells(player_pos(), store))
objective("Stop in front of the video store before it closes")
wait_stop(store, 1.0)
timer(nil)

eddie = let_out(store)[1]
set_look(eddie, "robber")
walk_to(eddie, { store, inside })
target(store)
for s = 10, 1, -1 do
    objective(string.format("Stay at the wheel: Eddie needs %d s", s))
    wait_seconds(1)
end
carry(eddie, "money_bag")
walk_to(eddie, store, true)
wanted(2)
objective("Here he comes: let him get in")
if not wait_pick_up(eddie, 1.5) then
    fail("Eddie is dead")
end

local before = crashes()
objective("Lose the police: every bump costs $50")
wait_wanted(0)

local home = real and HOME or kerb(12, 24).at
objective("Take Eddie home")
wait_stop(home, 1.0)
let_out()
dialog("Eddie", {
    "Four hundred bucks and a copy of every Bronson picture they had. Uncle Vince's gonna love you.",
    "He's got something bigger. Stone walls, a steel door. You didn't hear it from me.",
})
reward(math.max(750, 1500 - 50 * math.max(0, crashes() - before))) -- (a repair takes the bumps away)

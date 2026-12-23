-- Big Sal's ice cream truck: steal that one blue truck (marked), sell from it to three of Sal's
-- customers by the marina before the time runs out. Then Sal sends the police (two stars): lose them,
-- or have the truck painted, and bring it to a garage across town. Out of the truck, a wreck or a
-- dead customer fails it.
rings_at("gun shop")

local function kerb(min, max)
    while true do
        local k = kerb_near(player_pos(), min, max)
        if k then
            return k
        end
        wait_seconds(1)
    end
end

local clock = defs("mission_timers").mission_timers.lola_4_icecream

dialog("Lola", {
    "{name}, Big Sal's been selling ice cream on my beach. Ice cream, with a little something under the cones.",
    "His blue truck is parked near you. Not any blue truck, sugar: his. The freezer's full.",
    "Take it, and give his three customers by the marina my prices. Then bring the truck to a garage across town.",
    "It's slow, and Sal has a cousin on the force. Don't you bring the cops to my friends, {name}. Any garage will paint it over, and then they're looking for another truck.",
    { by = "{name}", text = "And Sal?" },
    "Sal can walk home. Everybody on this island walks home in the end.",
})

local k = kerb(8, 16)
local truck = spawn_car("truck_blue", k.road + vector.normalize(k.at - k.road) * 0.25, k.heading + math.pi / 2)
mark(truck)
objective("Steal Big Sal's ice cream truck")
wait_enter(truck)
unmark(truck)
stay_in_car("You left the truck")

-- where they wait, facing the street
local MARINA = {
    { at = vec(41.8, 1, 21.5), heading = math.pi / 2 }, -- the Pink Flamingo's door
    { at = vec(39.3, 1, 30.5), heading = -math.pi / 2 }, -- the middle of the quay
    { at = vec(40.2, 1, 36.5), heading = -math.pi / 2 }, -- the beach south of it
}
-- on a map without a marina, kerbs near the truck
local people = kerb_near(MARINA[1].at, 0, 0) and MARINA or {}
while #people < 3 do
    local c = kerb(4, 14)
    local free = true
    for _, p in people do
        free = free and vector.magnitude(c.at - p.at) >= 3
    end
    if free then
        table.insert(people, { at = c.at, heading = c.heading })
    end
end
local stops = {}
for i, p in people do
    stops[i] = p.at
    people[i] = spawn_person(p.at, p.heading, true)
    mark(people[i])
end
timer(clock.base + clock.per_cell * road_cells(player_pos(), stops))
for n = 1, 3 do
    objective(string.format("Sell from the truck: %d of 3", n - 1))
    local i = wait_hand_over(people, 1.2) -- stopped beside them
    if not i then
        fail("One of Sal's customers is dead")
    end
    table.remove(people, i)
    reward(250)
end
timer(nil)

dialog("Big Sal", { -- on the truck's CB radio
    "Breaker, breaker. This is Big Sal, and that's my truck you're sitting in.",
    "My cousin the sergeant is looking for it right now. Enjoy the ride.",
})
wanted(2)
objective("Lose the police, or get the truck painted at a garage")
wait_wanted(0)

objective("Take the truck to the garage")
wait_deliver()
dialog("Lola", {
    "Sal's truck in my garage and his customers on my list. You're good, {name}. Too good for Jake.",
    "My friend at the garage knows your face now. Whatever you need, sugar.",
})
reward(3500)
unlock("garage:lola")
return "Lola's on your side"

-- Big Sal's ice cream truck: steal that one blue truck (marked), sell from it to three of Sal's
-- customers by the marina before the time runs out, then bring it to the garage. Out of the truck, a wreck or
-- a dead customer fails it.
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

dialog("Lola", {
    "{name}, Big Sal's been selling ice cream on my beach. Ice cream, with a little something under the cones.",
    "His blue truck is parked near you. Not any blue truck, sugar: his. The freezer's full.",
    "Take it, and give his three customers by the marina my prices. Then bring the truck to the garage.",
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
for i, p in people do
    people[i] = spawn_person(p.at, p.heading, true)
    mark(people[i])
end
timer(120)
for n = 1, 3 do
    objective(string.format("Sell from the truck: %d of 3", n - 1))
    local i = wait_hand_over(people, 1.2) -- stopped beside them
    if not i then
        fail("One of Sal's customers is dead")
    end
    table.remove(people, i)
    reward(200)
end
timer(nil)

objective("Take the truck to the garage")
wait_deliver(nearest_garage())
dialog("Lola", {
    "Sal's truck in my garage and his customers on my list. You're good, {name}. Too good for Jake.",
    "My friend at the garage knows your face now. Whatever you need, sugar.",
})
reward(2500)
unlock("garage:lola")
return "Lola's on your side"

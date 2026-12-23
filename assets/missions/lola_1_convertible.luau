-- Lola calls: her ex-husband's white convertible, the one car she wants back. Only that car
-- counts (the ring marks it); any other white sports car is just a car.
rings_at("pond")

-- a kerb `min`-`max` road cells from the player (waits until there is one)
local function kerb(min, max)
    while true do
        local k = kerb_near(player_pos(), min, max)
        if k then
            return k
        end
        wait_seconds(1) -- off the road: try again soon
    end
end

dialog("Lola", {
    "{name}, sugar. You don't know me, but I know you. Everybody knows who owes Jake.",
    "I'm Lola. I run the Pink Flamingo, down on the beach. Jake isn't the only one on this island who pays for favours.",
    "My ex-husband Rico parked his white convertible a few blocks from you. It was my car before his lawyers got it.",
    "Not any white sports car, sugar. That one. I put a pink ring round it for you.",
    { by = "{name}", text = "And then?" },
    "Then you bring it to the garage, and Rico learns to walk.",
})

local k = kerb(8, 16)
-- parked at the side of the road, along it
local car = spawn_car("car_sport_white", k.road + vector.normalize(k.at - k.road) * 0.25, k.heading + math.pi / 2)
mark(car)
objective("Steal Rico's white convertible")
wait_enter(car) -- that car and no other; wrecked before you get there = failed
unmark(car)

objective("Take Rico's car to the garage")
wait_deliver(nearest_garage())
dialog("Lola", {
    "Rico's going to cry into his pina colada. Something for your trouble, {name}. I'll call again.",
})
reward(800)

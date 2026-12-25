-- Lola calls: her ex-husband's white convertible, the one car she wants back. Only that car
-- counts (the ring marks it); any other white sports car is just a car. Rico calls the police: one
-- star, and the garage is across town. The garage takes the car with the police behind it, too.
rings_at("pond")
rings_after("jake_3_cop")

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
    "{name}, sugar. You don't know me, but I've heard of your good work for Jake. Everybody has.",
    "I'm Lola. I run the Pink Flamingo, down on the beach. Jake isn't the only one on this island who pays for favours.",
    "My ex-husband Rico parked his white convertible a few blocks from you. It was my car before his lawyers got it.",
    "Not any white sports car, sugar. That one. I put a pink ring round it for you.",
    { by = "{name}", text = "And then?" },
    "Then you bring it to a garage across town, and Rico learns to walk. Not the one round the corner, that's the first place he'll look.",
    "He'll be on the phone to the cops before you're in second gear. It's a fast car, sugar. Use it.",
})

local k = kerb(8, 16)
-- parked at the side of the road, along it
local car = spawn_car("car_sport_white", k.road + vector.normalize(k.at - k.road) * 0.25, k.heading + math.pi / 2)
mark(car)
objective("Steal Rico's white convertible")
wait_enter(car) -- that car and no other; wrecked before you get there = failed
unmark(car)
wanted(1)

objective("Rico called the cops: take his car to the garage")
wait_deliver()
dialog("Lola", {
    "Rico's going to cry into his pina colada. Something for your trouble, {name}. I'll call again.",
})
reward(1200)

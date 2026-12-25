-- Salazar's brother Nando, on the west side with three guards and a car with the engine running.
-- When the alarm goes he runs to it and is driven off. Stop the car, or lose him.
rings_at("south-west suburb")

local SPOT = vec(15.5, 1, 18.5) -- a street on the west side

dialog("Ramona", {
    "{name}. The next one is Salazar's little brother. Nando drove the car the night they shot Hector.",
    "He's collecting in the city, on the west side, with three guards. His own car stands right behind him, driver at the wheel.",
    "One shot and he's in it and gone. Shoot the tyres, burn it, block the road, I don't care. He doesn't go home.",
    "There's an SMG in the bin next to you. Hector bought it for the restaurant. It was that kind of restaurant.",
})
give_gun("smg", 120)

local k = kerb_near(SPOT, 0, 0)
while not k do -- a map without that street: any kerb
    k = kerb_near(player_pos(), 10, 18)
    if not k then
        wait_seconds(1)
    end
end
local along = vec(math.cos(k.heading), 0, math.sin(k.heading))
local back = vector.normalize(k.at - k.road)
local car = spawn_car("car_black", k.road + back * 0.25 + along * 0.9, k.heading + math.pi / 2)
local man = spawn_target(k.at, k.heading)
flee_in(man, car)
spawn_guard(k.at + along * 0.5, k.heading, man)
spawn_guard(k.at - along * 0.5, k.heading, man)
spawn_guard(k.at + back * 0.5, k.heading, man)
mark(man)

objective("Kill Nando Salazar before he drives off")
if not wait_kill(man) then
    fail("Nando got away")
end

objective("Get away from there")
local there = player_pos()
wait_until(function()
    return vector.magnitude(player_pos() - there) > 10
end)
reward(2500)
dialog("Ramona", { "Two. Victor buried his brother's car keys with him, I hear. He knows it's me now. Good." })

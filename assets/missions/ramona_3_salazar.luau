-- Victor Salazar himself, in the park by the west beach: armed, tough, with three guards round him
-- and two more on the way in. He doesn't run.
rings_at("south suburb")

local PARK = vec(15, 1, 34.5)

dialog("Ramona", {
    "This is the last one, {name}. Victor sits in the park on the west side of the city and waits for me to send somebody.",
    "Five guards, and he shoots better than any of them. He won't run. A Salazar doesn't, he says.",
    "Buy armour first. Don't walk into the middle of them: stay back, let them come to you, a few at a time.",
    "Take the SMG again. And tell him Hector's kitchen is closed.",
})
give_gun("smg", 180)

local at
if kerb_near(PARK, 0, 4) then
    at = PARK
else -- a map without that park: any kerb
    local k
    repeat
        k = kerb_near(player_pos(), 10, 18)
        if not k then
            wait_seconds(1)
        end
    until k
    at = k.at
end
local man = spawn_target(at, math.pi / 2, true)
for i = 0, 2 do -- round him
    local a = i * math.pi * 2 / 3
    spawn_guard(at + vec(math.sin(a), 0, -math.cos(a)) * 0.9, a, man)
end
spawn_guard(at + vec(2.5, 0, 0), math.pi / 2, man) -- the way the player comes from
spawn_guard(at + vec(0, 0, -2), 0, man)
mark(man)

objective("Kill Victor Salazar")
wait_kill(man)

objective("Get away from there")
wait_until(function()
    return vector.magnitude(player_pos() - at) > 12
end)
reward(5000)
dialog("Ramona", {
    "It's quiet here tonight. First time since spring.",
    "I'm opening the restaurant again, {name}. There's always a table for you. By the wall, facing the door.",
})
return "Hector can rest"

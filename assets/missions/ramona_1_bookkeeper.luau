-- Ramona calls: Salazar's bookkeeper, on a quiet corner with two armed guards. He runs when the
-- alarm goes; too far away and he's gone.
rings_at("south suburb")
rings_after("jake_3_cop")

dialog("Ramona", {
    "So you're {name}. Ramona Vega. You ate at my husband's restaurant once. Everybody did.",
    "They tell me what you did for Jake, and that you didn't blink. I need somebody like that.",
    "Last spring Victor Salazar had Hector shot on his own doorstep. I want it paid back, one man at a time.",
    "We start with Salazar's bookkeeper. White suit, a quiet corner, two men with guns next to him. He runs at the first shot, so make it count.",
    "There's a pistol taped under this phone, too. Put it away (1) until you're close: they shoot at anyone who has a gun out, or comes too near.",
    { by = "{name}", text = "And if I get hit?" },
    "The hospital sells armour, {name}. Hector didn't wear any.",
})
give_gun("pistol", 36)

local k
repeat
    k = kerb_near(player_pos(), 12, 20)
    if not k then
        wait_seconds(1) -- off the road: try again soon
    end
until k
local along = vec(math.cos(k.heading), 0, math.sin(k.heading)) -- the way the sidewalk goes
local man = spawn_target(k.at, k.heading)
spawn_guard(k.at + along * 0.7, k.heading, man)
spawn_guard(k.at - along * 0.7, k.heading, man)
mark(man)

objective("Kill Salazar's bookkeeper")
if not wait_kill(man) then
    fail("The bookkeeper got away")
end

objective("Get away from there")
local there = player_pos()
wait_until(function()
    return vector.magnitude(player_pos() - there) > 10
end)
reward(1500)
dialog("Ramona", { "They tell me he was still holding his pencil. That's one, {name}. I'll call you." })

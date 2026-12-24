-- Out of town: Jake gets the ferry running again and sends you to New York. Collect from three men who
-- owe him, each on another corner downtown, then stay out of the way of the police.
rings_at("harbour")

dialog("Jake", {
    "I've got money sitting in New York, {name}, and nobody left there I'd trust with it.",
    "The ferry was laid up. I paid the harbour master, so now it runs. The pier is on the north-east shore, just off the road.",
    "Fifty bucks to get out. Coming back is free: nobody who goes there wants to stay.",
})

unlock("ferry")
local PIER = vec(44.5, 1, 15)
target(PIER)
objective("Take the ferry to New York")
-- across: anywhere on New York's side of the water
wait_until(function()
    local p = player_pos()
    return p.x > 90 and p.z < -28
end)

dialog("Jake", {
    "Cheerful, isn't it? Three men owe me. They know you're coming, and they'll have it on them.",
})

local MEN = {
    { at = vec(98.5, 1, -56.6), heading = 0 },
    { at = vec(116.5, 1, -68.6), heading = 0 },
    { at = vec(125.5, 1, -38.6), heading = 0 },
}
for i, m in MEN do
    local who = spawn_person(m.at, m.heading, true)
    target(who)
    objective(string.format("Collect what they owe Jake: %d of %d", i - 1, #MEN))
    if not wait_hand_over(who) then
        fail("He's dead, and so is the debt")
    end
end

target(nil)
dialog("Jake", {
    "All of it? I'm impressed. Keep your share. And look around, there's a pawn shop that doesn't ask questions.",
})
reward(5000)

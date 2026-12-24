-- Heating oil for a house on the Brooklyn waterfront that Krantz has cut off: a slow van full of drums,
-- over the bridge before the boiler man goes home, and every bump costs time. Krantz has three men at the
-- door: leave the van round the corner, get rid of them, then bring it to the door.
rings_at("terminal")

local CORNER = vec(76.5, 1, 66.8) -- down the street, out of their sight
local DOOR = vec(85.5, 1, 68.2)
local MEN = { vec(84.6, 1, 68.5), vec(86.4, 1, 68.6), vec(85.5, 1, 68.7) }

local clock = defs("mission_timers").mission_timers.moe_3_heat

dialog("Moe", {
    "You cold, {name}? My sister's cold. She lives on the Brooklyn waterfront, forty families, and Krantz turned the boiler off. In January!",
    "Empty house burns nice, see. The insurance pays him, he builds something with a doorman.",
    "So I bought oil. Four hundred gallons, don't ask from who. It's in a van round the corner from you, with a ring round it.",
    "The boiler man goes home at six, and he don't wait, he's got a wife. Take the bridge. And no bumps: every time those drums shift you'll lose time tying them down again.",
    { by = "{name}", text = "Is it going to blow up?" },
    "It's heating oil. It's what's behind you that blows up.",
})

local k = kerb_near(player_pos(), 3, 8)
local van = spawn_car("ny_van", k.road + vector.normalize(k.at - k.road) * 0.25, k.heading + math.pi / 2)
mark(van)
objective("Get in the van with the oil")
wait_enter(van)
unmark(van)
stay_in_car("You left the oil in the street")
timer(clock.base + clock.per_cell * road_cells(player_pos(), CORNER))
crash_costs(3)
objective("Bring the oil to the Brooklyn waterfront")
wait_stop(CORNER, 1.2)
timer(nil)
crash_costs(0)

local men = {}
for i, at in MEN do
    men[i] = spawn_guard(at, 0)
end
dialog("Moe", { -- on the van's radio
    "Moe here. My sister's at the window: three suits on the doorstep, and they're not selling encyclopedias.",
    "Leave the van where it is! That's four hundred gallons you're sitting on. Go say hello on foot. There's a box of bullets under the seat.",
})
give_gun("pistol", 48)
stay_in_car(nil)
while #men > 0 do
    for i = #men, 1, -1 do
        if not position(men[i]) then
            table.remove(men, i)
        end
    end
    objective(string.format("Get rid of the men at the door: %d left", #men))
    target(men[1])
    wait_frame()
end

mark(van)
objective("Get back in the van")
wait_enter(van)
unmark(van)
objective("Bring the van to the door")
wait_stop(DOOR, 1.0)
dialog("Moe", {
    "She says the pipes are knocking. Forty families, {name}, and every one of them is sitting there listening to it like it's the opera.",
    "Krantz won't like it. Good. Let him be cold for once.",
})
reward(2800)
return "The heat is on"

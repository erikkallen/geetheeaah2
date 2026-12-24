-- The last one, for all three: pick up Quill and Odette in Number One, drive to the neon square, where Krantz
-- and Captain Brandt are, both armed and with four guards. Both have to go; the two in the cab stay out of
-- it behind the cinema. Then all of the precinct: four stars and a road block, and the ferry pier.
rings_at("ferry")
rings_after("odette_3_freighter", "quill_3_ledger")

local QUILL = vec(17.5, 1, 44.8) -- the terminal
local ODETTE = vec(2.5, 1, 32.2) -- in front of her club
local SQUARE = vec(10.5, 1, 37.8) -- the kerb south of the square, the cinema between you and them
local KRANTZ = vec(10.5, 1, 28.3)
local BRANDT = vec(9.3, 1, 28.9)
local GUARDS = { vec(8.3, 1, 30.4), vec(12.7, 1, 30.4), vec(9.2, 1, 26.9), vec(11.9, 1, 26.9) }
local PIER = vec(8.5, 1, 78.2)

dialog("Moe", {
    "{name}. Pull up a phone. I got Quill here and I got Odette here, and they don't even like each other, and for once they're saying the same thing.",
    "Krantz is on the neon square tonight, buying it. The cinema, the hotel, my lot, everything. Captain Brandt's there to hold his pen.",
    { by = "{name}", text = "Quill has the ledger. Why doesn't he arrest them?" },
    "He's going to try! With his hat on! That's why you're driving.",
    "Number One's round the corner from you. Pick him up at the terminal, pick her up at the club, and park behind the cinema where it's quiet. Then you go round the front.",
    "They're both carrying, and there's four more. Armour, {name}. And when it's done, everybody back in the cab and down to the ferry. I'll keep the meter off.",
})
give_gun("smg", 240)

local k = kerb_near(player_pos(), 3, 8)
local cab = spawn_car("ny_cab", k.road + vector.normalize(k.at - k.road) * 0.25, k.heading + math.pi / 2)
mark(cab)
objective("Get in Number One")
wait_enter(cab)
unmark(cab)
stay_in_car("You left Number One")

local friends = { spawn_person(QUILL, math.pi, true, "ny_detective"), spawn_person(ODETTE, 0, true, "ny_boss") }
for _, f in friends do
    mark(f)
end
for n = 0, 1 do
    objective(string.format("Pick up Quill and Odette: %d of 2", n))
    local i = wait_pick_up(friends, 1.0)
    if not i then
        fail("One of your friends is dead")
    end
    table.remove(friends, i)
end
dialog("Odette", {
    "Detective. You still owe me for a window.",
    { by = "Quill", text = "Nineteen seventy-four. I have it written down." },
    { by = "{name}", text = "Can we do this afterwards?" },
})
objective("Park behind the cinema on the neon square")
wait_stop(SQUARE, 1.0)
stay_in_car(nil)
friends = let_out(SQUARE)
dialog("Quill", {
    "I've read them the warrant over the radio. Brandt laughed. That's resisting.",
    { by = "Odette", text = "We shall wait here, where the walls are. Do come back, my dear, neither of us can drive." },
})

local krantz = spawn_target(KRANTZ, 0, true)
local brandt = spawn_target(BRANDT, 0, true)
set_look(brandt, "ny_detective")
for _, at in GUARDS do
    spawn_guard(at, 0, krantz)
end
mark(krantz)
mark(brandt)
objective("Kill Krantz and Captain Brandt")
wait_frame() -- they are there from the next frame on
wait_until(function()
    local a, b = position(krantz), position(brandt)
    target(a and krantz or b and brandt or nil)
    return not a and not b
end)
target(nil)

mark(cab)
objective("Get back to Number One")
wait_enter(cab)
unmark(cab)
stay_in_car("You left Quill and Odette")
objective("Let Quill and Odette get in")
while #friends > 0 do
    local i = wait_pick_up(friends, 1.5)
    if not i then
        fail("One of your friends is dead")
    end
    table.remove(friends, i)
end
wanted(4)
road_block()
objective("Lose the police")
wait_wanted(0)

objective("Last stop: the ferry pier")
wait_stop(PIER, 1.0)
let_out()
dialog("Quill", {
    "For the record: two men were found on the neon square, and one ledger in the mail. Case closed. I'll have to learn what to do with an evening.",
    { by = "Odette", text = "Come to the club, Detective. There is a table by the window. The new one." },
    { by = "Moe", text = "Everybody out of my cab! ...{name}. There was a bag in Krantz's safe, Jake's name on it. I took his name off. It's yours." },
    { by = "Moe", text = "The boat goes whenever you want. But I got eleven cabs now, and all of them run. If you ever need a job." },
})
reward(12000)
return "New York owes you one"

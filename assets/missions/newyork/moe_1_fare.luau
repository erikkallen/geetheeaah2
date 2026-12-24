-- Moe calls as you step off the ferry: what's where in New York, and a first fare. Mr. Abbott says he's a
-- doctor who is needed at the hospital, fast. At the door two detectives are waiting for him: one star, and
-- he'd like to go somewhere else. He leaves his pistol on the back seat: your first gun here.
rings_at("ferry")

local TRINITY = vec(5.5, 1, 52.2) -- the kerb in front of the church
local HOSPITAL = vec(28.5, 1, 16.8) -- midtown's, at the door
local WEST_SIDE = vec(-15.5, 1, -9.2) -- a street beside the park

local clock = defs("mission_timers").mission_timers.moe_1_fare

dialog("Moe", {
    "You're {name}? Off the boat, no car, no gun, and you pick up a ringing phone. You'll fit right in.",
    "Moe. I got eleven cabs and six of them run. Jake said you drive. Jake also said he's got money here. Everybody's got money here, and Krantz is sitting on it.",
    { by = "{name}", text = "Who's Krantz?" },
    "Who's Krantz, it says. The landlord. I'll tell you when the meter's running.",
    "So, the city. You're downtown, at the bottom. The neon's in the middle, then the park, then Harlem. Docks on the left, Brooklyn on the right, over a bridge. Don't fall in, it's cold.",
    "Now work. There's a cab round the corner with a ring round it, and a fare at Trinity church. A doctor, he says. In a hurry, they all say.",
    "And any checker cab you find, sit in it, push C, and you're a cabbie. Nobody checks. That's how I started.",
})

local k = kerb_near(player_pos(), 3, 8)
local cab = spawn_car("ny_cab", k.road + vector.normalize(k.at - k.road) * 0.25, k.heading + math.pi / 2)
mark(cab)
objective("Get in Moe's cab")
wait_enter(cab)
unmark(cab)
stay_in_car("You left Moe's cab")

local abbott = spawn_person(TRINITY, 0, true, "ny_person_5")
mark(abbott)
objective("Pick up the doctor at Trinity church")
if not wait_pick_up(abbott, 1.0) then
    fail("The fare is dead")
end
dialog("Abbott", {
    "The hospital in midtown, driver, quick as you can. I'm Dr. Abbott. I'm expected.",
    { by = "{name}", text = "Somebody sick?" },
    "Somebody will be, if I'm late.",
})

timer(clock.base + clock.per_cell * road_cells(player_pos(), HOSPITAL))
objective("Drive Dr. Abbott to the midtown hospital")
target(HOSPITAL)
wait_until(function()
    return vector.magnitude(player_pos() - HOSPITAL) < 4
end)
timer(nil)
dialog("Abbott", {
    "Don't stop! Drive on, drive on. The two men at the door, in raincoats. Don't look at them.",
    { by = "{name}", text = "You said you were expected." },
    "I am. By them. I'm not that kind of doctor. I'm not any kind of doctor. I do the books for a man named Krantz. Did.",
})
wanted(1)
target(nil)
objective("Lose the police")
wait_wanted(0)

objective("Take Abbott to the West Side")
wait_stop(WEST_SIDE, 1.0)
let_out()
dialog("Abbott", {
    "Here is fine. Nobody I know can afford to live here, and nobody I'm afraid of would want to.",
    "I can't pay you what that was worth. Look on the back seat. I never learned to use it, and now I'd rather not have it on me.",
})
give_gun("pistol", 36)
reward(1000)
return "$ 1,000 and a pistol"

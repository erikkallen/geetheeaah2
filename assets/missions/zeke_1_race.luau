-- Zeke calls, who takes bets: a street race round the west island, in the car waiting at the line. In
-- before the last of the others is enough. From then on there are street races on the road.
rings_at("west island")
rings_after("jake_3_cop")

local race = defs("street_jobs").story_jobs.race

dialog("Zeke", {
    "{name}! Zeke. I take bets, on anything that moves. My driver didn't show up, and people have put money on that car.",
    "It's the yellow one with the ring round it, on the flag. Get in and you race three others, once round this side of the island.",
    { by = "{name}", text = "Through the traffic?" },
    "That's what they're betting on. Follow the arrow past every checkpoint. Don't come in last and don't leave my car behind, and the prize is yours.",
})

local heading = math.rad(race.heading)
local line = vec(race.at[1], 1, race.at[2])
local flag = spawn_object("race_start", line)
local car = spawn_car("car_sport_yellow", line - vec(math.cos(heading), 0, math.sin(heading)) * 0.19, heading)
mark(car)
objective("Get in Zeke's car")
wait_enter(car)
unmark(car)
remove(flag)

local place = script("race")(race)
unlock("street:race")
dialog("Zeke", {
    "Now that's driving! They'll let you in anywhere after this: from now on you can enter street races.",
    "Look for a chequered flag on the road and stop on it in the car you want to race in. Your map (Tab) shows where they all are.",
    "And stay near this phone. I have something for people who can aim, too.",
})
return place .. ". Street races unlocked"

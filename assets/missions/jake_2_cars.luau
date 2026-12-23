-- Fast cars: steal a sports car (or one somebody upgraded at a garage) and deliver it across town.
-- Every crash the car has had costs a tenth of the pay.
rings_at("harbour")

dialog("Jake", {
    "{name}, a buyer wants something fast. A sports car, or anything somebody spent money on at a garage.",
    "Grab one and bring it to the garage I'm marking for you. It's a drive: nobody sells a car on the block it was stolen from.",
    "And {name}? He's paying for a car, not an accordion. Every dent takes ten percent off your money.",
    { by = "{name}", text = "And if I get it fixed first?" },
    "Then I never saw a dent.",
})

objective("Steal an expensive car")
-- what a car is worth: by vehicle kind, or any upgraded car, plus per upgrade level
wait_steal({ cars = { sports = 2000 }, upgraded = 1300, per_upgrade = 40 })

objective("Deliver the car to the garage: every crash costs you 10%")
local worth, crashes = wait_deliver() -- a garage a drive away
reward(math.round(worth * math.max(0, 1 - 0.1 * crashes)))

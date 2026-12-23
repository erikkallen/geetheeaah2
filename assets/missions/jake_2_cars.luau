-- Fast cars: steal a sports car (or one somebody upgraded at a garage) and deliver it.
rings_at("harbour")

dialog("Jake", {
    "{name}, a buyer wants something fast. A sports car, or anything somebody spent money on at a garage.",
    "Grab one and bring it to the garage I'm marking for you. Not a scratch, or no deal.",
})

objective("Steal an expensive car")
-- what a car is worth: by vehicle kind, or any upgraded car, plus per upgrade level
wait_steal({ cars = { sports = 1500 }, upgraded = 1000, per_upgrade = 40 })

objective("Deliver the car to the garage")
local worth = wait_deliver() -- a garage picked at random
reward(worth)

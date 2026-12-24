-- Odette calls: Krantz's limousine, in front of a church in Brooklyn Heights with an armed chauffeur beside
-- it. One of his partners is asleep in the back: let him out at a slip by the water, he calls the police (two
-- stars), and the car goes to a garage downtown. Every dent costs money.
rings_at("neon square")
rings_after("moe_1_fare")

local CHURCH = vec(86.5, 1, 58.75) -- the car, along the kerb across the street from it
local CHAUFFEUR = vec(87.1, 1, 59.4)
local SLIP = vec(76.5, 1, 43.8) -- the end of a street by the East River
local GARAGE = vec(27.5, 1, 62.5) -- downtown's
local PAY, DENT, LEAST = 2400, 150, 1200

dialog("Odette", {
    "You found the telephone. Moe says you have good hands. Moe says a great deal, but he is seldom wrong about hands.",
    "I am Odette. The club across the square is mine, for as long as I can keep Mr. Krantz from having it.",
    "On Thursdays he sits in a church in Brooklyn Heights, to be seen there. His limousine waits outside. I should like it to stop waiting.",
    { by = "{name}", text = "What do you want with his car?" },
    "I want him to take the subway. The garage downtown will know what to do with it.",
    "There is a chauffeur, and he carries a gun. And I paid for a limousine, not for a bent one: a hundred and fifty for every dent.",
})

local limo = spawn_car("ny_limo", CHURCH, math.pi / 2)
local chauffeur = spawn_guard(CHAUFFEUR, 0)
set_look(chauffeur, "ny_fixer")
mark(limo)
objective("Steal Krantz's limousine in Brooklyn Heights")
wait_enter(limo)
unmark(limo)
alarm(chauffeur)
stay_in_car("You left the limousine")
local before = crashes()

objective("Get away from the church")
wait_until(function()
    return vector.magnitude(player_pos() - CHURCH) > 7
end)
dialog("Man in the back", {
    "Mmh. Are we at the opera already? ...You're not Dennis.",
    { by = "{name}", text = "Dennis has the night off." },
    "Do you know whose car this is? Do you know who I am? I'm his partner! Let me out! Let me out this instant!",
})
objective("Let Krantz's partner out by the water")
wait_stop(SLIP, 1.0)
local partner = spawn_person(SLIP, 0, false, "ny_person_6")
wait_frame()
walk_to(partner, SLIP + vec(-2.3, 0, 0), true)
dialog("Man in the back", {
    "There is a telephone on this corner! I have a dime! You're finished, do you hear me?",
})
wanted(2)

objective(string.format("Take the limousine to the downtown garage: every dent costs $%d", DENT))
local _, dents = wait_deliver(GARAGE)
dialog("Odette", {
    "He rode home on the subway, between a man with a radio and a man with a chicken. I hear he spoke to neither.",
    "Come back to the square when you are ready for something larger, my dear.",
})
reward(math.max(LEAST, PAY - DENT * math.max(0, dents - before)))

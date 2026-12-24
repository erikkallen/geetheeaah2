-- Number One, Moe's first cab, stolen by the gang at the projects: it stands in their court with three of
-- them round it. Shoot, or walk up without a gun in your hand and be quick. Then a garage on the East Side;
-- every dent costs money.
rings_at("park gate")

local COURT = vec(-27.5, 1, -32.5) -- on the lawn between the towers, nose to the street
local GANG = { vec(-28.7, 1, -33.3), vec(-26.3, 1, -33.6), vec(-26.2, 1, -30.9) }
local GARAGE = vec(17.5, 1, 8.5) -- the East Side's
local PAY, DENT, LEAST = 2200, 100, 1100

dialog("Moe", {
    "{name}, you ever love a car? Don't answer. Number One was my first. Nineteen fifty-eight, one owner, me.",
    "Last night she goes out to Harlem and she don't come back. The kid who drove her came back. On foot, in his socks.",
    "The violet jackets got her. She's in the court at the projects, up in the north-west, and they sit on her like a couch.",
    "There's three. Put that pistol away till you need it, they get nervous. There's bullets for it in the coin box, I keep them with the nickels.",
    "Then the garage on the East Side. And easy on the corners! Every dent is a hundred bucks. She's a lady.",
})
give_gun("pistol", 36)

local cab = spawn_car("ny_cab", COURT, math.pi)
mark(cab)
local gang = {}
for i, at in GANG do
    gang[i] = spawn_guard(at, math.pi)
    set_look(gang[i], i == 2 and "ny_person_10" or "ny_person_9")
end
objective("Steal Number One back from the projects")
wait_enter(cab)
unmark(cab)
for _, g in gang do
    alarm(g)
end

local before = crashes()
objective(string.format("Take Number One to the East Side garage: every dent costs $%d", DENT))
local _, dents = wait_deliver(GARAGE)
dents = math.max(0, dents - before)
dialog("Moe", {
    dents == 0 and "Not a scratch. I'm not crying, it's the exhaust." or string.format("%d dents. I counted them twice. She's home, {name}, she's home.", dents),
    "You know who tells those kids which cabs to take? The man who wants my lot. Krantz. He's buying the whole block, and what he can't buy catches fire.",
})
reward(math.max(LEAST, PAY - DENT * dents))

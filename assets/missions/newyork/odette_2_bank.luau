-- The bank on Wall Street, and this time you go in yourself: past two guards, into the vault, and stay there
-- while the lock is drilled. The alarm goes four seconds early: three stars and a road block. Have a car
-- waiting. Lose them, and bring the deeds to the club.
rings_at("neon square")

local FRONT = vec(14.5, 1, 65.4) -- the sidewalk at the bank's door
local VAULT = vec(14.5, 1, 67.5)
local GUARDS = { vec(13.3, 1, 65.5), vec(15.7, 1, 65.5) }
local CLUB = vec(2.5, 1, 34.3) -- through the club's door
local DRILL, ALARM = 14, 4

dialog("Odette", {
    "Mr. Krantz owns the paper on my club. He lent me the money for the roof, and now he would like the building under it.",
    "The deeds lie in a vault on Wall Street, in a box with his name on it. I would like them to lie somewhere else.",
    "You go in on foot. Two guards at the door, a drill in your bag. Fourteen seconds, my man says, and he has done it in twelve.",
    { by = "{name}", text = "And the alarm?" },
    "Will ring. Leave a fast car at the door with its nose the right way, and do not stand admiring the ceiling.",
    "There is a shotgun in the flower box beside you. The geraniums were dead already.",
})
give_gun("shotgun", 20)

for i, at in GUARDS do
    spawn_guard(at, 0)
end
objective("Go into the bank on Wall Street, on foot")
wait_goto(VAULT, 0.7)

local left, rung = DRILL, false
target(VAULT)
while left > 0 do
    local dt = wait_frame()
    if vector.magnitude(player_pos() - VAULT) < 0.8 then
        left -= dt
        objective(string.format("Stay at the vault: %d s", math.ceil(left)))
    else
        objective("Go back to the vault")
    end
    if left < ALARM and not rung then
        rung = true
        wanted(3)
    end
end

target(nil)
objective("You have the deeds: get in a car and lose the police")
road_block()
wait_wanted(0)

objective("Bring the deeds to the club at the neon square")
wait_goto(CLUB, 0.9)
dialog("Odette", {
    "My grandmother's signature. My father's. And here, look, a little coffee stain, that is mine.",
    "He will know who sent you. Let him. I have not had a roof of my own over my head in six years, my dear. Listen to the rain on it.",
})
reward(5500)
return "The club is Odette's"

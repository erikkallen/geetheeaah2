-- Abbott will talk, and hides on the platform of the elevated railway. Five of the violet jackets come up
-- the stairs for him: stop them before they reach him. Then a car, two stars from Brandt's men, and a church
-- in Brooklyn.
rings_at("West Side")

local PLATFORM = vec(35.5, 3, 5.7)
local ABBOTT = vec(35.5, 3, 7.6) -- its south end: nowhere to go from there
local FOOT = vec(36.5, 1, 9.1) -- of the stairs
local TOP = vec(36.5, 3, 6.6)
local KERB = vec(36.5, 1, 9.8)
local WAVES = { -- where they come from
    { vec(29.5, 1, 9.7) },
    { vec(43.5, 1, 9.7), vec(29.5, 1, 9.7) },
    { vec(29.5, 1, 9.7), vec(43.5, 1, 9.7) },
}
local CHURCH = vec(84.5, 1, 59.2) -- in Brooklyn Heights
local FOUR_DOORS = { ny_sedan = 0, ny_cab = 0, ny_wagon = 0, ny_limo = 0, ny_brougham = 0, ny_van = 0 }

dialog("Quill", {
    "Quill. I found Krantz's bookkeeper. Abbott. Grey suit, briefcase, shakes a lot. He says he knows you.",
    { by = "{name}", text = "He told me he was a doctor." },
    "He'll testify. He's on the platform of the elevated, on the East Side, because no train has stopped there since August.",
    "I told one person where he is. One. So now the wrong people know, and I know what my captain is worth.",
    "They'll come up the stairs with knives, there's no other way up. Get between them and Abbott. There's ammunition under the phone, I signed for it as pencils.",
    "Then take him to the church in Brooklyn Heights. The priest is deaf. It's the safest place in New York.",
})
give_gun("pistol", 72)

local abbott = spawn_person(ABBOTT, 0, false, "ny_person_5")
wait_frame()
walk_to(abbott, ABBOTT) -- he stays there
mark(abbott)
objective("Go up to Abbott on the platform of the elevated")
wait_goto(PLATFORM, 1.2)

dialog("Abbott", {
    "You! The driver! Oh, thank God. They're down there. I counted them twice, it's a habit.",
    "I'll stand here. Behind you. Tell me when it's over.",
})
target(abbott)
for n, wave in WAVES do
    local men = {}
    for i, from in wave do
        men[i] = spawn_person(from, 0, false, i == 1 and "ny_person_9" or "ny_person_10")
        walk_to(men[i], { FOOT, TOP, PLATFORM + vec(0, 0, 0.6), ABBOTT }, true)
        mark(men[i])
    end
    objective(string.format("Keep them away from Abbott: wave %d of %d", n, #WAVES))
    while #men > 0 do
        wait_frame()
        local him = position(abbott)
        if not him then
            fail("Abbott is dead")
        end
        for i = #men, 1, -1 do
            local at = position(men[i])
            if not at then
                table.remove(men, i)
            elseif vector.magnitude(at - him) < 0.45 then
                fail("They got to Abbott")
            end
        end
    end
    wait_seconds(2)
end

target(nil)
objective("Get a car with four doors")
wait_steal({ cars = FOUR_DOORS })
walk_to(abbott, { PLATFORM + vec(0, 0, 0.6), TOP, FOOT, KERB }, true)
objective("Pick up Abbott at the foot of the stairs")
if not wait_pick_up(abbott, 1.0) then
    fail("Abbott is dead")
end
stay_in_car("You left Abbott alone")
dialog("Abbott", {
    "There's a police car behind us. That's good, isn't it?",
    { by = "{name}", text = "Which police?" },
    "Oh. Oh no.",
})
wanted(2)
objective("Lose Captain Brandt's men")
wait_wanted(0)

objective("Take Abbott to the church in Brooklyn Heights")
wait_stop(CHURCH, 1.0)
let_out()
dialog("Abbott", {
    "He keeps two sets of books. One is for the tax. I wrote the other one, and I tore it in three.",
    "Mr. Krantz never looks up, you know. So I put them high. Tell the detective: high.",
})
reward(3200)

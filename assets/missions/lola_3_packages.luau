-- Party favours: four of Lola's regulars wait near the hospital, each for a package. Walk up to
-- them or stop beside them in a car, before the time runs out. Someone dying fails it.
rings_at("hospital")

-- where they wait, at the kerb facing the street
local PLACES = {
    { at = vec(21.5, 1, 37.2), heading = 0 }, -- the hospital's door
    { at = vec(29.8, 1, 39.5), heading = math.pi / 2 }, -- the gun shop's
    { at = vec(33.5, 1, 37.2), heading = 0 }, -- the church's
    { at = vec(25.2, 1, 27.5), heading = -math.pi / 2 }, -- the garage's
}

-- PLACES; on a map without them, `n` kerbs near the player at least `apart` from each other
local function kerbs(n, apart)
    if kerb_near(PLACES[1].at, 0, 0) then
        return PLACES
    end
    local found = {}
    while #found < n do
        local k = kerb_near(player_pos(), 4, 16)
        local free = k ~= nil
        for _, o in found do
            free = free and vector.magnitude(k.at - o.at) >= apart
        end
        if free then
            table.insert(found, k)
        elseif not k then
            wait_seconds(1) -- off the road: try again soon
        end
    end
    return found
end

dialog("Lola", {
    "Four regulars of mine are waiting for a little package each. Party favours, sugar. Don't open them.",
    "They're outside the hospital, the gun shop, the church and the garage, waving. Walk up to each one, or pull up beside them.",
    "Two and a half minutes. My regulars don't like to wait.",
})

local people = {}
for _, k in kerbs(4, 3) do
    local p = spawn_person(k.at, k.heading, true)
    mark(p)
    table.insert(people, p)
end
local total = #people
timer(150)
while #people > 0 do
    objective(string.format("Deliver the packages: %d of %d", total - #people, total))
    local i = wait_hand_over(people, 1.0)
    if not i then
        fail("One of Lola's regulars is dead")
    end
    table.remove(people, i)
    reward(150)
end
reward(math.round(4 * time_left()))
timer(nil)
dialog("Lola", { "All four, and not one complaint. You're a natural, {name}." })

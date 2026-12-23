-- Party favours: four of Lola's regulars wait all over the city, each for a package. Stop beside
-- them in a car (or walk up to them) before the time runs out. The one across from the police
-- station (`hot`) gets you a star. Someone dying fails it.
rings_at("hospital")

-- where they wait, at the kerb facing the street
local PLACES = {
    { at = vec(21.5, 1, 37.2), heading = 0 }, -- the hospital's door
    { at = vec(13.2, 1, 27.5), heading = -math.pi / 2 }, -- the west side garage's
    { at = vec(29.8, 1, 15.5), heading = math.pi / 2 }, -- the pond, across the street
    { at = vec(37.2, 1, 21.5), heading = -math.pi / 2, hot = true }, -- across from the police station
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
    found[n].hot = true
    return found
end

local clock = defs("mission_timers").mission_timers.lola_3_packages

dialog("Lola", {
    "Four regulars of mine are waiting for a little package each. Party favours, sugar. Don't open them.",
    "They're at the hospital, the garage on the west side, the pond, and one right across from the police station. That one likes to live dangerously.",
    "Get a car, you won't make it on foot. Pull up beside them and they'll do the rest. My regulars don't like to wait.",
    { by = "{name}", text = "Across from the police station?" },
    "The cops will want a word the moment you hand that one over. I'd save it for last, sugar.",
})

local places = kerbs(4, 3)
local people, stops = {}, {}
for _, k in places do
    local p = spawn_person(k.at, k.heading, true)
    mark(p)
    table.insert(people, p)
    table.insert(stops, k.at)
end
local total = #people
timer(clock.base + clock.per_cell * road_cells(player_pos(), stops))
while #people > 0 do
    objective(string.format("Deliver the packages: %d of %d", total - #people, total))
    local i = wait_hand_over(people, 1.0)
    if not i then
        fail("One of Lola's regulars is dead")
    end
    table.remove(people, i)
    if table.remove(places, i).hot then
        wanted(1)
    end
    reward(250)
end
reward(math.round(4 * time_left()))
timer(nil)
dialog("Lola", { "All four, and not one complaint. You're a natural, {name}." })

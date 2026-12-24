-- Krantz's real books, in three parts, each hidden somewhere high: a roof beside the elevated, the top of the
-- parking deck, the highest containers in the yard at the docks, where three armed men are looking for it.
-- Before Brandt's search party gets there. Then three stars and a road block, and Quill waits in the park.
rings_at("midtown")

local PARTS = {
    vec(37.5, 3, 6.5), -- the low roof beside the station of the el: up the stairs, over the platform
    vec(-14.5, 3, 34.5), -- the parking deck: up the ramps, by car if you like
    vec(-35.8, 4, 41.5), -- the containers: a ramp from the west, then steel plates
}
local STREET = { vec(36.5, 1, 9.8), vec(-21.2, 1, 34.5), vec(-43.8, 1, 41.5) } -- where a car stops for each
local MEN = { vec(-43.6, 1, 43.2), vec(-40.6, 1, 43.2), vec(-37.6, 1, 43.4) }
local PARK = vec(7.5, 1, -4.2) -- a road in the park, near the statue

local clock = defs("mission_timers").mission_timers.quill_3_ledger

dialog("Quill", {
    "Abbott's ledger. Three parts, three high places. He gave me the list, and somebody has been through my desk since.",
    "One on the low roof beside the elevated, where you kept him alive. One on top of the parking deck, west of the neon. One on the highest containers at the docks.",
    "Brandt is getting a search party together, which means coffee first. You have a few minutes. Get a car before you do anything else.",
    "Krantz has men in the container yard already, three of them. They're looking on the ground. People do.",
    { by = "{name}", text = "And when I have it?" },
    "Then every patrol car in the city will be told you shot somebody. Lose them, and come to the park, the road by the statue. I'll be the one in the raincoat. The other one in a raincoat.",
})

local bags, left = {}, table.clone(PARTS)
for i, at in PARTS do
    bags[i] = spawn_object("money_bag", at, 0)
end
for _, at in MEN do
    spawn_guard(at, math.pi / 2)
end
timer(clock.base + clock.per_cell * road_cells(player_pos(), STREET))
while #left > 0 do
    objective(string.format("Find the parts of the ledger: %d of %d", #PARTS - #left, #PARTS))
    local here
    repeat
        wait_frame()
        local near
        for i, at in left do
            local d = vector.magnitude(at - player_pos())
            if not near or d < near then
                here, near = i, d
            end
        end
        target(left[here])
    until near < 0.6
    remove(table.remove(bags, here))
    table.remove(left, here)
end
timer(nil)
target(nil)

dialog("Captain Brandt", { -- through a megaphone
    "This is Captain Brandt! You on the roof! Put the book down and nobody has to write a report!",
})
wanted(3)
road_block()
objective("Lose the police")
wait_wanted(0)

local quill = spawn_person(PARK, math.pi, true, "ny_detective")
mark(quill)
objective("Bring the ledger to Quill in the park")
if not wait_hand_over(quill, 1.0) then
    fail("Quill is dead")
end
dialog("Quill", {
    "Nine fires. Dates, prices, the name of the man with the matches. And here: 'Capt. B., weekly.' In ink.",
    "Twenty-two years I've been writing reports nobody reads. This one they'll read.",
    "For the record, {name}: thank you. Now stay near Moe's phone.",
})
reward(4000)

-- Taxi duty: taxis.rs starts this when you press C in a taxi, and ends it when you press C again.
-- A fare waves at a kerb a few road cells away; stop beside them and they get in, then drive them
-- to the marker in time and stop. They pay by distance plus the seconds left; then the next one.
local d = defs("taxis").taxis

stay_in_car("You left the taxi")
while true do
    local pickup = kerb_near(player_pos(), d.pickup_cells[1], d.pickup_cells[2])
    local dest = pickup and kerb_near(pickup.road, d.trip_cells[1], d.trip_cells[2])
    if not dest then
        wait_seconds(1) -- off the road, or nowhere to go: try again soon
        continue
    end

    local fare = spawn_person(pickup.at, pickup.heading, true)
    objective(d.pickup_objective)
    if not wait_pick_up(fare, d.stop_radius) then
        fail("The fare is dead")
    end

    timer(d.time_base + d.seconds_per_cell * dest.cells)
    objective(d.dropoff_objective)
    wait_stop(dest.at, d.stop_radius)
    reward(d.base + math.round(d.per_cell * dest.cells) + math.round(d.per_second * time_left()))
    timer(nil)
    let_out()
    passed() -- MISSION PASSED, with what this fare paid

    objective("")
    wait_seconds(d.next_fare)
end

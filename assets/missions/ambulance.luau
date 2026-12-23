-- Ambulance duty: ambulance.rs starts this when you press C in an ambulance you drive, and ends it
-- when you press C again. Round n: n injured people lie at kerbs nearby; stop beside each to load
-- them, in any order, then stop at the hospital before the timer runs out. Every crash costs
-- seconds. The pay grows per patient and per round. Any failure ends the shift.
local d = defs("ambulance").ambulance_job

stay_in_car("You left the ambulance")
crash_costs(d.crash_seconds)
local hosp = hospital()
if not hosp then
    fail("No hospital on this map")
end

-- `n` kerbs near the ambulance, `d.apart` from each other, or nil
local function kerbs(n)
    local found = {}
    for _ = 1, n * 5 do
        local k = kerb_near(player_pos(), d.patient_cells[1], d.patient_cells[2])
        local free = k ~= nil
        for _, o in found do
            free = free and vector.magnitude(k.at - o.at) >= d.apart
        end
        if free then
            table.insert(found, k)
            if #found == n then
                return found
            end
        end
    end
    return nil
end

local level = 1
while true do
    local spots = kerbs(level)
    if not spots then
        wait_seconds(1) -- off the road, or no room: try again soon
        continue
    end
    local patients, far = {}, 0
    for _, k in spots do
        table.insert(patients, spawn_patient(k.at, k.heading))
        far = math.max(far, road_cells(k.at, hosp) or vector.magnitude(k.at - hosp))
    end

    timer(d.time_base + d.seconds_per_patient * level + d.seconds_per_cell * far)
    while #patients > 0 do
        objective(string.format(d.pickup_objective, #patients))
        local i = wait_pick_up(patients, d.stop_radius)
        if not i then
            fail("A patient died")
        end
        table.remove(patients, i)
    end

    objective(d.hospital_objective)
    wait_stop(hosp, d.hospital_radius)
    reward(level * (d.pay_per_patient + d.pay_per_level * level) + math.round(d.per_second * time_left()))
    timer(nil)
    drop_off()
    passed() -- MISSION PASSED, with what this round paid

    objective("")
    level += 1
    wait_seconds(d.next_round)
end

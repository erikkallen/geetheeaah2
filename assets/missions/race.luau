-- A street race: src/street_jobs.rs starts it at its sign, in the car you race in. The course, the
-- rivals and the prizes are the sign's entry in assets/defs/street_jobs.json. A mission hands it its own
-- (`script("race")(entry)`, zeke_1_race.luau): that one can't be given up.
local LANE = 0.19                               -- from the middle of the road
local BEHIND = 0.95                             -- a rival on the grid to the next
local COUNTDOWN = 3
local LIMIT = 3                                 -- seconds a cell of the course: then it's over anyway
local PLACES = { "1st", "2nd", "3rd" }

local r = (...) or street_job()
local course = {}
for i, p in r.course do course[i] = vec(p[1], 1, p[2]) end
-- how far it is from each place to the finish: the course is straight in between
local rest = { [#course] = 0 }
for i = #course - 1, 1, -1 do rest[i] = rest[i + 1] + vector.magnitude(course[i + 1] - course[i]) end

local heading = math.rad(r.heading)
local ahead, right = vec(math.sin(heading), 0, -math.cos(heading)), vec(math.cos(heading), 0, math.sin(heading))
local line = vec(r.at[1], 1, r.at[2])
line_up(line - right * LANE, heading, COUNTDOWN)
stay_in_car("You left your car")
local rivals = {}
for i, rival in r.rivals do
    rivals[i] = { car = spawn_car(rival.sprite, line + right * LANE - ahead * BEHIND * (i - 1), heading), pace = rival.pace }
end
target(course[1])
objective("Get ready: past the arrow each time" .. (if r.give_up then `   [{r.give_up}] give up` else ""))
wait_seconds(COUNTDOWN)
for _, rival in rivals do drive_to(rival.car, course, rival.pace) end

local next, sign = 1, spawn_object("checkpoint", course[1])
local finished, seconds = 0, 0
while true do
    seconds += wait_frame()
    local to_next = vector.magnitude(course[next] - player_pos())
    if to_next < 1 then
        remove(sign)
        next += 1
        if next > #course then
            reward(r.prizes[finished + 1])
            return string.format("%s place, $%d", PLACES[finished + 1], r.prizes[finished + 1])
        end
        target(course[next])
        sign = spawn_object("checkpoint", course[next])
        to_next = vector.magnitude(course[next] - player_pos())
    end
    local mine, place = to_next + rest[next], finished + 1
    for i = #rivals, 1, -1 do
        local left = to_go(rivals[i].car)       -- nil: wrecked, out of the race
        if left == 0 then
            finished += 1
            table.remove(rivals, i)
        elseif left then
            if left < mine then place += 1 end
            -- close to you it's a race: in front they take it easy, behind they hurry
            pace(rivals[i].car, rivals[i].pace * math.clamp(1 + (left - mine) * 0.02, 0.75, 1.35))
        end
    end
    if finished >= #r.prizes then fail("The others are all in: no prize left") end
    if seconds > LIMIT * rest[1] then fail("Too late: everyone went home") end
    objective(string.format("%s of %d   Checkpoint %d of %d", PLACES[place] or "Last", #r.rivals + 1, next, #course))
end

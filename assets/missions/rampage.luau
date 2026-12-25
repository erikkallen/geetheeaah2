-- A rampage: src/street_jobs.rs starts it at its sign. So many kills or wrecks with the gun it lends,
-- in time; the numbers are the sign's entry in assets/defs/street_jobs.json.
local r = street_job()
lend_gun(r.gun, r.ammo)
timer(r.seconds)
local done = 0
while done < r.count do
    local hint = if done == 0 then string.format("   [%s] give up", r.give_up) else ""
    objective(string.format("%s: %d%s", r.goal, done, hint))
    done += wait_kill(r.target)
end
reward(r.prize)

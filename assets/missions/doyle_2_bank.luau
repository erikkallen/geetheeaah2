-- The bank job: a car with four seats, a crew of three from three kerbs, the bank before the vault's
-- clock runs out. They go in, the alarm goes early, a guard comes after them, three stars and a road
-- block; lose the police and bring the crew to the hideout on the west island. Each of the three carries
-- a bag worth $2,000; a dead one's bag is lost, every bump costs $100.
rings_at("marina")

local BANK = vec(25.2, 1, 33.5) -- the kerb in front of the bank, between its bays; the door is east of it
local HIDEOUT = vec(-23.2, 1, 37.5) -- a house on the far side of the west island
local CREW = {
    { at = vec(31.2, 1, 27.5), heading = -math.pi / 2, look = "person_7" }, -- Eddie, at the video store
    { at = vec(27.5, 1, 17.8), heading = math.pi, look = "person_6" }, -- Tina, south of the pond
    { at = vec(19.2, 1, 21.5), heading = -math.pi / 2, look = "person_3" }, -- Dutch, at the diner
}
local BAG, BUMP = 2000, 100

local function kerb(min, max)
    while true do
        local k = kerb_near(player_pos(), min, max)
        if k then
            return k
        end
        wait_seconds(1)
    end
end

local clock = defs("mission_timers").mission_timers.doyle_2_bank

dialog("Doyle", {
    "{name}. The bank on the main street. I've been looking at that door for eleven years.",
    "You need a car with four seats. An ordinary one: no sports car, no truck, no bike. In good shape, because you're not changing it.",
    "Eddie's at the video store again, he thinks that's funny. Tina's by the pond, Dutch is at the diner.",
    "The vault opens on a clock, so don't stroll. Stop right in front, they go in, you stay at the wheel.",
    { by = "{name}", text = "And when it goes wrong?" },
    "Then it's three stars, and they'll close the roads. Lose them first, then bring my people to the house on the west island.",
    "Three people, three bags, two thousand a bag for you. Whoever doesn't make it, their bag doesn't either. And every bump on the way is a hundred off.",
})

objective("Get a car with four seats: no sports car, truck or bike")
wait_steal({ cars = { car = 0, old = 0 } })
stay_in_car("You left the wheel")

-- a map without the bank: any kerbs, apart from each other
local real = kerb_near(BANK, 0, 0) ~= nil
local crew = {}
local spots = {}
for i, c in CREW do
    local at, heading = c.at, c.heading
    while not real do
        local k = kerb(4, 14)
        at, heading = k.at, k.heading
        local free = true
        for _, s in spots do
            free = free and vector.magnitude(s - at) >= 3
        end
        if free then
            break
        end
    end
    spots[i] = at
    crew[i] = spawn_person(at, heading, true, c.look)
    mark(crew[i])
end
for n = 0, 2 do
    objective(string.format("Pick up the crew: %d of 3", n))
    local i = wait_pick_up(crew, 1.0)
    if not i then
        fail("One of the crew is dead")
    end
    table.remove(crew, i)
end

local bank, back = BANK, vec(1, 0, 0)
local depth = 2.3 -- through the door, into the vault room
if not real then
    local k = kerb(6, 14)
    bank, back, depth = k.at, vector.normalize(k.at - k.road), 1.2
end
local along = vec(-back.z, 0, back.x)
local inside = bank + back * depth
spawn_object("bank_sign", bank + vec(0.4, 0, 0.5))

timer(clock.base + clock.per_cell * road_cells(player_pos(), bank))
objective("Stop in front of the bank before the vault locks")
wait_stop(bank, 1.0)
timer(nil)

crew = let_out(bank)
target(bank)
objective("Stay at the wheel: they're going in")
for i, p in crew do
    set_look(p, "robber")
    walk_to(p, { bank, inside + along * (i - 2) * 0.25 })
    wait_seconds(0.5)
end
for s = 20, 9, -1 do -- the alarm goes with 8 s left
    objective(string.format("Stay at the wheel: the vault opens in %d s", s))
    wait_seconds(1)
end

objective("The alarm! Let them get in")
wanted(3)
for _, p in crew do
    carry(p, "money_bag")
    walk_to(p, bank, true)
    wait_seconds(0.4)
end
wait_seconds(0.8) -- the last one is through the door: the guard stands in it
alarm(spawn_guard(bank + back * 0.95, 0))

local bags = 0
while #crew > 0 do
    local i = wait_pick_up(crew, 1.5)
    if i then
        bags += 1
        table.remove(crew, i)
    else -- one of them died: the others still come
        for j = #crew, 1, -1 do
            if not position(crew[j]) then
                table.remove(crew, j)
            end
        end
    end
end
if bags == 0 then
    fail("The crew is dead, and the money's gone")
end

local before = crashes()
road_block()
objective(string.format("Lose the police: %d bags aboard, every bump costs $%d", bags, BUMP))
wait_wanted(0)

local hideout = real and HIDEOUT or kerb(12, 24).at
objective("Take the crew to the hideout")
wait_stop(hideout, 1.0)
let_out()
local pay = bags * BAG
pay = math.max(pay / 2, pay - BUMP * math.max(0, crashes() - before)) -- (a repair takes the bumps away)
dialog("Doyle", {
    bags == 3 and "Three bags, three people. Eleven years, {name}, and it took you one afternoon." or "Not everybody came home. Neither did their bags. We'll drink to them.",
    "You never saw me, I never saw you. Best driver I never met.",
})
reward(pay)

-- Detective Quill calls: Krantz's bagman takes an envelope to somebody every week. Follow his car across the
-- city to the docks, not too close and not too far, and see who takes it.
rings_at("East Side")
rings_after("moe_1_fare")

local CAR = vec(26.5, 1, 10.25) -- at the kerb of the street below the phone
local DOCKS = vec(-43.8, 1, 32.5) -- the warehouse at the docks
local YARD = vec(-42.6, 1, 32.4)
local CAPTAIN = vec(-41.6, 1, 32.4)
local CLOSE, FAR = 2, 11 -- cells: nearer he sees you, further off you lose him
local SEEN, LOST = 4, 8 -- after so many seconds of that

local ANY_CAR = { ny_sedan = 0, ny_cab = 0, ny_wagon = 0, ny_limo = 0, ny_brougham = 0, ny_van = 0, ny_truck = 0, ny_muscle = 0, ny_motorbike = 0, ny_ambulance = 0 }

dialog("Quill", {
    "Quill, detective, second grade. Twenty-two years. For the record, this call isn't happening.",
    "Subject: Leopold Krantz, landlord. Nine of his buildings burnt down since spring. Nobody saw a thing, and it's always the same captain who writes that down.",
    "Every week a man called Rourke drives an envelope to somebody. Brown sedan, he's parked a block south of you. I want to know who opens it.",
    { by = "{name}", text = "You're the police. Follow him yourself." },
    "He knows my car. He knows my hat. You just got off a boat.",
    "Get a car, any car. Stay a few lengths back. If you can read his licence plate, he can read your face. If you can't see him any more, neither can I.",
})

local sedan = spawn_car("ny_sedan_brown", CAR, math.pi * 1.5)
mark(sedan)
target(sedan)
objective("Get a car")
wait_steal({ cars = ANY_CAR })
target(sedan)
objective("Drive up to Rourke's brown sedan")
local function gap(of)
    local at = position(of)
    if not at then
        fail("Rourke never got there")
    end
    return vector.magnitude(at - player_pos())
end
wait_until(function()
    return gap(sedan) < 6
end)

drive_to(sedan, DOCKS)
local close, far = 0, 0
repeat
    local dt, d = wait_frame(), gap(sedan)
    close = if d < CLOSE then close + dt else math.max(0, close - dt)
    far = if d > FAR then far + dt else 0
    if close > SEEN then
        fail("Rourke saw you")
    elseif far > LOST then
        fail("You lost Rourke")
    end
    objective(if d < CLOSE then "Too close: drop back" elseif d > FAR then "You're losing him" else "Follow Rourke, and keep your distance")
until vector.magnitude(position(sedan) - DOCKS) < 1.3

local captain = spawn_person(CAPTAIN, math.pi * 1.5, false, "ny_detective")
local rourke = spawn_person(DOCKS, math.pi / 2, false, "ny_person_7")
wait_frame()
walk_to(captain, CAPTAIN)
walk_to(rourke, YARD)
unmark(sedan)
mark(captain)
target(captain)
local watched = 0
while watched < 6 do
    local dt = wait_frame()
    if not position(captain) or not position(rourke) then
        fail("Dead men don't take envelopes")
    end
    local d = gap(captain)
    if d < CLOSE then
        fail("They saw you")
    end
    if d < 8 then
        watched += dt
    end
    objective(if d < 8 then "See who takes the envelope" else "Get closer, but not too close")
end
dialog("Quill", {
    "Tall, raincoat, brown hat, holds the envelope as if it smells. You're sure?",
    "That's Captain Brandt. My captain. He signed my commendation.",
    "...For the record: twenty past five, warehouse at the docks, two men, one envelope. I'll call you.",
})
reward(1600)

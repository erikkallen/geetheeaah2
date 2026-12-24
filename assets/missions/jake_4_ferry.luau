-- Out of town: Jake gets the ferry running again and sends you to New York. The city's last mission:
-- it's passed as you arrive (New York has a story of its own), and the ferry runs from then on.
rings_at("harbour")

dialog("Jake", {
    "I've got money sitting in New York, {name}, and nobody left there I'd trust with it.",
    "The ferry was laid up. I paid the harbour master, so now it runs. The pier is on the north-east shore, just off the road.",
    "Fifty bucks to get out. Coming back is free: nobody who goes there wants to stay.",
    "Leave your car and your guns here. I'll put a thousand in your pocket for when you land.",
})

unlock("ferry")
target(vec(44.5, 1, 15))
objective("Take the ferry to New York")
wait_arrive("newyork")
reward(1000)

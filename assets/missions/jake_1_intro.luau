-- Jake calls: the debt, and what you'll do about it. Nothing to do yet but listen. His first three
-- missions teach the game (phones, stealing and delivering, guns and the police); nobody else rings
-- before they're passed (`rings_after` in the others' first missions).
rings_at("city centre")

dialog("Jake", {
    "{name}. It's Jake. Don't hang up.",
    "Five hundred grand, {name}. That's what you owe me. I haven't forgotten, and neither have my boys.",
    { by = "{name}", text = "I'll get you your money, Jake. I just need time." },
    "Time costs money. So here's what's going to happen: you're going to do me some favours.",
    "We start small, so I can see what you're made of. Do it well and I'll put in a word: there are others in this town who pay.",
    "Cars first. Expensive ones. I have buyers. Follow the arrow to the next phone that rings.",
})
return "Jake calls" -- the MISSION PASSED line

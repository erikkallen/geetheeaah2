-- Jake calls: the debt, and what you'll do about it. Nothing to do yet but listen.
rings_at("city centre")

dialog("Jake", {
    "{name}. It's Jake. Don't hang up.",
    "Five hundred grand, {name}. That's what you owe me. I haven't forgotten, and neither have my boys.",
    { by = "{name}", text = "I'll get you your money, Jake. I just need time." },
    "Time costs money. So here's what's going to happen: you're going to do me some favours.",
    "Cars. Expensive ones. I have buyers. Stay near a phone, I'll call you.",
})
return "Jake calls" -- the MISSION PASSED line

-- Zeke calls again: a rampage a few blocks on, with a gun he lends. From then on there are rampages.
rings_at("west island")

local rampage = defs("street_jobs").story_jobs.rampage

dialog("Zeke", {
    "{name}, I've got a new bet going. How much damage can one person do in a minute and a half?",
    "There's a skull painted on the sidewalk, a few blocks from you. Go and stand on it, on foot, and you'll find a gun there.",
    { by = "{name}", text = "And then?" },
    "Then the clock runs. Eight people, anyone at all, before the time is up. The police don't bet, so don't expect them to look away.",
})

local at = vec(rampage.at[1], 1, rampage.at[2])
local skull = spawn_object("rampage_start", at)
objective("Go and stand on the skull")
wait_goto(at, 0.6)
remove(skull)

script("rampage")(rampage)
unlock("street:rampage")
dialog("Zeke", {
    "Eight! I'm a rich man, {name}, and you're not doing badly yourself. From now on you can go on a rampage anywhere in town.",
    "Look for a skull on the sidewalk and step on it. You get a gun, a target and a clock, and you keep your own guns for later.",
    "Your map (Tab) shows where they all are.",
})
return string.format("$%d. Rampages unlocked", rampage.prize)

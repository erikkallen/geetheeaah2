-- A message for the police: kill a cop, then lose the heat.
rings_at("police station")

dialog("Jake", {
    "One of the cops has been poking around my business, {name}. They need a reminder of who runs this town.",
    "Kill a cop. Then lose the heat. Get caught or get killed and you never heard of me.",
})

objective("Kill a cop")
wait_kill("cop")

objective("Lose the police")
wait_wanted(0)

reward(2500)
unlock("gunshop:shotgun")

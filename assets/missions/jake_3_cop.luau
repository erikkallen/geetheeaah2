-- A message for the police: kill a cop, then lose the heat: three stars, seen or not.
rings_at("police station")

dialog("Jake", {
    "One of the cops has been poking around my business, {name}. They need a reminder of who runs this town.",
    "There's a pistol taped under this phone. Kill a cop. They look after their own, so expect all of them after you, and they'll shoot. Have a fast car waiting.",
    "Then lose the heat. Stay out of sight, or get the car painted at a garage. Get caught or get killed and you never heard of me.",
    "Pull this off and people will hear about you, {name}. The kind who call.",
})

give_gun("pistol", 36)

objective("Kill a cop")
wait_kill("cop")

wanted(3)
objective("Lose the police")
wait_wanted(0)

reward(4000)
unlock("gunshop:shotgun")

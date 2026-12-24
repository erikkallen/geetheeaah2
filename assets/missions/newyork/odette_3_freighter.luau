-- The freighter at the docks: Krantz's guns come in on it. Up the gangway, five armed men on deck and the
-- captain, who shoots back. Then the harbour police: three stars and a road block.
rings_at("neon square")

local CAPTAIN = vec(-52.5, 2, 28.7) -- on the bow
local CREW = { -- the first is on the quay, the others come at you one or two at a time
    vec(-48.3, 1, 34.2),
    vec(-52.5, 2, 35.5),
    vec(-53.5, 2, 34.5),
    vec(-52.5, 2, 32.0),
    vec(-53.5, 2, 29.3),
}

dialog("Odette", {
    "A ship came in last night, at the docks on the west side. The papers say sewing machines.",
    "They are not sewing machines. Mr. Krantz is tired of lawyers. He is giving every boy in a violet jacket a gun, and my street is on his list.",
    "The captain's name is Voss. He is on the bow, with the manifest in his coat. Without Voss nobody signs, and nothing leaves the hold.",
    "Six men, all of them armed. There is one gangway, so everybody knows where you will come from. Buy armour first. The hospital sells it.",
    { by = "{name}", text = "Any good news?" },
    "Certainly. The dead geraniums have been replaced by a submachine gun.",
})
give_gun("smg", 200)

local captain = spawn_target(CAPTAIN, math.pi, true)
set_look(captain, "ny_dealer")
for i, at in CREW do
    spawn_guard(at, math.pi / 2)
end
mark(captain)
objective("Kill Captain Voss on the freighter at the docks")
wait_kill(captain)

wanted(3)
road_block()
objective("The harbour police: get off the ship and lose them")
wait_wanted(0)
dialog("Odette", {
    "The sewing machines have been impounded. It is in the evening paper, under the weather.",
    "A friend of the late captain sells to the gun shops now, from the crates that fell off. Ask for grenades. Do not ask for me.",
})
reward(5000)
unlock("gunshop:grenade")
return "Grenades at the gun shops"

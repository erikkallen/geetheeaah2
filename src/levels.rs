//! The levels: the first city and New York, one loaded at a time (`Level`). What makes each its
//! own (map, art, people, story) is in assets/defs/levels.json; a field left out there is the
//! city's. A map, atlas, sprite or car that doesn't exist yet falls back to the city's (said once
//! in the log), and is used by itself once it's there.
//!
//! To change level: insert a `GoTo` (and set the next state, if it isn't the editor's). It happens
//! between leaving one state and entering the next, so nothing in play sees the map change.
//! ferry.rs travels, save.rs loads, the editor picks.

use crate::defs::{DEFS_DIR, Defs, settings};
use crate::editor::{Editor, MapRes};
use crate::map::Map;
use crate::missions::{self, Missions};
use crate::save::Elsewhere;
use bevy::prelude::*;
use bevy::state::state::StateTransitionSystems;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// The first city, where the game starts.
pub const CITY: &str = "city";

/// The level that is loaded.
#[derive(Resource, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Level {
    /// Its key in levels.json.
    #[serde(skip)]
    pub name: String,
    /// As the ferry calls it.
    pub title: String,
    pub map: String,
    /// The tiles, in assets/.
    pub atlas: String,
    /// The directory of its story; empty: none. The side jobs (taxi, ambulance) are everywhere the city's.
    pub missions: String,
    /// The file in assets/defs with its `phones` and `callers`; empty: none.
    pub phones: String,
    /// Moving cars: sprite and how often. Empty: the mix in traffic.json.
    pub traffic: BTreeMap<String, u32>,
    /// The police car's sprite, and the officers' (`_walk`, `_down`, `_dead`).
    pub police_car: String,
    pub officer: String,
    pub ambulance: String,
    /// The looks of the people on the street.
    pub people: Vec<String>,
    /// The moving water: `<name>.png` and the foam at its shore, `<name>_foam.png` (water.rs).
    pub water: String,
    /// What can fall from the sky ("rain", "snow"), now and then (weather.rs).
    pub weather: Vec<String>,
    /// How grey the light is: 0 in the sun, 1 at its bleakest (daynight.rs).
    pub grey: f32,
    /// How the HUD, boxes and menus look (style.rs): `neon` or `meter`.
    pub hud: crate::style::Style,
}

impl Default for Level {
    fn default() -> Level {
        Level {
            name: CITY.into(),
            title: "the city".into(),
            map: "assets/map.ron".into(),
            atlas: "tiles.png".into(),
            missions: missions::MISSIONS_DIR.into(),
            phones: "missions.json".into(),
            traffic: BTreeMap::new(),
            police_car: "police_car".into(),
            officer: "officer".into(),
            ambulance: "ambulance".into(),
            people: (1..=9).map(|i| format!("person_{i}")).collect(),
            water: "waves".into(),
            weather: Vec::new(),
            grey: 0.0,
            hud: crate::style::Style::Neon,
        }
    }
}

fn texture(name: &str) -> bool {
    Path::new(&format!("assets/textures/{name}.png")).exists()
}

fn person(name: &str) -> bool {
    ["walk", "down", "dead", "shot"].iter().all(|kind| texture(&format!("{name}_{kind}")))
}

impl Level {
    /// What isn't there yet becomes the city's, or nothing for the story: Jake stays at home.
    fn with_fallbacks(mut self, defs: &Defs) -> Level {
        let city = Level::default();
        let missed = std::cell::RefCell::new(Vec::new());
        let missing = |what: &str| missed.borrow_mut().push(what.to_string());
        let car = |sprite: &str| defs.vehicles.values().any(|v| v.sprites.iter().any(|s| s == sprite)) && texture(sprite);
        if !Path::new(&self.map).exists() {
            missing(&self.map);
            self.map = city.map;
        }
        if !Path::new("assets").join(&self.atlas).exists() {
            missing(&self.atlas);
            self.atlas = city.atlas;
        }
        for (file, dir) in [(&mut self.missions, ""), (&mut self.phones, DEFS_DIR)] {
            if !file.is_empty() && !Path::new(dir).join(&*file).exists() {
                missing(file);
                file.clear();
            }
        }
        for (own, citys) in [(&mut self.police_car, city.police_car), (&mut self.ambulance, city.ambulance)] {
            if !car(own) {
                missing(own);
                *own = citys;
            }
        }
        if !person(&self.officer) {
            missing(&self.officer);
            self.officer = city.officer;
        }
        self.traffic.retain(|sprite, _| car(sprite) || { missing(sprite); false });
        self.people.retain(|look| person(look) || { missing(look); false });
        if self.people.is_empty() {
            self.people = city.people;
        }
        let missed = missed.into_inner();
        if !missed.is_empty() {
            info!("level {}: not there yet, so the city's (or no story): {}", self.name, missed.join(", "));
        }
        self
    }
}

/// Every level there is, the first city first.
#[derive(Resource)]
pub struct Levels(pub Vec<Level>);

impl Levels {
    pub fn load(defs: &Defs) -> Levels {
        let all: BTreeMap<String, Level> = settings(DEFS_DIR, "levels.json", "levels").unwrap_or_else(|e| panic!("{e}"));
        let mut all: Vec<Level> = all.into_iter().map(|(name, l)| Level { name, ..l }.with_fallbacks(defs)).collect();
        all.sort_by_key(|l| l.name != CITY);
        Levels(all)
    }

    /// The level called `name`; the city if there is none.
    pub fn get(&self, name: &str) -> &Level {
        self.0.iter().find(|l| l.name == name).unwrap_or(&self.0[0])
    }

    /// Where the ferry goes from `here`.
    // ponytail: two levels; a third needs a choice at the pier
    pub fn across(&self, here: &Level) -> Option<&Level> {
        self.0.iter().find(|l| l.name != here.name)
    }
}

/// Maps with unsaved edits of levels that aren't loaded, by name: kept when play goes elsewhere.
#[derive(Resource, Default)]
pub struct Edited(pub BTreeMap<String, Map>);

/// Go to this level, its map already read.
#[derive(Resource)]
pub struct GoTo {
    pub level: Level,
    pub map: Map,
    /// The map is as in its file.
    pub saved: bool,
    /// Unsaved edits of the level you leave are lost (the editor has warned); else kept in `Edited`.
    pub lose_edits: bool,
}

impl GoTo {
    /// `Err`: its map can't be read; stay where you are.
    pub fn new(level: &Level, edited: &mut Edited) -> Result<GoTo, String> {
        let edits = edited.0.remove(&level.name);
        let saved = edits.is_none();
        let map = edits.map_or_else(|| Map::load(&level.map), Ok).map_err(|e| format!("{}: {e}", level.map))?;
        Ok(GoTo { level: level.clone(), map, saved, lose_edits: false })
    }
}

/// The level the game starts in, from the command line.
pub struct LevelsPlugin(pub String);

impl Plugin for LevelsPlugin {
    fn build(&self, app: &mut App) {
        let levels = Levels::load(app.world().resource::<Defs>());
        app.insert_resource(levels.get(&self.0).clone())
            .insert_resource(levels)
            .init_resource::<Edited>()
            .init_resource::<Elsewhere>()
            .add_systems(
                StateTransition,
                switch.run_if(resource_exists::<GoTo>).after(StateTransitionSystems::ExitSchedules).before(StateTransitionSystems::EnterSchedules),
            );
    }
}

fn switch(world: &mut World) {
    let Some(GoTo { level, map, saved, lose_edits }) = world.remove_resource::<GoTo>() else { return };
    let old = std::mem::replace(&mut *world.resource_mut::<Level>(), level.clone());
    let focus = map.middle();
    let mut res = world.resource_mut::<MapRes>();
    let before = res.generation;
    let old_map = std::mem::replace(&mut res.map, map);
    res.generation += 1;
    let mut ed = world.resource_mut::<Editor>();
    let edits = ed.saved != before;
    ed.saved = if saved { before + 1 } else { before };
    (ed.focus, ed.level) = (focus, 0);
    ed.status = format!("{} {}", if saved { "loaded" } else { "unsaved edits of" }, level.map);
    if edits && !lose_edits {
        world.resource_mut::<Edited>().0.insert(old.name.clone(), old_map);
    }
    // each level its own story; what's passed in the other is kept
    if let Some(mut m) = world.remove_resource::<Missions>() {
        let (mut new, scripts, callers) = missions::load(&level);
        let mut elsewhere = world.resource_mut::<Elsewhere>();
        elsewhere.0.entry(old.name).or_default().missions = m.passed();
        if let Some(here) = elsewhere.0.get(&level.name) {
            new.set_passed(&here.missions);
        }
        new.unlocked = std::mem::take(&mut m.unlocked);
        world.insert_resource(new);
        world.insert_resource(scripts);
        world.insert_resource(callers);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_city_is_as_it_was_and_new_york_falls_back() {
        let defs = Defs::load(DEFS_DIR).unwrap();
        let levels = Levels::load(&defs);
        assert_eq!(levels.0.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), [CITY, "newyork"]);
        assert_eq!(levels.0[0], Level::default());
        assert_eq!(levels.get("atlantis").name, CITY);
        assert_eq!([levels.0[0].hud, levels.0[1].hud], [crate::style::Style::Neon, crate::style::Style::Meter]);
        assert_eq!(levels.across(&levels.0[1]).unwrap().name, CITY);

        let missing = || "no_such_thing".to_string();
        let new = Level {
            name: "x".into(),
            map: missing(),
            atlas: missing(),
            missions: missing(),
            phones: missing(),
            traffic: [("car_red".into(), 2), (missing(), 1)].into(),
            police_car: missing(),
            officer: missing(),
            ambulance: missing(),
            people: vec![missing()],
            ..default()
        };
        let got = new.with_fallbacks(&defs);
        let want = Level { name: "x".into(), missions: "".into(), phones: "".into(), traffic: [("car_red".into(), 2)].into(), ..default() };
        assert_eq!(got, want);
    }
}

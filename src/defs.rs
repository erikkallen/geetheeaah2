//! Vehicle and map-object definitions, read from every `*.json` file in assets/defs/.
//!
//! Each file holds one or more sections (`"vehicles"`, `"objects"`, later `"weapons"`...); the
//! files are merged, so each feature can own its own file. The same entry name in two files is
//! an error.
//!
//! Each entry may name `"extends": "<other entry in the same section>"`: it starts as a copy of
//! that entry and overrides only the fields it gives (nested objects such as `handling` merge
//! field by field; lists such as `sprites` are replaced). Unknown fields are ignored, so new
//! ones can be added to the file before the game reads them.
//! Sizes are in cells (1 cell = 128 sprite px: a car is 0.25 x 0.5), speeds in cells per second.

use bevy::prelude::Resource;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub const DEFS_DIR: &str = "assets/defs";

/// Arcade driving model; see `drive` in vehicles.rs for how each number is used. Speeds are
/// cells per second (a car is 0.5 cells, so ~8 m a cell; the player walks 0.8, runs 1.5),
/// accelerations cells per second squared.
#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Handling {
    /// Top speed. Keep police (police.json) between an ordinary car and the sports car, so a
    /// fast car can outrun them. The HUD shows it times 30 as km/h.
    pub max_speed: f32,
    pub reverse_speed: f32,
    /// Throttle. Drag slows the car by `drag` x speed, so `accel / drag` must stay well above
    /// `max_speed` or it never gets there (0 to top: ~2.4 s for a car, ~4.4 s for a truck).
    pub accel: f32,
    pub brake: f32,
    pub drag: f32,
    /// Distance between the axles; the vehicle pivots around the rear one. Not in the file:
    /// worked out from `parts.axles` when the defs load.
    #[serde(default)]
    pub wheelbase: f32,
    /// How far the rear axle (the pivot) sits behind the middle; also from `parts.axles`.
    #[serde(default)]
    pub rear_axle: f32,
    /// Front wheel angle at full lock (radians), standing still; less at speed.
    pub max_steer: f32,
    /// How much full lock shrinks with speed.
    pub steer_falloff: f32,
    /// How fast the wheels follow the steering input, per second ("turn ease").
    pub steer_speed: f32,
    /// How fast sideways sliding dies out; `handbrake_grip` while the handbrake is on.
    pub grip: f32,
    pub handbrake_grip: f32,
    /// With the handbrake on, the back wheels lock: the car turns this many times as fast as
    /// it would steering normally (the tail swings out) and slows by `handbrake_brake` cells/s².
    pub handbrake_turn: f32,
    pub handbrake_brake: f32,
    /// Collision height and the highest step it drives up.
    pub height: f32,
    pub step: f32,
    /// The player's car on a road, not steering, turns back to the nearest of the four tile
    /// directions when within `align_angle` (radians) of it: this share of the error per cell
    /// driven (it doesn't turn standing still). AI cars don't.
    pub align: f32,
    pub align_angle: f32,
}

#[derive(Deserialize, Clone, Debug)]
pub struct VehicleDef {
    /// Textures that drive like this; a map car picks its kind by sprite.
    pub sprites: Vec<String>,
    /// Drawn width and length.
    pub size: [f32; 2],
    /// Collision width and length.
    pub hitbox: [f32; 2],
    pub handling: Handling,
    /// The driver shows, sitting on top (motorbikes); otherwise they're hidden inside.
    #[serde(default)]
    pub rider: bool,
    pub damage: Damage,
    /// Texture left after it explodes.
    pub wreck: String,
    /// Its 3D shape (shapes.rs); flat when not given.
    #[serde(default)]
    pub shape: crate::shapes::Shape,
    pub parts: Parts,
    /// Which of its sprites are service vehicles, and what for.
    #[serde(default)]
    pub service: BTreeMap<String, Service>,
}

/// What you can do on duty in a vehicle.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    /// Wears a roof sign and takes fares (taxis.rs).
    Taxi,
    /// Fetches the injured (ambulance.rs).
    Ambulance,
}

/// Where a vehicle's lights and wheels are on its sprite, in sprite pixels from the sprite's
/// top-left corner: the sprite faces up, so that's the front left; x goes across to the right,
/// y back towards the tail. 128 px = 1 cell, as everywhere (`size` x 128 is the sprite's size).
/// Read from where tools/textures/*.py draws them; a test checks them against the images.
#[derive(Deserialize, Clone, Debug)]
pub struct Parts {
    pub headlights: Vec<[f32; 2]>,
    pub tail_lights: Vec<[f32; 2]>,
    /// The ones left of the middle blink for a left turn, the others for a right turn.
    pub indicators: Vec<[f32; 2]>,
    /// Police and ambulance light bars: they flash in turn (red, blue, red...).
    #[serde(default)]
    pub roof_lights: Vec<[f32; 2]>,
    /// y of the front and the rear axle (the middle of a group of axles).
    pub axles: [f32; 2],
    /// Between the left and right wheels' middles (0 for a motorbike).
    pub track: f32,
}

impl Parts {
    /// A point of the sprite as an offset from the vehicle's middle in cells: x to the right,
    /// y forward. `size` is the def's (width, length) in cells.
    pub fn offset(p: [f32; 2], size: [f32; 2]) -> bevy::math::Vec2 {
        bevy::math::Vec2::new(p[0] / 128.0 - size[0] / 2.0, size[1] / 2.0 - p[1] / 128.0)
    }
}

/// How a vehicle takes damage, catches fire and explodes; see damage.rs.
#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Damage {
    pub health: f32,
    /// Crashes slower than this (closing speed, cells per second) don't count.
    pub min_crash_speed: f32,
    /// A police car ramming it counts as a crash only from this closing speed (they ram a lot).
    pub police_ram_speed: f32,
    /// Below this health it shows dents and cracked glass.
    pub smash_below: f32,
    /// At or below this health it catches fire...
    pub burn_below: f32,
    /// ...and then loses this much health per second until it explodes at 0.
    pub burn_rate: f32,
    /// The explosion hurts cars and kills people within this distance (cells).
    pub explode_radius: f32,
    /// Damage to a car right next to it, less further out.
    pub explode_damage: f32,
    /// Crashes (`min_crash_speed` or faster) until a small flame: random in this range.
    pub small_flame_hits: [u32; 2],
    /// Crashes until a big flame, and the seconds from then until it explodes.
    pub big_flame_hits: u32,
    pub boom_after: f32,
}

/// Editor presets: picking the sprite fills the object brush with these.
#[derive(Deserialize, Clone, Debug)]
pub struct ObjectDef {
    pub sprite: String,
    /// Width in cells; the length follows the image's aspect.
    pub size: f32,
    #[serde(default)]
    pub lift: f32,
    #[serde(default)]
    pub radius: f32,
    #[serde(default)]
    pub trunk: f32,
    /// A car knocks it over instead of stopping, leaving this decal (texture name; "" = none) behind.
    #[serde(default)]
    pub knock: Option<String>,
    /// Cars drive through it (lamp posts): people still walk around it, shots still stop at it.
    #[serde(default)]
    pub cars_pass: bool,
    /// Water sprays out where it was knocked off (hydrants).
    #[serde(default)]
    pub spray: bool,
    /// Which defs file it came from ("objects", "decorations"...): the editor groups by it.
    #[serde(default)]
    pub group: String,
}

/// A gun; see weapons.rs. Picked up from a map object with the same sprite.
#[derive(Deserialize, Clone, Debug)]
pub struct WeaponDef {
    /// The map object (pickup) that gives this weapon.
    pub sprite: String,
    /// Health taken off per pellet that hits.
    pub damage: f32,
    pub shots_per_second: f32,
    /// Full width of the cone pellets fly in (radians).
    pub spread: f32,
    /// Pellets per shot (a shotgun fires several).
    #[serde(default = "one")]
    pub pellets: u32,
    /// How far a shot reaches, in cells.
    pub range: f32,
    /// Ammo a pickup of this gun (or an ammo box while holding it) gives.
    pub ammo: u32,
    /// HUD icon texture (e.g. "icon_pistol"); none shows no icon.
    #[serde(default)]
    pub icon: Option<String>,
    /// What it fires or throws instead of pellets (explosives.rs).
    #[serde(default)]
    pub projectile: Option<ProjectileDef>,
}

/// A rocket, grenade or petrol bomb; see explosives.rs. The weapon's `damage` is that of the
/// blast at its middle, or per second in the fire; its `range` how far a rocket flies, or where
/// something thrown lands on flat ground.
#[derive(Deserialize, Clone, Debug)]
pub struct ProjectileDef {
    /// Its texture and size in cells.
    pub sprite: String,
    pub size: f32,
    /// Texture and size of the weapon in hand, when that isn't the projectile itself.
    #[serde(default)]
    pub held: Option<(String, f32)>,
    /// Over the ground, cells per second.
    pub speed: f32,
    /// Flies in an arc instead of straight on.
    #[serde(default)]
    pub thrown: bool,
    /// Thrown: seconds until it goes off; without, it breaks on what it hits first.
    #[serde(default)]
    pub fuse: Option<f32>,
    /// Of the blast or the fire, cells.
    pub radius: f32,
    /// Leaves a fire for this many seconds instead of a blast.
    #[serde(default)]
    pub burn: Option<f32>,
}

/// An item lying on the map that the player picks up by walking over it; see pickups.rs.
#[derive(Deserialize, Clone, Debug)]
pub struct PickupDef {
    /// The map object sprite that is this item.
    pub sprite: String,
    pub kind: PickupKind,
    /// Health, armor points or money it gives (weapons and ammo: see `WeaponDef::ammo`).
    #[serde(default)]
    pub amount: f32,
    /// Seconds until it is back after being picked up.
    pub respawn: f32,
    /// HUD icon texture of what it gives (e.g. "icon_armor").
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PickupKind {
    /// The gun in assets/defs "weapons" with the same sprite.
    Weapon,
    /// More ammo for the gun held.
    Ammo,
    Health,
    Armor,
    Money,
}

/// One thing a garage sells; see garage.rs and assets/defs/garage.json. Upgrades have a price per
/// level (their count is the top level) and add their numbers once per level to the vehicle's
/// own; repair and respray have one price and can be bought again and again.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct GarageItem {
    pub prices: Vec<u32>,
    pub max_speed: f32,
    pub accel: f32,
    pub brake: f32,
    pub grip: f32,
    /// Added to the vehicle's health (its maximum).
    pub health: f32,
    /// Respray: wanted levels it takes off.
    pub wanted: u32,
    /// Respray: the colours it cycles through, as tints of the car's texture (rgb 0..1).
    pub colours: Vec<[f32; 3]>,
}

fn one() -> u32 {
    1
}

#[derive(Clone, Debug, Resource)]
pub struct Defs {
    pub vehicles: BTreeMap<String, VehicleDef>,
    pub objects: BTreeMap<String, ObjectDef>,
    pub weapons: BTreeMap<String, WeaponDef>,
    pub pickups: BTreeMap<String, PickupDef>,
    pub garage: BTreeMap<String, GarageItem>,
}

impl Defs {
    /// Every `*.json` in `dir`, merged.
    pub fn load(dir: &str) -> Result<Defs, String> {
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .map_err(|e| format!("{dir}: {e}"))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        let texts = files
            .iter()
            .map(|p| std::fs::read_to_string(p).map(|t| (p.display().to_string(), t)).map_err(|e| format!("{}: {e}", p.display())))
            .collect::<Result<Vec<_>, _>>()?;
        Defs::parse_all(texts.iter().map(|(name, text)| (name.as_str(), text.as_str())))
    }

    /// One JSON document.
    #[cfg(test)]
    pub fn parse(text: &str) -> Result<Defs, String> {
        Defs::parse_all([("<text>", text)])
    }

    /// Several JSON documents (name, text), their sections merged.
    pub fn parse_all<'a>(docs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Result<Defs, String> {
        let mut root = Map::new();
        for (name, text) in docs {
            let doc: Value = serde_json::from_str(text).map_err(|e| format!("{name}: {e}"))?;
            let Value::Object(sections) = doc else { return Err(format!("{name}: expected an object")) };
            for (section, entries) in sections {
                let Value::Object(entries) = entries else { return Err(format!("{name}: {section} must be an object")) };
                let merged = root.entry(section.clone()).or_insert_with(|| Value::Object(Map::new()));
                let merged = merged.as_object_mut().unwrap();
                for (key, mut entry) in entries {
                    // objects remember their file, so the editor can group its palette by it
                    if section == "objects"
                        && let Value::Object(fields) = &mut entry
                    {
                        let stem = std::path::Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or(name);
                        fields.entry("group").or_insert_with(|| Value::String(stem.into()));
                    }
                    if merged.insert(key.clone(), entry).is_some() {
                        return Err(format!("{name}: {section}.{key} is defined in another file too"));
                    }
                }
            }
        }
        let root = Value::Object(root);
        let mut vehicles: BTreeMap<String, VehicleDef> = section(&root, "vehicles")?;
        for v in vehicles.values_mut() {
            let [front, rear] = v.parts.axles;
            v.handling.wheelbase = (rear - front) / 128.0;
            v.handling.rear_axle = rear / 128.0 - v.size[1] / 2.0;
        }
        Ok(Defs {
            vehicles, objects: section(&root, "objects")?, weapons: section(&root, "weapons")?, pickups: section(&root, "pickups")?,
            garage: section(&root, "garage")?,
        })
    }

    /// The vehicle kind using this sprite; "car" when none lists it.
    pub fn vehicle(&self, sprite: &str) -> &VehicleDef {
        self.vehicles.values().find(|v| v.sprites.iter().any(|s| s == sprite)).unwrap_or(&self.vehicles["car"])
    }

    /// The service vehicle a car with this sprite is, if any.
    pub fn service(&self, sprite: &str) -> Option<Service> {
        self.vehicle(sprite).service.get(sprite).copied()
    }

    /// The pickup that map objects with this sprite are, if any.
    pub fn pickup(&self, sprite: &str) -> Option<&PickupDef> {
        self.pickups.values().find(|p| p.sprite == sprite)
    }

    pub fn object(&self, sprite: &str) -> Option<&ObjectDef> {
        self.objects.values().find(|o| o.sprite == sprite)
    }
}

/// One section of `file` in `dir` read as `T`: a feature's own settings (not entries, so
/// `Defs` skips the section), like sim_area.rs's.
pub fn settings<T: DeserializeOwned>(dir: &str, file: &str, name: &str) -> Result<T, String> {
    let file = format!("{dir}/{file}");
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
    serde_json::from_value(doc[name].clone()).map_err(|e| format!("{file}: {name}: {e}"))
}

fn section<T: DeserializeOwned>(root: &Value, name: &str) -> Result<BTreeMap<String, T>, String> {
    let empty = Map::new();
    let entries = root.get(name).and_then(Value::as_object).unwrap_or(&empty);
    entries
        .keys()
        .map(|k| {
            let v = resolve(entries, k, 0).map_err(|e| format!("{name}.{k}: {e}"))?;
            Ok((k.clone(), serde_json::from_value(v).map_err(|e| format!("{name}.{k}: {e}"))?))
        })
        .collect()
}

/// The entry with its `extends` chain merged in, base first.
fn resolve(entries: &Map<String, Value>, key: &str, depth: u32) -> Result<Value, String> {
    if depth > 16 {
        return Err("extends loop".into());
    }
    let mut v = entries.get(key).ok_or(format!("extends unknown entry {key:?}"))?.clone();
    let Some(base) = v.as_object_mut().and_then(|o| o.remove("extends")) else { return Ok(v) };
    let mut merged = resolve(entries, base.as_str().ok_or("extends must be a name")?, depth + 1)?;
    merge(&mut merged, v);
    Ok(merged)
}

fn merge(into: &mut Value, over: Value) {
    match (into, over) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in b {
                merge(a.entry(k).or_insert(Value::Null), v);
            }
        }
        (a, b) => *a = b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn police_cars_between_ordinary_and_fastest() {
        let d = Defs::load(DEFS_DIR).unwrap();
        let top = |k: &str| d.vehicles[k].handling.max_speed;
        assert!(top("car") < top("police") && top("police") < top("sports"), "a sports car outruns the police, a car doesn't");
        assert!(top("old") < top("car") && top("truck") < top("car") && top("car") < top("motorbike"));
        // New York's likewise: its police outrun everything but what is worth stealing
        assert!(top("ny_cab") < top("ny_police_car") && top("ny_police_car") < top("ny_motorbike") && top("ny_motorbike") < top("ny_muscle"));
        // and its traffic is all vehicles there are, cabs before anything else
        let traffic: Value = settings(DEFS_DIR, "ny_traffic.json", "ny_traffic").unwrap();
        let mix = traffic["mix"].as_object().unwrap();
        assert!(mix.keys().all(|s| d.vehicles.values().any(|v| v.sprites.contains(s))), "{mix:?}");
        assert!(mix.values().all(|n| n.as_u64() <= mix["ny_cab"].as_u64()));
        assert_eq!(["ny_cab", "car_yellow", "ambulance", "ny_ambulance", "car_red", "ny_police_car"].map(|s| d.service(s)), [Some(Service::Taxi), Some(Service::Taxi), Some(Service::Ambulance), Some(Service::Ambulance), None, None]);
        for (k, v) in &d.vehicles {
            assert!(v.handling.accel / v.handling.drag > v.handling.max_speed * 1.1, "{k} never reaches its top speed");
        }
    }

    #[test]
    fn things_on_the_ground_cast_their_shadow_under_them() {
        // An object is a flat sprite `lift` above its spot (+0.02 when drawn); the sun (editor.rs,
        // from (6, 6, 3)) throws its shadow about 1.1 x that height sideways, so keep the height
        // under 0.4 of its width (less for long thin sprites) or the shadow comes loose. Trunks
        // (trees, lamps, poles) join theirs up; the crane is tall on purpose.
        let d = Defs::load(DEFS_DIR).unwrap();
        for (name, o) in d.objects.iter().filter(|(n, o)| o.trunk == 0.0 && n.as_str() != "crane") {
            assert!(o.lift + 0.02 <= o.size * 0.4 + 1e-4, "{name}: lift {} for size {}: its shadow floats off", o.lift, o.size);
        }
    }

    #[test]
    fn shipped_defs_load_and_inherit() {
        let d = Defs::load(DEFS_DIR).unwrap();
        let (car, sports) = (&d.vehicles["car"], &d.vehicles["sports"]);
        assert_ne!(sports.handling.max_speed, car.handling.max_speed); // overridden
        assert_eq!(sports.handling.reverse_speed, car.handling.reverse_speed); // inherited inside `handling`
        // parts too: the police car has its own roof lights and the car's other lights
        let police = &d.vehicles["police"];
        assert_eq!((police.parts.headlights.clone(), police.parts.roof_lights.len()), (car.parts.headlights.clone(), 2));
        assert!(car.parts.roof_lights.is_empty());
        assert_eq!(d.vehicle("truck_blue").size, [0.3125, 0.75]);
        assert_eq!(d.vehicle("no_such_sprite").sprites, car.sprites);
        assert_eq!(d.object("pine_top").unwrap().lift, 0.5);
        // presets remember their file, for the editor's palette groups
        assert_eq!(d.object("pine_top").unwrap().group, "objects");
        // damage: trucks override some numbers and inherit the rest
        let truck = &d.vehicles["truck"];
        assert_eq!(truck.damage.health, 180.0);
        assert_eq!(truck.damage.burn_below, car.damage.burn_below);
        assert_eq!(truck.wreck, "wreck_truck");
        assert_eq!(sports.wreck, "wreck_car");
    }

    #[test]
    fn files_merge_but_not_twice() {
        let both = Defs::parse_all([("a.json", r#"{"objects": {"x": {"sprite": "x", "size": 1}}}"#), ("b.json", r#"{"objects": {"y": {"sprite": "y", "size": 2}}}"#)]);
        assert_eq!(both.unwrap().objects.len(), 2);
        let twice = Defs::parse_all([("a.json", r#"{"objects": {"x": {"sprite": "x", "size": 1}}}"#), ("b.json", r#"{"objects": {"x": {"sprite": "x", "size": 2}}}"#)]);
        assert!(twice.unwrap_err().contains("another file"));
    }

    #[test]
    fn extends_errors() {
        assert!(Defs::parse(r#"{"objects": {"a": {"extends": "a"}}}"#).unwrap_err().contains("loop"));
        assert!(Defs::parse(r#"{"objects": {"a": {"extends": "b"}}}"#).unwrap_err().contains("unknown"));
    }
}

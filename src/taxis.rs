//! Taxis: the yellow cars (`sprites` in assets/defs/taxis.json) wear a roof sign. Driving one,
//! C starts and stops taxi duty: the side job assets/missions/taxi.luau, a loop of fares (the
//! fare numbers are in taxis.json too). The objective line, the arrow, the timer and MISSION
//! PASSED / FAILED are the missions' own; leaving the taxi or wrecking it fails the job and ends
//! duty, other failures (time up, the fare dead) start it again. The kerbs fares
//! wait at: kerbs.rs.

use crate::common::{Car, Driving};
use crate::damage::Wreck;
use crate::missions::Missions;
use crate::schedule::Stage;
use crate::sprite::{self, PX};
use bevy::prelude::*;
use serde::Deserialize;

/// The side job's script.
pub const SCRIPT: &str = "taxi";
/// Starts and stops taxi duty, in a taxi you're driving.
pub const DUTY_KEY: KeyCode = KeyCode::KeyC;

pub struct TaxisPlugin;

impl Plugin for TaxisPlugin {
    fn build(&self, app: &mut App) {
        let defs = TaxiDefs::load(crate::defs::DEFS_DIR).unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(defs)
            .init_resource::<Duty>()
            .add_systems(Update, toggle_duty.in_set(Stage::Input))
            // before missions.rs runs the job (Effects)
            .add_systems(Update, duty.in_set(Stage::Deaths))
            .add_systems(Update, (sign_taxis, unsign_wrecks).in_set(Stage::Presentation));
    }
}

/// The "taxis" section of assets/defs/taxis.json, what the Rust side needs of it (the fare
/// numbers are taxi.luau's).
#[derive(Resource, Deserialize, Clone, Debug)]
pub struct TaxiDefs {
    /// Car textures that are taxis.
    pub sprites: Vec<String>,
}

impl TaxiDefs {
    pub fn load(dir: &str) -> Result<TaxiDefs, String> {
        let file = format!("{dir}/taxis.json");
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
        let doc: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        serde_json::from_value(doc["taxis"].clone()).map_err(|e| format!("{file}: taxis: {e}"))
    }
}

/// A taxi (by its texture).
#[derive(Component)]
pub struct Taxi;

#[derive(Component)]
struct TaxiSign;

/// Taxi duty: on while the taxi job runs or is about to.
#[derive(Resource, Default, Debug)]
pub struct Duty {
    pub on: bool,
}

fn is_taxi(driving: &Driving, taxis: &Query<(), (With<Taxi>, Without<Wreck>)>) -> Option<Entity> {
    driving.0.filter(|&e| taxis.contains(e))
}

fn toggle_duty(keys: Res<ButtonInput<KeyCode>>, driving: Res<Driving>, taxis: Query<(), (With<Taxi>, Without<Wreck>)>, mut missions: ResMut<Missions>, mut duty: ResMut<Duty>) {
    if !keys.just_pressed(DUTY_KEY) || is_taxi(&driving, &taxis).is_none() {
        return;
    }
    if duty.on {
        duty.on = false;
        if missions.side_job() == Some(SCRIPT)
            && let Some(run) = &mut missions.run
        {
            run.stop = true;
        }
    } else if missions.run.is_none() {
        // not in the middle of a story mission
        duty.on = true;
    }
}

/// On duty in a taxi, the job runs (again, after a fare failed).
fn duty(driving: Res<Driving>, taxis: Query<(), (With<Taxi>, Without<Wreck>)>, mut duty: ResMut<Duty>, mut missions: ResMut<Missions>) {
    let Some(taxi) = is_taxi(&driving, &taxis) else {
        // out of it or wrecked: the job fails by itself
        duty.on = false;
        return;
    };
    if duty.on && missions.run.is_none() {
        missions.start_side(SCRIPT, Some(taxi));
    }
}

/// Taxis get the `Taxi` marker and the roof sign when they appear.
fn sign_taxis(
    mut commands: Commands,
    (defs, vehicles): (Res<TaxiDefs>, Res<crate::defs::Defs>),
    assets: Res<AssetServer>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    cars: Query<(Entity, &MeshMaterial3d<StandardMaterial>), (With<Car>, Without<Taxi>, Without<Wreck>, Added<MeshMaterial3d<StandardMaterial>>)>,
    mut sign: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>,
) {
    for (e, m) in &cars {
        let sprite = materials.get(&m.0).and_then(|m| m.base_color_texture.as_ref()).and_then(|t| assets.get_path(t.id())).and_then(|p| p.path().file_stem()?.to_str().map(String::from));
        let Some(sprite) = sprite.filter(|s| defs.sprites.contains(s)) else { continue };
        let roof = vehicles.vehicle(&sprite).shape.roof();
        let (mesh, material) = sign
            .get_or_insert_with(|| (meshes.add(sprite::quad(24.0 * PX, 12.0 * PX, 0.0, 1.0)), materials.add(sprite::material(assets.load("textures/taxi_sign.png")))))
            .clone();
        commands.entity(e).insert(Taxi).with_child((TaxiSign, Mesh3d(mesh), MeshMaterial3d(material), Transform::from_xyz(0.0, roof + 0.01, 1.5 * PX)));
    }
}

/// A burnt-out taxi loses its sign.
fn unsign_wrecks(mut commands: Commands, wrecks: Query<&Children, (Added<Wreck>, With<Taxi>)>, signs: Query<(), With<TaxiSign>>) {
    for children in &wrecks {
        for c in children.iter().filter(|&c| signs.contains(c)) {
            commands.entity(c).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fare_numbers_make_sense() {
        let text = std::fs::read_to_string(format!("{}/taxis.json", crate::defs::DEFS_DIR)).unwrap();
        let d = &serde_json::from_str::<serde_json::Value>(&text).unwrap()["taxis"];
        let n = |k: &str| d[k].as_f64().unwrap_or_else(|| panic!("taxis.{k}")) as f32;
        let range = |k: &str| [0, 1].map(|i| d[k][i].as_u64().unwrap_or_else(|| panic!("taxis.{k}")) as u32);
        // the time limit can be made at a sensible speed: well under a car's top speed
        let long_time = n("time_base") + n("seconds_per_cell") * 40.0;
        let car = crate::defs::Defs::load(crate::defs::DEFS_DIR).unwrap().vehicles["car"].handling.max_speed;
        assert!(40.0 / long_time < car * 0.7, "{long_time} s for 40 cells");
        assert!(range("trip_cells")[0] > range("pickup_cells")[1] && n("per_second") > 0.0 && n("per_cell") > 0.0);
        assert!(n("stop_radius") > 0.0 && n("next_fare") >= 0.0 && n("base") >= 0.0);
        assert!(d["pickup_objective"].is_string() && d["dropoff_objective"].is_string());
    }

}

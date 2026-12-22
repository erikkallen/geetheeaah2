//! Taxis: the yellow cars (`sprites` in assets/defs/taxis.json) wear a roof sign. Driving one,
//! C starts and stops taxi duty. On duty a fare waits on a sidewalk a few road cells away,
//! waving; stop next to them and they get in, then drive them to the marker within the time
//! and stop: they get out and pay. Then the next one waves. The fare is a mission made in code
//! (missions.rs `PickUp` and `DropOff` steps), so the objective line, the arrow, the timer and
//! MISSION PASSED / FAILED are the missions' own; leaving the taxi or wrecking it fails it.
//!
//! The fare: `base + per_cell` x road cells from the pickup to the destination, plus
//! `per_second` x seconds left; the time limit is `time_base + seconds_per_cell` x road cells.

use crate::common::{Car, Dead, Driving, InPlay, Pedestrian, Rng, Walk, right};
use crate::damage::Wreck;
use crate::editor::MapRes;
use crate::map::{Dir, FULL, Map, Surface};
use crate::missions::{Guidance, Mission, Missions, Step, StepKind};
use crate::pedestrians::spawn_pedestrian;
use crate::schedule::Stage;
use crate::sprite::{self, PX};
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::{HashMap, VecDeque};

/// Starts and stops taxi duty, in a taxi you're driving.
pub const DUTY_KEY: KeyCode = KeyCode::KeyC;

pub struct TaxisPlugin;

impl Plugin for TaxisPlugin {
    fn build(&self, app: &mut App) {
        let defs = TaxiDefs::load(crate::defs::DEFS_DIR).unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(defs)
            .init_resource::<Duty>()
            .add_systems(Update, toggle_duty.in_set(Stage::Input))
            .add_systems(Update, hold_fare.in_set(Stage::Combat))
            // before missions.rs moves the fare on (Effects), after deaths
            .add_systems(Update, duty.in_set(Stage::Deaths))
            .add_systems(Update, (sign_taxis, unsign_wrecks).in_set(Stage::Presentation));
    }
}

/// The "taxis" section of assets/defs/taxis.json.
#[derive(Resource, Deserialize, Clone, Debug)]
pub struct TaxiDefs {
    /// Car textures that are taxis.
    pub sprites: Vec<String>,
    /// The fare waits this many road cells from the taxi (min, max)...
    pub pickup_cells: [u32; 2],
    /// ...and goes this many road cells (min, max).
    pub trip_cells: [u32; 2],
    pub base: u32,
    pub per_cell: f32,
    pub per_second: f32,
    pub time_base: f32,
    pub seconds_per_cell: f32,
    /// Stop this close (cells) to the fare or the destination.
    pub stop_radius: f32,
    /// Seconds from one fare to the next.
    pub next_fare: f32,
    pub pickup_objective: String,
    pub dropoff_objective: String,
}

impl TaxiDefs {
    pub fn load(dir: &str) -> Result<TaxiDefs, String> {
        let file = format!("{dir}/taxis.json");
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
        let doc: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        serde_json::from_value(doc["taxis"].clone()).map_err(|e| format!("{file}: taxis: {e}"))
    }
}

/// What a trip of `cells` road cells pays before the time bonus, and its time limit.
pub fn fare(d: &TaxiDefs, cells: u32) -> (u32, f32) {
    (d.base + (d.per_cell * cells as f32).round() as u32, d.time_base + d.seconds_per_cell * cells as f32)
}

/// A taxi (by its texture).
#[derive(Component)]
pub struct Taxi;

#[derive(Component)]
struct TaxiSign;

/// The hand over a waiting fare's head.
#[derive(Component)]
struct Wave;

/// Taxi duty, and the fare on now.
#[derive(Resource, Default, Debug)]
pub struct Duty {
    pub on: bool,
    /// The pedestrian waiting (despawned once aboard), where they stand and which way they face.
    pub fare: Option<(Entity, Vec3, f32)>,
    pub aboard: bool,
    /// The taxi the fare is for.
    pub taxi: Option<Entity>,
    wave: Option<Entity>,
    /// Seconds until the next fare waves.
    next_in: f32,
}

/// A sidewalk spot next to a road: where to stand, facing the road, and the road cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kerb {
    pub at: Vec3,
    pub heading: f32,
    pub road: IVec3,
}

/// Every kerb on the map: open ground (no roof over it) beside a road cell, one per side.
// ponytail: scans the whole map once per fare (every half minute or so); cache per map
// generation if it shows up in a profile
pub fn kerbs(map: &Map) -> Vec<Kerb> {
    let mut out = Vec::new();
    for (&[x, y, z], b) in &map.blocks {
        if b.surface != Surface::Ground || b.corners != [FULL; 4] || (y + 1..y + 16).any(|l| map.blocks.contains_key(&[x, l, z])) {
            continue;
        }
        let cell = IVec3::new(x, y, z);
        for d in Dir::ALL {
            let road = cell + d.step();
            if map.is_road(road) {
                let s = d.step().as_vec3();
                let at = Vec3::new(x as f32 + 0.5 + s.x * 0.3, y as f32 + 1.0, z as f32 + 0.5 + s.z * 0.3);
                out.push(Kerb { at, heading: heading_of(s.xz()), road });
            }
        }
    }
    out
}

fn heading_of(v: Vec2) -> f32 {
    v.x.atan2(-v.y)
}

/// Road cells reachable from `from` the way traffic may drive (`Map::exits`), and how many cells
/// away.
pub fn road_distances(map: &Map, from: IVec3) -> HashMap<IVec3, u32> {
    let mut dist = HashMap::from([(from, 0)]);
    let mut queue = VecDeque::from([from]);
    while let Some(c) = queue.pop_front() {
        let d = dist[&c];
        for e in map.exits(c) {
            dist.entry(c + e.step()).or_insert_with(|| {
                queue.push_back(c + e.step());
                d + 1
            });
        }
    }
    dist
}

/// A random kerb whose road is `range` road cells away (by `dist`), and how far.
pub fn pick_kerb(kerbs: &[Kerb], dist: &HashMap<IVec3, u32>, range: [u32; 2], rng: &mut Rng) -> Option<(Kerb, u32)> {
    let ok: Vec<(Kerb, u32)> = kerbs.iter().filter_map(|k| dist.get(&k.road).filter(|&&d| d >= range[0] && d <= range[1]).map(|&d| (*k, d))).collect();
    (!ok.is_empty()).then(|| ok[rng.pick(ok.len())])
}

/// The road cell a car is on.
fn road_cell(p: Vec3) -> IVec3 {
    IVec3::new(p.x.floor() as i32, (p.y - 0.5).floor() as i32, p.z.floor() as i32)
}

/// A fare from `taxi_at`: who waits where, where they go, and the mission for it.
pub fn plan_fare(map: &Map, d: &TaxiDefs, taxi_at: Vec3, rng: &mut Rng) -> Option<(Kerb, Kerb, Mission)> {
    let kerbs = kerbs(map);
    let (pickup, _) = pick_kerb(&kerbs, &road_distances(map, road_cell(taxi_at)), d.pickup_cells, rng)?;
    let (dest, cells) = pick_kerb(&kerbs, &road_distances(map, pickup.road), d.trip_cells, rng)?;
    let (pay, time) = fare(d, cells);
    let step = |kind, objective: &str, reward, time| Step { kind, objective: objective.into(), reward, time };
    let mission = Mission {
        id: "taxi".into(),
        title: "Taxi fare".into(),
        reward: 0,
        unlocks: Vec::new(),
        steps: vec![
            step(StepKind::PickUp { at: pickup.at.into(), radius: d.stop_radius }, &d.pickup_objective, 0, None),
            step(StepKind::DropOff { at: dest.at.into(), radius: d.stop_radius, per_second: d.per_second }, &d.dropoff_objective, pay, Some(time)),
        ],
    };
    Some((pickup, dest, mission))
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
        if missions.made.is_some() {
            (missions.run, missions.made) = (None, None);
        }
    } else if missions.run.is_none() {
        // not in the middle of a story mission
        (duty.on, duty.next_in) = (true, 0.0);
    }
}

/// Starts fares, lets the fare in and out, and ends the fare when duty stops.
#[allow(clippy::too_many_arguments)]
fn duty(
    mut commands: Commands,
    time: Res<Time>,
    (defs, map, driving, assets): (Res<TaxiDefs>, Res<MapRes>, Res<Driving>, Res<AssetServer>),
    (mut duty, mut missions, mut guidance, mut rng): (ResMut<Duty>, ResMut<Missions>, ResMut<Guidance>, ResMut<Rng>),
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    taxis: Query<(), (With<Taxi>, Without<Wreck>)>,
    cars: Query<&Car>,
    people: Query<Has<Dead>, With<Pedestrian>>,
) {
    let taxi = is_taxi(&driving, &taxis);
    if taxi.is_none() {
        duty.on = false;
    }
    // leaving or wrecking the taxi fails the fare in missions.rs
    let live = missions.made.is_some() && missions.run.is_some();
    if let Some((fare, ..)) = duty.fare
        && live
        && !duty.aboard
    {
        if people.get(fare).is_ok_and(|dead| dead) || people.get(fare).is_err() {
            (missions.run, missions.made) = (None, None);
            guidance.banner = Some((false, "The fare is dead".into()));
        } else if missions.run.as_ref().is_some_and(|r| r.step > 0) {
            // stopped beside them: in they get
            commands.entity(fare).despawn();
            duty.aboard = true;
        }
    }
    let live = missions.made.is_some() && missions.run.is_some();
    if duty.fare.is_some() && !live {
        // delivered, failed or off duty: out they get, beside the taxi
        if duty.aboard
            && let Some(c) = duty.taxi.and_then(|e| cars.get(e).ok())
        {
            let side = right(c.heading) * (c.half.y + 0.15);
            spawn_pedestrian(&mut commands, c.pos + Vec3::new(side.x, 0.0, side.y), c.heading);
        }
        if let Some(w) = duty.wave.take() {
            commands.entity(w).despawn();
        }
        (duty.fare, duty.aboard, duty.next_in) = (None, false, defs.next_fare);
    }
    if !duty.on || duty.fare.is_some() || missions.run.is_some() {
        return;
    }
    duty.next_in -= time.delta_secs();
    let Some(car) = taxi.and_then(|e| cars.get(e).ok().map(|c| (e, c.pos))) else { return };
    if duty.next_in > 0.0 {
        return;
    }
    let Some((pickup, _, mission)) = plan_fare(&map.map, &defs, car.1, &mut rng) else {
        duty.next_in = 1.0; // off the road, or nowhere to go: try again soon
        return;
    };
    let fare = spawn_pedestrian(&mut commands, pickup.at, pickup.heading);
    let wave = commands
        .spawn((
            InPlay,
            Wave,
            Mesh3d(meshes.add(sprite::quad(32.0 * PX * 1.5, 32.0 * PX * 1.5, 0.0, 1.0))),
            MeshMaterial3d(materials.add(sprite::material(assets.load("textures/taxi_wave.png")))),
            sprite::transform(pickup.at, 0.0, 0.5),
        ))
        .id();
    (duty.fare, duty.taxi) = (Some((fare, pickup.at, pickup.heading)), Some(car.0));
    duty.wave = Some(wave);
    missions.start_made(mission, car.0);
}

/// The waiting fare stands still facing the road, the hand over them waving.
// ponytail: puts them back every frame after pedestrians.rs walked them a step; a "hold" marker
// that `wander` skips if that ever shows
fn hold_fare(
    time: Res<Time>,
    duty: Res<Duty>,
    mut people: Query<(&mut Pedestrian, &mut Walk, &mut Transform), (Without<Dead>, Without<Wave>)>,
    mut waves: Query<&mut Transform, With<Wave>>,
) {
    let Some((e, at, heading)) = duty.fare.filter(|_| !duty.aboard) else { return };
    let Ok((mut p, mut w, mut t)) = people.get_mut(e) else { return };
    (p.pos, p.heading, w.moving) = (at, heading, false);
    *t = sprite::transform(at, heading, 0.03);
    if let Some(mut t) = duty.wave.and_then(|w| waves.get_mut(w).ok()) {
        let s = time.elapsed_secs();
        *t = sprite::transform(at + Vec3::new(0.0, 0.0, -0.3 - 0.04 * (s * 6.0).sin().abs()), 0.35 * (s * 8.0).sin(), 0.5);
    }
}

/// Taxis get the `Taxi` marker and the roof sign when they appear.
fn sign_taxis(
    mut commands: Commands,
    defs: Res<TaxiDefs>,
    assets: Res<AssetServer>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    cars: Query<(Entity, &MeshMaterial3d<StandardMaterial>), (With<Car>, Without<Taxi>, Without<Wreck>, Added<MeshMaterial3d<StandardMaterial>>)>,
    mut sign: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>,
) {
    for (e, m) in &cars {
        let sprite = materials.get(&m.0).and_then(|m| m.base_color_texture.as_ref()).and_then(|t| assets.get_path(t.id())).and_then(|p| p.path().file_stem()?.to_str().map(String::from));
        if !sprite.is_some_and(|s| defs.sprites.contains(&s)) {
            continue;
        }
        let (mesh, material) = sign
            .get_or_insert_with(|| (meshes.add(sprite::quad(24.0 * PX, 12.0 * PX, 0.0, 1.0)), materials.add(sprite::material(assets.load("textures/taxi_sign.png")))))
            .clone();
        commands.entity(e).insert(Taxi).with_child((TaxiSign, Mesh3d(mesh), MeshMaterial3d(material), Transform::from_xyz(0.0, 0.01, 1.5 * PX)));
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
    use crate::checks::maps;
    use crate::missions::{Progress, Run, Seen, advance};

    fn defs() -> TaxiDefs {
        TaxiDefs::load(crate::defs::DEFS_DIR).unwrap()
    }

    #[test]
    fn the_fare_grows_with_distance_and_time_left() {
        let d = defs();
        let (short, short_time) = fare(&d, 10);
        let (long, long_time) = fare(&d, 40);
        assert_eq!(short, d.base + (d.per_cell * 10.0).round() as u32);
        assert!(long > short && long_time > short_time);
        // the time limit can be made at a sensible speed: well under a car's top speed
        let car = crate::defs::Defs::load(crate::defs::DEFS_DIR).unwrap().vehicles["car"].handling.max_speed;
        assert!(40.0 / long_time < car * 0.7, "{long_time} s for 40 cells");
        assert!(d.trip_cells[0] > d.pickup_cells[1] && d.per_second > 0.0);
    }

    /// An east-west road at z = 2 (x 0..len), sidewalk either side; and an island of road at
    /// x = 100 nobody can drive to.
    fn map(len: i32) -> Map {
        let mut map = maps::strip(len);
        maps::paint(&mut map, 99..102, 0..5, Surface::Ground);
        maps::paint(&mut map, 100..101, 2..3, Surface::Road);
        map
    }

    #[test]
    fn destinations_are_reachable_kerbs_a_trip_away() {
        let map = map(60);
        let kerbs = kerbs(&map);
        // every road cell has a kerb on both sides (the island's road on all four)
        assert_eq!(kerbs.len(), 2 * 60 + 4);
        let from = IVec3::new(5, 0, 2);
        let dist = road_distances(&map, from);
        assert_eq!(dist.get(&IVec3::new(45, 0, 2)), Some(&40));
        assert!(!dist.contains_key(&IVec3::new(100, 0, 2)), "the island");
        let mut rng = Rng(7);
        for _ in 0..50 {
            let (k, cells) = pick_kerb(&kerbs, &dist, [15, 30], &mut rng).unwrap();
            assert!((15..=30).contains(&cells) && k.road.x - 5 == cells as i32, "{k:?} {cells}");
            // they stand at the kerb, facing the road
            assert!(((k.at.z - 2.5).abs() - 0.7).abs() < 1e-4, "{k:?}");
            assert!((k.at.z < 2.0) == (k.heading.abs() > 3.0), "{k:?}");
        }
        assert!(pick_kerb(&kerbs, &dist, [100, 200], &mut rng).is_none(), "nothing that far");
        // a whole fare: pickup near, destination a trip from the pickup
        let d = defs();
        let (pickup, dest, m) = plan_fare(&map, &d, Vec3::new(5.5, 1.0, 2.5), &mut rng).unwrap();
        assert!((pickup.road.x - 5).unsigned_abs() >= d.pickup_cells[0] && (pickup.road.x - 5).unsigned_abs() <= d.pickup_cells[1]);
        assert!((dest.road.x - pickup.road.x).unsigned_abs() >= d.trip_cells[0]);
        assert_eq!(m.steps.len(), 2);
    }

    #[test]
    fn the_fare_steps() {
        let d = defs();
        let mut rng = Rng(3);
        let (_, _, m) = plan_fare(&map(80), &d, Vec3::new(5.5, 1.0, 2.5), &mut rng).unwrap();
        let taxi = World::new().spawn_empty().id();
        let start = || {
            let mut run = Run::new(0, 0, &m);
            run.car = Some((taxi, 0));
            run
        };
        let frame = |run: &mut Run, seen: Seen| {
            run.entered = true;
            advance(&m, run, &Seen { dt: 1.0 / 60.0, ..seen })
        };
        let driving = || Seen { in_car: true, ..default() };
        // waiting: no time limit while they wave
        let mut run = start();
        for _ in 0..600 {
            assert_eq!(frame(&mut run, driving()), Progress::Going);
        }
        // picked up, then delivered with 10 s left
        assert_eq!(frame(&mut run, Seen { arrived: true, ..driving() }), Progress::Paid(0));
        let limit = run.time_left.unwrap();
        run.time_left = Some(10.0 + 1.0 / 60.0);
        let pay = m.steps[1].reward + (d.per_second * 10.0).round() as u32;
        assert_eq!(frame(&mut run, Seen { arrived: true, ..driving() }), Progress::Passed(pay));
        assert!(limit > d.time_base);
        // time up
        let mut run = start();
        frame(&mut run, Seen { arrived: true, ..driving() });
        let mut last = Progress::Going;
        for _ in 0..(limit * 60.0) as u32 + 2 {
            last = frame(&mut run, driving());
            if last != Progress::Going {
                break;
            }
        }
        assert_eq!(last, Progress::Failed("Out of time".into()));
        // the taxi wrecked, or the player out of it, waiting or with the fare aboard
        for picked in [false, true] {
            let mut run = start();
            if picked {
                frame(&mut run, Seen { arrived: true, ..driving() });
            }
            assert_eq!(frame(&mut run.clone(), Seen { car_lost: true, ..driving() }), Progress::Failed("The car was destroyed".into()));
            assert_eq!(frame(&mut run, Seen::default()), Progress::Failed("You left the taxi".into()));
        }
    }
}

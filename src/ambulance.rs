//! Ambulances clear away the dead. A dead pedestrian (an officer too) is a `Corpse`; after `dispatch_after` s one in the simulated area gets an ambulance: an idle one
//! already driving there, or a new one from the edge of the area, out of view. It drives there
//! along the lanes like traffic (traffic.rs `Destination`: the exits that get it there soonest,
//! and a stop in the body's road cell), takes every body within `collect_radius` (they fade
//! out), waits `load_time` s, then drives out of the area and is gone. At most `max` at a time.
//! A body no ambulance reaches fades away after `fade_after` s anyway. When the player goes off, an
//! ambulance left out of the area waits there (`Frozen`) as long as its body is out there as well;
//! a body still in the area gets another one.
//!
//! An ambulance is an ordinary car ("ambulance" in assets/defs/ambulance.json): the player can
//! steal one, and a stolen (or wrecked) one drops its job. Numbers: assets/defs/ambulance.json.
//!
//! Driving one, `DUTY_KEY` (the taxi's) starts and stops ambulance duty: the side job
//! assets/missions/ambulance.luau (its numbers: "ambulance_job" in ambulance.json). Its patients
//! are alive, never a `Corpse`, so no AI ambulance comes for them; any failure ends the shift.

use crate::common::{Car, Dead, Driving, Pedestrian, Player, right};
use crate::damage::Wreck;
use crate::editor::MapRes;
use crate::missions::Missions;
use crate::map::{CarSpawn, Dir, Map};
use crate::schedule::Stage;
use crate::sim_area::{Frozen, SimArea};
use crate::traffic::{CarAi, Destination};
use crate::camera::View;
use bevy::prelude::*;
use serde::Deserialize;
use std::f32::consts::FRAC_PI_2;

pub struct AmbulancePlugin;

impl Plugin for AmbulancePlugin {
    fn build(&self, app: &mut App) {
        let defs = AmbulanceDefs::load(crate::defs::DEFS_DIR).unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(defs)
            .add_systems(Update, toggle_duty.in_set(Stage::Input))
            .add_systems(Update, (mark_bodies, age_bodies, dispatch, ambulances).chain().in_set(Stage::Ai)).add_systems(Update, fade.in_set(Stage::Effects));
    }
}

/// The "ambulance" section of assets/defs/ambulance.json (its own section: defs.rs skips it).
#[derive(Resource, Deserialize, Clone, Debug)]
pub struct AmbulanceDefs {
    /// Ambulances on a job at once.
    pub max: usize,
    /// Seconds a body lies before one is sent; seconds before trying again for one none could reach.
    pub dispatch_after: f32,
    pub retry: f32,
    /// New ones appear at least this far (cells) from the player.
    pub unseen: f32,
    /// Stopped this close to the body: it is taken, with every other within `collect_radius`.
    pub reach: f32,
    pub collect_radius: f32,
    pub load_time: f32,
    /// Seconds before a body nobody took fades away by itself, and how long a fade takes.
    pub fade_after: f32,
    pub fade_time: f32,
}

impl AmbulanceDefs {
    pub fn load(dir: &str) -> Result<AmbulanceDefs, String> {
        let file = format!("{dir}/ambulance.json");
        let text = crate::files::read(&file).map_err(|e| format!("{file}: {e}"))?;
        let doc: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        serde_json::from_value(doc["ambulance"].clone()).map_err(|e| format!("{file}: ambulance: {e}"))
    }
}

/// The side job's script.
pub const SCRIPT: &str = "ambulance";
/// Starts and stops ambulance duty in an ambulance you drive: the taxi's key, duty in a service
/// vehicle.
pub const DUTY_KEY: KeyCode = crate::taxis::DUTY_KEY;

/// The duty key: on (not in the middle of another mission) or off. The job ends by itself when it
/// fails, and with it the shift.
fn toggle_duty(keys: Res<ButtonInput<KeyCode>>, driving: Res<Driving>, ambulances: Query<(), (With<Ambulance>, Without<Wreck>)>, missions: Option<ResMut<Missions>>) {
    // no missions (some tests): no duty
    let (Some(car), Some(mut missions)) = (driving.0.filter(|&e| ambulances.contains(e)), missions) else { return };
    if !keys.just_pressed(DUTY_KEY) {
        return;
    }
    if missions.side_job() == Some(SCRIPT) {
        if let Some(run) = &mut missions.run {
            run.stop = true;
        }
    } else if missions.run.is_none() {
        missions.start_side(SCRIPT, Some(car));
    }
}

/// A dead pedestrian: seconds since, and when to look for an ambulance again.
#[derive(Component, Default)]
pub struct Corpse {
    pub age: f32,
    next_try: f32,
}

/// Going: seconds of fading left, then despawned.
#[derive(Component)]
pub struct Fading(f32);

/// On every car whose def says `"service": "ambulance"` (vehicles.rs `spawn_car`).
#[derive(Component, Default)]
pub struct Ambulance {
    pub job: Job,
}

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Job {
    /// Driving around like traffic, or stolen.
    #[default]
    Idle,
    /// On the way to this body.
    Fetch(Entity),
    /// Stopped by it, seconds left.
    Load(f32),
    /// Off out of the area.
    Leave,
}

/// Spawns an ambulance with an AI driver, idle (for `dispatch`, and tests that place their own).
pub fn spawn_ambulance(commands: &mut Commands, sprite: &str, pos: Vec3, heading: f32) -> Entity {
    crate::vehicles::spawn_car(commands, CarSpawn { pos: pos.into(), angle: heading, sprite: sprite.into(), parked: false, driver: false })
}

fn mark_bodies(mut commands: Commands, dead: Query<Entity, (Added<Dead>, With<Pedestrian>)>) {
    for e in &dead {
        commands.entity(e).insert(Corpse::default());
    }
}

fn age_bodies(mut commands: Commands, time: Res<Time>, defs: Res<AmbulanceDefs>, mut bodies: Query<(Entity, &mut Corpse), Without<Fading>>) {
    for (e, mut c) in &mut bodies {
        c.age += time.delta_secs();
        if c.age > defs.fade_after {
            commands.entity(e).insert(Fading(defs.fade_time));
        }
    }
}

/// Fades out (see-through, then gone).
fn fade(mut commands: Commands, time: Res<Time>, defs: Res<AmbulanceDefs>, mut materials: ResMut<Assets<StandardMaterial>>, mut going: Query<(Entity, &mut Fading, Option<&MeshMaterial3d<StandardMaterial>>)>) {
    for (e, mut f, mat) in &mut going {
        f.0 -= time.delta_secs();
        if f.0 <= 0.0 {
            commands.entity(e).despawn();
        } else if let Some(mut m) = mat.and_then(|m| materials.get_mut(&m.0)) {
            m.alpha_mode = AlphaMode::Blend;
            m.base_color.set_alpha(f.0 / defs.fade_time.max(1e-3));
        }
    }
}

/// The road cell beside a body lying at `pos`: the nearest within a cell and a half.
fn road_beside(map: &Map, pos: Vec3) -> Option<IVec3> {
    let here = IVec3::new(pos.x.floor() as i32, (pos.y - 0.5).floor() as i32, pos.z.floor() as i32);
    let near = (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| here + IVec3::new(dx, 0, dz)));
    let dist = |c: IVec3| Vec2::new(c.x as f32 + 0.5, c.z as f32 + 0.5).distance(pos.xz());
    near.filter(|&c| map.is_road(c)).min_by(|&a, &b| dist(a).total_cmp(&dist(b)))
}

/// Where a new ambulance for `dest` comes in: a road cell in the area that the road enters from
/// outside it, at least `unseen` from `player` and out of view, the fewest cells from the body; and the way it
/// faces.
fn entry(map: &Map, area: &SimArea, dest: &Destination, player: Vec2, unseen: f32, view: &View) -> Option<(IVec3, f32)> {
    let edge = |c: IVec3| Dir::ALL.iter().map(|d| c - d.step()).any(|o| !area.contains_cell(o.x, o.z) && map.is_road(o));
    let far = |c: IVec3| {
        let p = Vec2::new(c.x as f32 + 0.5, c.z as f32 + 0.5);
        p.distance(player) >= unseen && !view.shows(player, p)
    };
    let (cell, n) = dest.cells().filter(|&(c, n)| n > 0 && edge(c) && far(c)).min_by_key(|&(c, n)| (n, c.x, c.z))?;
    // the first step on the way there
    let way = map.exits(cell).into_iter().find(|d| dest.distance(cell + d.step()) == Some(n - 1))?;
    Some((cell, way as usize as f32 * FRAC_PI_2))
}

/// Off out of the area, by the nearest way out ahead (or anywhere, with no way out or no area).
fn send_off(ai: &mut CarAi, map: &Map, area: Option<&SimArea>, car: &Car) {
    let facing = Dir::ALL[((car.heading / FRAC_PI_2).round() as i32).rem_euclid(4) as usize];
    let out = area.and_then(|a| way_out(map, a, cell_of(car.pos), facing));
    ai.dest = out.map(|c| Destination::new(map, c, |x| x == c || area.is_none_or(|a| a.contains_cell(x.x, x.z))));
    (ai.leave_area, ai.rush) = (true, false);
}

/// The nearest road cell just out of the area reachable from `from` driving as traffic does:
/// setting off the way it faces, never turning back but at a dead end.
fn way_out(map: &Map, area: &SimArea, from: IVec3, facing: Dir) -> Option<IVec3> {
    let mut seen = std::collections::HashSet::from([(from, facing as u8)]);
    let mut queue = std::collections::VecDeque::from([(from, facing)]);
    while let Some((c, came)) = queue.pop_front() {
        if !area.contains_cell(c.x, c.z) {
            return Some(c);
        }
        let exits = map.exits(c);
        for &d in exits.iter().filter(|&&d| d != came.rotated(2) || exits.len() == 1) {
            if seen.insert((c + d.step(), d as u8)) {
                queue.push_back((c + d.step(), d));
            }
        }
    }
    None
}

fn cell_of(pos: Vec3) -> IVec3 {
    IVec3::new(pos.x.floor() as i32, (pos.y - 0.5).floor() as i32, pos.z.floor() as i32)
}

/// Sends an ambulance for the longest-lying body in the area nobody is fetching yet, while
/// fewer than `max` are on a job.
#[allow(clippy::too_many_arguments)]
fn dispatch(
    mut commands: Commands,
    (defs, level, view): (Res<AmbulanceDefs>, Res<crate::levels::Level>, Res<View>),
    map: Res<MapRes>,
    area: Option<Res<SimArea>>,
    player: Single<&Player>,
    driving: Res<Driving>,
    cars: Query<&Car>,
    mut bodies: Query<(Entity, &Pedestrian, &mut Corpse), (Without<Fading>, Without<Frozen>)>,
    mut ambulances: Query<(Entity, &Car, &mut Ambulance, &mut CarAi), Without<Frozen>>,
) {
    let busy: Vec<Job> = ambulances.iter().map(|a| a.2.job).filter(|&j| j != Job::Idle).collect();
    if busy.len() >= defs.max {
        return;
    }
    let fetched = |e: Entity| busy.contains(&Job::Fetch(e));
    let Some((body, pos, mut corpse)) = bodies
        .iter_mut()
        .filter(|(e, p, c)| c.age >= defs.dispatch_after && c.age >= c.next_try && !fetched(*e) && area.as_ref().is_none_or(|a| a.contains(p.pos.xz())))
        .max_by(|a, b| a.2.age.total_cmp(&b.2.age))
        .map(|(e, p, c)| (e, p.pos, c))
    else {
        return;
    };
    corpse.next_try = corpse.age + defs.retry;
    let map = &map.map;
    let Some(cell) = road_beside(map, pos) else { return };
    let dest = Destination::new(map, cell, |c| area.as_ref().is_none_or(|a| a.contains_cell(c.x, c.z)));
    // an idle one nearby that can get there, else a new one
    let idle = ambulances.iter_mut().filter(|a| a.2.job == Job::Idle).filter_map(|a| Some((dest.distance(cell_of(a.1.pos))?, a))).min_by_key(|x| x.0);
    if let Some((_, (_, _, mut amb, mut ai))) = idle {
        amb.job = Job::Fetch(body);
        (ai.dest, ai.leave_area, ai.rush) = (Some(dest), true, true);
        return;
    }
    let Some(area) = area else { return };
    let at = driving.0.and_then(|e| cars.get(e).ok()).map_or(player.pos, |c| c.pos).xz();
    let Some((start, heading)) = entry(map, &area, &dest, at, defs.unseen, &view) else { return };
    let p = Vec2::new(start.x as f32 + 0.5, start.z as f32 + 0.5) + right(heading) * LANE;
    if cars.iter().any(|c| c.pos.xz().distance(p) < 1.0) {
        corpse.next_try = corpse.age; // the way in is blocked: next frame
        return;
    }
    let e = spawn_ambulance(&mut commands, &level.ambulance, Vec3::new(p.x, start.y as f32 + 1.0, p.y), heading);
    commands.entity(e).insert(Ambulance { job: Job::Fetch(body) });
}

/// Slower than this (cells/s): stopped. Traffic doesn't brake below 0.1, it rolls to a stop.
const STOPPED: f32 = 0.1;

/// Right-hand lane, as traffic.rs drives.
const LANE: f32 = 0.19;

/// Each ambulance on a job: fetch, load, leave. Stolen or wrecked (no AI driver): the job is off.
#[allow(clippy::too_many_arguments)]
fn ambulances(
    mut commands: Commands,
    time: Res<Time>,
    defs: Res<AmbulanceDefs>,
    map: Res<MapRes>,
    area: Option<Res<SimArea>>,
    mut ambulances: Query<(Entity, &Car, &mut Ambulance, Option<&mut CarAi>, Has<Frozen>)>,
    mut bodies: Query<(Entity, &Pedestrian, &mut Corpse), Without<Fading>>,
) {
    for (e, car, mut amb, ai, frozen) in &mut ambulances {
        let Some(mut ai) = ai else {
            amb.job = Job::Idle;
            continue;
        };
        if amb.job == Job::Idle {
            continue;
        }
        if frozen {
            // left the area (or the area moved off): gone, and another one may come for its body
            // at once; but it waits for the player to come back if the body is out here too
            let waits = match amb.job {
                Job::Fetch(body) => bodies.get_mut(body).is_ok_and(|(_, b, mut corpse)| {
                    corpse.next_try = 0.0;
                    area.as_ref().is_some_and(|a| !a.contains(b.pos.xz()))
                }),
                _ => false,
            };
            if !waits {
                commands.entity(e).despawn();
            }
            continue;
        }
        match amb.job {
            Job::Idle => {}
            Job::Fetch(body) => {
                let Ok((_, b, _)) = bodies.get(body) else {
                    amb.job = Job::Leave;
                    send_off(&mut ai, &map.map, area.as_deref(), car);
                    continue;
                };
                if ai.dest.is_none() {
                    // a new ambulance: its driver came with spawn_car
                    match road_beside(&map.map, b.pos) {
                        Some(cell) => ai.dest = Some(Destination::new(&map.map, cell, |c| area.as_ref().is_none_or(|a| a.contains_cell(c.x, c.z)))),
                        None => {
                            amb.job = Job::Leave;
                            send_off(&mut ai, &map.map, area.as_deref(), car);
                            continue;
                        }
                    }
                    (ai.leave_area, ai.rush) = (true, true);
                }
                if car.vel.length() < STOPPED && car.pos.xz().distance(b.pos.xz()) < defs.reach {
                    for (other, p, _) in &bodies {
                        if p.pos.xz().distance(car.pos.xz()) < defs.collect_radius {
                            commands.entity(other).insert(Fading(defs.fade_time));
                        }
                    }
                    amb.job = Job::Load(defs.load_time);
                }
            }
            Job::Load(left) => {
                let left = left - time.delta_secs();
                amb.job = if left > 0.0 { Job::Load(left) } else { Job::Leave };
                if left <= 0.0 {
                    send_off(&mut ai, &map.map, area.as_deref(), car);
                }
            }
            Job::Leave => {
                if area.as_ref().is_some_and(|a| !a.contains(car.pos.xz())) {
                    commands.entity(e).despawn();
                }
            }
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::map::{Block, FULL, Surface, Tile};

    fn road_map(cells: &[(i32, i32)]) -> Map {
        let mut map = Map::default();
        for &(x, z) in cells {
            map.blocks.insert([x, 0, z], Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface: Surface::Road, flow: 0 });
        }
        map
    }

    #[test]
    fn ambulances_come_in_from_the_edge_out_of_view() {
        let d = AmbulanceDefs::load(crate::defs::DEFS_DIR).unwrap();
        assert!((1..=2).contains(&d.max) && d.fade_after >= 30.0 && d.reach < d.collect_radius);
        // a road west-east along z = 4 across the area (cells 0..48 round chunk (1, 0)), the body
        // beside it at x = 30; one way in from each end
        let cells: Vec<(i32, i32)> = (-10..60).map(|x| (x, 4)).collect();
        let map = road_map(&cells);
        let area = SimArea { centre: IVec2::new(1, 0), chunks: 1, active: (0, 0) };
        let dest = Destination::new(&map, IVec3::new(30, 0, 4), |c| area.contains_cell(c.x, c.z));
        assert_eq!(dest.distance(IVec3::new(0, 0, 4)), Some(30));
        assert_eq!(dest.distance(IVec3::new(-1, 0, 4)), None, "out of the area: not searched");
        // the player stands by the east end: it comes in from the west, facing east
        assert_eq!(entry(&map, &area, &dest, Vec2::new(44.0, 4.5), 12.0, &View::default()), Some((IVec3::new(0, 0, 4), FRAC_PI_2)));
        // by the west end: from the east (x = 47, facing west)
        assert_eq!(entry(&map, &area, &dest, Vec2::new(2.0, 4.5), 12.0, &View::default()), Some((IVec3::new(47, 0, 4), 3.0 * FRAC_PI_2)));
        // then it leaves by the nearest way out
        assert_eq!(way_out(&map, &area, IVec3::new(40, 0, 4), Dir::East), Some(IVec3::new(48, 0, 4)));
        assert_eq!(way_out(&map, &area, IVec3::new(40, 0, 4), Dir::West), Some(IVec3::new(-1, 0, 4)), "no U-turn for a shorter way");
        assert_eq!(road_beside(&map, Vec3::new(30.5, 1.0, 5.6)), Some(IVec3::new(30, 0, 4)));
        assert_eq!(road_beside(&map, Vec3::new(30.5, 1.0, 7.5)), None, "too far from the road");
    }
}

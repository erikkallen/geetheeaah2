//! The police: crimes (`Crime` events) raise the wanted level (`Wanted`, 0..=5), which slowly
//! drops again when nobody sees you. While wanted, police cars turn up on the roads around you
//! and chase you: they ram your car, and stop next to you when you're on foot. Caught (stopped
//! next to on foot, or boxed in in your car) = busted: back at the respawn point, on foot, not
//! wanted and without a weapon (`Busted` event). The police car kind: assets/defs/police.json.

use crate::AppState;
use crate::common::{Car, Driving, Health, InPlay, Pedals, Player, RespawnPoint, Rng, Sinking, Wanted, Weapon, focus};
use crate::damage::{VehicleDamage, Wreck};
use crate::defs::Defs;
use crate::editor::MapRes;
use crate::events::{Busted, Crime, CrimeKind};
use crate::map::{Map, Surface};
use crate::schedule::Stage;
use crate::sprite;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::PI;

pub const MAX_WANTED: u32 = 5;
/// Seconds without crimes, and without a police car close by, for the level to drop by one.
const DECAY_SECS: f32 = 20.0;
/// A police car this close (cells) sees you: the wanted level doesn't drop.
const SEEN_RANGE: f32 = 6.0;
/// At most this many police cars at once (fewer at low levels: one per star).
const MAX_POLICE: usize = 4;
/// Police cars turn up on road cells this far from the player (cells): out of view.
const SPAWN_NEAR: f32 = 8.0;
const SPAWN_FAR: f32 = 14.0;
/// Seconds between two police cars turning up.
const SPAWN_EVERY: f32 = 1.5;
/// Police cars further away than this are gone (new ones come closer).
const DESPAWN_FAR: f32 = 25.0;
/// Seconds after the wanted level drops to 0 before the police go home.
const GO_HOME_SECS: f32 = 6.0;
/// Below this speed (cells per second) a car counts as stopped.
const STOPPED: f32 = 0.3;
/// Throttle on but not moving this long (s): wedged, back up...
const WEDGED_SECS: f32 = 1.0;
/// ...for this long, steering the other way.
const BACK_UP_SECS: f32 = 1.0;
/// On foot: the police aim to stop this close to you (cells, centre to centre).
const STOP_AT: f32 = 0.55;
/// On foot: a police car stopped this close to you for `BUST_ON_FOOT_SECS` busts you.
const BUST_RANGE: f32 = 0.7;
const BUST_ON_FOOT_SECS: f32 = 1.0;
/// In a car: stopped with a police car touching yours for this long busts you.
const BUST_BOXED_SECS: f32 = 2.0;
/// Closer than this (cells) the police drive straight at you; further out they follow the roads.
const DIRECT_RANGE: f32 = 3.0;
/// Following the roads, they aim this many road cells ahead (cuts corners a little).
const LOOK_AHEAD: usize = 2;
/// Seconds between two updates of the road routes to the player.
const ROUTE_EVERY: f32 = 0.5;
/// Two cars this much (cells) beyond their half lengths apart still count as touching.
const TOUCH_MARGIN: f32 = 0.08;

pub struct PolicePlugin;

impl Plugin for PolicePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Heat>()
            .add_systems(OnEnter(AppState::Play), |mut wanted: ResMut<Wanted>, mut heat: ResMut<Heat>| {
                wanted.level = 0;
                *heat = Heat::default();
            })
            .add_systems(Update, (wanted_level, dispatch, chase).chain().in_set(Stage::Ai))
            .add_systems(Update, bust.in_set(Stage::Deaths));
    }
}

/// A police car and its driver's state.
#[derive(Component, Default)]
pub struct Police {
    /// Seconds with the throttle on but not moving.
    wedged: f32,
    /// Seconds of backing up left.
    backing: f32,
}

/// Timers behind the wanted level and getting busted.
#[derive(Resource, Default)]
struct Heat {
    /// Seconds without a crime and unseen, towards the next drop.
    quiet: f32,
    /// Seconds not wanted (for sending the police home).
    calm: f32,
    /// Seconds caught (police stopped next to you, or boxed in).
    caught: f32,
    /// Seconds until the next police car may turn up.
    spawn_in: f32,
}

/// The wanted level after a crime. Stealing a car alone only gets you one star.
fn after_crime(level: u32, kind: CrimeKind) -> u32 {
    match kind {
        // a punch alone is one star, like stealing a car
        CrimeKind::CarTheft | CrimeKind::Assault => level.max(1),
        CrimeKind::RunOver | CrimeKind::Shooting => (level + 1).min(MAX_WANTED),
        CrimeKind::Murder => (level + 2).min(MAX_WANTED),
    }
}

/// One frame of cooling down: the quiet time grows while unseen, and every `DECAY_SECS` of it
/// takes a star off. Returns the new level and quiet time.
fn cool_down(level: u32, quiet: f32, dt: f32, seen: bool) -> (u32, f32) {
    if level == 0 || seen {
        return (level, 0.0);
    }
    let quiet = quiet + dt;
    if quiet >= DECAY_SECS { (level - 1, 0.0) } else { (level, quiet) }
}

/// How many police cars should be out at this wanted level.
fn wanted_cars(level: u32) -> usize {
    (level as usize).min(MAX_POLICE)
}

/// Where a police car can turn up: the middle of open road cells (nothing on top) between
/// `SPAWN_NEAR` and `SPAWN_FAR` from `at`, as ground positions.
// ponytail: scans every block once per spawn; bucket roads by area if maps get big
fn spawn_spots(map: &Map, at: Vec2, height: f32, step: f32) -> Vec<Vec3> {
    map.blocks
        .iter()
        .filter(|(_, b)| b.surface == Surface::Road)
        .map(|(k, _)| Vec3::new(k[0] as f32 + 0.5, k[1] as f32 + 1.0, k[2] as f32 + 0.5))
        .filter(|p| (SPAWN_NEAR..=SPAWN_FAR).contains(&p.xz().distance(at)))
        .filter_map(|p| {
            let floor = map.ground_at(p.x, p.y, p.z, height, step)?;
            (map.surface_at(p.x, p.y, p.z, height, step) == Some(Surface::Road)).then(|| p.with_y(floor))
        })
        .collect()
}

/// The road cell nearest to `at` (any level, a level counts as a few cells away).
// ponytail: scans every block; fine twice a second
fn nearest_road(map: &Map, at: Vec3) -> Option<IVec3> {
    let cost = |k: &[i32; 3]| Vec2::new(k[0] as f32 + 0.5 - at.x, k[2] as f32 + 0.5 - at.z).length() + 3.0 * (k[1] as f32 + 1.0 - at.y).abs();
    map.blocks.iter().filter(|(_, b)| b.surface.drivable()).map(|(k, _)| k).min_by(|a, b| cost(a).total_cmp(&cost(b))).map(|k| IVec3::from_array(*k))
}

/// Road cells next to `cell`: the four sides, on the same level or one up or down (ramps).
// ponytail: a road bridge right over another road links them too; check ramp corners if maps get bridges
fn road_neighbours(map: &Map, cell: IVec3) -> impl Iterator<Item = IVec3> + '_ {
    [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y]
        .into_iter()
        .flat_map(move |d| (-1..=1).map(move |dl| cell + IVec3::new(d.x, dl, d.y)))
        .filter(|&n| map.is_road(n))
}

/// Steps along the roads from every road cell to `goal` (breadth first).
fn road_steps(map: &Map, goal: IVec3) -> HashMap<IVec3, u32> {
    let mut steps = HashMap::default();
    steps.insert(goal, 0);
    let mut queue = VecDeque::from([goal]);
    while let Some(c) = queue.pop_front() {
        let next = steps[&c] + 1;
        for n in road_neighbours(map, c) {
            if !steps.contains_key(&n) {
                steps.insert(n, next);
                queue.push_back(n);
            }
        }
    }
    steps
}

/// Where to drive from road cell `from`: `LOOK_AHEAD` steps down the route. `None` off the
/// routes (not on a road, or a road not linked to the goal).
fn waypoint(map: &Map, steps: &HashMap<IVec3, u32>, from: IVec3) -> Option<IVec3> {
    let mut at = from;
    for _ in 0..LOOK_AHEAD {
        let left = *steps.get(&at)?;
        match road_neighbours(map, at).find(|n| steps.get(n) == Some(&left.saturating_sub(1))) {
            Some(n) if left > 0 => at = n,
            _ => break,
        }
    }
    Some(at)
}

/// The road cell a car at `pos` is on, if any (cars stand on top of their block: level y - 1).
fn road_under(map: &Map, pos: Vec3) -> Option<IVec3> {
    let cell = IVec3::new(pos.x.floor() as i32, (pos.y - 1.0).round() as i32, pos.z.floor() as i32);
    [cell, cell - IVec3::Y].into_iter().find(|&c| map.is_road(c))
}

/// Heading (0 = north, clockwise) that points along `dir`.
fn heading_of(dir: Vec2) -> f32 {
    dir.x.atan2(-dir.y)
}

/// `a` in -PI..PI.
fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(2.0 * PI) - PI
}

/// What a police driver presses to get to `target`: steer at it, slow down for sharp turns,
/// and on foot (`stop` = true) brake to stand right next to it. Ramming a car is the plan.
fn pursue(car: &Car, target: Vec2, stop: bool) -> Pedals {
    let to = target - car.pos.xz();
    let turn = wrap(heading_of(to) - car.heading);
    let steer = (turn * 2.0).clamp(-1.0, 1.0);
    let dist = to.length();
    // full speed straight on, a crawl for a U-turn
    let mut wanted_speed = car.handling.max_speed * (1.0 - turn.abs() / PI).max(0.2);
    if stop {
        // ease in: about 2 cells per second per cell left, stopped at STOP_AT
        wanted_speed = wanted_speed.min(((dist - STOP_AT) * 2.0).max(0.0));
    }
    let speed = car.speed();
    let throttle = if speed < wanted_speed - 0.2 {
        1.0
    } else if speed > wanted_speed + 0.2 || (stop && dist < STOP_AT + 0.1 && speed > 0.0) {
        -1.0
    } else {
        0.0
    };
    Pedals { throttle, steer }
}

/// Crimes raise the level, quiet time lowers it.
fn wanted_level(
    time: Res<Time>,
    mut crimes: MessageReader<Crime>,
    mut wanted: ResMut<Wanted>,
    mut heat: ResMut<Heat>,
    driving: Res<Driving>,
    player: Single<(Entity, &Player)>,
    cars: Query<&Car>,
    police: Query<&Car, (With<Police>, Without<Wreck>)>,
) {
    let (pe, p) = *player;
    let mut crime = false;
    for c in crimes.read().filter(|c| c.by == pe) {
        wanted.level = after_crime(wanted.level, c.kind);
        crime = true;
    }
    let at = focus(p, &driving, &cars).xz();
    let seen = crime || police.iter().any(|c| c.pos.xz().distance(at) < SEEN_RANGE);
    (wanted.level, heat.quiet) = cool_down(wanted.level, heat.quiet, time.delta_secs(), seen);
    heat.calm = if wanted.level == 0 { heat.calm + time.delta_secs() } else { 0.0 };
}

/// Police cars turn up around the player while wanted, and go when far away or not needed.
#[allow(clippy::too_many_arguments)]
fn dispatch(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<AssetServer>,
    map: Res<MapRes>,
    defs: Res<Defs>,
    wanted: Res<Wanted>,
    mut heat: ResMut<Heat>,
    mut rng: ResMut<Rng>,
    driving: Res<Driving>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    player: Single<&Player>,
    cars: Query<&Car>,
    police: Query<(Entity, &Car, Has<Wreck>, Has<Sinking>), With<Police>>,
) {
    let at = focus(&player, &driving, &cars).xz();
    let mut active = 0;
    for (e, c, wreck, sinking) in &police {
        if driving.0 == Some(e) {
            // the player took it: it's just a car now
            commands.entity(e).remove::<Police>();
        } else if c.pos.xz().distance(at) > DESPAWN_FAR || heat.calm > GO_HOME_SECS {
            commands.entity(e).despawn();
        } else if !wreck && !sinking {
            active += 1;
        }
    }
    heat.spawn_in -= time.delta_secs();
    if active >= wanted_cars(wanted.level) || heat.spawn_in > 0.0 {
        return;
    }
    heat.spawn_in = SPAWN_EVERY;
    let def = defs.vehicles["police"].clone();
    let half = Vec2::new(def.hitbox[1], def.hitbox[0]) / 2.0;
    // a free spot: no car within a cell
    let spots: Vec<Vec3> = spawn_spots(&map.map, at, def.handling.height, def.handling.step)
        .into_iter()
        .filter(|s| cars.iter().all(|c| c.pos.xz().distance(s.xz()) > 1.0))
        .collect();
    if spots.is_empty() {
        return;
    }
    let pos = spots[rng.pick(spots.len())];
    let heading = heading_of(at - pos.xz());
    // ponytail: same bundle as vehicles::spawn_cars (minus CarAi); share a helper once traffic settles
    commands.spawn((
        InPlay,
        Mesh3d(meshes.add(sprite::quad(def.size[0], def.size[1], 0.0, 1.0))),
        MeshMaterial3d(materials.add(sprite::material(assets.load(format!("textures/{}.png", def.sprites[0]))))),
        sprite::transform(pos, heading, 0.04),
        Car { pos, heading, vel: Vec2::ZERO, half, steer: 0.0, input: Pedals::default(), handling: def.handling, rider: def.rider, impact: 0.0 },
        Health::new(def.damage.health),
        VehicleDamage::new(&def),
        Police::default(),
    ));
}

/// Police drivers head for the player along the roads (straight at them when close), backing
/// up when wedged against something.
#[allow(clippy::too_many_arguments)]
fn chase(
    time: Res<Time>,
    map: Res<MapRes>,
    mut routes: Local<(HashMap<IVec3, u32>, f32)>,
    wanted: Res<Wanted>,
    driving: Res<Driving>,
    player: Single<&Player>,
    others: Query<&Car, Without<Police>>,
    mut police: Query<(&mut Car, &mut Police), (Without<Wreck>, Without<Sinking>)>,
) {
    let dt = time.delta_secs();
    let on_foot = driving.0.is_none();
    let target3 = driving.0.and_then(|e| others.get(e).ok()).map_or(player.pos, |c| c.pos);
    let target = target3.xz();
    routes.1 -= dt;
    if routes.1 <= 0.0 && !police.is_empty() {
        routes.1 = ROUTE_EVERY;
        routes.0 = nearest_road(&map.map, target3).map_or_else(HashMap::default, |goal| road_steps(&map.map, goal));
    }
    for (mut c, mut p) in &mut police {
        let direct = c.pos.xz().distance(target) < DIRECT_RANGE;
        // on the road the player is nearest to (or off the routes), it's straight at them
        let next = road_under(&map.map, c.pos)
            .filter(|cell| !direct && routes.0.get(cell).is_some_and(|&s| s > 0))
            .and_then(|cell| waypoint(&map.map, &routes.0, cell));
        // a road cell to head for, or the player themself
        let (aim, stop) = next.map_or((target, on_foot), |w| (Vec2::new(w.x as f32 + 0.5, w.z as f32 + 0.5), false));
        if wanted.level == 0 {
            // not wanted any more: pull over
            c.input = Pedals { throttle: if c.speed() > STOPPED { -1.0 } else { 0.0 }, steer: 0.0 };
            continue;
        }
        if p.backing > 0.0 {
            p.backing -= dt;
            c.input = Pedals { throttle: -1.0, steer: -pursue(&c, aim, stop).steer };
            continue;
        }
        let pedals = pursue(&c, aim, stop);
        p.wedged = if pedals.throttle > 0.0 && c.speed().abs() < STOPPED { p.wedged + dt } else { 0.0 };
        if p.wedged > WEDGED_SECS {
            p.wedged = 0.0;
            p.backing = BACK_UP_SECS;
        }
        c.input = pedals;
    }
}

/// Caught: on foot with a police car stopped right next to you, or in a car that's stopped
/// with a police car touching it. Back to the respawn point, out of the car, not wanted.
#[allow(clippy::too_many_arguments)]
fn bust(
    mut commands: Commands,
    time: Res<Time>,
    respawn: Res<RespawnPoint>,
    mut wanted: ResMut<Wanted>,
    mut heat: ResMut<Heat>,
    mut driving: ResMut<Driving>,
    mut busted: MessageWriter<Busted>,
    player: Single<(Entity, &mut Player, &mut Visibility)>,
    others: Query<&Car, Without<Police>>,
    police: Query<&Car, (With<Police>, Without<Wreck>)>,
) {
    let (pe, mut p, mut vis) = player.into_inner();
    let (caught, needed) = match driving.0.and_then(|e| others.get(e).ok()) {
        _ if wanted.level == 0 => (false, 0.0),
        // ponytail: "touching" = centres within the half lengths; a side-on touch counts from a bit further
        Some(mine) => {
            let touching = police.iter().any(|c| c.pos.xz().distance(mine.pos.xz()) < c.half.x + mine.half.x + TOUCH_MARGIN);
            (touching && mine.speed().abs() < STOPPED, BUST_BOXED_SECS)
        }
        None => (police.iter().any(|c| c.speed().abs() < STOPPED && c.pos.xz().distance(p.pos.xz()) < BUST_RANGE), BUST_ON_FOOT_SECS),
    };
    heat.caught = if caught { heat.caught + time.delta_secs() } else { 0.0 };
    if heat.caught < needed || !caught {
        return;
    }
    heat.caught = 0.0;
    driving.0 = None;
    p.pos = respawn.0;
    p.vy = 0.0;
    *vis = Visibility::Inherited;
    wanted.level = 0;
    commands.entity(pe).remove::<Weapon>();
    busted.write(Busted { player: pe });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tests::car_at;
    use crate::map::Block;

    #[test]
    fn crimes_raise_the_level() {
        assert_eq!(after_crime(0, CrimeKind::CarTheft), 1);
        assert_eq!(after_crime(1, CrimeKind::CarTheft), 1, "stealing alone stays at one star");
        assert_eq!(after_crime(3, CrimeKind::CarTheft), 3, "but doesn't lower it");
        assert_eq!(after_crime(1, CrimeKind::RunOver), 2);
        assert_eq!(after_crime(0, CrimeKind::Shooting), 1);
        assert_eq!(after_crime(1, CrimeKind::Murder), 3);
        assert_eq!(after_crime(4, CrimeKind::Murder), MAX_WANTED, "capped");
        assert_eq!(wanted_cars(5), MAX_POLICE);
        assert_eq!(wanted_cars(2), 2);
    }

    #[test]
    fn the_level_drops_only_when_unseen() {
        let (mut level, mut quiet) = (2, 0.0);
        for _ in 0..(DECAY_SECS as usize - 1) {
            (level, quiet) = cool_down(level, quiet, 1.0, false);
        }
        assert_eq!(level, 2, "not yet");
        (level, quiet) = cool_down(level, quiet, 0.5, true);
        assert_eq!((level, quiet), (2, 0.0), "seen: start over");
        for _ in 0..DECAY_SECS as usize {
            (level, quiet) = cool_down(level, quiet, 1.0, false);
        }
        assert_eq!(level, 1);
        assert_eq!(cool_down(0, 5.0, 1.0, false), (0, 0.0));
    }

    #[test]
    fn police_turn_up_on_roads_in_a_ring() {
        let mut map = Map::default();
        let road = Block { corners: [crate::map::FULL; 4], faces: [Some(crate::map::Tile::default()); 5], collides: true, surface: Surface::Road, flow: 0 };
        for x in 0..30 {
            map.blocks.insert([x, 0, 0], road.clone());
            map.blocks.insert([x, 0, 1], Block { surface: Surface::Ground, ..road.clone() });
        }
        // a wall on one road cell in the ring: no room there
        map.blocks.insert([10, 1, 0], Block { surface: Surface::Ground, ..road.clone() });
        let spots = spawn_spots(&map, Vec2::new(0.5, 0.5), 0.3, 0.2);
        let xs: Vec<i32> = spots.iter().map(|p| p.x.floor() as i32).collect();
        assert_eq!(xs, (8..=14).filter(|&x| x != 10).collect::<Vec<_>>());
        assert!(spots.iter().all(|p| p.z == 0.5 && p.y == 1.0));
    }

    #[test]
    fn routes_follow_the_roads() {
        // an L of road: along x at z = 0, then up z at x = 5; a wall of nothing in between
        let mut map = Map::default();
        let road = Block { corners: [crate::map::FULL; 4], faces: [Some(crate::map::Tile::default()); 5], collides: true, surface: Surface::Road, flow: 0 };
        for i in 0..6 {
            map.blocks.insert([i, 0, 0], road.clone());
            map.blocks.insert([5, 0, i], road.clone());
        }
        let goal = nearest_road(&map, Vec3::new(5.5, 1.0, 6.2)).unwrap();
        assert_eq!(goal, IVec3::new(5, 0, 5));
        let steps = road_steps(&map, goal);
        assert_eq!(steps[&IVec3::new(0, 0, 0)], 10);
        // from the start of the L the way is along x first, not straight at the goal
        assert_eq!(waypoint(&map, &steps, IVec3::new(0, 0, 0)), Some(IVec3::new(2, 0, 0)));
        assert_eq!(waypoint(&map, &steps, IVec3::new(5, 0, 4)), Some(goal), "stops at the goal");
        assert_eq!(road_under(&map, Vec3::new(5.3, 1.0, 2.7)), Some(IVec3::new(5, 0, 2)));
    }

    #[test]
    fn pursuers_steer_at_the_target_and_stop_beside_it() {
        let mut car = car_at(0.5, 0.5, 0.0); // facing north (-z)
        let ahead = pursue(&car, Vec2::new(0.5, -5.0), false);
        assert_eq!((ahead.throttle, ahead.steer), (1.0, 0.0));
        assert!(pursue(&car, Vec2::new(3.0, 0.5), false).steer > 0.9, "east is a right turn");
        car.vel = Vec2::new(0.0, -car.handling.max_speed);
        assert_eq!(pursue(&car, Vec2::new(0.5, 3.0), false).throttle, -1.0, "slows for a U-turn");
        assert_eq!(pursue(&car, Vec2::new(0.5, -1.0), true).throttle, -1.0, "brakes next to someone on foot");
    }
}

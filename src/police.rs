//! The police: crimes (`Crime` events) raise the wanted level (`Wanted`, 0..=5), which slowly
//! drops again when nobody sees you. Not wanted yet, a crime only counts when a cop sees it
//! (`witnessed`: close, nothing in between); once wanted, every crime counts. A few police cars
//! patrol with the normal traffic AI; while you're wanted they chase you along the roads: they
//! ram your car, and stop next to you when you're on foot. Close by and (nearly) stopped, or
//! stuck where the car can't follow, the officers get out and chase you on foot; from 3 stars
//! they shoot. Caught (an officer or a stopped police car next to you on foot, or boxed in in
//! your car) = busted: back at the respawn point, on foot, not wanted and without a weapon
//! (`Busted` event). Dying (WASTED) also ends being wanted. The police car kind:
//! assets/defs/police.json.
//!
//! Officers on foot are pedestrians (`Pedestrian` + `Health`) with an `Officer` marker, so
//! punching, shooting, running over, panic and dying (melee.rs, weapons.rs, pedestrians.rs)
//! work on them unchanged. They have no `Walk`, which keeps pedestrians.rs from moving them:
//! its `wander` needs one. This file walks and animates them itself, and puts the officer
//! sprites back where pedestrians.rs gives them a pedestrian's (`officer_sprites`).

use crate::AppState;
use crate::common::{
    Car, Dead, Driver, Driving, Health, InPlay, PERSON_HEIGHT, PERSON_RADIUS, PERSON_STEP, Pedals, Pedestrian, Player, RespawnPoint, Rng, Sinking,
    WALK_SPEED, Walk, Wanted, Weapon, blocking_cars, focus, forward, person_outline, right, settle, walk_frames, walker_floor,
};
use crate::damage::{VehicleDamage, Wreck};
use crate::defs::Defs;
use crate::editor::MapRes;
use crate::events::{Busted, Crime, CrimeKind, Damage, Died, ShotFired};
use crate::map::{Map, Surface, raycast};
use crate::pedestrians::{Down, Panic};
use crate::schedule::Stage;
use crate::sprite::{self, PX};
use crate::traffic::CarAi;
use crate::weapons::{HAND_HEIGHT, ray_car, ray_circle, wall_distance};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, PI};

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
/// Police cars patrolling (with the traffic AI) while you're not wanted.
const PATROL_CARS: usize = 3;
/// A cop sees a crime this far away (cells), with nothing in between...
const SIGHT: f32 = 8.0;
/// ...looking from this high above their feet (or the car's wheels) to as high above the crime.
const EYE: f32 = 0.3;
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
/// The officers get out when their car is this close (cells) to you on foot and this slow...
const EXIT_RANGE: f32 = 2.5;
const EXIT_SPEED: f32 = 1.0;
/// ...or when it got no closer (by `STALL_PROGRESS`) for `STALLED_SECS` within `STALLED_RANGE`:
/// you're somewhere it can't follow (a park, indoors).
const STALL_PROGRESS: f32 = 0.5;
const STALLED_SECS: f32 = 3.0;
const STALLED_RANGE: f32 = 10.0;
/// Officers on foot: a bit slower than you running, faster than walking.
const OFFICER_SPEED: f32 = WALK_SPEED * 1.4;
/// Punches to knock one out for good (bullets and cars kill at once).
const OFFICER_HEALTH: f32 = 5.0 * crate::melee::PUNCH_DAMAGE;
/// An officer this close to you on foot (feet to feet, same level) for `BUST_ON_FOOT_SECS` busts you.
const ARREST_RANGE: f32 = 0.3;
/// From this many stars officers shoot: up to `SHOOT_RANGE` cells away with a clear line, one shot
/// per `SHOOT_EVERY` s give or take, `SPREAD` radians wide; they stand `SHOOT_STAND` cells off.
const SHOOT_LEVEL: u32 = 3;
const SHOOT_RANGE: f32 = 6.0;
const SHOOT_EVERY: f32 = 0.9;
const SPREAD: f32 = 0.12;
const SHOOT_STAND: f32 = 2.0;
const SHOT_DAMAGE: f32 = 8.0;
/// Someone more than this far above or below (another level) is out of reach.
const LEVEL_REACH: f32 = 0.6;
/// Back at their car (this close to its footprint), officers get in (are removed).
const BOARD_MARGIN: f32 = 0.25;
/// Distance per walk-cycle frame (as player.rs).
const STRIDE: f32 = 0.12;
/// Turns tried, in order, when the way to the goal is blocked: slide along walls and cars.
const TURNS: [f32; 7] = [0.0, 0.6, -0.6, 1.2, -1.2, 1.8, -1.8];
const TRACER_TIME: f32 = 0.08;
const TRACER_WIDTH: f32 = 0.025;

pub struct PolicePlugin;

impl Plugin for PolicePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Heat>()
            .add_systems(Startup, load_looks)
            .add_systems(OnEnter(AppState::Play), |mut wanted: ResMut<Wanted>, mut heat: ResMut<Heat>| {
                wanted.level = 0;
                *heat = Heat::default();
            })
            .add_systems(Update, (wanted_level, dispatch, chase, get_out).chain().in_set(Stage::Ai))
            .add_systems(Update, officers_on_foot.in_set(Stage::Movement))
            .add_systems(Update, bust.in_set(Stage::Deaths))
            .add_systems(Update, (officer_sprites, fade_tracers).in_set(Stage::Effects));
    }
}

/// A police car and its driver's state.
#[derive(Component, Default)]
pub struct Police {
    /// The officers are out (on foot, or lying somewhere): the car stays where it is.
    pub out: bool,
    /// Closest it got to the player in this chase (0 = not chasing), and seconds since.
    best: f32,
    stalled: f32,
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
    /// Seconds caught (police stopped next to you, or boxed in).
    caught: f32,
    /// Seconds until the next police car may turn up.
    spawn_in: f32,
}

/// A police officer on foot (also a `Pedestrian`), out of police car `car`.
#[derive(Component)]
pub struct Officer {
    car: Entity,
    /// Distance walked, for the walk cycle.
    walked: f32,
    /// Seconds until the next shot.
    shoot_in: f32,
}

/// Officer sprites and the tracer of their shots, made once.
#[derive(Resource)]
struct OfficerLooks {
    frames: [Handle<Mesh>; 4],
    walk: Handle<StandardMaterial>,
    down: Handle<StandardMaterial>,
    dead: Handle<StandardMaterial>,
    /// 48x48 quad for lying on the ground.
    lying: Handle<Mesh>,
    tracer: (Handle<Mesh>, Handle<StandardMaterial>),
}

/// A shot's tracer: gone after this many seconds.
#[derive(Component)]
struct Tracer(f32);

fn load_looks(mut commands: Commands, assets: Res<AssetServer>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let mut look = |name: &str| materials.add(sprite::material(assets.load(format!("textures/{name}.png"))));
    let (walk, down, dead) = (look("officer_walk"), look("officer_down"), look("officer_dead"));
    let tracer = materials.add(StandardMaterial { unlit: true, alpha_mode: AlphaMode::Blend, ..sprite::material(assets.load("textures/tracer.png")) });
    commands.insert_resource(OfficerLooks {
        frames: walk_frames(&mut meshes),
        walk,
        down,
        dead,
        lying: meshes.add(sprite::quad(48.0 * PX, 48.0 * PX, 0.0, 1.0)),
        tracer: (meshes.add(sprite::quad(1.0, 1.0, 0.0, 1.0)), tracer),
    });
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

/// The wanted level after a crime that `witnessed` says a cop saw or not: unseen, it only counts
/// once you're wanted already (the police are after you anyway).
fn after_seen_crime(level: u32, kind: CrimeKind, witnessed: bool) -> u32 {
    if level == 0 && !witnessed { 0 } else { after_crime(level, kind) }
}

/// Whether a cop at one of `cops` (feet or wheels) sees something happen at `at`: within
/// `SIGHT`, and no block in between. Indoors, behind buildings or round a corner goes unseen.
fn witnessed(map: &Map, cops: &[Vec3], at: Vec3) -> bool {
    let to = at + Vec3::Y * EYE;
    cops.iter().any(|&cop| {
        let from = cop + Vec3::Y * EYE;
        let dist = from.distance(to);
        dist < 0.01 || (dist < SIGHT && raycast(map, from, (to - from) / dist, None).is_none_or(|h| h.point.distance(from) >= dist))
    })
}

/// Whether the officers of a police car `dist` cells from you on foot, going at `speed`, get
/// out: close and (nearly) stopped, or stalled for a while: the car can't get any closer.
fn gets_out(speed: f32, dist: f32, stalled: f32) -> bool {
    (speed.abs() < EXIT_SPEED && dist < EXIT_RANGE) || (stalled > STALLED_SECS && dist < STALLED_RANGE)
}

/// Officers in a car: one at one star, two from two.
fn crew(level: u32) -> usize {
    if level >= 2 { 2 } else { 1 }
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

/// Crimes the police see raise the level, quiet time lowers it; dying ends it.
#[allow(clippy::too_many_arguments)]
fn wanted_level(
    time: Res<Time>,
    map: Res<MapRes>,
    mut crimes: MessageReader<Crime>,
    mut deaths: MessageReader<Died>,
    mut wanted: ResMut<Wanted>,
    mut heat: ResMut<Heat>,
    driving: Res<Driving>,
    player: Single<(Entity, &Player)>,
    cars: Query<&Car>,
    police: Query<(&Car, &Police), (Without<Wreck>, Without<Sinking>)>,
    officers: Query<&Pedestrian, (With<Officer>, Without<Dead>, Without<Down>)>,
) {
    let (pe, p) = *player;
    // who can see: officers on foot, and police cars with their officers in them
    let cops: Vec<Vec3> = police.iter().filter(|(_, p)| !p.out).map(|(c, _)| c.pos).chain(officers.iter().map(|o| o.pos)).collect();
    let mut crime = false;
    for c in crimes.read().filter(|c| c.by == pe) {
        let seen = wanted.level > 0 || witnessed(&map.map, &cops, c.at);
        wanted.level = after_seen_crime(wanted.level, c.kind, seen);
        crime |= seen;
    }
    let at = focus(p, &driving, &cars).xz();
    let seen = crime || cops.iter().any(|c| c.xz().distance(at) < SEEN_RANGE);
    (wanted.level, heat.quiet) = cool_down(wanted.level, heat.quiet, time.delta_secs(), seen);
    // WASTED: a fresh start, like BUSTED
    if deaths.read().any(|d| d.entity == pe) {
        wanted.level = 0;
        *heat = Heat::default();
    }
}

/// Police cars turn up around the player (a few patrols when not wanted, more while wanted) and
/// go when far away or not needed. Not wanted, they patrol with the traffic AI; wanted, they chase.
#[allow(clippy::too_many_arguments)]
fn dispatch(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<AssetServer>,
    map: Res<MapRes>,
    defs: Res<Defs>,
    wanted: Res<Wanted>,
    settings: Res<crate::common::SpawnSettings>,
    mut heat: ResMut<Heat>,
    mut rng: ResMut<Rng>,
    driving: Res<Driving>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    player: Single<&Player>,
    cars: Query<&Car>,
    mut police: Query<(Entity, &Car, &mut Police, Has<Wreck>, Has<Sinking>, Has<CarAi>, Has<Driver>)>,
    officers: Query<(&Officer, Has<Dead>)>,
) {
    let at = focus(&player, &driving, &cars).xz();
    let patrols = if settings.police_patrols { PATROL_CARS } else { 0 };
    let needed = if wanted.level == 0 { patrols } else { wanted_cars(wanted.level) };
    let mut active = 0;
    for (e, c, mut p, wreck, sinking, patrolling, manned) in &mut police {
        // out = its officers are out, standing or lying; a car with only dead ones stays empty
        p.out = officers.iter().any(|(o, _)| o.car == e);
        let crew_on_foot = officers.iter().any(|(o, dead)| o.car == e && !dead);
        let dist = c.pos.xz().distance(at);
        if driving.0 == Some(e) {
            // the player took it: it's just a car now
            commands.entity(e).remove::<Police>();
            continue;
        }
        // someone at the wheel while the crew is in (player.rs: no pulling them out)
        if p.out == manned {
            if p.out {
                commands.entity(e).remove::<Driver>();
            } else {
                commands.entity(e).insert(Driver);
            }
        }
        if dist > DESPAWN_FAR && !crew_on_foot {
            commands.entity(e).despawn();
        } else if wreck || sinking {
        } else if active >= needed && !p.out && dist > SPAWN_NEAR {
            // one too many now the level dropped: gone while out of view
            commands.entity(e).despawn();
        } else {
            active += 1;
            if wanted.level == 0 && !p.out && !patrolling {
                commands.entity(e).insert(CarAi::new(c.pos, c.heading));
            } else if wanted.level > 0 && patrolling {
                commands.entity(e).remove::<CarAi>();
            }
        }
    }
    heat.spawn_in -= time.delta_secs();
    if active >= needed || heat.spawn_in > 0.0 {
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
    // a patrol drives off the way the road's traffic goes; a chase starts facing the player
    let exits = map.map.exits(IVec3::new(pos.x.floor() as i32, pos.y.round() as i32 - 1, pos.z.floor() as i32));
    let patrol = wanted.level == 0 && !exits.is_empty();
    let heading = if patrol { exits[rng.pick(exits.len())] as usize as f32 * FRAC_PI_2 } else { heading_of(at - pos.xz()) };
    // ponytail: same bundle as vehicles::spawn_cars; share a helper once traffic settles
    let mut car = commands.spawn((
        InPlay,
        Mesh3d(meshes.add(sprite::quad(def.size[0], def.size[1], 0.0, 1.0))),
        MeshMaterial3d(materials.add(sprite::material(assets.load(format!("textures/{}.png", def.sprites[0]))))),
        sprite::transform(pos, heading, 0.04),
        Car { pos, heading, vel: Vec2::ZERO, half, steer: 0.0, input: Pedals::default(), handling: def.handling, rider: def.rider, impact: 0.0 },
        Health::new(def.damage.health),
        VehicleDamage::new(&def),
        Police::default(),
        Driver,
    ));
    if patrol {
        car.insert(CarAi::new(pos, heading));
    }
}

/// Police drivers head for the player along the roads (straight at them when close), backing
/// up when wedged against something. Patrols (traffic AI) and empty cars don't chase.
#[allow(clippy::too_many_arguments)]
fn chase(
    time: Res<Time>,
    map: Res<MapRes>,
    mut routes: Local<(HashMap<IVec3, u32>, f32)>,
    wanted: Res<Wanted>,
    driving: Res<Driving>,
    player: Single<&Player>,
    others: Query<&Car, Without<Police>>,
    mut police: Query<(&mut Car, &mut Police), (Without<Wreck>, Without<Sinking>, Without<CarAi>)>,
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
        if wanted.level == 0 || p.out {
            // not wanted any more, or nobody at the wheel: stop (dispatch makes it a patrol again)
            c.input = Pedals { throttle: if c.speed() > STOPPED { -1.0 } else { 0.0 }, steer: 0.0 };
            (p.best, p.stalled) = (0.0, 0.0);
            continue;
        }
        let dist = c.pos.xz().distance(target);
        if p.best == 0.0 || dist < p.best - STALL_PROGRESS {
            (p.best, p.stalled) = (dist, 0.0);
        } else {
            p.stalled += dt;
        }
        let direct = dist < DIRECT_RANGE;
        // on the road the player is nearest to (or off the routes), it's straight at them
        let next = road_under(&map.map, c.pos)
            .filter(|cell| !direct && routes.0.get(cell).is_some_and(|&s| s > 0))
            .and_then(|cell| waypoint(&map.map, &routes.0, cell));
        // a road cell to head for, or the player themself
        let (aim, stop) = next.map_or((target, on_foot), |w| (Vec2::new(w.x as f32 + 0.5, w.z as f32 + 0.5), false));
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

/// Chasing you on foot, the officers get out by the doors when the car is close and stopped,
/// or can't get any closer. The car stays, empty.
#[allow(clippy::too_many_arguments)]
fn get_out(
    mut commands: Commands,
    map: Res<MapRes>,
    wanted: Res<Wanted>,
    driving: Res<Driving>,
    looks: Res<OfficerLooks>,
    mut rng: ResMut<Rng>,
    player: Single<&Player>,
    mut police: Query<(Entity, &Car, &mut Police), (Without<Wreck>, Without<Sinking>, Without<CarAi>)>,
) {
    if wanted.level == 0 || driving.0.is_some() {
        return;
    }
    for (e, c, mut p) in &mut police {
        if p.out || !gets_out(c.speed(), c.pos.xz().distance(player.pos.xz()), p.stalled) {
            continue;
        }
        p.out = true;
        // driver's door first (left), then the other side, then front and back
        let (s, f) = (right(c.heading) * (c.half.y + 0.15), forward(c.heading) * (c.half.x + 0.15));
        let doors = [-s, s, f, -f].into_iter().filter_map(|o| {
            let spot = c.pos + Vec3::new(o.x, 0.0, o.y);
            Some(spot.with_y(map.map.ground_at(spot.x, spot.y, spot.z, PERSON_HEIGHT, PERSON_STEP)?))
        });
        for pos in doors.take(crew(wanted.level)) {
            commands.spawn((
                InPlay,
                Mesh3d(looks.frames[0].clone()),
                MeshMaterial3d(looks.walk.clone()),
                sprite::transform(pos, c.heading, 0.03),
                Pedestrian { pos, heading: c.heading, turn_in: 0.0, look: 0 },
                Health::new(OFFICER_HEALTH),
                Officer { car: e, walked: 0.0, shoot_in: rng.range(0.3, SHOOT_EVERY) },
            ));
        }
    }
}

/// One step of `dist` along `heading` from `pos`, if a person can go there: floor (no wall, no
/// car) and no water ahead.
fn walk_step(map: &Map, cars: &[&Car], outline: &[Vec2], pos: Vec3, heading: f32, dist: f32, dt: f32) -> Option<Vec3> {
    let fwd = forward(heading);
    let next = pos + Vec3::new(fwd.x, 0.0, fwd.y) * dist;
    let look = next + Vec3::new(fwd.x, 0.0, fwd.y) * 0.2;
    let floor = walker_floor(map, cars, next, outline)?;
    map.surface_at(look.x, look.y, look.z, PERSON_HEIGHT, PERSON_STEP).filter(|&s| s != Surface::Water)?;
    Some(next.with_y(settle(next.y, floor, dt)))
}

/// Officers on foot: after you (to arrest you, or from 3 stars to shoot at you from a few cells
/// off), and back to their car when you're not wanted any more.
#[allow(clippy::too_many_arguments)]
fn officers_on_foot(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    wanted: Res<Wanted>,
    driving: Res<Driving>,
    looks: Res<OfficerLooks>,
    mut rng: ResMut<Rng>,
    mut shots: MessageWriter<ShotFired>,
    mut damage: MessageWriter<Damage>,
    player: Single<(Entity, &Player)>,
    cars: Query<&Car>,
    homes: Query<&Car, (With<Police>, Without<Wreck>)>,
    mut officers: Query<(Entity, &mut Officer, &mut Pedestrian, &mut Transform, &mut Mesh3d), (Without<Dead>, Without<Down>)>,
) {
    let dt = time.delta_secs();
    let map = &map.map;
    let (pe, p) = *player;
    let in_car = driving.0.and_then(|e| Some((e, cars.get(e).ok()?)));
    let (target_e, target) = in_car.map_or((pe, p.pos), |(e, c)| (e, c.pos));
    let outline = person_outline();
    let all_cars: Vec<&Car> = cars.iter().collect();
    for (e, mut o, mut ped, mut t, mut mesh) in &mut officers {
        let to_target = (target - ped.pos).xz();
        let dist = to_target.length();
        if dist > DESPAWN_FAR {
            commands.entity(e).despawn();
            continue;
        }
        let hand = ped.pos + Vec3::Y * HAND_HEIGHT;
        let dir = to_target.normalize_or_zero();
        // a clear line to you (to the side of your car)
        let margin = in_car.map_or(0.0, |(_, c)| c.half.y) + 0.1;
        let shooting = wanted.level >= SHOOT_LEVEL
            && dist < SHOOT_RANGE
            && (target.y - ped.pos.y).abs() < LEVEL_REACH
            && wall_distance(map, hand, dir, SHOOT_RANGE) >= dist - margin;
        let (goal, stop_at) = if wanted.level == 0 {
            // ponytail: they vanish into their car; a stolen or burnt-out one and they just vanish
            match homes.get(o.car) {
                Ok(home) if !home.covers(ped.pos.xz(), BOARD_MARGIN) => (home.pos, 0.0),
                _ => {
                    commands.entity(e).despawn();
                    continue;
                }
            }
        } else if shooting {
            (target, SHOOT_STAND)
        } else if let Some((_, c)) = in_car {
            // they can't arrest you in a car: they stand by it
            (target, c.half.y + 0.2)
        } else {
            (target, ARREST_RANGE * 0.7)
        };
        // walk: straight at the goal, or the nearest turn that isn't blocked
        let to_goal = (goal - ped.pos).xz();
        let mut moving = false;
        if to_goal.length() > stop_at {
            let cars_here = blocking_cars(map, &all_cars, ped.pos, &outline);
            let stride = OFFICER_SPEED * dt;
            let want = heading_of(to_goal);
            if let Some((h, next)) = TURNS.iter().find_map(|turn| Some((want + turn, walk_step(map, cars_here, &outline, ped.pos, want + turn, stride, dt)?))) {
                (ped.heading, ped.pos) = (h, next);
                o.walked += stride;
                moving = true;
            }
        } else if wanted.level > 0 && dist > 1e-3 {
            ped.heading = heading_of(to_target);
        }
        o.shoot_in -= dt;
        if shooting && o.shoot_in <= 0.0 {
            o.shoot_in = SHOOT_EVERY * rng.range(0.8, 1.2);
            let aim = heading_of(to_target) + rng.range(-0.5, 0.5) * SPREAD;
            let (from, d) = (ped.pos.xz(), forward(aim));
            let wall = wall_distance(map, hand, d, SHOOT_RANGE);
            // ponytail: only you (or your car) can be hit; pedestrians in between are missed
            let hit = in_car.map_or_else(|| ray_circle(from, d, p.pos.xz(), PERSON_RADIUS), |(_, c)| ray_car(from, d, c)).filter(|&h| h < wall);
            if hit.is_some() {
                damage.write(Damage { target: target_e, amount: SHOT_DAMAGE, source: Some(e) });
            }
            shots.write(ShotFired { shooter: e, from: hand, heading: aim });
            let end = hit.unwrap_or(wall);
            let mid = from + d * end / 2.0;
            commands.spawn((
                InPlay,
                Mesh3d(looks.tracer.0.clone()),
                MeshMaterial3d(looks.tracer.1.clone()),
                sprite::transform(Vec3::new(mid.x, hand.y, mid.y), aim, 0.0).with_scale(Vec3::new(TRACER_WIDTH, 1.0, end)),
                Tracer(TRACER_TIME),
            ));
        }
        let frame = if moving { (o.walked / STRIDE) as usize % 4 } else { 0 };
        if mesh.0 != looks.frames[frame] {
            mesh.0 = looks.frames[frame].clone();
        }
        *t = sprite::transform(ped.pos, ped.heading, 0.03);
    }
}

/// pedestrians.rs knocks officers down, gets them up and lays them out dead like anyone else,
/// with a pedestrian's sprites; this puts the officer's back. Getting up gives them a `Walk`
/// and a `Panic` (running off): taken away again, officers keep chasing.
// ponytail: runs after the frame it happens, so a getting-up officer may take one panicked step
fn officer_sprites(
    mut commands: Commands,
    looks: Res<OfficerLooks>,
    officers: Query<(Entity, Has<Dead>, Has<Down>), (With<Officer>, Or<(Added<Walk>, Added<Down>, Added<Dead>)>)>,
) {
    for (e, dead, down) in &officers {
        let mut officer = commands.entity(e);
        if dead {
            officer.insert((Mesh3d(looks.lying.clone()), MeshMaterial3d(looks.dead.clone())));
        } else if down {
            officer.insert(MeshMaterial3d(looks.down.clone()));
        } else {
            officer.remove::<(Walk, Panic)>().insert((Mesh3d(looks.frames[0].clone()), MeshMaterial3d(looks.walk.clone())));
        }
    }
}

fn fade_tracers(mut commands: Commands, time: Res<Time>, mut tracers: Query<(Entity, &mut Tracer)>) {
    for (e, mut t) in &mut tracers {
        t.0 -= time.delta_secs();
        if t.0 <= 0.0 {
            commands.entity(e).despawn();
        }
    }
}

/// Caught: on foot with an officer or a stopped police car right next to you, or in a car
/// that's stopped with a police car touching it. Back to the respawn point, out of the car, not
/// wanted.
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
    police: Query<(&Car, &Police), (Without<Wreck>, Without<CarAi>)>,
    officers: Query<&Pedestrian, (With<Officer>, Without<Dead>, Without<Down>)>,
) {
    let (pe, mut p, mut vis) = player.into_inner();
    let manned = || police.iter().filter(|(_, pc)| !pc.out).map(|(c, _)| c);
    let (caught, needed) = match driving.0.and_then(|e| others.get(e).ok()) {
        _ if wanted.level == 0 => (false, 0.0),
        // ponytail: "touching" = centres within the half lengths; a side-on touch counts from a bit further
        Some(mine) => {
            let touching = manned().any(|c| c.pos.xz().distance(mine.pos.xz()) < c.half.x + mine.half.x + TOUCH_MARGIN);
            (touching && mine.speed().abs() < STOPPED, BUST_BOXED_SECS)
        }
        None => {
            let car = manned().any(|c| c.speed().abs() < STOPPED && c.pos.xz().distance(p.pos.xz()) < BUST_RANGE);
            let officer = officers.iter().any(|o| o.pos.xz().distance(p.pos.xz()) < ARREST_RANGE && (o.pos.y - p.pos.y).abs() < LEVEL_REACH);
            (car || officer, BUST_ON_FOOT_SECS)
        }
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
    commands.entity(pe).remove::<(Weapon, crate::player::Jacking)>();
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

    #[test]
    fn unseen_crimes_only_count_once_wanted() {
        assert_eq!(after_seen_crime(0, CrimeKind::Murder, false), 0, "nobody saw it");
        assert_eq!(after_seen_crime(0, CrimeKind::Murder, true), 2);
        assert_eq!(after_seen_crime(1, CrimeKind::Shooting, false), 2, "already wanted: it counts");
    }

    #[test]
    fn cops_see_crimes_close_by_and_not_through_walls() {
        // open ground from x = 0 to 19 at z = 0, a wall on top at x = 5
        let mut map = Map::default();
        let ground = Block { corners: [crate::map::FULL; 4], faces: [Some(crate::map::Tile::default()); 5], collides: true, surface: Surface::Ground, flow: 0 };
        for x in 0..20 {
            map.blocks.insert([x, 0, 0], ground.clone());
        }
        let cop = [Vec3::new(1.5, 1.0, 0.5)];
        assert!(witnessed(&map, &cop, Vec3::new(4.5, 1.0, 0.5)), "close, nothing in between");
        assert!(witnessed(&map, &cop, cop[0]), "right on top of them");
        assert!(!witnessed(&map, &cop, Vec3::new(1.5, 1.0, 0.5 + SIGHT + 0.5)), "too far");
        map.blocks.insert([3, 1, 0], ground.clone());
        assert!(!witnessed(&map, &cop, Vec3::new(4.5, 1.0, 0.5)), "behind a wall");
        assert!(witnessed(&map, &cop, Vec3::new(2.5, 1.0, 0.5)), "this side of it");
        assert!(!witnessed(&map, &[], cop[0]), "no cops at all");
    }

    #[test]
    fn officers_get_out_when_close_and_slow_or_stuck() {
        assert!(gets_out(0.5, 2.0, 0.0));
        assert!(!gets_out(4.0, 2.0, 0.0), "still driving up");
        assert!(!gets_out(0.0, 6.0, 0.0), "too far, not stuck");
        assert!(gets_out(0.0, 6.0, STALLED_SECS + 0.1), "stuck: walk the rest");
        assert!(!gets_out(0.0, STALLED_RANGE + 1.0, STALLED_SECS + 0.1));
        assert_eq!((crew(1), crew(2), crew(5)), (1, 2, 2));
    }
}

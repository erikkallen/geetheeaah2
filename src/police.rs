//! The police: crimes (`Crime` events) raise the wanted level (`Wanted`, 0..=5). A crime only
//! counts when a cop sees it (`witnessed`: close, less so in rain and snow, nothing in between and
//! not behind their back, unless they hear it), also while you're wanted;
//! a seen crime is reported where it happened. An unseen one while you're not wanted draws the
//! nearest patrol car: it drives to the scene and searches around it for a while
//! (`Investigate`, assets/defs/police.json), then patrols again. The police only know where you are
//! while a cop (a manned police car or an officer on foot) sees you; otherwise they go to where
//! you were last seen (a bit on the way you were going) and search the roads around it
//! (`Heat::known`). Unseen for `BLINK_SECS` the stars blink, `DROP_SECS` later one goes and the
//! clock starts again; at 5 stars they never give up. A few police cars patrol with the normal
//! traffic AI; while you're wanted they chase you along the roads: they ram your car, and stop
//! next to you when you're on foot. Police cars are slower than fast cars: get out of sight and
//! they lose you. Close by and (nearly) stopped, or
//! stuck where the car can't follow, the officers get out and chase you on foot; from 3 stars
//! they shoot. Caught (an officer or a stopped police car next to you on foot, or boxed in in
//! your car) = busted: on foot outside the police station (shops.rs moves you there), not wanted and
//! without a weapon (`Busted` event).
//!
//! The police station (`station`: the building with the `STATION_SIGN` desk sign, tools/gen_map.py):
//! new police cars set out from the road in front of it while it's in the simulated area and near
//! enough, searching cars now and then head back towards it, and so does every car once there is
//! nothing left to chase or look into, to patrol on from there; one left too far away is
//! recycled (`dispatch`). The officer at the desk sees whoever walks in (`DESK_SIGHT`); the one
//! you see there (`DeskOfficer`) is part of the furniture, no `Officer`. Dying (WASTED) also ends being wanted. The police car kind:
//! assets/defs/police.json.
//!
//! Officers on foot are pedestrians (`Pedestrian` + `Health`) with an `Officer` marker, so
//! punching, shooting, running over, panic and dying (melee.rs, weapons.rs, pedestrians.rs)
//! work on them unchanged. They have no `Walk`, which keeps pedestrians.rs from moving them:
//! its `wander` needs one. This file walks and animates them itself, and puts the officer
//! sprites back where pedestrians.rs gives them a pedestrian's (`officer_sprites`).

use crate::AppState;
use crate::alarms::Unseen;
use crate::common::{
    Car, Dead, Driver, Driving, Health, InPlay, PERSON_HEIGHT, PERSON_RADIUS, PERSON_STEP, Pedals, Pedestrian, Player, RespawnPoint, Rng, Sinking,
    WALK_SPEED, Walk, Wanted, Weapon, blocking_cars, focus, forward, person_outline, right, settle, walk_frames,
};
use crate::damage::Wreck;
use crate::defs::Defs;
use crate::editor::MapRes;
use crate::events::{Busted, Crime, CrimeKind, Damage, Died, ShotFired};
use crate::levels::Level;
use crate::map::{CarSpawn, Map, Surface, raycast};
use crate::pedestrians::{Down, Panic};
use crate::roadblocks::{BlockCar, RoadBlocks, StandBy};
use crate::schedule::Stage;
use crate::shapes::{self, Lying, PERSON_LIFT};
use crate::sprite;
use crate::traffic::{CarAi, Destination};
use crate::weapons::{HAND_HEIGHT, ray_car, ray_circle, wall_distance};
use bevy::ecs::system::SystemParam;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, PI};

pub const MAX_WANTED: u32 = 5;
/// Unseen this long (s), the stars blink...
const BLINK_SECS: f32 = 20.0;
/// ...and this much longer, a star goes (not at `MAX_WANTED`) and the clock starts again.
const DROP_SECS: f32 = 10.0;
/// A police car sees this far (cells); officers on foot see `SIGHT`.
const CAR_SIGHT: f32 = 10.0;
/// Lost you: they first try where you were heading, this many seconds on from where you were seen...
const GUESS_SECS: f32 = 2.0;
/// ...then road cells this close (cells) to where you were seen, a new one when there or after
/// `SEARCH_SPOT_SECS`, within `SEARCH_REACHED` cells. Officers on foot search `OFFICER_SEARCH`
/// cells around it, a new spot every `OFFICER_SPOT_SECS`.
const SEARCH_RADIUS: f32 = 8.0;
const SEARCH_SPOT_SECS: f32 = 8.0;
const SEARCH_REACHED: f32 = 2.0;
/// Searching, police cars go at most this fast (cells/s).
const SEARCH_SPEED: f32 = 1.15;
const OFFICER_SEARCH: f32 = 4.0;
const OFFICER_SPOT_SECS: f32 = 5.0;
/// At most this many police cars at once (fewer at low levels: one per star).
const MAX_POLICE: usize = 4;
/// Police cars turn up on road cells this far from where the player was last seen (cells),
/// and at least `SPAWN_NEAR` from where they are, out of view (`camera::View`).
const SPAWN_NEAR: f32 = 8.0;
const SPAWN_FAR: f32 = 14.0;
/// Seconds between two police cars turning up.
const SPAWN_EVERY: f32 = 1.5;
/// Police cars further away than this are gone (new ones come closer).
const DESPAWN_FAR: f32 = 25.0;
/// Police cars patrolling (with the traffic AI) while you're not wanted.
const PATROL_CARS: usize = 3;
/// A cop sees a crime this far away (cells), with nothing in between...
pub(crate) const SIGHT: f32 = 8.0;
/// ...looking from this high above their feet (or the car's wheels) to as high above the crime.
const EYE: f32 = 0.3;
/// Behind a cop's back is this far (radians) to either side of straight behind...
const BLIND: f32 = PI / 4.0;
/// ...but this close (cells) they notice anything.
const NOTICES: f32 = 0.7;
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
/// Officers on foot: as fast as you walk, so only running gets you away.
pub(crate) const OFFICER_SPEED: f32 = WALK_SPEED;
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
pub(crate) const TURNS: [f32; 7] = [0.0, 0.6, -0.6, 1.2, -1.2, 1.8, -1.8];
const TRACER_TIME: f32 = 0.08;
const TRACER_WIDTH: f32 = 0.025;
/// The police station's front desk: a map object with this sprite in the station's room.
pub const STATION_SIGN: &str = "shop_police";
/// The officer at the desk sees this far (cells): the room and its doorway.
const DESK_SIGHT: f32 = 1.6;
/// They stand this far (cells) behind the desk's sign, at the back wall.
const BEHIND_DESK: f32 = 0.32;
/// Searching, a car picks the road in front of the station as its next spot this often (0..1),
/// when that's within `2 * SEARCH_RADIUS` of where you were seen.
const BACK_TO_STATION: f32 = 0.25;

pub struct PolicePlugin;

impl Plugin for PolicePlugin {
    fn build(&self, app: &mut App) {
        let investigate: Investigate = crate::defs::settings(crate::defs::DEFS_DIR, "police.json", "investigate").unwrap_or_else(|e| panic!("{e}"));
        app.init_resource::<Heat>()
            .insert_resource(investigate)
                        .add_systems(OnEnter(AppState::Play), load_looks)
            .add_systems(OnEnter(AppState::Play), |mut wanted: ResMut<Wanted>, mut heat: ResMut<Heat>| {
                wanted.level = 0;
                *heat = Heat::default();
            })
            .add_systems(Update, (wanted_level, dispatch, chase, get_out).chain().in_set(Stage::Ai))
            .add_systems(Update, officers_on_foot.in_set(Stage::Movement))
            .add_systems(Update, bust.in_set(Stage::Deaths))
            .add_systems(Update, (officer_sprites, fade_tracers, staff_desk).in_set(Stage::Effects));
    }
}

/// A police car and its driver's state.
#[derive(Component, Default)]
pub struct Police {
    /// The officers are out (on foot, or lying somewhere): the car stays where it is.
    pub out: bool,
    /// One of them died: it stays empty, also once an ambulance has taken the body.
    lost: bool,
    /// Closest it got to the player in this chase (0 = not chasing), and seconds since.
    best: f32,
    stalled: f32,
    /// Seconds with the throttle on but not moving.
    wedged: f32,
    /// Seconds of backing up left.
    backing: f32,
    /// Searching (you're out of sight): the spot it's heading for, its road cell and seconds left.
    search: Option<(Vec3, IVec3, f32)>,
    /// Going to `Heat::scene` (not wanted) instead of patrolling.
    investigating: bool,
}

impl Police {
    /// Driving to an unseen crime's scene (car_lights.rs flashes the roof lights).
    pub fn investigating(&self) -> bool {
        self.investigating
    }
}

/// What the police know, and the timers behind the wanted level and getting busted.
#[derive(Resource, Default)]
pub(crate) struct Heat {
    /// Seconds since a cop last saw you (or a crime of yours was reported), towards the next drop.
    unseen: f32,
    /// Where you were last seen (or a crime was reported), and your velocity then (cells/s).
    known: Option<(Vec3, Vec2)>,
    /// A cop sees you right now.
    seen: bool,
    /// The level last frame: raised from elsewhere (a script) counts as reported where you are.
    level: u32,
    /// Seconds caught (police stopped next to you, or boxed in).
    caught: f32,
    /// Seconds until the next police car may turn up.
    spawn_in: f32,
    /// An unseen crime while not wanted: where, and seconds left to investigate it.
    scene: Option<(Vec3, f32)>,
}

/// Unseen crimes draw a patrol: the "investigate" section of assets/defs/police.json.
#[derive(Resource, serde::Deserialize)]
struct Investigate {
    /// Seconds the patrol drives there and searches around it.
    secs: f32,
    /// Only a patrol car this close (cells) notices.
    notice: f32,
}

/// A police officer on foot (also a `Pedestrian`), out of police car `car`.
#[derive(Component)]
pub struct Officer {
    car: Entity,
    /// Distance walked, for the walk cycle.
    walked: f32,
    /// Seconds until the next shot.
    shoot_in: f32,
    /// Searching (you're out of sight): the spot they walk to, and seconds left.
    search: Option<(Vec3, f32)>,
}

/// An officer on foot out of `car`, for headless tests in other files (missions.rs).
#[cfg(test)]
pub fn test_officer(car: Entity) -> Officer {
    Officer { car, walked: 0.0, shoot_in: SHOOT_EVERY, search: None }
}

/// For headless tests (src/checks): seconds since the police last saw the player, as if they
/// had been out of sight that long.
#[cfg(test)]
pub fn set_unseen(world: &mut World, secs: f32) {
    world.resource_mut::<Heat>().unseen = secs;
}

/// For headless tests (src/checks): whether a police car (crew in) sees the player on foot.
#[cfg(test)]
pub fn sees_player(world: &mut World) -> bool {
    let at = world.query::<&Player>().single(world).expect("a player").pos;
    let cops: Vec<Eyes> =
        world.query::<(&Car, &Police)>().iter(world).filter(|(_, p)| !p.out).map(|(c, _)| Eyes { at: c.pos, sight: CAR_SIGHT, facing: Some(c.heading) }).collect();
    witnessed(&world.resource::<MapRes>().map, &cops, at, false)
}

/// The police station on `map`: its desk sign and the way out of its door (a unit step on the
/// ground: the side of the desk's cell with no wall). Outside the door is `desk + 2 * out`, the
/// road in front `desk + 3 * out`.
pub fn station(map: &Map, near: Vec3) -> Option<(Vec3, Vec3)> {
    stations(map).min_by(|a, b| a.0.distance_squared(near).total_cmp(&b.0.distance_squared(near)))
}

/// Every station.
fn stations(map: &Map) -> impl Iterator<Item = (Vec3, Vec3)> {
    let desks = map.objects.iter().filter(|o| o.sprite == STATION_SIGN).map(|o| Vec3::from(o.pos));
    desks.filter_map(|desk| Some((desk, map.way_out(desk)?)))
}

/// The road in front of the door of the police station nearest `near`.
fn station_road(map: &Map, near: Vec3) -> Option<Vec3> {
    station(map, near).map(|(desk, out)| desk + out * 3.0)
}

/// The officer standing at the station's desk: only to look at. No `Officer` or `Pedestrian`, so
/// they don't chase, count or get hurt; what they see is up to `wanted_level`.
#[derive(Component)]
pub struct DeskOfficer;

/// Puts an officer behind each station's desk sign, facing the door.
fn staff_desk(mut commands: Commands, map: Res<MapRes>, looks: Res<OfficerLooks>, there: Query<(), With<DeskOfficer>>) {
    if !there.is_empty() {
        return;
    }
    for (desk, out) in stations(&map.map) {
        let at = desk - out * BEHIND_DESK;
        commands.spawn((InPlay, DeskOfficer, Mesh3d(looks.frames[0].clone()), MeshMaterial3d(looks.walk.clone()), sprite::transform(at, heading_of(out.xz()), PERSON_LIFT)));
    }
}

/// The level's officer sprites and the tracer of their shots, made when play starts.
#[derive(Resource)]
struct OfficerLooks {
    frames: [Handle<Mesh>; 4],
    walk: Handle<StandardMaterial>,
    down: Handle<StandardMaterial>,
    dead: Handle<StandardMaterial>,
    /// Lying dead.
    lying: Handle<Mesh>,
    tracer: (Handle<Mesh>, Handle<StandardMaterial>),
}

/// A shot's tracer: gone after this many seconds.
#[derive(Component)]
struct Tracer(f32);

fn load_looks(mut commands: Commands, level: Res<Level>, assets: Res<AssetServer>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let mut look = |kind: &str| materials.add(sprite::material(assets.load(format!("textures/{}_{kind}.png", level.officer))));
    let (walk, down, dead) = (look("walk"), look("down"), look("dead"));
    let tracer = materials.add(StandardMaterial { unlit: true, alpha_mode: AlphaMode::Blend, ..sprite::material(assets.load("textures/tracer.png")) });
    commands.insert_resource(OfficerLooks {
        frames: walk_frames(&mut meshes, shapes::BODY_HALF),
        walk,
        down,
        dead,
        lying: meshes.add(shapes::lying(Lying::Dead)),
        tracer: (meshes.add(sprite::quad(1.0, 1.0, 0.0, 1.0)), tracer),
    });
}

/// The wanted level after a crime. Stealing a car alone only gets you one star.
fn after_crime(level: u32, kind: CrimeKind) -> u32 {
    match kind {
        // a punch alone is one star, like stealing a car
        CrimeKind::CarTheft | CrimeKind::CarAlarm | CrimeKind::Assault | CrimeKind::Ramming => level.max(1),
        CrimeKind::RunOver | CrimeKind::Shooting => (level + 1).min(MAX_WANTED),
        CrimeKind::Murder => (level + 2).min(MAX_WANTED),
    }
}

/// The wanted level after a crime that `witnessed` says a cop saw or not: unseen, it doesn't
/// count, wanted or not.
fn after_seen_crime(level: u32, kind: CrimeKind, witnessed: bool) -> u32 {
    if witnessed { after_crime(level, kind) } else { level }
}

/// A cop looking around: from where (feet or wheels), how far, and which way they face (`None`:
/// every way).
#[derive(Clone, Copy)]
struct Eyes {
    at: Vec3,
    sight: f32,
    facing: Option<f32>,
}

/// Crimes a cop also notices behind their back: they hear or feel them, and look.
fn heard(kind: CrimeKind) -> bool {
    matches!(kind, CrimeKind::Shooting | CrimeKind::CarAlarm | CrimeKind::Ramming)
}

/// Whether one of `cops` sees something at `at`: within sight, not behind their back (unless
/// `heard`), and no block in between. Indoors, behind buildings or round a corner goes unseen.
fn witnessed(map: &Map, cops: &[Eyes], at: Vec3, heard: bool) -> bool {
    let to = at + Vec3::Y * EYE;
    cops.iter().any(|cop| {
        let from = cop.at + Vec3::Y * EYE;
        let dist = from.distance(to);
        let behind = || cop.facing.is_some_and(|h| forward(h).dot((at - cop.at).xz().normalize_or_zero()) < -BLIND.cos());
        dist < 0.01
            || (dist < cop.sight
                && (heard || dist < NOTICES || !behind())
                && raycast(map, from, (to - from) / dist, None).is_none_or(|h| h.point.distance(from) >= dist))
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

/// One frame of cooling down: the unseen time grows, and `BLINK_SECS + DROP_SECS` of it takes
/// a star off (never at `MAX_WANTED`). Returns the new level and unseen time.
fn cool_down(level: u32, unseen: f32, dt: f32, seen: bool) -> (u32, f32) {
    if level == 0 || seen {
        return (level, 0.0);
    }
    let unseen = unseen + dt;
    if level < MAX_WANTED && unseen >= BLINK_SECS + DROP_SECS { (level - 1, 0.0) } else { (level, unseen) }
}

/// The stars blink: unseen long enough that one is about to go.
fn blinking(level: u32, unseen: f32) -> bool {
    level > 0 && level < MAX_WANTED && unseen >= BLINK_SECS
}

impl Heat {
    /// One frame of what the police know: `seen` = where a cop sees you now and how fast you
    /// go, `reported` = where a crime of yours was reported. Returns the new wanted level.
    fn track(&mut self, level: u32, seen: Option<(Vec3, Vec2)>, reported: Option<Vec3>, dt: f32) -> u32 {
        if level == 0 {
            (self.known, self.unseen, self.seen) = (None, 0.0, false);
            return 0;
        }
        if seen.is_some() {
            self.known = seen;
        } else if let Some(at) = reported {
            self.known = Some((at, Vec2::ZERO));
        }
        self.seen = seen.is_some();
        let new;
        (new, self.unseen) = cool_down(level, self.unseen, dt, seen.is_some() || reported.is_some());
        new
    }

    /// Seconds since a cop last saw you.
    pub(crate) fn unseen(&self) -> f32 {
        self.unseen
    }

    /// Where to look first having lost you: on from where you were seen, the way you were going.
    fn guess(&self) -> Option<Vec3> {
        self.known.map(|(at, v)| at + Vec3::new(v.x, 0.0, v.y) * GUESS_SECS)
    }
}

/// How many police cars should be out at this wanted level.
fn wanted_cars(level: u32) -> usize {
    (level as usize).min(MAX_POLICE)
}

/// Where a police car can turn up or search: the middle of open road cells (nothing on top) at a
/// distance in `range` from `at`, as ground positions.
// ponytail: scans every block once per spawn or search spot; bucket roads by area if maps get big
fn spawn_spots(map: &Map, at: Vec2, range: std::ops::RangeInclusive<f32>, height: f32, step: f32) -> Vec<Vec3> {
    map.blocks
        .iter()
        .filter(|(_, b)| b.surface == Surface::Road)
        .map(|(k, _)| Vec3::new(k[0] as f32 + 0.5, k[1] as f32 + 1.0, k[2] as f32 + 0.5))
        .filter(|p| range.contains(&p.xz().distance(at)))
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

/// What a police driver presses to get to `target` going at most `top` (cells/s): steer at it,
/// slow down for sharp turns, and on foot (`stop` = true) brake to stand right next to it.
/// Ramming a car is the plan.
fn pursue(car: &Car, target: Vec2, stop: bool, top: f32) -> Pedals {
    let to = target - car.pos.xz();
    let turn = wrap(heading_of(to) - car.heading);
    let steer = (turn * 2.0).clamp(-1.0, 1.0);
    let dist = to.length();
    // full speed straight on, a crawl for a U-turn
    let mut wanted_speed = top.min(car.handling.max_speed) * (1.0 - turn.abs() / PI).max(0.2);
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

/// Crimes the police see raise the level, time unseen lowers it; dying ends it. Keeps track of
/// where the police last saw you.
#[allow(clippy::too_many_arguments)]
fn wanted_level(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    mut crimes: MessageReader<Crime>,
    mut deaths: MessageReader<Died>,
    mut wanted: ResMut<Wanted>,
    mut heat: ResMut<Heat>,
    investigate: Res<Investigate>,
    driving: Res<Driving>,
    // the stations' desks, looked up again when the map changes
    mut desks: Local<Option<(u64, Vec<Vec3>)>>,
    player: Single<(Entity, &Player)>,
    cars: Query<&Car>,
    police: Query<(&Car, &Police), (Without<Wreck>, Without<Sinking>)>,
    officers: Query<&Pedestrian, (With<Officer>, Without<Dead>, Without<Down>)>,
    alarms: Query<(Entity, &Car, &Unseen)>,
    weather: Option<Res<crate::weather::Effects>>,
) {
    let (pe, p) = *player;
    let (at, vel) = driving.0.and_then(|e| cars.get(e).ok()).map_or((p.pos, Vec2::ZERO), |c| (c.pos, c.vel));
    // raised by something else than a crime: as good as reported where you are
    let mut reported = (wanted.level > heat.level).then_some(at);
    // who can see: officers on foot, and police cars with their officers in them
    if desks.as_ref().is_none_or(|(generation, _)| *generation != map.generation) {
        *desks = Some((map.generation, stations(&map.map).map(|s| s.0).collect()));
    }
    let desks = desks.iter().flat_map(|d| &d.1).map(|&at| Eyes { at, sight: DESK_SIGHT, facing: None });
    let clear = weather.map_or(1.0, |w| w.sight);
    let crews = police.iter().filter(|(_, p)| !p.out).map(|(c, _)| Eyes { at: c.pos, sight: CAR_SIGHT * clear, facing: Some(c.heading) });
    let on_foot = officers.iter().map(|o| Eyes { at: o.pos, sight: SIGHT * clear, facing: Some(o.heading) });
    let cops: Vec<Eyes> = crews.chain(on_foot).chain(desks).collect();
    heat.scene = heat.scene.map(|(at, left)| (at, left - time.delta_secs())).filter(|s| s.1 > 0.0 && wanted.level == 0);
    for c in crimes.read().filter(|c| c.by == pe) {
        let counts = witnessed(&map.map, &cops, c.at, heard(c.kind));
        wanted.level = after_seen_crime(wanted.level, c.kind, counts);
        if counts {
            reported = Some(c.at);
        } else if wanted.level == 0 {
            heat.scene = Some((c.at, investigate.secs));
        }
    }
    // a cop comes across a car whose alarm still goes on
    for (e, c, _) in alarms.iter().filter(|(_, c, by)| by.0 == pe && witnessed(&map.map, &cops, c.pos, true)) {
        wanted.level = after_crime(wanted.level, CrimeKind::CarAlarm);
        reported = Some(c.pos);
        commands.entity(e).remove::<Unseen>();
    }
    let seen = witnessed(&map.map, &cops, at, false).then_some((at, vel));
    wanted.level = heat.track(wanted.level, seen, reported, time.delta_secs());
    // WASTED: a fresh start, like BUSTED
    if deaths.read().any(|d| d.entity == pe) {
        wanted.level = 0;
        *heat = Heat::default();
    }
    heat.level = wanted.level;
    wanted.blinking = blinking(wanted.level, heat.unseen);
}

/// Police cars turn up around the player (a few patrols when not wanted, more while wanted) and
/// go when far away or not needed. Not wanted, they patrol with the traffic AI; wanted, they chase.
#[allow(clippy::too_many_arguments)]
fn dispatch(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    (defs, level): (Res<Defs>, Res<Level>),
    wanted: Res<Wanted>,
    settings: Res<crate::common::SpawnSettings>,
    // (a pair: a system takes at most 16 parameters)
    (mut heat, investigate, area, blocks, view): (ResMut<Heat>, Res<Investigate>, Option<Res<crate::sim_area::SimArea>>, Option<Res<RoadBlocks>>, Res<crate::camera::View>),
    mut rng: ResMut<Rng>,
    driving: Res<Driving>,
    player: Single<&Player>,
    cars: Query<&Car>,
    mut police: Query<(Entity, &Car, &mut Police, Has<Wreck>, Has<Sinking>, Option<&mut CarAi>, Has<Driver>, Has<crate::sim_area::Frozen>, Has<BlockCar>)>,
    officers: Query<(&Officer, Has<Dead>)>,
) {
    let at = focus(&player, &driving, &cars).xz();
    // police cars go where they think you are, and stay while near there or near you
    let known = heat.known.map_or(at, |k| k.0.xz());
    let patrols = if settings.police_patrols { PATROL_CARS } else { 0 };
    let needed = if wanted.level == 0 { patrols } else { wanted_cars(wanted.level) };
    // an unseen crime: the nearest manned patrol in notice range goes, unless one is on it
    let scene = heat.scene.map(|s| s.0.xz());
    let nearest = scene.filter(|_| !police.iter().any(|q| q.2.investigating)).and_then(|s| {
        police
            .iter()
            .filter(|(_, c, p, wreck, sinking, _, manned, ..)| *manned && !p.out && !wreck && !sinking && c.pos.xz().distance(s) < investigate.notice)
            .min_by(|a, b| a.1.pos.xz().distance(s).total_cmp(&b.1.pos.xz().distance(s)))
            .map(|q| q.0)
    });
    // the way to the station, worked out when a car needs it
    let mut way_home: Option<Option<Destination>> = None;
    let mut active = 0;
    for (e, c, mut p, wreck, sinking, ai, manned, frozen, block) in &mut police {
        p.investigating = scene.is_some() && (p.investigating || nearest == Some(e));
        // out = its officers are out, standing or lying; a car with only dead ones stays empty
        p.lost |= officers.iter().any(|(o, dead)| o.car == e && dead);
        p.out = p.lost || officers.iter().any(|(o, _)| o.car == e);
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
        // a patrol left out of the simulation area (sim_area.rs) is gone too: new ones come near
        if (dist.min(c.pos.xz().distance(known)) > DESPAWN_FAR || frozen) && !crew_on_foot {
            commands.entity(e).despawn();
        } else if wreck || sinking || block {
            // (road blocks come on top of the chase)
        } else if active >= needed && !p.out && dist > SPAWN_NEAR && !view.shows(at, c.pos.xz()) {
            // one too many now the level dropped: gone while out of view
            commands.entity(e).despawn();
        } else {
            active += 1;
            let chasing = wanted.level > 0 || p.investigating;
            match ai {
                // done here: back to the station
                None if !chasing && !p.out => {
                    let home = way_home.get_or_insert_with(|| Some(Destination::new(&map.map, nearest_road(&map.map, station_road(&map.map, c.pos)?)?, |_| true)));
                    let mut ai = CarAi::new(c.pos, c.heading);
                    ai.dest = home.clone();
                    commands.entity(e).insert(ai);
                }
                Some(_) if chasing => {
                    commands.entity(e).remove::<CarAi>();
                }
                // stopped in front of it: patrol on
                Some(mut ai) if c.speed().abs() < STOPPED && ai.dest.as_ref().is_some_and(|d| road_under(&map.map, c.pos) == Some(d.cell)) => ai.dest = None,
                _ => {}
            }
        }
    }
    heat.spawn_in -= time.delta_secs();
    if active >= needed || heat.spawn_in > 0.0 {
        return;
    }
    heat.spawn_in = SPAWN_EVERY;
    let def = defs.vehicle(&level.police_car);
    // (out of view, and not from beyond a road block: they would drive through it before you get there)
    let free = |s: &Vec3| !view.shows(at, s.xz()) && cars.iter().all(|c| c.pos.xz().distance(s.xz()) > 1.0) && blocks.as_ref().is_none_or(|b| b.this_side(s.xz(), at));
    // from the road in front of the police station, while it's simulated and near enough to stay
    let from_station = station_road(&map.map, Vec3::new(known.x, 0.0, known.y)).and_then(|road| {
        spawn_spots(&map.map, road.xz(), 0.0..=1.0, def.handling.height, def.handling.step).into_iter().find(|s| {
            area.as_ref().is_none_or(|a| a.contains(s.xz())) && s.xz().distance(at).min(s.xz().distance(known)) < DESPAWN_FAR && free(s)
        })
    });
    // else a free spot (no car within a cell) around where you were seen, out of your view: no
    // turning up right on top of you while they don't know where you are
    let spots: Vec<Vec3> = match from_station {
        Some(s) => vec![s],
        None => spawn_spots(&map.map, known, SPAWN_NEAR..=SPAWN_FAR, def.handling.height, def.handling.step)
            .into_iter()
            .filter(|s| s.xz().distance(at) >= SPAWN_NEAR && free(s))
            .collect(),
    };
    if spots.is_empty() {
        return;
    }
    let pos = spots[rng.pick(spots.len())];
    // a patrol drives off the way the road's traffic goes; a chase starts facing where you were seen
    let exits = map.map.exits(IVec3::new(pos.x.floor() as i32, pos.y.round() as i32 - 1, pos.z.floor() as i32));
    let patrol = wanted.level == 0 && !exits.is_empty();
    let heading = if patrol { exits[rng.pick(exits.len())] as usize as f32 * FRAC_PI_2 } else { heading_of(known - pos.xz()) };
    let spawn = CarSpawn { pos: pos.into(), angle: heading, sprite: level.police_car.clone(), parked: !patrol, driver: true };
    let car = crate::vehicles::spawn_car(&mut commands, spawn);
    commands.entity(car).insert(Police::default());
}

/// Police drivers head for the player along the roads (straight at them when close), backing
/// up when wedged against something. Out of sight, they drive to where you were last seen and
/// search the roads around it. Patrols (traffic AI) and empty cars don't chase.
#[allow(clippy::too_many_arguments)]
fn chase(
    time: Res<Time>,
    map: Res<MapRes>,
    mut rng: ResMut<Rng>,
    // routes to road cells, by goal, on this generation of the map; and the player's road cell with seconds until it's updated
    (mut routes, mut generation): (Local<HashMap<IVec3, HashMap<IVec3, u32>>>, Local<u64>),
    mut player_road: Local<(Option<IVec3>, f32)>,
    wanted: Res<Wanted>,
    heat: Res<Heat>,
    driving: Res<Driving>,
    player: Single<&Player>,
    others: Query<&Car, Without<Police>>,
    mut police: Query<(&mut Car, &mut Police), (Without<Wreck>, Without<Sinking>, Without<CarAi>)>,
) {
    let dt = time.delta_secs();
    // routes kept until 16 goals pile up, or the map is another
    if routes.len() > 16 || *generation != map.generation {
        *generation = map.generation;
        routes.clear();
    }
    let map = &map.map;
    let on_foot = driving.0.is_none();
    let target3 = driving.0.and_then(|e| others.get(e).ok()).map_or(player.pos, |c| c.pos);
    player_road.1 -= dt;
    if player_road.1 <= 0.0 && heat.seen && !police.is_empty() {
        *player_road = (nearest_road(map, target3), ROUTE_EVERY);
    }
    for (mut c, mut p) in &mut police {
        let scene = heat.scene.filter(|_| p.investigating).map(|s| (s.0, Vec2::ZERO));
        let known = if wanted.level > 0 { heat.known } else { scene }.filter(|_| !p.out);
        let Some((seen_at, _)) = known else {
            // not wanted any more, or nobody at the wheel: stop (dispatch makes it a patrol again)
            c.input = Pedals { throttle: if c.speed() > STOPPED { -1.0 } else { 0.0 }, steer: 0.0 };
            (p.best, p.stalled, p.search) = (0.0, 0.0, None);
            continue;
        };
        // where to go: you while seen, else the search spot (first where you were heading)
        let (aim, goal, stop) = if heat.seen {
            p.search = None;
            let dist = c.pos.xz().distance(target3.xz());
            if p.best == 0.0 || dist < p.best - STALL_PROGRESS {
                (p.best, p.stalled) = (dist, 0.0);
            } else {
                p.stalled += dt;
            }
            (target3, player_road.0, on_foot)
        } else {
            (p.best, p.stalled) = (0.0, 0.0);
            let done = p.search.is_none_or(|(spot, _, left)| left <= 0.0 || c.pos.xz().distance(spot.xz()) < SEARCH_REACHED);
            if done {
                let spot = match p.search {
                    None => heat.guess().unwrap_or(seen_at),
                    Some(_) => {
                        // now and then back towards the station, when it's near where you were seen
                        let home = station_road(map, seen_at).filter(|h| h.xz().distance(seen_at.xz()) < 2.0 * SEARCH_RADIUS);
                        let spots = spawn_spots(map, seen_at.xz(), 0.0..=SEARCH_RADIUS, c.handling.height, c.handling.step);
                        match home {
                            Some(home) if rng.next() < BACK_TO_STATION => home,
                            _ if spots.is_empty() => seen_at,
                            _ => spots[rng.pick(spots.len())],
                        }
                    }
                };
                p.search = Some((spot, nearest_road(map, spot).unwrap_or_default(), SEARCH_SPOT_SECS));
            }
            let (spot, cell, left) = p.search.as_mut().expect("just set");
            *left -= dt;
            (*spot, Some(*cell), false)
        };
        let target = aim.xz();
        let direct = c.pos.xz().distance(target) < DIRECT_RANGE;
        let steps = goal.map(|g| &*routes.entry(g).or_insert_with(|| road_steps(map, g)));
        // on the goal's road cell (or off the routes), it's straight at the aim
        let next = road_under(map, c.pos)
            .filter(|cell| !direct && steps.is_some_and(|s| s.get(cell).is_some_and(|&n| n > 0)))
            .and_then(|cell| waypoint(map, steps?, cell));
        // searching, they cruise: looking around, and not crashing into each other
        let top = if heat.seen { c.handling.max_speed } else { SEARCH_SPEED };
        let (aim, stop) = next.map_or((target, stop), |w| (Vec2::new(w.x as f32 + 0.5, w.z as f32 + 0.5), false));
        if p.backing > 0.0 {
            p.backing -= dt;
            c.input = Pedals { throttle: -1.0, steer: -pursue(&c, aim, stop, top).steer };
            continue;
        }
        let pedals = pursue(&c, aim, stop, top);
        p.wedged = if pedals.throttle > 0.0 && c.speed().abs() < STOPPED { p.wedged + dt } else { 0.0 };
        if p.wedged > WEDGED_SECS {
            p.wedged = 0.0;
            p.backing = BACK_UP_SECS;
        }
        c.input = pedals;
    }
}

/// Chasing you on foot, the officers get out by the doors when the car is close and stopped,
/// or can't get any closer, while they see you. The car stays, empty.
#[allow(clippy::too_many_arguments)]
fn get_out(
    mut commands: Commands,
    map: Res<MapRes>,
    wanted: Res<Wanted>,
    heat: Res<Heat>,
    driving: Res<Driving>,
    looks: Res<OfficerLooks>,
    mut rng: ResMut<Rng>,
    player: Single<&Player>,
    mut police: Query<(Entity, &Car, &mut Police), (Without<Wreck>, Without<Sinking>, Without<CarAi>)>,
) {
    if wanted.level == 0 || driving.0.is_some() || !heat.seen {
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
            commands.spawn(officer(&looks, pos, c.heading, e, rng.range(0.3, SHOOT_EVERY)));
        }
    }
}

/// An officer on foot at `pos`, out of police car `car`, first shot in `shoot_in` s.
fn officer(looks: &OfficerLooks, pos: Vec3, heading: f32, car: Entity, shoot_in: f32) -> impl Bundle {
    (
        InPlay,
        Mesh3d(looks.frames[0].clone()),
        MeshMaterial3d(looks.walk.clone()),
        sprite::transform(pos, heading, PERSON_LIFT),
        Pedestrian { pos, heading, turn_in: 0.0, look: 0 },
        Health::new(OFFICER_HEALTH),
        Officer { car, walked: 0.0, shoot_in, search: None },
    )
}

/// An officer on foot at `pos`, out of police car `car` (which then waits for them): at a road
/// block (roadblocks.rs), and in tests.
pub fn spawn_officer(commands: &mut Commands, pos: Vec3, heading: f32, car: Entity) -> Entity {
    let e = commands.spawn_empty().id();
    commands.queue(move |world: &mut World| {
        let bundle = officer(world.resource::<OfficerLooks>(), pos, heading, car, SHOOT_EVERY);
        world.entity_mut(e).insert(bundle);
    });
    e
}

/// One step of `dist` along `heading` from `pos` (sliding round what is in the way,
/// `common::slide`), if a person can go there: no water ahead.
pub(crate) fn walk_step(map: &Map, cars: &[&Car], outline: &[Vec2], pos: Vec3, heading: f32, dist: f32, dt: f32) -> Option<Vec3> {
    let fwd = forward(heading);
    let (next, floor) = crate::common::slide(map, cars, pos, fwd * dist, outline)?;
    let look = next + Vec3::new(fwd.x, 0.0, fwd.y) * 0.2;
    // a wall or an object ahead (no surface) is for `slide`
    if map.water_at(look.x, look.y, look.z, PERSON_HEIGHT, PERSON_STEP) {
        return None;
    }
    Some(next.with_y(settle(next.y, floor, dt)))
}

/// Whether someone standing at `feet` can shoot at `target` (the player, or the `car` they drive):
/// at most `range` cells away, on the same level and no wall in between.
pub(crate) fn clear_shot(map: &Map, feet: Vec3, target: Vec3, car: Option<&Car>, range: f32) -> bool {
    let to = (target - feet).xz();
    // up to the side of the car
    let margin = car.map_or(0.0, |c| c.half.y) + 0.1;
    to.length() < range && (target.y - feet.y).abs() < LEVEL_REACH && wall_distance(map, feet + Vec3::Y * HAND_HEIGHT, to.normalize_or_zero(), range) >= to.length() - margin
}

/// Shots at the player, by officers and by armed guards (guards.rs).
#[derive(SystemParam)]
pub(crate) struct Gunfire<'w> {
    looks: Res<'w, OfficerLooks>,
    pub(crate) rng: ResMut<'w, Rng>,
    shots: MessageWriter<'w, ShotFired>,
    damage: MessageWriter<'w, Damage>,
}

impl Gunfire<'_> {
    /// `by`, standing at `feet`, fires one shot at `target` (the player, or the car they drive,
    /// `car`), up to `range` cells far and `spread` radians wide. A hit does `damage`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn shoot(&mut self, commands: &mut Commands, map: &Map, by: Entity, feet: Vec3, (target, at): (Entity, Vec3), car: Option<&Car>, range: f32, spread: f32, damage: f32) {
        let hand = feet + Vec3::Y * HAND_HEIGHT;
        let aim = heading_of((at - feet).xz()) + self.rng.range(-0.5, 0.5) * spread;
        let (from, d) = (feet.xz(), forward(aim));
        let wall = wall_distance(map, hand, d, range);
        // ponytail: only you (or your car) can be hit; pedestrians in between are missed
        let hit = car.map_or_else(|| ray_circle(from, d, at.xz(), PERSON_RADIUS), |c| ray_car(from, d, c)).filter(|&h| h < wall);
        if hit.is_some() {
            self.damage.write(Damage { target, amount: damage, source: Some(by) });
        }
        self.shots.write(ShotFired { shooter: by, from: hand, heading: aim });
        let end = hit.unwrap_or(wall);
        let mid = from + d * end / 2.0;
        commands.spawn((
            InPlay,
            Mesh3d(self.looks.tracer.0.clone()),
            MeshMaterial3d(self.looks.tracer.1.clone()),
            sprite::transform(Vec3::new(mid.x, hand.y, mid.y), aim, 0.0).with_scale(Vec3::new(TRACER_WIDTH, 1.0, end)),
            Tracer(TRACER_TIME),
        ));
    }
}

/// Officers on foot: after you while they see you (to arrest you, or from 3 stars to shoot at
/// you from a few cells off), searching around where you were last seen while not, and back to
/// their car when you're not wanted any more.
#[allow(clippy::too_many_arguments)]
fn officers_on_foot(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    wanted: Res<Wanted>,
    heat: Res<Heat>,
    driving: Res<Driving>,
    looks: Res<OfficerLooks>,
    mut gun: Gunfire,
    player: Single<(Entity, &Player)>,
    cars: Query<&Car>,
    homes: Query<&Car, (With<Police>, Without<Wreck>)>,
    mut officers: Query<(Entity, &mut Officer, &mut Pedestrian, &mut Transform, &mut Mesh3d), (Without<Dead>, Without<Down>, Without<StandBy>)>,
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
        let shooting = heat.seen && wanted.level >= SHOOT_LEVEL && clear_shot(map, ped.pos, target, in_car.map(|c| c.1), SHOOT_RANGE);
        let (goal, stop_at) = if wanted.level == 0 {
            // ponytail: they vanish into their car; a stolen or burnt-out one and they just vanish
            match homes.get(o.car) {
                Ok(home) if !home.covers(ped.pos.xz(), BOARD_MARGIN) => (home.pos, 0.0),
                _ => {
                    commands.entity(e).despawn();
                    continue;
                }
            }
        } else if let Some((seen_at, _)) = heat.known.filter(|_| !heat.seen) {
            // lost you: where you were heading, then spots around where you were seen
            let done = o.search.is_none_or(|(spot, left)| left <= 0.0 || (spot - ped.pos).xz().length() < 0.3);
            if done {
                let spot = match o.search {
                    None => heat.guess().unwrap_or(seen_at),
                    Some(_) => seen_at + Vec3::new(gun.rng.range(-1.0, 1.0), 0.0, gun.rng.range(-1.0, 1.0)) * OFFICER_SEARCH,
                };
                o.search = Some((spot, OFFICER_SPOT_SECS));
            }
            let (spot, left) = o.search.as_mut().expect("just set");
            *left -= dt;
            (*spot, 0.0)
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
        } else if heat.seen && wanted.level > 0 && dist > 1e-3 {
            ped.heading = heading_of(to_target);
        }
        if heat.seen {
            o.search = None;
        }
        o.shoot_in -= dt;
        if shooting && o.shoot_in <= 0.0 {
            o.shoot_in = SHOOT_EVERY * gun.rng.range(0.8, 1.2);
            gun.shoot(&mut commands, map, e, ped.pos, (target_e, target), in_car.map(|c| c.1), SHOOT_RANGE, SPREAD, SHOT_DAMAGE);
        }
        let frame = if moving { (o.walked / STRIDE) as usize % 4 } else { 0 };
        if mesh.0 != looks.frames[frame] {
            mesh.0 = looks.frames[frame].clone();
        }
        *t = sprite::transform(ped.pos, ped.heading, PERSON_LIFT);
    }
}

/// pedestrians.rs knocks officers down, gets them up and lays them out dead like anyone else,
/// with a pedestrian's sprites; this puts the officer's back. Getting up gives them a `Walk`
/// and a `Panic` (running off): taken away again, officers keep chasing.
// ponytail: runs after the frame it happens, so a getting-up officer may take one panicked step
fn officer_sprites(
    mut commands: Commands,
    looks: Res<OfficerLooks>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    officers: Query<(Entity, Has<Dead>, Has<Down>), (With<Officer>, Or<(Added<Walk>, Added<Down>, Added<Dead>)>)>,
) {
    for (e, dead, down) in &officers {
        let mut officer = commands.entity(e);
        if dead {
            // their own material: ambulance.rs fades it out
            let own = materials.get(&looks.dead).cloned().unwrap_or_default();
            officer.insert((Mesh3d(looks.lying.clone()), MeshMaterial3d(materials.add(own))));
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
        assert_eq!((after_crime(0, CrimeKind::Ramming), after_crime(3, CrimeKind::Ramming)), (1, 3), "into a police car: wanted, not more so");
        assert_eq!(after_crime(1, CrimeKind::RunOver), 2);
        assert_eq!(after_crime(0, CrimeKind::Shooting), 1);
        assert_eq!(after_crime(1, CrimeKind::Murder), 3);
        assert_eq!(after_crime(4, CrimeKind::Murder), MAX_WANTED, "capped");
        assert_eq!(wanted_cars(5), MAX_POLICE);
        assert_eq!(wanted_cars(2), 2);
    }

    #[test]
    fn unseen_the_stars_blink_then_one_goes() {
        let mut heat = Heat::default();
        let me = (Vec3::new(3.0, 1.0, 4.0), Vec2::new(2.0, 0.0));
        let mut level = heat.track(2, Some(me), None, 0.1);
        assert!(heat.seen && heat.known == Some(me));
        // unseen, a second at a time
        let tick = |heat: &mut Heat, level: &mut u32, secs: usize| (0..secs).for_each(|_| *level = heat.track(*level, None, None, 1.0));
        tick(&mut heat, &mut level, 19);
        assert!(!heat.seen && !blinking(level, heat.unseen), "19 s: not yet");
        tick(&mut heat, &mut level, 1);
        assert!(blinking(level, heat.unseen), "20 s: blinking");
        assert_eq!(level, 2);
        tick(&mut heat, &mut level, 10);
        assert_eq!(level, 1, "30 s: a star goes");
        assert!(!blinking(level, heat.unseen), "and the clock starts again");
        assert_eq!(heat.known, Some(me), "they still search where you were seen");
        tick(&mut heat, &mut level, 20);
        assert!(blinking(level, heat.unseen));
        level = heat.track(level, Some(me), None, 1.0);
        assert!(!blinking(level, heat.unseen) && heat.unseen == 0.0, "seen again: start over");
        tick(&mut heat, &mut level, 31);
        assert_eq!(level, 0);
        level = heat.track(level, None, None, 1.0);
        assert_eq!((level, heat.known), (0, None), "not wanted: nothing to know");
    }

    #[test]
    fn at_five_stars_they_never_stop_looking() {
        let (mut level, mut unseen) = (MAX_WANTED, 0.0);
        for _ in 0..600 {
            (level, unseen) = cool_down(level, unseen, 1.0, false);
        }
        assert_eq!(level, MAX_WANTED);
        assert!(!blinking(level, unseen));
        assert_eq!(cool_down(0, 5.0, 1.0, false), (0, 0.0));
    }

    #[test]
    fn a_reported_crime_tells_them_where_and_resets_the_clock() {
        let mut heat = Heat { unseen: 25.0, known: Some((Vec3::ZERO, Vec2::X)), ..default() };
        let at = Vec3::new(9.0, 1.0, 9.0);
        assert_eq!(heat.track(3, None, Some(at), 1.0), 3);
        assert_eq!((heat.known, heat.unseen, heat.seen), (Some((at, Vec2::ZERO)), 0.0, false));
        // lost while going east at 2 cells/s: they look on ahead first
        heat.known = Some((at, Vec2::new(2.0, 0.0)));
        assert_eq!(heat.guess(), Some(at + Vec3::X * 2.0 * GUESS_SECS));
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
        let spots = spawn_spots(&map, Vec2::new(0.5, 0.5), SPAWN_NEAR..=SPAWN_FAR, 0.3, 0.2);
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
        let ahead = pursue(&car, Vec2::new(0.5, -5.0), false, 9.0);
        assert_eq!((ahead.throttle, ahead.steer), (1.0, 0.0));
        assert!(pursue(&car, Vec2::new(3.0, 0.5), false, 9.0).steer > 0.9, "east is a right turn");
        car.vel = Vec2::new(0.0, -car.handling.max_speed);
        assert_eq!(pursue(&car, Vec2::new(0.5, 3.0), false, 9.0).throttle, -1.0, "slows for a U-turn");
        assert_eq!(pursue(&car, Vec2::new(0.5, -0.5), true, 9.0).throttle, -1.0, "brakes next to someone on foot");
    }

    #[test]
    fn unseen_crimes_never_count() {
        assert_eq!(after_seen_crime(0, CrimeKind::Murder, false), 0, "nobody saw it");
        assert_eq!(after_seen_crime(0, CrimeKind::Murder, true), 2);
        assert_eq!(after_seen_crime(1, CrimeKind::Shooting, false), 1, "already wanted: still nothing");
        assert_eq!(after_seen_crime(1, CrimeKind::Shooting, true), 2);
    }

    #[test]
    fn cops_see_crimes_close_by_and_not_through_walls() {
        // open ground from x = 0 to 19 at z = 0, a wall on top at x = 5
        let mut map = Map::default();
        let ground = Block { corners: [crate::map::FULL; 4], faces: [Some(crate::map::Tile::default()); 5], collides: true, surface: Surface::Ground, flow: 0 };
        for x in 0..20 {
            map.blocks.insert([x, 0, 0], ground.clone());
        }
        let at = |x: f32, z: f32| Vec3::new(x, 1.0, z);
        let cop = [Eyes { at: at(1.5, 0.5), sight: SIGHT, facing: None }];
        let sees = |cops: &[Eyes], map: &Map, p| witnessed(map, cops, p, false);
        assert!(sees(&cop, &map, at(4.5, 0.5)), "close, nothing in between");
        assert!(sees(&cop, &map, cop[0].at), "right on top of them");
        assert!(!sees(&cop, &map, at(1.5, 0.5 + SIGHT + 0.5)), "too far");
        assert!(sees(&[Eyes { sight: CAR_SIGHT, ..cop[0] }], &map, at(1.5, 0.5 + SIGHT + 0.5)), "a car sees further");

        // facing north (-z): blind to the south, not to the sides
        let north = [Eyes { at: at(10.5, 0.5), sight: SIGHT, facing: Some(0.0) }];
        assert!(!sees(&north, &map, at(10.5, 3.5)) && !sees(&north, &map, at(12.0, 3.5)), "sees behind their back");
        assert!(sees(&north, &map, at(10.5, -2.5)) && sees(&north, &map, at(13.5, 0.5)) && sees(&north, &map, at(13.5, 2.5)));
        assert!(sees(&north, &map, at(10.5, 1.0)), "right behind them");
        assert!(witnessed(&map, &north, at(10.5, 3.5), true), "didn't hear it");
        assert!(!witnessed(&map, &north, at(10.5, 0.5 + SIGHT + 0.5), true), "heard too far away");

        map.blocks.insert([3, 1, 0], ground.clone());
        assert!(!sees(&cop, &map, at(4.5, 0.5)), "behind a wall");
        assert!(!witnessed(&map, &cop, at(4.5, 0.5), true), "heard behind a wall");
        assert!(sees(&cop, &map, at(2.5, 0.5)), "this side of it");
        assert!(!sees(&[], &map, cop[0].at), "no cops at all");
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

    #[test]
    fn a_chase_from_far_away_keeps_moving() {
        // a straight road along z = 2, 100 cells long; the player at its east end, a police
        // car (chasing) and another car at the west end, more than a chunk out of the
        // simulation area
        use crate::common::{Driving, Rng};
        use crate::map::{FULL, Tile};
        use crate::schedule::Stage;
        let mut map = Map::default();
        for x in 0..100 {
            for z in 0..5 {
                let surface = if z == 2 { Surface::Road } else { Surface::Ground };
                map.blocks.insert([x, 0, z], Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface, flow: 0 });
            }
        }
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, crate::sim_area::SimAreaPlugin, crate::vehicles::VehiclesPlugin))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1.0 / 60.0)))
            .configure_sets(Update, (Stage::Input, Stage::Ai, Stage::Movement).chain())
            .add_systems(Update, chase.in_set(Stage::Ai))
            .insert_resource(MapRes { map, generation: 0 })
            .insert_resource(Defs::load(crate::defs::DEFS_DIR).unwrap())
            .insert_resource(Rng(3))
            .insert_resource(Wanted { level: 2, blinking: false })
            .insert_resource(Heat { seen: true, known: Some((Vec3::new(95.5, 1.0, 2.5), Vec2::ZERO)), ..default() })
            .init_resource::<Driving>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<crate::events::Knocked>().add_message::<crate::events::Crime>();
        app.world_mut().spawn(Player { pos: Vec3::new(95.5, 1.0, 1.5), heading: 0.0, vy: 0.0 });
        let east = std::f32::consts::FRAC_PI_2;
        let police = app.world_mut().spawn((car_at(4.5, 2.5, east), Police::default(), Transform::default())).id();
        let mut other = car_at(4.5, 0.5, east);
        other.input.throttle = 1.0;
        let other = app.world_mut().spawn((other, Transform::default())).id();
        for _ in 0..120 {
            app.update();
        }
        let x = |e| app.world().get::<Car>(e).unwrap().pos.x;
        assert!(x(police) > 6.0, "the chasing car drove on, to x {}", x(police));
        // any other car out there is frozen, foot on the gas or not
        assert!((x(other) - 4.5).abs() < 0.01, "the other car stood still, at x {}", x(other));
    }
}

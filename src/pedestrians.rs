//! Pedestrians: people wandering the sidewalks, parks and crossings; run over (bumps.rs) or blown up, they
//! die and lie still on their `<look>_dead.png`. Shots, explosions and deaths nearby make them
//! panic and run away for a few seconds, across roads if need be. Punched (melee.rs), they fall
//! down for a few seconds (`<look>_down.png`), then get up and run; a few punches kill them and
//! they lie on `<look>_beaten.png` instead. Pulled out of their car (player.rs carjacking:
//! `throw_out`), drivers tumble onto the ground beside it, lie down a moment, then run.
//!
//! The crowd lives around the player: `keep_crowd` keeps `crowd.target` (assets/defs/crowd.json)
//! living pedestrians in the simulated area (sim_area.rs), adding them on sidewalk in the outer
//! chunks of the area, out of view, and moving frozen ones left behind over there rather than
//! making new ones. The first time it fills the whole area.

use crate::AppState;
use crate::common::{
    Car, Dead, Driving, Health, InPlay, SpawnSettings, PERSON_HEIGHT, PERSON_STEP, Pedestrian, Rng, WALK_SPEED,
    Walk, blocking_cars, forward, person_outline, settle, slide, walk_frames,
};
use crate::editor::{Editor, MapRes};
use crate::events::{Died, Exploded, Punched, ShotFired};
use crate::levels::Level;
use crate::map::{FULL, Map, Surface, chunk_of};
use crate::tracks::{Dirt, Puddle};
use crate::schedule::Stage;
use crate::sim_area::{Frozen, SimArea};
use crate::shapes::{self, Lying, PERSON_LIFT};
use crate::sprite;
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

pub struct PedestriansPlugin;

impl Plugin for PedestriansPlugin {
    fn build(&self, app: &mut App) {
        let defs = CrowdDefs::load(crate::defs::DEFS_DIR).unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(defs)
            .add_systems(OnEnter(AppState::Play), spawn_pedestrians)
            .add_systems(Update, (keep_crowd, notice_danger, get_up).in_set(Stage::Ai))
            .add_systems(Update, (wander, tumble).in_set(Stage::Movement))
            .add_systems(Update, (die, knock_down).in_set(Stage::Deaths));
    }
}

/// The "crowd" section of assets/defs/crowd.json (its own section: defs.rs skips it).
#[derive(Resource, Deserialize, Clone, Copy, Debug)]
pub(crate) struct CrowdDefs {
    /// Living pedestrians kept in the simulated area, unless `SpawnSettings` says otherwise.
    pub target: usize,
    /// New and moved ones appear at least this far (cells) from the player: out of view, even
    /// zoomed out in a fast car.
    pub unseen: f32,
}

impl CrowdDefs {
    fn load(dir: &str) -> Result<CrowdDefs, String> {
        let file = format!("{dir}/crowd.json");
        let text = crate::files::read(&file).map_err(|e| format!("{file}: {e}"))?;
        let doc: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        serde_json::from_value(doc["crowd"].clone()).map_err(|e| format!("{file}: crowd: {e}"))
    }
}

/// Open ground of the start level (sidewalks, parks; no roofs), per chunk; made on entering play.
#[derive(Resource)]
struct Sidewalks {
    cells: HashMap<(i32, i32), Vec<[i32; 3]>>,
    /// The area has been filled once; from then on only its edge gets new people.
    filled: bool,
}
/// Health is this many punches (random per pedestrian, inclusive); a car, a blast or a bullet
/// takes it all in one go.
const PUNCHES_TO_KILL: (usize, usize) = (3, 5);
/// Seconds lying down after a punch (random in between).
const DOWN_TIME: (f32, f32) = (3.0, 5.0);
pub(crate) const PEDESTRIAN_SPEED: f32 = WALK_SPEED * 0.45;
/// Running away: a bit slower than the player runs, so you can catch them (the walk cycle
/// speeds up with it).
pub(crate) const PANIC_SPEED: f32 = crate::common::RUN_SPEED * 0.9;
/// How long a panic lasts, seconds (random in between).
const PANIC_TIME: (f32, f32) = (4.0, 8.0);
/// A shot is heard this far from the shooter (cells).
const SHOT_HEARD: f32 = 5.0;
/// A shot passing this close in front of someone scares them too, up to `SHOT_RANGE` away.
const SHOT_NEAR_MISS: f32 = 1.5;
const SHOT_RANGE: f32 = 20.0;
/// An explosion scares everyone within this many times its blast radius.
const BLAST_SCARE: f32 = 2.0;
/// How far the blood around a body reaches (cells).
const BLOOD_POOL: f32 = 0.24;
/// Seeing someone die this close (cells) is enough to run.
const DEATH_SEEN: f32 = 4.0;
/// Turns tried, in order, when running away is blocked: straight away first, then wider and
/// wider to either side, so runners slide along walls and around cars instead of freezing.
const FLEE_TURNS: [f32; 9] = [0.0, 0.5, -0.5, 1.0, -1.0, 1.6, -1.6, 2.3, -2.3];

/// People of the missions, never in the random crowd; the level's people (`Level::people`) come after them.
const CAST: [&str; 8] = ["candy", "guard", "mobster", "robber", "ny_boss", "ny_fixer", "ny_dealer", "ny_detective"];

fn look_names(level: &Level) -> impl Iterator<Item = &str> {
    CAST.into_iter().chain(level.people.iter().map(String::as_str))
}

/// Gives a person just spawned another look (`look`, `Pedestrian::look`).
pub fn set_look(commands: &mut Commands, e: Entity, look: usize) {
    commands.queue(move |world: &mut World| {
        let material = world.resource::<Looks>().walk[look].clone();
        let Some(mut p) = world.get_mut::<Pedestrian>(e) else { return }; // gone meanwhile
        p.look = look;
        world.entity_mut(e).insert(MeshMaterial3d(material));
    });
}

/// The look called `name` ("candy") in this level.
pub fn look(level: &Level, name: &str) -> Option<usize> {
    look_names(level).position(|n| n == name)
}

/// The look of one of the `CAST`, the same in every level.
pub fn cast_look(name: &str) -> usize {
    CAST.iter().position(|n| *n == name).expect("in CAST")
}

/// The sprites, and where on the start level people may walk; `keep_crowd` puts them there.
fn spawn_pedestrians(
    mut commands: Commands,
    assets: Res<AssetServer>,
    (map, level): (Res<MapRes>, Res<Level>),
    ed: Res<Editor>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // the sprites first: scenarios spawn their own people with them too
    let frames = walk_frames(&mut meshes, shapes::BODY_HALF);
    let material = |materials: &mut Assets<StandardMaterial>, n: &str, kind: &str| materials.add(sprite::material(assets.load(format!("textures/{n}_{kind}.png"))));
    let walk = look_names(&level).map(|n| material(&mut materials, n, "walk")).collect();
    let down = look_names(&level).map(|n| material(&mut materials, n, "down")).collect();
    commands.insert_resource(Looks { walk, down, frames, lying: meshes.add(shapes::lying(Lying::Down)) });
    let map = &map.map;
    let mut cells: HashMap<(i32, i32), Vec<[i32; 3]>> = HashMap::new();
    for (&[x, y, z], b) in &map.blocks {
        if y == ed.level && b.surface == Surface::Ground && b.corners == [FULL; 4] && (y + 1..y + 16).all(|l| !map.blocks.contains_key(&[x, l, z])) {
            cells.entry(chunk_of(x, z)).or_default().push([x, y, z]);
        }
    }
    for c in cells.values_mut() {
        c.sort_unstable(); // the map's order differs per run; the same seed gives the same crowd
    }
    commands.insert_resource(Sidewalks { cells, filled: false });
}

/// Keeps `CrowdDefs::target` living pedestrians (not officers or a mission's guards) in the simulated area, or as many
/// as `SpawnSettings` says: when there are too few, frozen ones out of view move to sidewalk in
/// the outer chunks of the area, out of view; only when none are left are new ones made. The
/// first time anywhere in the area. Dead and knocked-down people stay where they are.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn keep_crowd(
    mut commands: Commands,
    settings: Res<SpawnSettings>,
    (defs, view): (Res<CrowdDefs>, Res<crate::camera::View>),
    area: Option<Res<SimArea>>,
    walks: Option<ResMut<Sidewalks>>,
    map: Res<MapRes>,
    mut rng: ResMut<Rng>,
    player: Single<&crate::common::Player>,
    driving: Res<Driving>,
    cars: Query<&Car>,
    mut people: Query<(Entity, &mut Pedestrian, &mut Transform, Has<Frozen>, Has<Down>, Has<Tumble>), (Without<Dead>, Without<crate::police::Officer>, Without<crate::guards::Guard>)>,
) {
    let target = settings.pedestrians.unwrap_or(defs.target);
    let (Some(area), Some(mut walks)) = (area, walks) else { return };
    let here = people.iter().filter(|p| !p.3).count();
    if target == 0 || here >= target {
        return;
    }
    let at = driving.0.and_then(|e| cars.get(e).ok()).map_or(player.pos, |c| c.pos).xz();
    let first = !walks.filled;
    walks.filled = true;
    let mut spares: Vec<Entity> = people.iter().filter(|p| p.3 && !p.4 && !p.5 && p.1.pos.xz().distance(at) > defs.unseen).map(|p| p.0).collect();
    let (n, side) = (target - here, 2 * area.chunks + 1);
    let mut placed = 0;
    // ponytail: random tries, a few per person; a ring with little sidewalk fills over a few frames
    for _ in 0..n * 8 {
        if placed == n {
            break;
        }
        let (dx, dz) = (rng.pick(side as usize) as i32 - area.chunks, rng.pick(side as usize) as i32 - area.chunks);
        if !first && dx == 0 && dz == 0 {
            continue; // the edge only
        }
        let Some(cells) = walks.cells.get(&(area.centre.x + dx, area.centre.y + dz)) else { continue };
        let [x, y, z] = cells[rng.pick(cells.len())];
        let pos = Vec3::new(x as f32 + rng.range(0.2, 0.8), y as f32 + 1.0, z as f32 + rng.range(0.2, 0.8));
        if (!first && (pos.xz().distance(at) < defs.unseen || view.shows(at, pos.xz()))) || map.map.ground_at(pos.x, pos.y, pos.z, PERSON_HEIGHT, PERSON_STEP).is_none() {
            continue; // in view, or a tree trunk
        }
        let heading = rng.range(0.0, TAU);
        match spares.pop() {
            Some(e) => {
                let (_, mut p, mut t, ..) = people.get_mut(e).unwrap();
                (p.pos, p.heading) = (pos, heading);
                *t = sprite::transform(pos, heading, PERSON_LIFT);
                commands.entity(e).remove::<Panic>(); // sim_area.rs wakes them next frame
            }
            None => {
                spawn_pedestrian(&mut commands, pos, heading);
            }
        }
        placed += 1;
    }
}

/// Spawns a pedestrian standing at `pos` (on the ground), with a random look and health. For
/// the random crowd and for scenarios that place their own; only in play mode (it needs the
/// sprites `spawn_pedestrians` makes). The entity is there at once, its parts follow.
pub fn spawn_pedestrian(commands: &mut Commands, pos: Vec3, heading: f32) -> Entity {
    let e = commands.spawn(InPlay).id();
    commands.queue(move |world: &mut World| {
        let people = world.resource::<Level>().people.len();
        let mut rng = world.resource_mut::<Rng>();
        let (turn_in, look) = (rng.range(1.0, 4.0), CAST.len() + rng.pick(people));
        let punches = PUNCHES_TO_KILL.0 + rng.pick(PUNCHES_TO_KILL.1 - PUNCHES_TO_KILL.0 + 1);
        let looks = world.resource::<Looks>();
        let (frames, material) = (looks.frames.clone(), looks.walk[look].clone());
        world.entity_mut(e).insert((
            Mesh3d(frames[0].clone()),
            MeshMaterial3d(material),
            sprite::transform(pos, heading, PERSON_LIFT),
            Pedestrian { pos, heading, turn_in, look },
            Walk { frames, walked: 0.0, moving: false },
            Health::new(punches as f32 * crate::melee::PUNCH_DAMAGE),
        ));
    });
    e
}

/// Pedestrian sprites, made once: walking and knocked down, per look.
#[derive(Resource)]
struct Looks {
    walk: Vec<Handle<StandardMaterial>>,
    down: Vec<Handle<StandardMaterial>>,
    frames: [Handle<Mesh>; 4],
    /// 48x48 quad for lying on the ground.
    lying: Handle<Mesh>,
}

/// Knocked down by a punch from `by`: lying still for `left` more seconds, then up and running.
#[derive(Component)]
pub struct Down {
    pub left: f32,
    by: Entity,
}

/// Running away from `from` (a point on the ground) for `left` more seconds.
#[derive(Component)]
pub struct Panic {
    pub from: Vec2,
    pub left: f32,
}

/// Something scary that just happened.
#[derive(Clone, Copy, Debug)]
enum Danger {
    Shot { from: Vec2, heading: f32 },
    Blast { at: Vec2, radius: f32 },
    Death { at: Vec2 },
}

/// The point someone at `pos` runs away from because of `danger`, if it scares them: the
/// shooter when they heard the shot, else the nearest point of a shot passing close in front.
// ponytail: ground-plane distances only; a shot on a roof scares the street below too
fn threat(danger: Danger, pos: Vec2) -> Option<Vec2> {
    match danger {
        Danger::Shot { from, heading } => {
            if pos.distance(from) < SHOT_HEARD {
                return Some(from);
            }
            let along = (pos - from).dot(forward(heading));
            let closest = from + forward(heading) * along;
            (along > 0.0 && along < SHOT_RANGE && pos.distance(closest) < SHOT_NEAR_MISS).then_some(closest)
        }
        Danger::Blast { at, radius } => (pos.distance(at) < radius * BLAST_SCARE).then_some(at),
        Danger::Death { at } => (pos.distance(at) < DEATH_SEEN).then_some(at),
    }
}

/// The heading (0 = north, clockwise) that points along `dir`: the inverse of `forward`.
fn heading_of(dir: Vec2) -> f32 {
    dir.x.atan2(-dir.y)
}

/// Shots, explosions and deaths nearby: whoever they scare starts (or keeps) running.
fn notice_danger(
    mut commands: Commands,
    mut rng: ResMut<Rng>,
    mut shots: MessageReader<ShotFired>,
    mut blasts: MessageReader<Exploded>,
    mut deaths: MessageReader<Died>,
    living: Query<(Entity, &Pedestrian), Without<Dead>>,
) {
    let dangers: Vec<Danger> = shots
        .read()
        .map(|s| Danger::Shot { from: s.from.xz(), heading: s.heading })
        .chain(blasts.read().map(|b| Danger::Blast { at: b.at.xz(), radius: b.radius }))
        // anyone's death, the player's too (`at` is where they fell, not the respawn point)
        .chain(deaths.read().map(|d| Danger::Death { at: d.at.xz() }))
        .collect();
    if dangers.is_empty() {
        return;
    }
    for (e, p) in &living {
        if let Some(from) = dangers.iter().find_map(|&d| threat(d, p.pos.xz())) {
            commands.entity(e).insert(Panic { from, left: rng.range(PANIC_TIME.0, PANIC_TIME.1) });
        }
    }
}

/// Where one step of `dist` along `heading` from `pos` takes a person (sliding round what is in
/// the way, `common::slide`), if they can go there: a surface ahead that `ok` accepts.
fn step(map: &Map, cars: &[&Car], outline: &[Vec2], pos: Vec3, heading: f32, dist: f32, dt: f32, ok: impl Fn(Surface) -> bool) -> Option<Vec3> {
    let fwd = forward(heading);
    let (next, floor) = slide(map, cars, pos, fwd * dist, outline)?;
    let look = next + Vec3::new(fwd.x, 0.0, fwd.y) * 0.2;
    // a wall or an object ahead (no surface) is for `slide`: only roads and water turn them
    if map.surface_at(look.x, look.y, look.z, PERSON_HEIGHT, PERSON_STEP).is_some_and(|s| !ok(s)) {
        return None;
    }
    Some(next.with_y(settle(next.y, floor, dt)))
}

/// Walking about, or running away; never out of the simulation area (sim_area.rs: out there
/// they'd freeze, mid-run).
pub(crate) fn wander(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    mut rng: ResMut<Rng>,
    area: Option<Res<SimArea>>,
    weather: Option<Res<crate::weather::Effects>>,
    cars: Query<&Car>,
    mut pedestrians: Query<(Entity, &mut Pedestrian, &mut Walk, &mut Transform, Option<&mut Panic>), (Without<Dead>, Without<Down>, Without<Frozen>)>,
) {
    let dt = time.delta_secs();
    // paused: a step of no length would look blocked, and they'd turn away every frame
    if dt == 0.0 {
        return;
    }
    // in the rain they hurry
    let walk = PEDESTRIAN_SPEED * weather.map_or(1.0, |w| w.hurry);
    let map = &map.map;
    let outline = person_outline();
    let all_cars: Vec<&Car> = cars.iter().collect();
    let grid = crate::grid::Grid::new(all_cars.iter().map(|c| c.pos.xz()));
    let reach = all_cars.iter().map(|c| c.half.length()).fold(0.0, f32::max) + outline.iter().map(|o| o.length()).fold(0.0, f32::max);
    for (e, mut p, mut w, mut t, panic) in &mut pedestrians {
        // a car under any point of the outline, this step or the next, has its middle this near
        let cars: Vec<&Car> = grid.near(p.pos.xz(), reach + PANIC_SPEED.max(walk) * dt).into_iter().map(|i| all_cars[i]).collect();
        let cars = blocking_cars(map, &cars, p.pos, &outline);
        let speed = if let Some(mut panic) = panic {
            panic.left -= dt;
            if panic.left <= 0.0 {
                commands.entity(e).remove::<Panic>();
            }
            // away from the danger, around whatever is in the way; roads are fine, water isn't
            let away = p.pos.xz() - panic.from;
            let away = if away.length_squared() > 1e-6 { heading_of(away) } else { p.heading };
            let run = FLEE_TURNS.iter().find_map(|turn| {
                let h = away + turn;
                step(map, cars, &outline, p.pos, h, PANIC_SPEED * dt, dt, |s| s != Surface::Water)
                    .filter(|next| area.as_ref().is_none_or(|a| a.contains(next.xz())))
                    .map(|next| (h, next))
            });
            run.map(|(h, next)| {
                p.heading = h;
                p.pos = next;
                PANIC_SPEED
            })
        } else {
            p.turn_in -= dt;
            if p.turn_in <= 0.0 {
                p.heading += rng.range(-0.8, 0.8);
                p.turn_in = rng.range(1.0, 4.0);
            }
            // only ground or a crossing ahead: no roads, no water, no walls, no cars; but someone
            // left on a road after a panic may walk on until they're off it
            let on_road = !map.surface_at(p.pos.x, p.pos.y, p.pos.z, PERSON_HEIGHT, PERSON_STEP).is_some_and(Surface::for_pedestrians);
            let step = step(map, cars, &outline, p.pos, p.heading, walk * dt, dt, |s| s.for_pedestrians() || (on_road && s != Surface::Water));
            match step.filter(|next| area.as_ref().is_none_or(|a| a.contains(next.xz()))) {
                Some(next) => {
                    p.pos = next;
                    Some(walk)
                }
                None => {
                    // turn away, left or right, a bit more than a quarter turn
                    let side = if rng.next() < 0.5 { -1.0 } else { 1.0 };
                    p.heading += side * (FRAC_PI_2 + rng.range(0.0, 0.6));
                    None
                }
            }
        };
        w.moving = speed.is_some();
        w.walked += speed.unwrap_or(0.0) * dt;
        *t = sprite::transform(p.pos, p.heading, PERSON_LIFT);
    }
}

/// Seconds lying down after being pulled out of a car (random in between).
const THROWN_DOWN_TIME: (f32, f32) = (1.5, 2.5);
/// Seconds from the driver's seat to the ground beside the car.
const TUMBLE_TIME: f32 = 0.35;
/// How high they fly on the way out (cells).
const TUMBLE_HOP: f32 = 0.25;

/// On the way out of a car, or knocked over by one (bumps.rs): from `from` (the seat) to `to` (the
/// ground), `t` seconds so far.
#[derive(Component)]
pub struct Tumble {
    from: Vec3,
    to: Vec3,
    t: f32,
}

impl Tumble {
    pub fn new(from: Vec3, to: Vec3) -> Tumble {
        Tumble { from, to, t: 0.0 }
    }
}

/// A car's driver pulled out by `by` (carjacking): a pedestrian with a random look
/// (off a motorbike, `bike`: its rider's) tumbles from
/// `from` (in the car) to `to` (on the ground beside it), lies there knocked down for a moment,
/// then gets up and runs away from `by`. Only in play mode, like `spawn_pedestrian`.
pub fn throw_out(commands: &mut Commands, from: Vec3, to: Vec3, by: Entity, bike: Option<Entity>) -> Entity {
    let away = to.xz() - from.xz();
    let e = spawn_pedestrian(commands, from, if away.length_squared() > 1e-6 { heading_of(away) } else { 0.0 });
    commands.queue(move |world: &mut World| {
        let left = world.resource_mut::<Rng>().range(THROWN_DOWN_TIME.0, THROWN_DOWN_TIME.1);
        let rider = bike.map(|b| CAST.len() + crate::vehicles::rider_look(b, world.resource::<Level>().people.len()));
        let look = world.get_mut::<Pedestrian>(e).map_or(0, |mut p| {
            p.look = rider.unwrap_or(p.look);
            p.look
        });
        let looks = world.resource::<Looks>();
        let (lying, down) = (looks.lying.clone(), looks.down[look].clone());
        world.entity_mut(e).remove::<Walk>().insert((Down { left, by }, Tumble::new(from, to), Mesh3d(lying), MeshMaterial3d(down)));
    });
    e
}

/// Where someone tumbling out of a car is `k` (0..1) of the way: along the line, with a hop
/// and a full turn.
fn tumble_at(from: Vec3, to: Vec3, heading: f32, k: f32) -> (Vec3, f32) {
    (from.lerp(to, k) + Vec3::Y * TUMBLE_HOP * (k * std::f32::consts::PI).sin(), heading + k * TAU)
}

fn tumble(mut commands: Commands, time: Res<Time>, mut people: Query<(Entity, &mut Pedestrian, &mut Transform, &mut Tumble)>) {
    for (e, mut p, mut t, mut tb) in &mut people {
        tb.t += time.delta_secs();
        let k = (tb.t / TUMBLE_TIME).min(1.0);
        let (at, spin) = tumble_at(tb.from, tb.to, p.heading, k);
        p.pos = tb.from.lerp(tb.to, k);
        *t = sprite::transform(at, spin, PERSON_LIFT);
        if k >= 1.0 {
            commands.entity(e).remove::<Tumble>();
        }
    }
}

/// Health at 0: dead. A punch this frame did it: beaten; a car driving into them: run over, with
/// its tyre print; anything else (shot, blown up): shot.
#[allow(clippy::too_many_arguments)]
fn die(
    mut commands: Commands,
    level: Res<Level>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut died: MessageWriter<Died>,
    (mut punches, mut hits): (MessageReader<Punched>, MessageReader<crate::events::Damage>),
    driving: Query<(), (With<Car>, Without<crate::damage::Wreck>)>,
    pedestrians: Query<(Entity, &Pedestrian, &Health, Option<&crate::damage::HurtBy>), Without<Dead>>,
) {
    let punched: Vec<Entity> = punches.read().map(|p| p.target).collect();
    let run_over: Vec<Entity> = hits.read().filter(|d| d.source.is_some_and(|s| driving.contains(s))).map(|d| d.target).collect();
    for (e, p, h, by) in &pedestrians {
        if h.hp <= 0.0 {
            let sprite = if punched.contains(&e) { "beaten" } else if run_over.contains(&e) { "dead" } else { "shot" };
            kill(&mut commands, &level, &assets, &mut meshes, &mut materials, e, p, sprite);
            died.write(Died { entity: e, source: by.map(|b| b.0), at: p.pos });
        }
    }
}

/// Punched, or knocked over by a car, and still alive: falls down (again: the time starts over).
fn knock_down(
    mut commands: Commands,
    looks: Res<Looks>,
    mut rng: ResMut<Rng>,
    mut punches: MessageReader<Punched>,
    pedestrians: Query<(&Pedestrian, &Health), Without<Dead>>,
) {
    for hit in punches.read() {
        let Ok((p, h)) = pedestrians.get(hit.target) else { continue };
        if h.hp > 0.0 {
            commands.entity(hit.target).remove::<(Walk, Panic)>().insert((
                Down { left: rng.range(DOWN_TIME.0, DOWN_TIME.1), by: hit.by },
                Mesh3d(looks.lying.clone()),
                MeshMaterial3d(looks.down[p.look].clone()),
            ));
        }
    }
}

/// Lying hurt on the ground where they are until `Down::left` is set (a script's patient,
/// missions.rs `spawn_patient`); then up and running like anyone knocked down.
pub fn lie_down(commands: &mut Commands, e: Entity) {
    commands.queue(move |world: &mut World| {
        let look = world.get::<Pedestrian>(e).map_or(0, |p| p.look);
        let looks = world.resource::<Looks>();
        let (lying, down) = (looks.lying.clone(), looks.down[look].clone());
        // nobody knocked them down: they get up running from a spot behind them
        world.entity_mut(e).remove::<Walk>().insert((Down { left: f32::INFINITY, by: Entity::PLACEHOLDER }, Mesh3d(lying), MeshMaterial3d(down)));
    });
}

/// Lying down long enough: back on their feet and running away from whoever punched them.
fn get_up(
    mut commands: Commands,
    time: Res<Time>,
    looks: Res<Looks>,
    mut rng: ResMut<Rng>,
    mut pedestrians: Query<(Entity, &Pedestrian, &mut Down), Without<Dead>>,
    places: Query<&Transform>,
) {
    for (e, p, mut down) in &mut pedestrians {
        down.left -= time.delta_secs();
        if down.left > 0.0 {
            continue;
        }
        // ponytail: from where the puncher is now; just away from where they lie if they're gone
        let from = places.get(down.by).map_or(p.pos.xz() - forward(p.heading), |t| t.translation.xz());
        commands.entity(e).remove::<Down>().insert((
            Walk { frames: looks.frames.clone(), walked: 0.0, moving: false },
            Mesh3d(looks.frames[0].clone()),
            MeshMaterial3d(looks.walk[p.look].clone()),
            Panic { from, left: rng.range(PANIC_TIME.0, PANIC_TIME.1) },
        ));
    }
}

/// Lies still where it was, on `<look>_<sprite>.png` (48x48): `dead` (run over), `shot` or
/// `beaten`.
fn kill(
    commands: &mut Commands,
    level: &Level,
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    e: Entity,
    p: &Pedestrian,
    sprite: &str,
) {
    let name = look_names(level).nth(p.look).unwrap();
    let mut body = commands.entity(e);
    body.insert(Dead).remove::<(Walk, Down, Panic, Tumble)>();
    if sprite != "beaten" {
        body.insert(Puddle { of: Dirt::Blood, radius: BLOOD_POOL });
    }
    if std::path::Path::new(&format!("assets/textures/{name}_{sprite}.png")).exists() {
        body.insert((
            Mesh3d(meshes.add(shapes::lying(match sprite {
                "beaten" => Lying::Beaten,
                "shot" => Lying::Shot,
                _ => Lying::Dead,
            }))),
            MeshMaterial3d(materials.add(sprite::material(assets.load(format!("textures/{name}_{sprite}.png"))))),
        ));
    } else {
        // ponytail: placeholder for a look without a dead sprite
        let tinted = StandardMaterial { base_color: Color::srgb(0.6, 0.1, 0.1), ..sprite::material(assets.load(format!("textures/{name}_walk.png"))) };
        body.insert(MeshMaterial3d(materials.add(tinted)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_a_shot_scares() {
        let shot = Danger::Shot { from: Vec2::ZERO, heading: 0.0 }; // northwards, -z
        assert_eq!(threat(shot, Vec2::new(3.0, 2.0)), Some(Vec2::ZERO), "heard it: run from the shooter");
        assert_eq!(threat(shot, Vec2::new(1.0, -10.0)), Some(Vec2::new(0.0, -10.0)), "it passed close in front");
        assert_eq!(threat(shot, Vec2::new(4.0, -10.0)), None, "too far beside the line");
        assert_eq!(threat(shot, Vec2::new(0.0, 10.0)), None, "behind the shooter, out of earshot");
        assert_eq!(threat(shot, Vec2::new(0.0, -30.0)), None, "beyond the shot's range");
    }

    #[test]
    fn who_blasts_and_deaths_scare() {
        let blast = Danger::Blast { at: Vec2::ZERO, radius: 2.0 };
        assert!(threat(blast, Vec2::new(3.5, 0.0)).is_some());
        assert!(threat(blast, Vec2::new(4.5, 0.0)).is_none());
        let death = Danger::Death { at: Vec2::ZERO };
        assert!(threat(death, Vec2::new(0.0, 3.0)).is_some());
        assert!(threat(death, Vec2::new(0.0, 5.0)).is_none());
    }

    #[test]
    fn thrown_out_drivers_land_where_aimed() {
        let (from, to) = (Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.6, 1.0, 0.0));
        assert_eq!(tumble_at(from, to, 0.5, 0.0), (from, 0.5), "starts in the seat");
        let (mid, _) = tumble_at(from, to, 0.5, 0.5);
        assert!(mid.y > from.y + 0.2, "in the air half way");
        let (end, spin) = tumble_at(from, to, 0.5, 1.0);
        assert!(end.distance(to) < 1e-5 && (spin - 0.5 - TAU).abs() < 1e-5, "on the ground, a full turn later");
    }

    #[test]
    fn flee_heading_points_away() {
        for h in [0.0, 1.0, -2.0, 3.0] {
            let back = forward(heading_of(forward(h)));
            assert!(back.distance(forward(h)) < 1e-5, "heading_of undoes forward for {h}");
        }
        // danger to the west (-x): run east, heading a quarter turn clockwise
        assert!((heading_of(Vec2::new(5.0, 0.0) - Vec2::ZERO) - FRAC_PI_2).abs() < 1e-5);
    }
}

//! Road blocks: from 3 stars, while the police are on your trail and you're driving, now and then
//! a row of barriers across the road ahead of you, out of view, with one or two police cars behind
//! it on the left half of the road and officers standing by (`StandBy`) until you come near; then
//! they do what officers do (police.rs). Numbers: assets/defs/roadblocks.json.
//!
//! The barriers are map objects while they stand (`Map::objects`, taken out again when play ends),
//! so cars knock them over like trash cans (vehicles.rs `Knocked`, damage.rs) and people walk
//! around them. `hit` takes more of the car's speed for it. AI traffic waits at them (traffic.rs).
//!
//! A mission that wants one soon sets `RoadBlocks::wait` to 0 (and `Wanted` to 3 or more).

use crate::AppState;
use crate::common::{Car, Dead, Driving, InPlay, Player, Rng, Wanted, forward, right};
use crate::damage::Debris;
use crate::defs::Defs;
use crate::editor::MapRes;
use crate::events::{Damage, Knocked};
use crate::map::{CarSpawn, Dir, FULL, Map, Object};
use crate::police::{Heat, Officer, Police, spawn_officer};
use crate::schedule::Stage;
use crate::shapes::{self, OBJECT_LIFT};
use crate::sim_area::SimArea;
use crate::sprite;
use crate::traffic::{cell_of, is_junction};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI};

const BARRIER: &str = "roadblock_barrier";
/// Barriers side by side: together as wide as the road's cell.
const ROW: usize = 4;
/// Length of the barrier's image, as a share of its width.
const ASPECT: f32 = 0.5;
/// AI traffic keeps this far (cells) from a barrier's middle: they roll on a little when stopping.
pub const KEEP_OFF: f32 = 0.3;
/// The police cars: how far behind the barriers and to the right of the road's middle, and which
/// way they stand from the road's direction. The right-hand lane stays open behind the barriers.
const CARS: [(f32, f32, f32); 2] = [(0.75, -0.22, FRAC_PI_2), (1.65, -0.3, 0.0)];
const OFFICERS: [(f32, f32); 2] = [(0.4, -0.38), (1.1, -0.3)];
/// Straight, level, open road needed before the barriers (to see them in time) and behind them, cells.
const ROOM: std::ops::RangeInclusive<i32> = -3..=2;
/// Nothing parked or driving this close (cells) to the middle of it all, `MIDDLE` behind the barriers.
const CLEAR: f32 = 1.7;
const MIDDLE: f32 = 0.6;
/// This far (cells) from the road in front of the police station.
const STATION: f32 = 4.0;
/// No place for one now: look again after this many seconds.
const RETRY: f32 = 0.5;
/// Seconds a barrier's lamp is on, and off.
const FLASH: f32 = 0.4;
/// A regular car's footprint (cells²): what `RoadBlockDefs::keep` is for.
const CAR_AREA: f32 = 0.22 * 0.47;

pub struct RoadBlocksPlugin;

impl Plugin for RoadBlocksPlugin {
    fn build(&self, app: &mut App) {
        let defs: RoadBlockDefs = crate::defs::settings(crate::defs::DEFS_DIR, "roadblocks.json", "roadblocks").unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(RoadBlocks { wait: defs.first, blocks: vec![], slots: vec![] })
            .insert_resource(defs)
            .add_systems(Startup, load_looks)
            .add_systems(Update, hit.in_set(Stage::Combat))
            // after the police's `dispatch`, to see the cars it sends
            .add_systems(Update, ((clear_away, set_up, wake).chain(), flash).in_set(Stage::Effects))
            .add_systems(OnExit(AppState::Play), pack_up);
    }
}

/// The "roadblocks" section of assets/defs/roadblocks.json. Distances in cells, times in seconds;
/// pairs: below and from `more_stars`.
#[derive(Resource, serde::Deserialize, Clone, Debug)]
pub struct RoadBlockDefs {
    pub stars: u32,
    pub more_stars: u32,
    /// At most this many at once.
    most: [usize; 2],
    /// Between two of them, and before the first.
    every: [f32; 2],
    first: f32,
    /// None while the police haven't seen you for this long...
    lost: f32,
    /// ...or you drive slower than this.
    min_speed: f32,
    /// How far ahead along the road.
    pub ahead: [i32; 2],
    /// Out of view: they appear and go at least this far from you.
    pub unseen: f32,
    /// Gone this far from you, or after `secs` (out of view).
    far: f32,
    secs: f32,
    /// The officers stand by until you're this close.
    wake: f32,
    /// Share of its speed a regular car keeps driving into one; heavier ones keep more, lighter
    /// ones less but at least `keep_min`. (On top of what vehicles.rs takes for anything knocked over.)
    keep: f32,
    keep_min: f32,
    /// Health it costs the car.
    damage: f32,
}

#[derive(Resource)]
pub struct RoadBlocks {
    /// Seconds of being chased in a car until the next one. A mission may set it to 0.
    pub wait: f32,
    blocks: Vec<Block>,
    /// Every place in `Map::objects` used for barriers this session.
    slots: Vec<usize>,
}

struct Block {
    /// The middle of the row of barriers.
    at: Vec2,
    age: f32,
    /// The barriers' places in `Map::objects`.
    slots: Vec<usize>,
    /// Sprites, police cars and officers.
    entities: Vec<Entity>,
    /// Cars that drove into it: slowed down once.
    hit: Vec<Entity>,
}

impl RoadBlocks {
    /// Whether police coming from `from` get to `player` without passing a road block first.
    pub fn this_side(&self, from: Vec2, player: Vec2) -> bool {
        self.blocks.iter().all(|b| this_side(b.at, from, player))
    }
}

/// As good as: further from the road block at `block` than the player is.
fn this_side(block: Vec2, from: Vec2, player: Vec2) -> bool {
    from.distance(block) > player.distance(block)
}

/// A barrier standing in the road: map object `object`, at `at`.
#[derive(Component)]
pub struct Barrier {
    pub object: usize,
    pub at: Vec2,
}

/// The lit lamp on a barrier; every other one flashes in turn.
#[derive(Component)]
struct BarrierLamp(bool);

/// A police car standing at a road block: not one of the chase's (police.rs `dispatch`).
#[derive(Component)]
pub struct BlockCar;

/// An officer at a road block who stays where they are until you come near.
#[derive(Component)]
pub struct StandBy;

#[derive(Resource)]
struct Looks {
    barrier: (Handle<Mesh>, Handle<StandardMaterial>),
    lamp: (Handle<Mesh>, Handle<StandardMaterial>),
}

fn load_looks(mut commands: Commands, assets: Res<AssetServer>, defs: Res<Defs>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let w = defs.objects[BARRIER].size;
    commands.insert_resource(Looks {
        barrier: (meshes.add(shapes::object(BARRIER, [w, w * ASPECT], OBJECT_LIFT)), materials.add(sprite::material(assets.load(format!("textures/{BARRIER}.png"))))),
        lamp: (meshes.add(Cuboid::new(0.036, 0.034, 0.036)), materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.8, 0.2), unlit: true, ..default() })),
    });
}

/// Where a road block can stand on the way of a car at `at` going `vel`, nearest first: road cells
/// `ahead` along the road, straight on where roads meet, with `ROOM` around them; and the direction.
fn spots(map: &Map, at: Vec3, vel: Vec2, ahead: [i32; 2], rng: &mut Rng) -> Vec<(IVec3, Dir)> {
    let step = |d: Dir| d.step().as_vec3().xz();
    let mut d = Dir::ALL.into_iter().max_by(|a, b| step(*a).dot(vel).total_cmp(&step(*b).dot(vel))).unwrap();
    let mut cell = cell_of(at);
    let plain = |c: IVec3| {
        !is_junction(map, c)
            && map.blocks.get(&c.to_array()).is_some_and(|b| b.surface.drivable() && b.corners == [FULL; 4])
            && (1..8).all(|up| !map.blocks.contains_key(&[c.x, c.y + up, c.z]))
    };
    let mut found = vec![];
    if !map.is_road(cell) {
        return found;
    }
    for n in 1..=ahead[1] {
        if !map.is_road(cell + d.step()) {
            let sides: Vec<Dir> = [1, 3].map(|r| d.rotated(r)).into_iter().filter(|s| map.is_road(cell + s.step())).collect();
            if sides.is_empty() {
                break;
            }
            d = sides[rng.pick(sides.len())];
        }
        cell += d.step();
        if n >= ahead[0] && ROOM.into_iter().all(|i| plain(cell + d.step() * i)) {
            found.push((cell, d));
        }
    }
    found
}

/// Share of its speed a car of half size `half` keeps when it drives into a road block.
fn keep(defs: &RoadBlockDefs, half: Vec2) -> f32 {
    defs.keep.powf(CAR_AREA / (4.0 * half.x * half.y)).max(defs.keep_min)
}

/// A new road block ahead of the player, when it's time for one.
#[allow(clippy::too_many_arguments)]
fn set_up(
    mut commands: Commands,
    time: Res<Time>,
    mut map: ResMut<MapRes>,
    (defs, level, view): (Res<Defs>, Res<crate::levels::Level>, Res<crate::camera::View>),
    settings: Res<RoadBlockDefs>,
    mut blocks: ResMut<RoadBlocks>,
    looks: Res<Looks>,
    mut rng: ResMut<Rng>,
    wanted: Res<Wanted>,
    heat: Res<Heat>,
    driving: Res<Driving>,
    area: Option<Res<SimArea>>,
    cars: Query<&Car>,
    chasing: Query<&Car, (With<Police>, Without<BlockCar>)>,
) {
    let Some(me) = driving.0.and_then(|e| cars.get(e).ok()) else { return };
    let more = (wanted.level >= settings.more_stars) as usize;
    if wanted.level < settings.stars || heat.unseen() > settings.lost || me.vel.length() < settings.min_speed {
        return;
    }
    blocks.wait -= time.delta_secs();
    if blocks.wait > 0.0 || blocks.blocks.len() >= settings.most[more] {
        return;
    }
    blocks.wait = RETRY;
    let station = crate::police::station(&map.map, me.pos).map(|(desk, out)| (desk + out * 3.0).xz());
    let good = |&(cell, d): &(IVec3, Dir)| {
        let (at, f) = (cell.as_vec3().xz() + 0.5, d.step().as_vec3().xz());
        let (a, b) = (at - f * 0.3, at + f * 2.1);
        let side = f.perp() * 0.5;
        at.distance(me.pos.xz()) >= settings.unseen
            && !view.shows(me.pos.xz(), at)
            && !view.shows(me.pos.xz(), b)
            && station.is_none_or(|s| s.distance(at) > STATION)
            && area.as_ref().is_none_or(|area| area.contains(at) && area.contains(b))
            && cars.iter().all(|c| c.pos.xz().distance(at + f * MIDDLE) > CLEAR)
            // nobody chasing you from beyond it, who would drive through it first
            && chasing.iter().all(|c| this_side(at, c.pos.xz(), me.pos.xz()))
            && !map.map.objects_in((a - side).min(a + side).min(b - side).min(b + side), (a - side).max(a + side).max(b - side).max(b + side)).into_iter().any(|i| {
                let o = &map.map.objects[i];
                let to = Vec2::new(o.pos[0], o.pos[2]) - at;
                to.dot(f) > -0.3 - o.radius && to.dot(f) < 2.1 + o.radius && to.perp_dot(f).abs() < 0.5 + o.radius
            })
    };
    let Some((cell, d)) = spots(&map.map, me.pos, me.vel, settings.ahead, &mut rng).into_iter().find(good) else { return };
    blocks.wait = settings.every[more];

    let heading = d as usize as f32 * FRAC_PI_2;
    let at = cell.as_vec3() + Vec3::new(0.5, 1.0, 0.5);
    let place = |along: f32, side: f32| {
        let o = forward(heading) * along + right(heading) * side;
        at + Vec3::new(o.x, 0.0, o.y)
    };
    let mut block = Block { at: at.xz(), age: 0.0, slots: vec![], entities: vec![], hit: vec![] };
    let def = &defs.objects[BARRIER];
    for i in 0..ROW {
        let pos = place(0.0, (i as f32 - (ROW - 1) as f32 / 2.0) * def.size);
        let object = Object { pos: pos.into(), angle: heading, sprite: def.sprite.clone(), size: [def.size, def.size * ASPECT], lift: def.lift, radius: def.radius, trunk: 0.0 };
        // a place no block uses now, or a new one
        let used = |s: &usize| block.slots.contains(s) || blocks.blocks.iter().any(|b| b.slots.contains(s));
        let slot = match blocks.slots.iter().copied().find(|s| !used(s)) {
            Some(slot) => {
                map.map.objects[slot] = object;
                slot
            }
            None => {
                map.map.objects.push(object);
                blocks.slots.push(map.map.objects.len() - 1);
                map.map.objects.len() - 1
            }
        };
        block.slots.push(slot);
        let lamp = (BarrierLamp(i % 2 == 0), Mesh3d(looks.lamp.0.clone()), MeshMaterial3d(looks.lamp.1.clone()), NotShadowCaster, Transform::from_xyz(0.0, 0.175 - OBJECT_LIFT, 0.0));
        let barrier = (InPlay, Barrier { object: slot, at: pos.xz() }, Mesh3d(looks.barrier.0.clone()), MeshMaterial3d(looks.barrier.1.clone()), sprite::transform(pos, heading, OBJECT_LIFT));
        block.entities.push(commands.spawn(barrier).with_child(lamp).id());
    }
    // drawn here, not by the editor: no new map generation, that would redraw every object
    map.map.objects_changed();
    let police: Vec<Entity> = CARS[..=more]
        .iter()
        .map(|&(along, side, turn)| {
            let spawn = CarSpawn { pos: place(along, side).into(), angle: heading + turn, sprite: level.police_car.clone(), parked: true, driver: false };
            let car = crate::vehicles::spawn_car(&mut commands, spawn);
            commands.entity(car).insert((Police::default(), BlockCar));
            car
        })
        .collect();
    for (i, &(along, side)) in OFFICERS.iter().enumerate() {
        let officer = spawn_officer(&mut commands, place(along, side), heading + PI, police[i % police.len()]);
        commands.entity(officer).insert(StandBy);
        block.entities.push(officer);
    }
    block.entities.extend(police);
    blocks.blocks.push(block);
}

/// Road blocks go, knocked-over barriers and all, once out of view and no longer needed: too few
/// stars, left far behind, or there for a while (which also lets the traffic through).
#[allow(clippy::too_many_arguments)]
fn clear_away(
    mut commands: Commands,
    time: Res<Time>,
    mut map: ResMut<MapRes>,
    (settings, view): (Res<RoadBlockDefs>, Res<crate::camera::View>),
    mut blocks: ResMut<RoadBlocks>,
    wanted: Res<Wanted>,
    driving: Res<Driving>,
    player: Single<&Player>,
    cars: Query<&Car>,
    // the player's now: no longer the block's
    taken: Query<(), (With<Car>, Without<Police>)>,
    officers: Query<&crate::common::Pedestrian, With<Officer>>,
    dead: Query<(), With<Dead>>,
    debris: Query<(Entity, &Debris)>,
) {
    let me = crate::common::focus(&player, &driving, &cars).xz();
    blocks.blocks.retain_mut(|b| {
        b.age += time.delta_secs();
        let dist = b.at.distance(me);
        if dist <= settings.unseen || view.shows(me, b.at) || (wanted.level >= settings.stars && dist <= settings.far && b.age < settings.secs) {
            return true;
        }
        for &e in &b.entities {
            // bodies lie there for the ambulance; who or what is near you stays, police.rs sees to them
            let at = officers.get(e).map(|o| o.pos).or(cars.get(e).map(|c| c.pos));
            if dead.contains(e) || taken.contains(e) {
                continue;
            }
            if at.is_ok_and(|p| p.xz().distance(me) <= settings.unseen || view.shows(me, p.xz())) {
                commands.entity(e).remove::<(StandBy, BlockCar)>();
            } else {
                commands.entity(e).try_despawn();
            }
        }
        for (e, _) in debris.iter().filter(|(_, d)| b.slots.contains(&d.object)) {
            commands.entity(e).despawn();
        }
        for &slot in &b.slots {
            map.map.objects[slot].radius = 0.0;
        }
        map.map.objects_changed();
        false
    });
}

/// The officers stop standing by when they see you near, or when it's over.
fn wake(
    mut commands: Commands,
    settings: Res<RoadBlockDefs>,
    wanted: Res<Wanted>,
    heat: Res<Heat>,
    driving: Res<Driving>,
    player: Single<&Player>,
    cars: Query<&Car>,
    waiting: Query<(Entity, &crate::common::Pedestrian), With<StandBy>>,
) {
    let me = crate::common::focus(&player, &driving, &cars);
    for (e, o) in &waiting {
        if wanted.level == 0 || (heat.unseen() == 0.0 && o.pos.distance(me) < settings.wake) {
            commands.entity(e).remove::<StandBy>();
        }
    }
}

/// A car drove into a barrier: damage.rs shows it tumbling off; here it costs the car speed and a
/// little health, once per road block.
fn hit(
    mut commands: Commands,
    settings: Res<RoadBlockDefs>,
    mut blocks: ResMut<RoadBlocks>,
    mut knocked: MessageReader<Knocked>,
    barriers: Query<(Entity, &Barrier)>,
    mut cars: Query<(Entity, &mut Car)>,
    mut damage: MessageWriter<Damage>,
) {
    for k in knocked.read() {
        let Some((e, barrier)) = barriers.iter().find(|(_, b)| b.object == k.object) else { continue };
        commands.entity(e).despawn();
        // the message doesn't say who: the nearest car it is
        let near = |c: &Car| c.pos.xz().distance(barrier.at);
        let Some((car, mut c)) = cars.iter_mut().min_by(|a, b| near(&a.1).total_cmp(&near(&b.1))) else { continue };
        let Some(block) = blocks.blocks.iter_mut().find(|b| b.slots.contains(&k.object)) else { continue };
        if !block.hit.contains(&car) {
            block.hit.push(car);
            let share = keep(&settings, c.half);
            c.vel *= share;
            damage.write(Damage { target: car, amount: settings.damage, source: None });
        }
    }
}

fn flash(time: Res<Time>, mut lamps: Query<(&BarrierLamp, &mut Visibility)>) {
    let even = (time.elapsed_secs() / FLASH) as u32 % 2 == 0;
    for (lamp, mut vis) in &mut lamps {
        vis.set_if_neq(if lamp.0 == even { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// Play ends: the map is as it was (the editor may save it). The entities are `InPlay`.
fn pack_up(mut map: ResMut<MapRes>, settings: Res<RoadBlockDefs>, mut blocks: ResMut<RoadBlocks>) {
    let mut slots = std::mem::take(&mut blocks.slots);
    slots.sort_unstable();
    for slot in slots.into_iter().rev() {
        map.map.objects.remove(slot);
    }
    map.map.objects_changed();
    (blocks.wait, blocks.blocks) = (settings.first, vec![]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::maps;
    use crate::map::Surface;

    #[test]
    fn spots_are_straight_road_ahead() {
        // east along z = 2 to x = 30, a side road at x = 16
        let mut map = maps::strip(31);
        maps::paint(&mut map, 16..17, 3..5, Surface::Road);
        let at = Vec3::new(4.5, 1.0, 2.7);
        let xs = |map: &Map, at: Vec3, vel: Vec2| spots(map, at, vel, [8, 24], &mut Rng(1)).into_iter().map(|(c, _)| c.x).collect::<Vec<_>>();
        // three cells of plain road before it and two behind, so not near the side road or the end
        assert_eq!(xs(&map, at, Vec2::new(2.0, 0.1)), (12..=13).chain(20..=27).collect::<Vec<_>>());
        assert!(xs(&map, at, Vec2::new(-2.0, 0.1)).is_empty(), "the road ends behind the car");
        assert!(xs(&map, at + Vec3::NEG_Z, Vec2::X).is_empty(), "not on a road");
        // a bridge over it, a slope
        map.blocks.insert([24, 3, 2], maps::block(Surface::Road));
        assert_eq!(xs(&map, at, Vec2::X), [12, 13, 20, 21]);
        map.blocks.get_mut(&[11, 0, 2]).unwrap().corners = crate::map::Block::ramp(Dir::East);
        assert_eq!(xs(&map, at, Vec2::X), [20, 21]);
    }

    #[test]
    fn heavy_cars_keep_more_speed() {
        let defs = Defs::load(crate::defs::DEFS_DIR).unwrap();
        let set: RoadBlockDefs = crate::defs::settings(crate::defs::DEFS_DIR, "roadblocks.json", "roadblocks").unwrap();
        let k = |v: &str| keep(&set, Vec2::new(defs.vehicles[v].hitbox[1], defs.vehicles[v].hitbox[0]) / 2.0);
        assert!((k("car") - set.keep).abs() < 1e-3);
        assert!(k("truck") > set.keep + 0.1 && k("motorbike") < set.keep - 0.1 && k("motorbike") >= set.keep_min);
    }
}

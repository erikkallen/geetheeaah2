//! The player: walking (A/D turn, W/S walk, Shift run, Space jump), getting in and out of
//! vehicles (E), riding on motorbikes, dying and respawning. Also animates every walker.
//! E at a car with a `Driver`: a carjacking (`Jacking`): step to the driver's door, pull them
//! out (pedestrians::throw_out), get in. A police car's crew isn't pulled out: they get out
//! themselves and arrest you (police.rs), the attempt is a crime.

use crate::AppState;
use crate::common::{
    Car, Driver, Driving, Health, InPlay, Pedals, PERSON_HEIGHT, PERSON_STEP, Player, RespawnPoint, Sinking, WALK_SPEED, Walk,
    blocking_cars, forward, movement, person_outline, right, walk_frames, walker_floor,
};
use crate::editor::{Editor, MapRes};
use crate::events::{Crime, CrimeKind, Died};
use crate::map::{Dir, Map, Surface};
use crate::schedule::Stage;
use crate::sprite;
use bevy::prelude::*;

const RUN_SPEED: f32 = 2.4;
/// Walking backwards is slower.
const BACK_FACTOR: f32 = 0.6;
/// Turning on the spot with A/D, radians per second.
const PERSON_TURN: f32 = 3.5;
/// Distance per walk-cycle frame.
const STRIDE: f32 = 0.12;
/// How close to a car's side the player has to be to get in.
const ENTER_RANGE: f32 = 0.3;
const GRAVITY: f32 = 14.0;
/// Jump (Space): reaches about 0.45 of a level, enough to get onto or over a car.
const JUMP_SPEED: f32 = 3.6;
const PLAYER_HEALTH: f32 = 100.0;
/// Carjacking: seconds to step to the driver's door (then the driver is pulled out)...
const JACK_STEP: f32 = 0.25;
/// ...and until the player sits in the car and drives.
const JACK_TIME: f32 = 0.7;
/// Where the pulled-out driver lands: this far out from the door, and this far forward.
const THROW_OUT: f32 = 0.35;
const THROW_FORWARD: f32 = 0.25;

/// Taking `car` from its driver: `t` seconds in, from where the player stood (`from`) to its
/// door. Walking, punching and E wait meanwhile.
#[derive(Component)]
pub struct Jacking {
    car: Entity,
    from: Vec3,
    door: Vec3,
    t: f32,
    pulled: bool,
}

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Play), spawn_player)
            .add_systems(Update, (enter_exit, walk, jack).chain().in_set(Stage::Input))
            .add_systems(Update, player_death.in_set(Stage::Deaths))
            .add_systems(Update, (ride, animate_walks).in_set(Stage::Effects));
    }
}

/// How far from the editor focus a doorway still counts as "near" (cells).
const DOOR_RANGE: f32 = 8.0;
/// How far from the editor focus to look for a start at all (cells).
const START_RANGE: i32 = 24;

/// Where the player starts, and their heading: outdoors on the floor of `level` (the editor's
/// edit level, so street level by default), near (x, z). Best is a sidewalk cell (plain ground
/// next to a road, nothing overhead) in front of a building's doorway within `DOOR_RANGE`;
/// then the nearest sidewalk; then the nearest open ground that isn't a roof. Facing the
/// nearest road cell.
fn start_spot(map: &Map, x: f32, z: f32, level: i32) -> Option<(Vec3, f32)> {
    let focus = Vec2::new(x, z);
    let sides = Dir::ALL.map(|d| d.step());
    let road = |c: IVec3| map.is_road(c);
    // ground floor gap in a building: an empty cell with blocks over it (a doorway, or any
    // covered spot such as under a bridge; ponytail: good enough for the generated city)
    let doorway = |c: IVec3| !map.blocks.contains_key(&(c + IVec3::Y).to_array()) && !map.building_above(c.x as f32 + 0.5, level as f32 + 1.0, c.z as f32 + 0.5).is_empty();
    // (tier, distance, spot): lower tier is better
    let mut best: Option<(u8, f32, Vec3)> = None;
    for dx in -START_RANGE..=START_RANGE {
        for dz in -START_RANGE..=START_RANGE {
            let cell = IVec3::new(x.floor() as i32 + dx, level, z.floor() as i32 + dz);
            let p = Vec3::new(cell.x as f32 + 0.5, level as f32 + 1.0, cell.z as f32 + 0.5);
            // plain ground to stand on, at this level, with open sky above: not in a building,
            // not on water or a road
            let ground = map.blocks.get(&cell.to_array()).is_some_and(|b| b.surface == Surface::Ground);
            let Some(y) = map.ground_at(p.x, p.y, p.z, PERSON_HEIGHT, PERSON_STEP).filter(|_| ground) else { continue };
            if !map.building_above(p.x, p.y, p.z).is_empty() {
                continue;
            }
            let dist = p.xz().distance(focus);
            let tier = if sides.iter().any(|&s| road(cell + s)) {
                if dist <= DOOR_RANGE && sides.iter().any(|&s| doorway(cell + s)) { 0 } else { 1 }
            } else if (1..=8).any(|i| map.blocks.contains_key(&(cell - IVec3::Y * i).to_array())) {
                // standing on something with no road beside it: likely a roof
                // ponytail: also rules out stacked hills; only this fallback tier cares
                continue;
            } else {
                2
            };
            if best.is_none_or(|(t, d, _)| (tier, dist) < (t, d)) {
                best = Some((tier, dist, p.with_y(y)));
            }
        }
    }
    let (_, _, spot) = best?;
    // face the nearest road cell on this level (north if there is none)
    let to_road = map
        .blocks
        .iter()
        .filter(|(k, b)| k[1] == level && b.surface.drivable())
        .map(|(k, _)| Vec2::new(k[0] as f32 + 0.5, k[2] as f32 + 0.5) - spot.xz())
        .min_by(|a, b| a.length().total_cmp(&b.length()));
    // heading 0 = north (-z), clockwise: forward(h) = (sin h, -cos h)
    let heading = to_road.map_or(0.0, |v| v.x.atan2(-v.y));
    Some((spot, heading))
}

fn spawn_player(
    mut commands: Commands,
    assets: Res<AssetServer>,
    map: Res<MapRes>,
    ed: Res<Editor>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut driving: ResMut<Driving>,
) {
    driving.0 = None;
    let (pos, heading) = start_spot(&map.map, ed.focus.x, ed.focus.z, ed.level).unwrap_or((ed.focus, 0.0));
    // ponytail: respawn where play started; a hospital comes later
    commands.insert_resource(RespawnPoint(pos));
    let frames = walk_frames(&mut meshes);
    commands.spawn((
        InPlay,
        Mesh3d(frames[0].clone()),
        MeshMaterial3d(materials.add(sprite::material(assets.load("textures/player_walk.png")))),
        sprite::transform(pos, heading, 0.03),
        Player { pos, heading, vy: 0.0 },
        Walk { frames, walked: 0.0, moving: false },
        Health::new(PLAYER_HEALTH),
    ));
}

fn walk(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    map: Res<MapRes>,
    driving: Res<Driving>,
    cars: Query<&Car>,
    mut player: Single<(Entity, &mut Player, &mut Walk, &mut Transform, Has<Sinking>, Has<Jacking>)>,
) {
    let (e, p, w, t, sinking, jacking) = &mut *player;
    w.moving = false;
    if driving.0.is_some() || *sinking || *jacking {
        return;
    }
    let dt = time.delta_secs();
    // left/right turn on the spot, up/down walk forward/back along the facing direction
    let (ahead, turn) = movement(&keys);
    p.heading += turn * PERSON_TURN * dt;
    let throttle = if ahead < 0.0 { ahead * BACK_FACTOR } else { ahead };
    let outline = person_outline();
    let all_cars: Vec<&Car> = cars.iter().collect();
    let cars = blocking_cars(&map.map, &all_cars, p.pos, &outline);
    let floor_here = walker_floor(&map.map, cars, p.pos, &[]);
    let on_floor = floor_here.is_some_and(|f| p.pos.y - f < 0.02) && p.vy <= 0.0;
    if on_floor && keys.just_pressed(KeyCode::Space) {
        p.vy = JUMP_SPEED;
    }
    if throttle != 0.0 {
        let run = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        let step = forward(p.heading) * throttle * if run { RUN_SPEED } else { WALK_SPEED } * dt;
        // one axis at a time, so you slide along walls instead of sticking to them
        for delta in [Vec3::new(step.x, 0.0, 0.0), Vec3::new(0.0, 0.0, step.y)] {
            let next = p.pos + delta;
            if let Some(floor) = walker_floor(&map.map, cars, next, &outline) {
                p.pos = next.with_y(next.y.max(floor)); // step up at once
                w.walked += delta.length();
                w.moving = true;
            }
        }
    }
    // jumping and falling
    if let Some(floor) = walker_floor(&map.map, cars, p.pos, &[]) {
        p.vy -= GRAVITY * dt;
        p.pos.y += p.vy * dt;
        if p.pos.y <= floor {
            p.pos.y = floor;
            p.vy = 0.0;
        }
    }
    **t = sprite::transform(p.pos, p.heading, 0.03);
    if map.map.water_at(p.pos.x, p.pos.y, p.pos.z, PERSON_HEIGHT, PERSON_STEP) {
        commands.entity(*e).insert(Sinking(0.0));
    }
}

/// Spots to stand beside a car, on the ground: the driver's door first (left), then the other
/// side, then front and back.
fn doors(map: &Map, c: &Car) -> impl Iterator<Item = Vec3> {
    let (s, f) = (right(c.heading) * (c.half.y + 0.15), forward(c.heading) * (c.half.x + 0.15));
    [-s, s, f, -f].into_iter().filter_map(|o| {
        let spot = c.pos + Vec3::new(o.x, 0.0, o.y);
        Some(spot.with_y(map.ground_at(spot.x, spot.y, spot.z, PERSON_HEIGHT, PERSON_STEP)?))
    })
}

/// Where a driver pulled out of `c` by its door `door` lands: a bit further out and forward,
/// or by the door if that's a wall.
fn landing(map: &Map, c: &Car, door: Vec3) -> Vec3 {
    let out = (door - c.pos).with_y(0.0).normalize_or_zero();
    let fwd = forward(c.heading);
    let fwd = Vec3::new(fwd.x, 0.0, fwd.y);
    [door + out * THROW_OUT + fwd * THROW_FORWARD, door + out * THROW_OUT, door + fwd * THROW_FORWARD]
        .into_iter()
        .find_map(|p| Some(p.with_y(map.ground_at(p.x, door.y, p.z, PERSON_HEIGHT, PERSON_STEP)?)))
        .unwrap_or(door)
}

/// E: get into the nearest car in reach (pulling its driver out first), or out of the one
/// you're driving.
#[allow(clippy::too_many_arguments)]
fn enter_exit(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<MapRes>,
    mut driving: ResMut<Driving>,
    mut crimes: MessageWriter<Crime>,
    player: Single<(Entity, &mut Player, &mut Visibility), (Without<Sinking>, Without<Jacking>)>,
    cars: Query<(Entity, &Car, Has<Driver>, Has<crate::police::Police>), (Without<Sinking>, Without<crate::damage::Wreck>)>,
) {
    if !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    let (pe, mut p, mut vis) = player.into_inner();
    match driving.0 {
        Some(e) => {
            let Ok((_, c, _, _)) = cars.get(e) else { return };
            if let Some(spot) = doors(&map.map, c).next() {
                p.pos = spot;
                p.heading = c.heading;
                p.vy = 0.0;
                *vis = Visibility::Inherited;
                driving.0 = None;
            }
        }
        None => {
            let near = cars
                .iter()
                .filter(|(_, c, _, _)| c.covers(p.pos.xz(), ENTER_RANGE))
                .min_by(|a, b| a.1.pos.distance(p.pos).total_cmp(&b.1.pos.distance(p.pos)));
            let Some((e, c, driver, police)) = near else { return };
            crimes.write(Crime { by: pe, kind: CrimeKind::CarTheft, at: p.pos });
            if driver && police {
                // the crew stays in charge: the crime gets them out of the car and after you
            } else if driver {
                let door = doors(&map.map, c).next().unwrap_or(p.pos);
                commands.entity(e).remove::<(crate::traffic::CarAi, Driver)>();
                commands.entity(pe).insert(Jacking { car: e, from: p.pos, door, t: 0.0, pulled: false });
            } else {
                driving.0 = Some(e);
                *vis = Visibility::Hidden;
            }
        }
    }
}

/// A carjacking under way: to the door, the driver out, in.
#[allow(clippy::too_many_arguments)]
fn jack(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    mut driving: ResMut<Driving>,
    mut crimes: MessageWriter<Crime>,
    player: Single<(Entity, &mut Player, &mut Walk, &mut Visibility, &mut Transform, &mut Jacking)>,
    mut cars: Query<&mut Car, (Without<Sinking>, Without<crate::damage::Wreck>)>,
) {
    let (pe, mut p, mut w, mut vis, mut t, mut j) = player.into_inner();
    let Ok(mut c) = cars.get_mut(j.car) else {
        // burnt out or sunk meanwhile
        commands.entity(pe).remove::<Jacking>();
        return;
    };
    // the car waits
    (c.vel, c.input) = (Vec2::ZERO, Pedals::default());
    j.t += time.delta_secs();
    let k = (j.t / JACK_STEP).min(1.0);
    let next = j.from.lerp(j.door, k);
    w.walked += next.distance(p.pos);
    w.moving = k < 1.0;
    p.pos = next;
    let to_car = c.pos.xz() - p.pos.xz();
    if to_car.length_squared() > 1e-6 {
        p.heading = to_car.x.atan2(-to_car.y);
    }
    *t = sprite::transform(p.pos, p.heading, 0.03);
    if k >= 1.0 && !j.pulled {
        j.pulled = true;
        // from the driver's seat, out past the player
        let seat = c.pos.lerp(j.door, 0.3).with_y(j.door.y);
        crate::pedestrians::throw_out(&mut commands, seat, landing(&map.map, &c, j.door), pe);
        crimes.write(Crime { by: pe, kind: CrimeKind::Assault, at: p.pos });
    }
    if j.t >= JACK_TIME {
        driving.0 = Some(j.car);
        *vis = Visibility::Hidden;
        commands.entity(pe).remove::<Jacking>();
    }
}

/// Health at 0 (blown up, drowned, later shot): back at the respawn point, healed.
fn player_death(
    mut commands: Commands,
    respawn: Res<RespawnPoint>,
    mut driving: ResMut<Driving>,
    mut died: MessageWriter<Died>,
    player: Single<(Entity, &mut Player, &mut Health, &mut Visibility)>,
) {
    let (e, mut p, mut h, mut vis) = player.into_inner();
    if h.hp > 0.0 {
        return;
    }
    driving.0 = None;
    p.pos = respawn.0;
    p.vy = 0.0;
    h.hp = h.max;
    *vis = Visibility::Inherited;
    commands.entity(e).remove::<(Sinking, Jacking)>();
    died.write(Died { entity: e, source: None });
}

/// On a motorbike (a vehicle with a rider) you stay visible, sitting on it.
fn ride(driving: Res<Driving>, cars: Query<&Car>, player: Single<(&mut Transform, &mut Visibility), With<Player>>) {
    let Some(c) = driving.0.and_then(|e| cars.get(e).ok()).filter(|c| c.rider) else { return };
    let (mut t, mut vis) = player.into_inner();
    *vis = Visibility::Inherited;
    // a bit smaller than walking, so the bike shows around them
    *t = sprite::transform(c.pos, c.heading, 0.06).with_scale(Vec3::splat(0.8));
}

/// Walk-cycle frames for everyone walking (player and pedestrians).
fn animate_walks(mut q: Query<(&Walk, &mut Mesh3d)>) {
    for (w, mut mesh) in &mut q {
        let frame = if w.moving { (w.walked / STRIDE) as usize % 4 } else { 0 };
        if mesh.0 != w.frames[frame] {
            mesh.0 = w.frames[frame].clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::forward;
    use crate::map::{Block, FULL, Tile};

    fn block(surface: Surface) -> Block {
        Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface, flow: 0 }
    }

    /// Ground at level 0 over x, z in 0..10, with a road along z = 0.
    fn street() -> Map {
        let mut map = Map::default();
        for x in 0..10 {
            for z in 0..10 {
                map.blocks.insert([x, 0, z], block(if z == 0 { Surface::Road } else { Surface::Ground }));
            }
        }
        map
    }

    /// A 3x3 building over x 4..7, z 2..5, two levels high, with a hollow ground floor room at
    /// (5, 3) and a doorway at (5, 2) facing the road side.
    fn with_building(mut map: Map) -> Map {
        for x in 4..7 {
            for z in 2..5 {
                for l in 1..3 {
                    let room = l == 1 && x == 5 && (z == 3 || z == 2);
                    if !room {
                        map.blocks.insert([x, l, z], block(Surface::Ground));
                    }
                }
            }
        }
        map
    }

    #[test]
    fn starts_in_front_of_the_doorway_facing_the_street() {
        let map = with_building(street());
        // the camera looks right into the room
        let (p, heading) = start_spot(&map, 5.5, 3.5, 0).unwrap();
        assert_eq!(p, Vec3::new(5.5, 1.0, 1.5), "sidewalk in front of the doorway");
        assert!(map.building_above(p.x, p.y, p.z).is_empty());
        assert!((forward(heading) - Vec2::new(0.0, -1.0)).length() < 1e-4, "faces the road to the north");
    }

    #[test]
    fn without_a_doorway_the_nearest_sidewalk() {
        let mut map = with_building(street());
        map.blocks.insert([5, 1, 2], block(Surface::Ground)); // brick up the doorway
        let (p, _) = start_spot(&map, 8.5, 6.5, 0).unwrap();
        assert_eq!((p.x, p.z), (8.5, 1.5));
    }

    #[test]
    fn open_ground_without_roads_or_water() {
        let mut map = Map::default();
        map.blocks.insert([0, 0, 0], block(Surface::Water));
        map.blocks.insert([1, 0, 0], block(Surface::Ground));
        let (p, heading) = start_spot(&map, 0.5, 0.5, 0).unwrap();
        assert_eq!((p, heading), (Vec3::new(1.5, 1.0, 0.5), 0.0));
        map.blocks.remove(&[1, 0, 0]);
        assert_eq!(start_spot(&map, 0.5, 0.5, 0), None, "never on water");
    }

    #[test]
    fn never_on_a_roof() {
        // looking at the top of a building, with the edit level on its roof
        let map = with_building(street());
        assert_eq!(start_spot(&map, 5.5, 3.5, 2), None);
    }
}

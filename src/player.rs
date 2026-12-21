//! The player: walking (A/D turn, W/S walk, Shift run, Space jump), getting in and out of
//! vehicles (E), riding on motorbikes, dying and respawning. Also animates every walker.

use crate::AppState;
use crate::common::{
    Car, Driving, Health, InPlay, PERSON_HEIGHT, PERSON_STEP, Player, RespawnPoint, Sinking, WALK_SPEED, Walk,
    blocking_cars, forward, person_outline, right, walk_frames, walker_floor,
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

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Play), spawn_player)
            .add_systems(Update, (enter_exit, walk).chain().in_set(Stage::Input))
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
    mut player: Single<(Entity, &mut Player, &mut Walk, &mut Transform, Has<Sinking>)>,
) {
    let (e, p, w, t, sinking) = &mut *player;
    w.moving = false;
    if driving.0.is_some() || *sinking {
        return;
    }
    let dt = time.delta_secs();
    // A/D turn on the spot, W/S walk forward/back along the facing direction
    let pressed = |k| keys.pressed(k) as i32 as f32;
    p.heading += (pressed(KeyCode::KeyD) - pressed(KeyCode::KeyA)) * PERSON_TURN * dt;
    let throttle = pressed(KeyCode::KeyW) - pressed(KeyCode::KeyS) * BACK_FACTOR;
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

/// E: get into the nearest car in reach, or out of the one you're driving.
fn enter_exit(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<MapRes>,
    mut driving: ResMut<Driving>,
    mut crimes: MessageWriter<Crime>,
    player: Single<(Entity, &mut Player, &mut Visibility), Without<Sinking>>,
    cars: Query<(Entity, &Car), (Without<Sinking>, Without<crate::damage::Wreck>)>,
) {
    if !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    let (pe, mut p, mut vis) = player.into_inner();
    match driving.0 {
        Some(e) => {
            let Ok((_, c)) = cars.get(e) else { return };
            // driver's door first (left), then the other side, then front and back
            let (s, f) = (right(c.heading) * (c.half.y + 0.15), forward(c.heading) * (c.half.x + 0.15));
            for o in [-s, s, f, -f] {
                let spot = c.pos + Vec3::new(o.x, 0.0, o.y);
                if let Some(floor) = map.map.ground_at(spot.x, spot.y, spot.z, PERSON_HEIGHT, PERSON_STEP) {
                    p.pos = spot.with_y(floor);
                    p.heading = c.heading;
                    p.vy = 0.0;
                    *vis = Visibility::Inherited;
                    driving.0 = None;
                    return;
                }
            }
        }
        None => {
            let near = cars
                .iter()
                .filter(|(_, c)| c.covers(p.pos.xz(), ENTER_RANGE))
                .map(|(e, c)| (e, c.pos.distance(p.pos)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((e, _)) = near {
                // taking over a car that was driving around: its AI driver is out
                commands.entity(e).remove::<crate::traffic::CarAi>();
                driving.0 = Some(e);
                *vis = Visibility::Hidden;
                crimes.write(Crime { by: pe, kind: CrimeKind::CarTheft, at: p.pos });
            }
        }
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
    commands.entity(e).remove::<Sinking>();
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

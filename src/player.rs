//! The player: walking (A/D turn, W/S walk, Shift run, Space jump), getting in and out of
//! vehicles (E), riding on motorbikes, dying and respawning. Also animates every walker.

use crate::AppState;
use crate::common::{
    Car, Driving, Health, InPlay, PERSON_HEIGHT, PERSON_STEP, Player, RespawnPoint, Sinking, WALK_SPEED, Walk,
    blocking_cars, forward, person_outline, right, walk_frames, walker_floor,
};
use crate::editor::{Editor, MapRes};
use crate::events::{Crime, CrimeKind, Died};
use crate::map::Map;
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

/// Where the player starts: the free spot nearest to (x, z) on the floor of `level`
/// (the editor's edit level, so street level by default), searching outwards ring by ring.
fn start_spot(map: &Map, x: f32, z: f32, level: i32) -> Option<Vec3> {
    let y = level as f32 + 1.0;
    (0..24).find_map(|r: i32| {
        let ring = (-r..=r).flat_map(|dx| (-r..=r).map(move |dz| (dx, dz))).filter(|&(dx, dz)| dx.abs().max(dz.abs()) == r);
        ring.map(|(dx, dz)| Vec3::new(x.floor() + dx as f32 + 0.5, y, z.floor() + dz as f32 + 0.5))
            .find_map(|p| Some(p.with_y(map.ground_at(p.x, p.y, p.z, PERSON_HEIGHT, PERSON_STEP)?)))
    })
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
    let pos = start_spot(&map.map, ed.focus.x, ed.focus.z, ed.level).unwrap_or(ed.focus);
    commands.insert_resource(RespawnPoint(pos));
    let frames = walk_frames(&mut meshes);
    commands.spawn((
        InPlay,
        Mesh3d(frames[0].clone()),
        MeshMaterial3d(materials.add(sprite::material(assets.load("textures/player_walk.png")))),
        sprite::transform(pos, 0.0, 0.03),
        Player { pos, heading: 0.0, vy: 0.0 },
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

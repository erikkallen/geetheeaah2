//! Play mode: walk around as a top-down sprite, get in and drive cars, and see inside
//! buildings (everything above you is hidden while something is overhead).

use crate::AppState;
use crate::editor::{Editor, MapRes, MeshCutoff};
use crate::map::Map;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

pub struct PlayPlugin;

impl Plugin for PlayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Driving>()
            .add_systems(OnEnter(AppState::Play), spawn)
            .add_systems(OnExit(AppState::Play), despawn)
            .add_systems(
                Update,
                (enter_exit, walk, drive, animate, roofs, follow_camera)
                    .chain()
                    .run_if(in_state(AppState::Play)),
            );
    }
}

/// World units per sprite pixel: map tiles are 128 px per cell.
const PX: f32 = 1.0 / 128.0;

const WALK_SPEED: f32 = 1.2;
const RUN_SPEED: f32 = 2.4;
/// Distance per walk-cycle frame.
const STRIDE: f32 = 0.12;
const PERSON_RADIUS: f32 = 0.08;
const PERSON_HEIGHT: f32 = 0.4;
const PERSON_STEP: f32 = 0.3;

// Cars: arcade handling, tune by feel.
const CAR_ACCEL: f32 = 4.0;
const CAR_BRAKE: f32 = 8.0;
const CAR_MAX: f32 = 7.0;
const CAR_REVERSE_MAX: f32 = 2.5;
const CAR_DRAG: f32 = 0.5;
const CAR_TURN: f32 = 2.6;
/// How fast sideways sliding dies out; lower with the handbrake for drifts.
const CAR_GRIP: f32 = 9.0;
const CAR_HANDBRAKE_GRIP: f32 = 1.5;
const CAR_HEIGHT: f32 = 0.3;
const CAR_STEP: f32 = 0.2;
/// How close the player has to be to a car to get in.
const ENTER_RANGE: f32 = 0.45;

#[derive(Component)]
struct InPlay;

/// Heading: radians, 0 = north (-Z), clockwise seen from above. `pos` is at the feet.
#[derive(Component)]
struct Player {
    pos: Vec3,
    heading: f32,
    walked: f32,
    frames: [Handle<Mesh>; 4],
}

#[derive(Component)]
struct Car {
    pos: Vec3,
    heading: f32,
    /// Velocity in the ground plane (x, z).
    vel: Vec2,
    /// Half length and half width.
    half: Vec2,
}

/// The car the player is driving.
#[derive(Resource, Default)]
struct Driving(Option<Entity>);

fn forward(heading: f32) -> Vec2 {
    Vec2::new(heading.sin(), -heading.cos())
}

fn right(heading: f32) -> Vec2 {
    Vec2::new(heading.cos(), heading.sin())
}

/// Flat quad lying on the ground, image top pointing north, showing `u0..u1` of the texture.
fn sprite_quad(w: f32, h: f32, u0: f32, u1: f32) -> Mesh {
    let (x, z) = (w / 2.0, h / 2.0);
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[-x, 0.0, z], [x, 0.0, z], [x, 0.0, -z], [-x, 0.0, -z]])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 4])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[u0, 1.0], [u1, 1.0], [u1, 0.0], [u0, 0.0]])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

fn sprite_material(texture: Handle<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: Some(texture),
        alpha_mode: AlphaMode::Mask(0.5),
        cull_mode: None,
        perceptual_roughness: 1.0,
        ..default()
    }
}

fn sprite_transform(pos: Vec3, heading: f32, lift: f32) -> Transform {
    Transform::from_translation(pos + Vec3::Y * lift).with_rotation(Quat::from_rotation_y(-heading))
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

fn spawn(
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

    // walk sheet: 4 frames side by side, frame 0 doubles as the standing pose
    let size = 32.0 * PX;
    let frames = [0, 1, 2, 3].map(|i| meshes.add(sprite_quad(size, size, i as f32 / 4.0, (i + 1) as f32 / 4.0)));
    commands.spawn((
        InPlay,
        Mesh3d(frames[0].clone()),
        MeshMaterial3d(materials.add(sprite_material(assets.load("textures/player_walk.png")))),
        sprite_transform(pos, 0.0, 0.03),
        Player { pos, heading: 0.0, walked: 0.0, frames },
    ));

    let car_mesh = meshes.add(sprite_quad(32.0 * PX, 64.0 * PX, 0.0, 1.0));
    for c in &map.map.cars {
        let pos = Vec3::from(c.pos);
        commands.spawn((
            InPlay,
            Mesh3d(car_mesh.clone()),
            MeshMaterial3d(materials.add(sprite_material(assets.load(format!("textures/{}.png", c.sprite))))),
            sprite_transform(pos, c.angle, 0.04),
            Car { pos, heading: c.angle, vel: Vec2::ZERO, half: Vec2::new(30.0, 14.0) * PX },
        ));
    }
}

fn despawn(mut commands: Commands, q: Query<Entity, With<InPlay>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

/// Floor under a round mover at `p`, if it can be there: every point of its outline must have
/// ground it can step onto. Returns the floor at the centre.
fn floor_for(map: &Map, p: Vec3, outline: &[Vec2], height: f32, step: f32) -> Option<f32> {
    for o in outline {
        map.ground_at(p.x + o.x, p.y, p.z + o.y, height, step)?;
    }
    map.ground_at(p.x, p.y, p.z, height, step)
}

/// Settle onto the floor: step up at once, fall gradually.
fn settle(y: f32, floor: f32, dt: f32) -> f32 {
    if floor >= y { floor } else { (y - 6.0 * dt).max(floor) }
}

fn walk(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    map: Res<MapRes>,
    driving: Res<Driving>,
    mut player: Single<(&mut Player, &mut Transform)>,
) {
    if driving.0.is_some() {
        return;
    }
    let (p, t) = &mut *player;
    let dt = time.delta_secs();
    // the camera looks straight down with north up, so screen directions are world directions
    let mut dir = Vec2::ZERO;
    for (k, d) in [(KeyCode::KeyW, Vec2::NEG_Y), (KeyCode::KeyS, Vec2::Y), (KeyCode::KeyA, Vec2::NEG_X), (KeyCode::KeyD, Vec2::X)] {
        if keys.pressed(k) {
            dir += d;
        }
    }
    let r = PERSON_RADIUS;
    let outline = [Vec2::new(r, 0.0), Vec2::new(-r, 0.0), Vec2::new(0.0, r), Vec2::new(0.0, -r)];
    if dir != Vec2::ZERO {
        let dir = dir.normalize();
        p.heading = dir.x.atan2(-dir.y);
        let run = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        let step = dir * if run { RUN_SPEED } else { WALK_SPEED } * dt;
        // one axis at a time, so you slide along walls instead of sticking to them
        for delta in [Vec3::new(step.x, 0.0, 0.0), Vec3::new(0.0, 0.0, step.y)] {
            let next = p.pos + delta;
            if let Some(floor) = floor_for(&map.map, next, &outline, PERSON_HEIGHT, PERSON_STEP) {
                p.pos = next.with_y(settle(next.y, floor, dt));
                p.walked += delta.length();
            }
        }
    }
    if let Some(floor) = floor_for(&map.map, p.pos, &[], PERSON_HEIGHT, PERSON_STEP) {
        p.pos.y = settle(p.pos.y, floor, dt);
    }
    **t = sprite_transform(p.pos, p.heading, 0.03);
}

fn drive(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    map: Res<MapRes>,
    driving: Res<Driving>,
    mut cars: Query<(Entity, &mut Car, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (e, mut c, mut t) in &mut cars {
        let driven = driving.0 == Some(e);
        let key = |k| driven && keys.pressed(k);
        let (fwd, side) = (forward(c.heading), right(c.heading));
        let mut speed = c.vel.dot(fwd);
        let mut slide = c.vel.dot(side);

        if key(KeyCode::KeyW) {
            speed += CAR_ACCEL * dt;
        }
        if key(KeyCode::KeyS) {
            speed -= if speed > 0.1 { CAR_BRAKE } else { CAR_ACCEL * 0.6 } * dt;
        }
        speed = (speed * (1.0 - CAR_DRAG * dt)).clamp(-CAR_REVERSE_MAX, CAR_MAX);
        let grip = if key(KeyCode::Space) { CAR_HANDBRAKE_GRIP } else { CAR_GRIP };
        slide *= (-grip * dt).exp();
        if !driven && speed.abs() < 0.05 {
            speed = 0.0;
        }
        // steering works in proportion to speed, and flips when reversing
        let steer = key(KeyCode::KeyD) as i32 as f32 - key(KeyCode::KeyA) as i32 as f32;
        c.heading += steer * CAR_TURN * (speed / 2.0).clamp(-1.0, 1.0) * dt;
        c.vel = fwd * speed + side * slide;

        if c.vel != Vec2::ZERO {
            let next = c.pos + Vec3::new(c.vel.x, 0.0, c.vel.y) * dt;
            let (f, s) = (forward(c.heading) * c.half.x, right(c.heading) * c.half.y);
            let outline = [f + s, f - s, -f + s, -f - s, f, -f];
            match floor_for(&map.map, next, &outline, CAR_HEIGHT, CAR_STEP) {
                Some(floor) => c.pos = next.with_y(settle(next.y, floor, dt)),
                // ponytail: bounce off walls; cars don't hit each other or people yet
                None => c.vel *= -0.3,
            }
        }
        if let Some(floor) = floor_for(&map.map, c.pos, &[], CAR_HEIGHT, CAR_STEP) {
            c.pos.y = settle(c.pos.y, floor, dt);
        }
        *t = sprite_transform(c.pos, c.heading, 0.04);
    }
}

/// E: get into the nearest car in reach, or out of the one you're driving.
fn enter_exit(
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<MapRes>,
    mut driving: ResMut<Driving>,
    player: Single<(&mut Player, &mut Visibility)>,
    cars: Query<(Entity, &Car)>,
) {
    if !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    let (mut p, mut vis) = player.into_inner();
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
                    *vis = Visibility::Inherited;
                    driving.0 = None;
                    return;
                }
            }
        }
        None => {
            let near = cars
                .iter()
                .map(|(e, c)| (e, c.pos.distance(p.pos)))
                .filter(|&(_, d)| d < ENTER_RANGE + PERSON_RADIUS + 0.1)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((e, _)) = near {
                driving.0 = Some(e);
                *vis = Visibility::Hidden;
            }
        }
    }
}

fn animate(mut q: Query<(&Player, &mut Mesh3d)>, keys: Res<ButtonInput<KeyCode>>) {
    let moving = [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD].iter().any(|&k| keys.pressed(k));
    for (p, mut mesh) in &mut q {
        let frame = if moving { (p.walked / STRIDE) as usize % 4 } else { 0 };
        if mesh.0 != p.frames[frame] {
            mesh.0 = p.frames[frame].clone();
        }
    }
}

/// Where the camera and the roof check follow: the player, or the car they drive.
fn focus(player: &Player, driving: &Driving, cars: &Query<&Car>) -> Vec3 {
    driving.0.and_then(|e| cars.get(e).ok()).map_or(player.pos, |c| c.pos)
}

/// Indoors (or under a bridge): hide every level above the one you're on.
fn roofs(
    map: Res<MapRes>,
    driving: Res<Driving>,
    player: Single<&Player>,
    cars: Query<&Car>,
    mut cutoff: ResMut<MeshCutoff>,
) {
    let at = focus(&player, &driving, &cars);
    let level = (at.y + 0.01).floor() as i32;
    let (x, z) = (at.x.floor() as i32, at.z.floor() as i32);
    let covered = (level + 1..level + 16).any(|l| map.map.blocks.contains_key(&[x, l, z]));
    cutoff.set_if_neq(MeshCutoff(covered.then_some(level)));
}

fn follow_camera(
    time: Res<Time>,
    driving: Res<Driving>,
    player: Single<&Player>,
    cars: Query<&Car>,
    mut cam: Single<&mut Transform, (With<Camera3d>, Without<Player>, Without<Car>)>,
) {
    let at = focus(&player, &driving, &cars);
    // zoom out with speed so you can see where you're going
    let speed = driving.0.and_then(|e| cars.get(e).ok()).map_or(0.0, |c| c.vel.length());
    let target_height = if driving.0.is_some() { 7.0 + speed * 0.8 } else { 6.0 };
    let height = cam.translation.y - at.y;
    let height = height + (target_height - height) * (3.0 * time.delta_secs()).min(1.0);
    let eye = Vec3::new(at.x, at.y + height.max(3.0), at.z);
    **cam = Transform::from_translation(eye).looking_at(at, Vec3::NEG_Z);
}

//! Play mode: walk around as a top-down sprite, get in and drive cars, and see inside
//! buildings (the building over you turns see-through). Traffic and pedestrians: npc.rs.

use crate::AppState;
use crate::defs::{Defs, Handling};
use crate::editor::{Editor, MapRes, MeshView};
use crate::map::Map;
use crate::sprite::{self, PX};
use bevy::prelude::*;

pub struct PlayPlugin;

impl Plugin for PlayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Driving>()
            .init_resource::<crate::npc::Rng>()
            .add_systems(OnEnter(AppState::Play), (spawn, crate::npc::spawn_pedestrians))
            .add_systems(OnExit(AppState::Play), despawn)
            .add_systems(
                Update,
                (
                    enter_exit,
                    walk,
                    crate::npc::traffic,
                    drive,
                    crate::npc::wander,
                    crate::npc::run_over,
                    crate::damage::take_damage,
                    crate::damage::explode,
                    crate::damage::animate_effects,
                    sink,
                    ride,
                    animate,
                    roofs,
                    follow_camera,
                )
                    .chain()
                    .run_if(in_state(AppState::Play)),
            );
    }
}

pub(crate) const WALK_SPEED: f32 = 1.2;
const RUN_SPEED: f32 = 2.4;
/// Walking backwards is slower.
const BACK_FACTOR: f32 = 0.6;
/// Turning on the spot with A/D, radians per second.
const PERSON_TURN: f32 = 3.5;
/// Distance per walk-cycle frame.
const STRIDE: f32 = 0.12;
pub(crate) const PERSON_RADIUS: f32 = 0.08;
pub(crate) const PERSON_HEIGHT: f32 = 0.4;
pub(crate) const PERSON_STEP: f32 = 0.3;

// Vehicle handling, sizes and hitboxes come from assets/defs.json.
/// How close to a car's side the player has to be to get in.
const ENTER_RANGE: f32 = 0.3;
/// Of a bump between two cars, how much speed bounces back (0 = none, 1 = all).
const BOUNCE: f32 = 0.3;

const GRAVITY: f32 = 14.0;
/// Jump (Space): reaches about 0.45 of a level, enough to get onto or over a car.
const JUMP_SPEED: f32 = 3.6;
/// A car roof is always at least this much higher than a person can step: walk around or jump.
const ROOF_MARGIN: f32 = 0.05;

/// Everything spawned for a game; removed when going back to the editor.
#[derive(Component)]
pub(crate) struct InPlay;

/// Heading: radians, 0 = north (-Z), clockwise seen from above. `pos` is at the feet.
#[derive(Component)]
pub(crate) struct Player {
    pub pos: Vec3,
    heading: f32,
    /// Vertical speed: jumping and falling.
    vy: f32,
}

/// A walking sprite (player or pedestrian): walk-cycle frames, advanced by distance walked.
#[derive(Component)]
pub(crate) struct Walk {
    pub frames: [Handle<Mesh>; 4],
    pub walked: f32,
    pub moving: bool,
}

/// The four walk-cycle frames of a 4-frame sheet; frame 0 doubles as the standing pose.
pub(crate) fn walk_frames(meshes: &mut Assets<Mesh>) -> [Handle<Mesh>; 4] {
    let size = 32.0 * PX;
    [0, 1, 2, 3].map(|i| meshes.add(sprite::quad(size, size, i as f32 / 4.0, (i + 1) as f32 / 4.0)))
}

#[derive(Component)]
pub(crate) struct Car {
    pub pos: Vec3,
    pub heading: f32,
    /// Velocity in the ground plane (x, z).
    pub vel: Vec2,
    /// Half length and half width of the hitbox.
    half: Vec2,
    /// Front wheels, -1 (full left) .. 1 (full right).
    steer: f32,
    /// What the AI driver presses; the player's car reads the keyboard instead.
    pub input: Pedals,
    pub handling: Handling,
    /// The driver sits on top, visible (motorbikes).
    rider: bool,
    /// Hardest crash this frame (closing speed), for damage.rs to turn into damage.
    pub impact: f32,
}

impl Car {
    /// Whether ground point `p` is on the car's footprint, grown by `margin`.
    pub fn covers(&self, p: Vec2, margin: f32) -> bool {
        let rel = p - self.pos.xz();
        rel.dot(forward(self.heading)).abs() < self.half.x + margin && rel.dot(right(self.heading)).abs() < self.half.y + margin
    }

    /// Height of the roof, too high to step onto.
    pub fn roof(&self) -> f32 {
        self.pos.y + self.handling.height.max(PERSON_STEP + ROOF_MARGIN)
    }

    pub fn speed(&self) -> f32 {
        self.vel.dot(forward(self.heading))
    }
}

/// Footprint of a car as three circles along its length (front, middle, back).
fn circles(pos: Vec2, heading: f32, half: Vec2) -> [Vec2; 3] {
    let f = forward(heading) * (half.x - half.y).max(0.0);
    [pos + f, pos, pos - f]
}

/// Whether two car footprints (position, heading, half size) overlap.
fn overlap(a: (Vec2, f32, Vec2), b: (Vec2, f32, Vec2)) -> bool {
    let reach = a.2.y + b.2.y;
    circles(a.0, a.1, a.2).iter().any(|ca| circles(b.0, b.1, b.2).iter().any(|cb| ca.distance(*cb) < reach))
}

#[derive(Default, Clone, Copy)]
pub(crate) struct Pedals {
    /// 1 full throttle, -1 full brake (then reverse).
    pub throttle: f32,
    /// -1 full left .. 1 full right.
    pub steer: f32,
}

/// The car the player is driving.
#[derive(Resource, Default)]
pub(crate) struct Driving(pub Option<Entity>);

/// Where the player comes back after drowning.
// ponytail: the start spot; a hospital object can take over later
#[derive(Resource)]
pub(crate) struct RespawnPoint(pub Vec3);

/// In the water, going under; seconds so far.
#[derive(Component)]
pub(crate) struct Sinking(f32);

/// How long sinking takes before a car is gone and the player respawns.
const SINK_TIME: f32 = 1.2;

pub(crate) fn forward(heading: f32) -> Vec2 {
    Vec2::new(heading.sin(), -heading.cos())
}

pub(crate) fn right(heading: f32) -> Vec2 {
    Vec2::new(heading.cos(), heading.sin())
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
    defs: Res<Defs>,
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
    ));

    for c in &map.map.cars {
        // the kind (car, truck, motorbike...) follows from the sprite
        let def = defs.vehicle(&c.sprite);
        let pos = Vec3::from(c.pos);
        let mut car = commands.spawn((
            InPlay,
            Mesh3d(meshes.add(sprite::quad(def.size[0], def.size[1], 0.0, 1.0))),
            MeshMaterial3d(materials.add(sprite::material(assets.load(format!("textures/{}.png", c.sprite))))),
            sprite::transform(pos, c.angle, 0.04),
            Car {
                pos,
                heading: c.angle,
                vel: Vec2::ZERO,
                half: Vec2::new(def.hitbox[1], def.hitbox[0]) / 2.0,
                steer: 0.0,
                input: Pedals::default(),
                handling: def.handling,
                rider: def.rider,
                impact: 0.0,
            },
            crate::damage::Health::new(def),
        ));
        if !c.parked {
            car.insert(crate::npc::CarAi::new(pos, c.angle));
        }
    }
}

fn despawn(mut commands: Commands, q: Query<Entity, With<InPlay>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

/// Floor under a round mover at `p`, if it can be there: every point of its outline must have
/// ground it can step onto. Returns the floor at the centre.
pub(crate) fn floor_for(map: &Map, p: Vec3, outline: &[Vec2], height: f32, step: f32) -> Option<f32> {
    for o in outline {
        map.ground_at(p.x + o.x, p.y, p.z + o.y, height, step)?;
    }
    map.ground_at(p.x, p.y, p.z, height, step)
}

/// Settle onto the floor: step up at once, fall gradually.
pub(crate) fn settle(y: f32, floor: f32, dt: f32) -> f32 {
    if floor >= y { floor } else { (y - 6.0 * dt).max(floor) }
}

/// Floor for a person at `p`: the map's floor, or the roof of a car under them. `None` when a
/// wall or a car is in the way: a car is too high to step onto, so jump onto it or over it.
pub(crate) fn walker_floor(map: &Map, cars: &[&Car], p: Vec3, outline: &[Vec2]) -> Option<f32> {
    let mut floor = floor_for(map, p, outline, PERSON_HEIGHT, PERSON_STEP)?;
    for o in outline.iter().copied().chain([Vec2::ZERO]) {
        for c in cars.iter().filter(|c| c.covers(p.xz() + o, 0.0)) {
            if c.roof() <= p.y + PERSON_STEP {
                floor = floor.max(c.roof());
            } else if c.pos.y < p.y + PERSON_HEIGHT {
                return None;
            }
        }
    }
    Some(floor)
}

/// Cars to walk around: all of them, unless one already overlaps you (it drove into you),
/// then none, so you can always walk out.
pub(crate) fn blocking_cars<'a>(map: &Map, cars: &'a [&'a Car], p: Vec3, outline: &[Vec2]) -> &'a [&'a Car] {
    if walker_floor(map, cars, p, outline).is_some() { cars } else { &[] }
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
    let r = PERSON_RADIUS;
    let outline = [Vec2::new(r, 0.0), Vec2::new(-r, 0.0), Vec2::new(0.0, r), Vec2::new(0.0, -r)];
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

fn drive(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    map: Res<MapRes>,
    driving: Res<Driving>,
    mut cars: Query<(Entity, &mut Car, &mut Transform), Without<Sinking>>,
) {
    let dt = time.delta_secs();
    // where everyone was at the start of the frame, for car-to-car bumps
    let others: Vec<(Entity, Vec2, f32, Vec2, Vec2)> = cars.iter().map(|(e, c, _)| (e, c.pos.xz(), c.heading, c.half, c.vel)).collect();
    let mut pushes: Vec<(Entity, Vec2, f32)> = Vec::new();
    for (e, mut c, mut t) in &mut cars {
        let h = c.handling;
        let driven = driving.0 == Some(e);
        let key = |k| (driven && keys.pressed(k)) as i32 as f32;
        // the player's car reads the keyboard, the others what their AI driver presses
        let (throttle, steer) = if driven {
            (key(KeyCode::KeyW) - key(KeyCode::KeyS), key(KeyCode::KeyD) - key(KeyCode::KeyA))
        } else {
            (c.input.throttle, c.input.steer)
        };
        let (fwd, side) = (forward(c.heading), right(c.heading));
        let mut speed = c.vel.dot(fwd);
        let mut slide = c.vel.dot(side);

        if throttle > 0.0 {
            speed += h.accel * throttle * dt;
        } else if throttle < 0.0 {
            speed += if speed > 0.1 { h.brake } else { h.accel * 0.6 } * throttle * dt;
        }
        speed = (speed * (1.0 - h.drag * dt)).clamp(-h.reverse_speed, h.max_speed);
        let grip = if key(KeyCode::Space) > 0.0 { h.handbrake_grip } else { h.grip };
        slide *= (-grip * dt).exp();
        if throttle == 0.0 && speed.abs() < 0.05 {
            speed = 0.0;
        }
        // front wheels ease towards the steering input; full lock shrinks with speed
        c.steer += (steer - c.steer) * (h.steer_speed * dt).min(1.0);
        let wheel = c.steer * h.max_steer / (1.0 + speed.abs() * h.steer_falloff);
        // bicycle model: the rear axle follows, the car turns around it (reversing turns the other way)
        let heading = c.heading + speed / h.wheelbase * wheel.tan() * dt;
        let rear = c.pos.xz() - fwd * h.wheelbase / 2.0;
        let centre = rear + forward(heading) * h.wheelbase / 2.0;
        let vel = forward(heading) * speed + right(heading) * slide;
        let next = centre + vel * dt;

        if next != c.pos.xz() || heading != c.heading {
            let (f, s) = (forward(heading) * c.half.x, right(heading) * c.half.y);
            let outline = [f + s, f - s, -f + s, -f - s, f, -f];
            let floor = floor_for(&map.map, Vec3::new(next.x, c.pos.y, next.y), &outline, h.height, h.step);
            // another car in the way (moving apart from one you already touch is fine)
            let here = (c.pos.xz(), c.heading, c.half);
            let hit = others.iter().find(|o| {
                let other = (o.1, o.2, o.3);
                o.0 != e && overlap((next, heading, c.half), other) && !(overlap(here, other) && next.distance(o.1) > here.0.distance(o.1))
            });
            match (floor, hit) {
                // the turn and the move happen together, or neither does
                (Some(floor), None) => {
                    c.pos = Vec3::new(next.x, settle(c.pos.y, floor, dt), next.y);
                    c.heading = heading;
                    c.vel = vel;
                }
                // bump: equal masses, share the speed along the line between them
                (Some(_), Some(o)) => {
                    let n = (o.1 - here.0).normalize_or_zero();
                    let closing = (vel - o.4).dot(n);
                    c.vel = vel;
                    if closing > 0.0 {
                        let j = closing * (1.0 + BOUNCE) / 2.0;
                        c.vel -= n * j;
                        c.impact = c.impact.max(closing);
                        pushes.push((o.0, n * j, closing));
                    }
                }
                // into a wall or off a ledge: bounce back
                (None, _) => {
                    c.impact = c.impact.max(speed.abs());
                    c.vel = vel * -0.3;
                }
            }
        }
        if let Some(floor) = floor_for(&map.map, c.pos, &[], h.height, h.step) {
            c.pos.y = settle(c.pos.y, floor, dt);
        }
        *t = sprite::transform(c.pos, c.heading, 0.04);
        if map.map.water_at(c.pos.x, c.pos.y, c.pos.z, h.height, h.step) {
            commands.entity(e).insert(Sinking(0.0));
        }
    }
    for (e, push, closing) in pushes {
        if let Ok((_, mut c, _)) = cars.get_mut(e) {
            c.vel += push;
            c.impact = c.impact.max(closing);
        }
    }
}

/// Going under: shrink and drop out of sight. Cars are then gone; the player (or the driver of
/// a drowned car) comes back at the respawn point.
fn sink(
    mut commands: Commands,
    time: Res<Time>,
    respawn: Res<RespawnPoint>,
    mut driving: ResMut<Driving>,
    mut cars: Query<(Entity, &mut Sinking, &mut Transform), With<Car>>,
    player: Single<(Entity, &mut Player, &mut Visibility, Option<&mut Sinking>, &mut Transform), Without<Car>>,
) {
    let dt = time.delta_secs();
    let going_under = |s: &mut Sinking, t: &mut Transform| {
        s.0 += dt;
        t.translation.y -= 0.3 * dt;
        t.scale = Vec3::splat((1.0 - s.0 / SINK_TIME).max(0.05));
        s.0 >= SINK_TIME
    };
    let (pe, mut p, mut vis, sinking, mut pt) = player.into_inner();
    let mut respawn_player = false;
    if let Some(mut s) = sinking {
        respawn_player = going_under(&mut s, &mut pt);
    }
    for (e, mut s, mut t) in &mut cars {
        if going_under(&mut s, &mut t) {
            commands.entity(e).despawn();
            if driving.0 == Some(e) {
                driving.0 = None;
                respawn_player = true;
            }
        }
    }
    if respawn_player {
        p.pos = respawn.0;
        *vis = Visibility::Inherited;
        commands.entity(pe).remove::<Sinking>();
        *pt = sprite::transform(p.pos, p.heading, 0.03);
    }
}

/// On a motorbike (a vehicle with a rider) you stay visible, sitting on it.
fn ride(driving: Res<Driving>, cars: Query<&Car>, player: Single<(&mut Transform, &mut Visibility), With<Player>>) {
    let Some(c) = driving.0.and_then(|e| cars.get(e).ok()).filter(|c| c.rider) else { return };
    let (mut t, mut vis) = player.into_inner();
    *vis = Visibility::Inherited;
    // a bit smaller than walking, so the bike shows around them
    *t = sprite::transform(c.pos, c.heading, 0.06).with_scale(Vec3::splat(0.8));
}

/// E: get into the nearest car in reach, or out of the one you're driving.
fn enter_exit(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<MapRes>,
    mut driving: ResMut<Driving>,
    player: Single<(&mut Player, &mut Visibility), Without<Sinking>>,
    cars: Query<(Entity, &Car), (Without<Sinking>, Without<crate::damage::Wreck>)>,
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
                commands.entity(e).remove::<crate::npc::CarAi>();
                driving.0 = Some(e);
                *vis = Visibility::Hidden;
            }
        }
    }
}

fn animate(mut q: Query<(&Walk, &mut Mesh3d)>) {
    for (w, mut mesh) in &mut q {
        let frame = if w.moving { (w.walked / STRIDE) as usize % 4 } else { 0 };
        if mesh.0 != w.frames[frame] {
            mesh.0 = w.frames[frame].clone();
        }
    }
}

/// Where the camera and the roof check follow: the player, or the car they drive.
fn focus(player: &Player, driving: &Driving, cars: &Query<&Car>) -> Vec3 {
    driving.0.and_then(|e| cars.get(e).ok()).map_or(player.pos, |c| c.pos)
}

/// Indoors (or under a bridge): the building over you turns see-through; the rest stays.
fn roofs(
    map: Res<MapRes>,
    driving: Res<Driving>,
    player: Single<&Player>,
    cars: Query<&Car>,
    mut view: ResMut<MeshView>,
) {
    let at = focus(&player, &driving, &cars);
    let see_through = map.map.building_above(at.x, at.y, at.z);
    view.set_if_neq(MeshView { hide_above: None, see_through });
}

fn follow_camera(
    time: Res<Time>,
    driving: Res<Driving>,
    player: Single<&Player>,
    cars: Query<&Car>,
    view: Res<MeshView>,
    mut cam: Single<&mut Transform, (With<Camera3d>, Without<Player>, Without<Car>)>,
) {
    let at = focus(&player, &driving, &cars);
    // zoom out with speed so you can see where you're going
    let speed = driving.0.and_then(|e| cars.get(e).ok()).map_or(0.0, |c| c.vel.length());
    let mut target_height = if driving.0.is_some() { 7.0 + speed * 0.8 } else { 6.0 };
    // indoors: stay above the roof, so its walls don't fill the screen
    if let Some(top) = view.see_through.iter().map(|k| k[1] + 1).max() {
        target_height = target_height.max(top as f32 - at.y + 3.0);
    }
    let height = cam.translation.y - at.y;
    let height = height + (target_height - height) * (3.0 * time.delta_secs()).min(1.0);
    let eye = Vec3::new(at.x, at.y + height.max(3.0), at.z);
    **cam = Transform::from_translation(eye).looking_at(at, Vec3::NEG_Z);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{Block, Surface, Tile, FULL};

    fn car_at(x: f32, z: f32, heading: f32) -> Car {
        let def = Defs::load(crate::defs::DEFS_FILE).unwrap().vehicle("car_red").clone();
        let half = Vec2::new(def.hitbox[1], def.hitbox[0]) / 2.0;
        Car { pos: Vec3::new(x, 1.0, z), heading, vel: Vec2::ZERO, half, steer: 0.0, input: Pedals::default(), handling: def.handling, rider: def.rider, impact: 0.0 }
    }

    #[test]
    fn car_footprints_overlap() {
        let a = car_at(0.5, 0.5, 0.0);
        let side_by_side = car_at(0.5 + a.half.y * 2.0 + 0.02, 0.5, 0.0);
        let nose_to_tail = car_at(0.5, 0.5 - a.half.x * 2.0 + 0.05, 0.0);
        let fp = |c: &Car| (c.pos.xz(), c.heading, c.half);
        assert!(!overlap(fp(&a), fp(&side_by_side)), "parked next to each other");
        assert!(overlap(fp(&a), fp(&nose_to_tail)), "bumper in the boot");
        assert!(a.covers(Vec2::new(0.5, 0.5 - a.half.x + 0.01), 0.0) && !a.covers(Vec2::new(0.5 + a.half.y + 0.01, 0.5), 0.0));
    }

    #[test]
    fn people_walk_around_cars_or_jump_onto_them() {
        let mut map = Map::default();
        map.blocks.insert([0, 0, 0], Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface: Surface::Road, flow: 0 });
        let car = car_at(0.5, 0.5, 0.0);
        let cars = [&car];
        let on_car = Vec3::new(0.5, 1.0, 0.5);
        assert_eq!(walker_floor(&map, &cars, on_car, &[]), None, "can't walk into a car");
        let jumping = on_car.with_y(1.2);
        assert_eq!(walker_floor(&map, &cars, jumping, &[]), Some(car.roof()), "lands on the roof");
        assert_eq!(walker_floor(&map, &cars, Vec3::new(0.95, 1.0, 0.5), &[]), Some(1.0), "beside it");
        // a car that drove into you doesn't trap you
        assert!(blocking_cars(&map, &cars, on_car, &[]).is_empty());
    }
}

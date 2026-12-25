//! Vehicles: spawning the map's cars, and driving them (the player's car from the keyboard,
//! the others from what their AI driver presses), with collisions against the map and each
//! other. Handling, sizes and hitboxes per kind: assets/defs/vehicles.json.

use crate::AppState;
use crate::common::{Car, Driving, Health, InPlay, Pedals, Player, Sinking, SpawnSettings, forward, right, settle};
use crate::defs::{Defs, Handling};
use crate::editor::MapRes;
use crate::events::{Crime, CrimeKind, Knocked};
use crate::map::{CarSpawn, Map, Object};
use crate::police::Police;
use crate::schedule::Stage;
use crate::shapes::{self, CAR_LIFT};
use crate::sprite;
use bevy::prelude::*;

/// Held while driving: the handbrake. The back wheels lock: less grip, the tail swings out
/// round the front axle, the car slows and keeps sliding the way it was going.
pub const HANDBRAKE_KEY: KeyCode = KeyCode::Space;
/// Sliding sideways faster than this (cells/s), drive-align leaves the heading alone.
const ALIGN_SLIDE: f32 = 0.1;

/// Between other cars: so often it's pushed out of one (and maybe into the next) before it stops.
const SLIDE_TRIES: usize = 6;
/// Of a bump between two cars, how much speed bounces back (0 = none, 1 = all).
const BOUNCE: f32 = 0.3;
/// Knocking over a trash can or hydrant keeps this share of the car's speed.
const KNOCK_SLOW: f32 = 0.85;
/// The player driving into a police car faster than this is a crime; slower, it's parking.
const RAMMED: f32 = 0.4;
/// Looking for things to knock over this far around a car's footprint (cells).
const KNOCK_MARGIN: f32 = 0.3;

pub struct VehiclesPlugin;

impl Plugin for VehiclesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Play), spawn_cars)
            .add_systems(Update, drive.in_set(Stage::Movement))
            // not in test apps without assets
            .add_systems(Update, seat_riders.in_set(Stage::Presentation).run_if(resource_exists::<AssetServer>));
    }
}

/// The map's cars, as far as `SpawnSettings` wants them.
fn spawn_cars(mut commands: Commands, map: Res<MapRes>, settings: Res<SpawnSettings>) {
    for c in &map.map.cars {
        if if c.parked { settings.parked_cars } else { settings.traffic } {
            spawn_car(&mut commands, c.clone());
        }
    }
}

/// What a car's tyres are doing this frame, for tyre marks (tracks.rs) and a screech
/// (`tracks::marking` says when the marks, and so a screech, are on).
#[derive(Component, Default, Clone, Copy, Debug)]
pub struct Tyres {
    /// Sideways speed over the ground (cells/s): a handbrake skid, a car knocked sideways.
    pub slide: f32,
    /// Sideways pull of the turn (speed x turn rate, cells/s²): high in a sharp corner.
    pub corner: f32,
    /// The foot brake on while rolling forward (the handbrake shows as `slide`).
    pub braking: bool,
    /// Where the wheels are, from the car's middle in cells (x to the right, y forward):
    /// rear left, rear right, front left, front right. A motorbike has both pairs in the middle.
    pub wheels: [Vec2; 4],
}

impl Tyres {
    pub fn new(def: &crate::defs::VehicleDef) -> Tyres {
        let p = &def.parts;
        let mid = def.size[0] * 64.0;
        let wheel = |axle: f32, side: f32| crate::defs::Parts::offset([mid + side * p.track / 2.0, axle], def.size);
        let [front, rear] = p.axles;
        Tyres { wheels: [wheel(rear, -1.0), wheel(rear, 1.0), wheel(front, -1.0), wheel(front, 1.0)], ..default() }
    }
}

/// Spawns a car (AI-driven unless `parked`), for the map's cars and for scenarios that place
/// their own. The entity is there at once; its parts are added when the commands run.
pub fn spawn_car(commands: &mut Commands, c: CarSpawn) -> Entity {
    let e = commands.spawn(InPlay).id();
    commands.queue(move |world: &mut World| {
        // the kind (car, truck, motorbike...) follows from the sprite
        let def = world.resource::<Defs>().vehicle(&c.sprite).clone();
        let texture = world.resource::<AssetServer>().load(format!("textures/{}.png", c.sprite));
        let mesh = world.resource_mut::<Assets<Mesh>>().add(def.shape.mesh(def.size));
        let material = world.resource_mut::<Assets<StandardMaterial>>().add(sprite::material(texture));
        let pos = Vec3::from(c.pos);
        let mut car = world.entity_mut(e);
        car.insert((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            sprite::transform(pos, c.angle, CAR_LIFT),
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
            Health::new(def.damage.health),
            crate::damage::VehicleDamage::new(&def),
            Tyres::new(&def),
        ));
        if !c.parked {
            car.insert(crate::traffic::CarAi::new(pos, c.angle));
        }
        if !c.parked || c.driver {
            car.insert(crate::common::Driver);
        }
        if def.service.get(&c.sprite) == Some(&crate::defs::Service::Ambulance) {
            car.insert(crate::ambulance::Ambulance::default());
        }
        if def.loud_radio > 0.0 && world.resource_mut::<crate::common::Rng>().next() < def.loud_radio {
            world.entity_mut(e).insert(crate::audio::LoudRadio);
        }
        crate::car_lights::fit(world, e, &def);
    });
    e
}

/// The person sitting on a ridden motorbike (a child of the bike) for AI riders and police;
/// the player on a bike shows themselves (player.rs `ride`).
#[derive(Component)]
pub struct Rider(pub Entity);

/// Which of the level's `people` looks (how many there are) rides motorbike `bike`.
pub fn rider_look(bike: Entity, people: usize) -> usize {
    bike.index_u32() as usize % people
}

/// Riders on and off motorbikes: one sits on every bike with a `Driver` (not a wreck), in a
/// pedestrian's look (an officer's on a police bike), in the seated shape.
#[allow(clippy::type_complexity)]
fn seat_riders(
    mut commands: Commands,
    cars: Query<(Entity, &Car, Has<crate::common::Driver>, Has<Police>, Has<crate::damage::Wreck>, Option<&Rider>)>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    level: Res<crate::levels::Level>,
    mut looks: Local<Option<(Handle<Mesh>, Vec<Handle<StandardMaterial>>)>>,
) {
    if level.is_changed() {
        *looks = None;
    }
    for (e, c, driver, police, wreck, rider) in &cars {
        let wanted = c.rider && driver && !wreck;
        match (wanted, rider) {
            (true, None) => {
                let (mesh, mats) = looks.get_or_insert_with(|| {
                    let names = level.people.iter().chain([&level.officer]);
                    let mats = names.map(|n| materials.add(sprite::material(assets.load(format!("textures/{n}_walk.png"))))).collect();
                    (meshes.add(shapes::rider(shapes::BODY_HALF)), mats)
                });
                let n = mats.len() - 1;
                let look = if police { n } else { rider_look(e, n) };
                let seat = Transform::from_xyz(0.0, shapes::saddle(), 0.0).with_scale(Vec3::splat(shapes::RIDER_SCALE));
                let child = commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mats[look].clone()), seat, ChildOf(e))).id();
                commands.entity(e).insert(Rider(child));
            }
            (false, Some(r)) => {
                commands.entity(r.0).despawn();
                commands.entity(e).remove::<Rider>();
            }
            _ => {}
        }
    }
}

/// Footprint of a car as three circles along its length (front, middle, back).
fn circles(pos: Vec2, heading: f32, half: Vec2) -> [Vec2; 3] {
    let f = forward(heading) * (half.x - half.y).max(0.0);
    [pos + f, pos, pos - f]
}

/// Whether a round object of radius `r` at `at` touches the car's box (position, heading, half size).
fn touches(car: (Vec2, f32, Vec2), at: Vec2, r: f32) -> bool {
    let (pos, heading, half) = car;
    let d = at - pos;
    d.dot(forward(heading)).abs() < half.x + r && d.dot(right(heading)).abs() < half.y + r
}

/// The crash a bump of `closing` speed is for a car (`Car::impact`): a police car ramming it
/// (`by_police`) only counts from `ram_speed`.
fn crash_impact(closing: f32, by_police: bool, ram_speed: f32) -> f32 {
    if by_police && closing < ram_speed { 0.0 } else { closing }
}

/// `heading` turned `share` (0..1) of the way to the nearest of the four tile directions, when
/// it is within `max` (radians) of it; further off (a real turn) it stays.
fn align(heading: f32, max: f32, share: f32) -> f32 {
    let quarter = std::f32::consts::FRAC_PI_2;
    let error = heading - (heading / quarter).round() * quarter;
    if error.abs() < max { heading - error * share } else { heading }
}

/// `common::floor_for` for a car: objects `pass` lets through (lamp posts) aren't in the way.
fn car_floor(map: &Map, p: Vec3, outline: &[Vec2], h: &Handling, pass: &dyn Fn(&Object) -> bool) -> Option<f32> {
    let mut floor = None;
    for o in outline.iter().chain(&[Vec2::ZERO]) {
        floor = Some(map.ground_past(p.x + o.x, p.y, p.z + o.y, h.height, h.step, pass)?);
    }
    floor
}

/// Where a car's middle goes when it turns from `heading` to `turned` about its rear axle,
/// `rear` cells behind the middle (the bicycle model: the rear axle stays put).
pub(crate) fn pivot(pos: Vec2, heading: f32, turned: f32, rear: f32) -> Vec2 {
    pos - forward(heading) * rear + forward(turned) * rear
}

/// Steps longer than this (cells) could jump over a railing, the thinnest thing in the way.
const FENCE_STEP: f32 = 0.08;

/// A car's footprint: position, heading, half size.
type Print = (Vec2, f32, Vec2);

/// How deep two footprints are in each other where they are deepest (negative: how far apart), and
/// the way out for `a` there.
fn contact(a: Print, b: Print) -> (f32, Vec2) {
    let mut nearest = Vec2::splat(f32::INFINITY);
    for ca in circles(a.0, a.1, a.2) {
        for cb in circles(b.0, b.1, b.2) {
            if (ca - cb).length_squared() < nearest.length_squared() {
                nearest = ca - cb;
            }
        }
    }
    (a.2.y + b.2.y - nearest.length(), nearest.try_normalize().or((a.0 - b.0).try_normalize()).unwrap_or(Vec2::X))
}

/// Whether two footprints overlap.
#[cfg(test)]
pub(crate) fn overlap(a: Print, b: Print) -> bool {
    contact(a, b).0 > 0.0
}

/// `to` moved along the sides of the `others` it touches, until it's no deeper in any of them than
/// at `from`; `None`: there's no room.
fn slide_past(from: Print, to: Print, others: &[Print]) -> Option<Vec2> {
    let mut to = to;
    for _ in 0..SLIDE_TRIES {
        let deeper = others.iter().map(|&o| {
            let (depth, out) = contact(to, o);
            (depth - contact(from, o).0.max(0.0), out)
        });
        match deeper.max_by(|a, b| a.0.total_cmp(&b.0)) {
            Some((d, out)) if d > 0.0 => to.0 += out * (d + 1e-4),
            _ => return Some(to.0),
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub fn drive(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    defs: Res<Defs>,
    mut map: ResMut<MapRes>,
    driving: Res<Driving>,
    mut cars: Query<
        (Entity, &mut Car, &mut Transform, Option<&crate::damage::VehicleDamage>, Has<Police>, Option<&mut crate::car_lights::Lamps>, Option<&mut Tyres>, Option<&crate::traffic::CarAi>, Has<crate::common::Driver>),
        // (in the air: jumps.rs)
        (Without<Sinking>, Without<crate::jumps::Airborne>),
    >,
    frozen: Query<(), With<crate::sim_area::Frozen>>,
    (mut knocked, mut crimes): (MessageWriter<Knocked>, MessageWriter<Crime>),
    player: Query<Entity, With<Player>>,
    weather: Option<Res<crate::weather::Effects>>,
) {
    let dt = time.delta_secs();
    // 1, or less on wet and snowy roads
    let grip = weather.map_or(1.0, |w| w.grip);
    // where everyone was at the start of the frame, for car-to-car bumps
    let ram_speed = |d: Option<&crate::damage::VehicleDamage>| d.map_or(0.0, |d| d.def().police_ram_speed);
    let others: Vec<(Entity, Vec2, f32, Vec2, Vec2, bool, f32)> =
        cars.iter().map(|(e, c, _, d, police, ..)| (e, c.pos.xz(), c.heading, c.half, c.vel, police, ram_speed(d))).collect();
    let grid = crate::grid::Grid::new(others.iter().map(|o| o.1));
    // two cars touch only with their middles less than their half lengths apart
    let longest = others.iter().map(|o| o.3.x).fold(0.0, f32::max);
    let mut pushes: Vec<(Entity, Vec2, f32, Entity)> = Vec::new();
    let passable: Vec<&str> = defs.objects.values().filter(|d| d.cars_pass).map(|d| d.sprite.as_str()).collect();
    let pass = |o: &Object| passable.contains(&o.sprite.as_str());
    for (e, mut c, mut t, d, police, lamps, tyres, ai, manned) in &mut cars {
        // far off: stands where it is (still in the way of others)
        if frozen.contains(e) {
            continue;
        }
        let h = c.handling;
        let driven = driving.0 == Some(e);
        let key = |k| (driven && keys.pressed(k)) as i32 as f32;
        // the player's car reads the keyboard (arrows or WASD), the others what their AI driver presses
        let (throttle, steer) = if driven {
            crate::common::movement(&keys)
        } else {
            (c.input.throttle, c.input.steer)
        };
        let (fwd, side) = (forward(c.heading), right(c.heading));
        let mut speed = c.vel.dot(fwd);
        let mut slide = c.vel.dot(side);

        let handbrake = key(HANDBRAKE_KEY) > 0.0;
        if throttle > 0.0 {
            speed += h.accel * throttle * dt;
        } else if throttle < 0.0 {
            speed += if speed > 0.1 { h.brake * grip.sqrt() } else { h.accel * 0.6 } * throttle * dt;
        }
        if let Some(mut l) = lamps {
            use crate::car_lights::Indicate;
            // an AI driver or a police crew holding the car still (waiting in a queue) keeps a foot
            // on the brake; someone sitting in a parked car doesn't
            let waiting = !driven && (ai.is_some() || (police && manned)) && throttle == 0.0 && speed.abs() < 0.1;
            // the pedal against the way it rolls brakes: also the gas while rolling backwards
            let brake = handbrake || waiting || (throttle < 0.0 && speed > 0.1) || (throttle > 0.0 && speed < -0.1);
            // indicators: AI drivers know where they'll turn; anyone else, steering hard into a turn
            let indicate = if let Some(ai) = ai { ai.signal } else if steer > 0.5 { Indicate::Right } else if steer < -0.5 { Indicate::Left } else { Indicate::Off };
            if l.brake != brake || l.indicate != indicate {
                (l.brake, l.indicate) = (brake, indicate);
            }
        }
        speed = (speed * (1.0 - h.drag * dt)).clamp(-h.reverse_speed, h.max_speed);
        if handbrake {
            speed -= speed.signum() * (h.handbrake_brake * dt).min(speed.abs());
        }
        slide *= (-if handbrake { h.handbrake_grip } else { h.grip } * grip * dt).exp();
        if throttle == 0.0 && speed.abs() < 0.05 {
            speed = 0.0;
        }
        // front wheels ease towards the steering input; full lock shrinks with speed
        c.steer += (steer - c.steer) * (h.steer_speed * dt).min(1.0);
        let wheel = c.steer * h.max_steer / (1.0 + speed.abs() * h.steer_falloff);
        // bicycle model: the rear axle follows, the car turns around it (reversing turns the other way)
        // handbrake: the locked back wheels swing out, so it turns faster, round the front axle
        let turn = if handbrake { h.handbrake_turn } else { 1.0 };
        let mut heading = c.heading + speed / h.wheelbase * wheel.tan() * turn * dt;
        // not steering on a road: ease back into the tile direction (a tap changes lane);
        // never against a skid
        if driven && steer == 0.0 && !handbrake && slide.abs() < ALIGN_SLIDE
            && map.map.surface_at(c.pos.x, c.pos.y, c.pos.z, h.height, h.step).is_some_and(|s| s.drivable())
        {
            heading = align(heading, h.align_angle, 1.0 - (-h.align * speed.abs() * dt).exp());
        }
        let centre = pivot(c.pos.xz(), c.heading, heading, if handbrake { h.rear_axle - h.wheelbase } else { h.rear_axle });
        // gripping wheels take the speed round with the car; locked ones keep sliding the way
        // the car was going (the grip above slowly pulls it round); slippery wheels a bit of both
        let (on, round) = (fwd * speed + side * slide, forward(heading) * speed + right(heading) * slide);
        let vel = if handbrake { on } else if grip < 1.0 { on.lerp(round, grip) } else { round };
        let yaw = (heading - c.heading) / dt;
        let next = centre + vel * dt;

        if next != c.pos.xz() || heading != c.heading {
            // trash cans and hydrants in the way: knocked over (radius 0: no longer in the way)
            // rather than stopping the car; not a crash. The map file never changes: damage.rs
            // puts the radius back after play.
            // the index lists each object by every cell its circle reaches; the margin covers
            // `touches` reaching a little past the circle at the box's corners
            let reach = Vec2::splat(c.half.length() + KNOCK_MARGIN);
            let close = map.map.objects_in(next - reach, next + reach);
            // the end of a fence between the points of the outline (`car_floor`)
            let old = (c.pos.xz(), c.heading, c.half);
            let poked = close.iter().map(|&i| &map.map.objects[i]).any(|o| {
                o.long() && (o.pos[1] - c.pos.y).abs() < h.height && o.ends().iter().any(|&p| touches((next, heading, c.half), p, o.radius) && !touches(old, p, o.radius))
            });
            let knock: Vec<usize> = close.into_iter()
                .filter(|&i| {
                    let o = &map.map.objects[i];
                    (o.pos[1] - c.pos.y).abs() < h.height
                        && touches((next, heading, c.half), Vec2::new(o.pos[0], o.pos[2]), o.radius)
                        && defs.object(&o.sprite).is_some_and(|d| d.knock.is_some())
                })
                .collect();
            for &i in &knock {
                let o = &mut map.map.objects[i];
                knocked.write(Knocked { object: i, radius: o.radius, vel });
                o.radius = 0.0;
            }
            if !knock.is_empty() {
                map.map.objects_changed(); // ground_at's object index, this frame
            }
            let (f, s) = (forward(heading) * c.half.x, right(heading) * c.half.y);
            let outline = [f + s, f - s, -f + s, -f - s, f, -f];
            // a long step (few frames a second) could jump a fence: look halfway too
            let halfway = c.pos.xz().midpoint(next);
            let jumps = vel.length() * dt > FENCE_STEP && car_floor(&map.map, Vec3::new(halfway.x, c.pos.y, halfway.y), &outline, &h, &pass).is_none();
            let floor = if poked || jumps { None } else { car_floor(&map.map, Vec3::new(next.x, c.pos.y, next.y), &outline, &h, &pass) };
            // another car in the way (one you already touch isn't, unless you'd go deeper)
            let here = (c.pos.xz(), c.heading, c.half);
            let around: Vec<&(Entity, Vec2, f32, Vec2, Vec2, bool, f32)> = grid.near(next, c.half.x + longest).into_iter().map(|i| &others[i]).filter(|o| o.0 != e).collect();
            let hit = around.iter().find(|o| {
                let other = (o.1, o.2, o.3);
                contact((next, heading, c.half), other).0 > contact(here, other).0.max(0.0)
            });
            match (floor, hit) {
                // the turn and the move happen together, or neither does
                (Some(floor), None) => {
                    c.pos = Vec3::new(next.x, settle(c.pos.y, floor, dt), next.y);
                    c.heading = heading;
                    c.vel = if knock.is_empty() { vel } else { vel * KNOCK_SLOW };
                }
                // bump: equal masses, share the speed along the line between them where they touch,
                // and slide along the other's side; without the turn when only that has no room
                (Some(_), Some(o)) => {
                    let n = -contact((next, heading, c.half), (o.1, o.2, o.3)).1;
                    let prints: Vec<Print> = around.iter().map(|o| (o.1, o.2, o.3)).collect();
                    let y = c.pos.y;
                    let free = [(next, heading), (here.0 + vel * dt, here.1)].into_iter().find_map(|(at, heading)| {
                        let at = slide_past(here, (at, heading, here.2), &prints)?;
                        let (f, s) = (forward(heading) * here.2.x, right(heading) * here.2.y);
                        let floor = car_floor(&map.map, Vec3::new(at.x, y, at.y), &[f + s, f - s, -f + s, -f - s, f, -f], &h, &pass)?;
                        Some((at, heading, floor))
                    });
                    if let Some((at, heading, floor)) = free {
                        c.pos = Vec3::new(at.x, settle(y, floor, dt), at.y);
                        c.heading = heading;
                    }
                    let closing = (vel - o.4).dot(n);
                    c.vel = vel;
                    if driven && o.5 && vel.dot(n) > RAMMED && closing > RAMMED && let Ok(by) = player.single() {
                        crimes.write(Crime { by, kind: CrimeKind::Ramming, at: c.pos });
                    }
                    if closing > 0.0 {
                        let j = closing * (1.0 + BOUNCE) / 2.0;
                        c.vel -= n * j;
                        c.impact = c.impact.max(crash_impact(closing, o.5, ram_speed(d)));
                        pushes.push((o.0, n * j, crash_impact(closing, police, o.6), e));
                    }
                }
                // into a wall or off a ledge: bounce back
                (None, _) => {
                    c.impact = c.impact.max(speed.abs());
                    c.vel = vel * -0.3;
                }
            }
        }
        if let Some(floor) = car_floor(&map.map, c.pos, &[], &h, &pass) {
            c.pos.y = settle(c.pos.y, floor, dt);
        }
        *t = sprite::transform(c.pos, c.heading, CAR_LIFT);
        if let Some(mut tyres) = tyres {
            (tyres.slide, tyres.corner, tyres.braking) = (c.vel.dot(right(c.heading)).abs(), (speed * yaw).abs(), speed > 0.1 && throttle < 0.0);
        }
        if map.map.water_at(c.pos.x, c.pos.y, c.pos.z, h.height, h.step) {
            commands.entity(e).insert(Sinking(0.0));
        }
    }
    for (e, push, closing, by) in pushes {
        if let Ok((_, mut c, _, d, ..)) = cars.get_mut(e) {
            c.vel += push;
            c.impact = c.impact.max(closing);
            // a real crash: whoever drove into it is to blame for what comes of it
            if d.is_some_and(|d| closing >= d.def().min_crash_speed) {
                let by = player.single().ok().filter(|_| driving.0 == Some(by)).unwrap_or(by);
                commands.entity(e).insert(crate::damage::HurtBy(by));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tests::car_at;

    #[test]
    fn car_footprints_overlap() {
        let a = car_at(0.5, 0.5, 0.0);
        let side_by_side = car_at(0.5 + a.half.y * 2.0 + 0.02, 0.5, 0.0);
        let nose_to_tail = car_at(0.5, 0.5 - a.half.x * 2.0 + 0.05, 0.0);
        let fp = |c: &Car| (c.pos.xz(), c.heading, c.half);
        assert!(!overlap(fp(&a), fp(&side_by_side)), "parked next to each other");
        assert!(overlap(fp(&a), fp(&nose_to_tail)), "bumper in the boot");
        assert!(touches(fp(&a), Vec2::new(0.5, 0.5 - a.half.x - 0.02), 0.03), "a can at the bumper");
        assert!(!touches(fp(&a), Vec2::new(0.5 + a.half.y + 0.05, 0.5), 0.03), "a can beside it");
        assert!(a.covers(Vec2::new(0.5, 0.5 - a.half.x + 0.01), 0.0) && !a.covers(Vec2::new(0.5 + a.half.y + 0.01, 0.5), 0.0));
    }

    #[test]
    fn align_to_the_nearest_tile_direction() {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let max = 25f32.to_radians();
        assert_eq!(align(0.1, max, 1.0), 0.0);
        assert!((align(FRAC_PI_2 + 0.2, max, 0.5) - (FRAC_PI_2 + 0.1)).abs() < 1e-6, "half way");
        assert!((align(-0.2, max, 0.5) + 0.1).abs() < 1e-6, "from the other side");
        assert!((align(TAU - 0.1, max, 1.0) - TAU).abs() < 1e-6, "past a full turn");
        assert_eq!(align(0.7, max, 1.0), 0.7, "40 degrees: a real turn");
        assert_eq!(align(FRAC_PI_2 / 2.0, max, 1.0), FRAC_PI_2 / 2.0, "diagonal");
    }

    #[test]
    fn police_rams_count_only_when_hard() {
        let defs = crate::defs::Defs::load(crate::defs::DEFS_DIR).unwrap();
        let d = defs.vehicle("car_red").damage;
        assert!(d.police_ram_speed > d.min_crash_speed);
        let between = (d.min_crash_speed + d.police_ram_speed) / 2.0;
        assert_eq!(crash_impact(between, false, d.police_ram_speed), between, "another car: a crash");
        assert_eq!(crash_impact(between, true, d.police_ram_speed), 0.0, "a police ram: nothing");
        assert_eq!(crash_impact(d.police_ram_speed, true, d.police_ram_speed), d.police_ram_speed, "a hard police ram: a crash");
    }
}

/// Headless: `drive` in a `MinimalPlugins` app on a road built here, one frame = 1/60 s.
#[cfg(test)]
mod app_tests {
    use super::*;
    use crate::common::tests::car_at;
    use crate::map::{Block, FULL, Surface, Tile};
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    /// 6 x 20 cells of `surface`, maybe an object at (1.5, 13), and a car at (1.5, 15) heading
    /// `heading` at top speed with nobody pressing anything; its heading, position and crash
    /// (`impact`) after `frames` frames.
    fn run(surface: Surface, object: Option<&str>, driven: bool, heading: f32, frames: u32) -> (f32, Vec3, f32) {
        let mut map = Map::default();
        for x in 0..6 {
            for z in 0..20 {
                map.blocks.insert([x, 0, z], Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface, flow: 0 });
            }
        }
        let defs = Defs::load(crate::defs::DEFS_DIR).unwrap();
        if let Some(name) = object {
            let d = &defs.objects[name];
            map.objects.push(Object { pos: [1.5, 1.0, 13.0], angle: 0.0, sprite: d.sprite.clone(), size: [d.size; 2], lift: d.lift, radius: d.radius, trunk: d.trunk });
        }
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(defs)
            .insert_resource(MapRes { map, generation: 0 })
            .init_resource::<Driving>()
            .add_message::<Knocked>().add_message::<crate::events::Crime>()
            .add_systems(Update, drive);
        let mut car = car_at(1.5, 15.0, heading);
        car.vel = forward(heading) * 3.0;
        let e = app.world_mut().spawn((car, Transform::default())).id();
        if driven {
            app.world_mut().resource_mut::<Driving>().0 = Some(e);
        }
        for _ in 0..frames {
            app.update();
        }
        let c = app.world().get::<Car>(e).unwrap();
        (c.heading, c.pos, c.impact)
    }

    #[test]
    fn not_steering_on_a_road_lines_up() {
        let small = 10f32.to_radians();
        assert!(run(Surface::Road, None, true, small, 60).0.abs() < 0.005, "10 degrees off: back in line within a second");
        let wide = 30f32.to_radians();
        assert!(run(Surface::Road, None, true, wide, 60).0.abs() < 0.01, "30 degrees off: back in line too");
        let turned = 40f32.to_radians();
        assert_eq!(run(Surface::Road, None, true, turned, 60).0, turned, "40 degrees: a real turn, kept");
        assert_eq!(run(Surface::Ground, None, true, small, 60).0, small, "off-road: free");
        assert_eq!(run(Surface::Road, None, false, small, 60).0, small, "AI cars: not aligned");
        handbrake_swings_the_car_round_and_drive_align_lets_it();
    }

    /// The player's car at (10.5, 10.5) on 20 x 20 cells of road, heading `heading` at `vel`
    /// (world), `keys` held for `frames` frames; the car and its tyres after.
    fn skid(keys: &[KeyCode], heading: f32, vel: Vec2, frames: u32) -> (f32, f32, Tyres) {
        let mut map = Map::default();
        for x in 0..20 {
            for z in 0..20 {
                map.blocks.insert([x, 0, z], Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface: Surface::Road, flow: 0 });
            }
        }
        let defs = Defs::load(crate::defs::DEFS_DIR).unwrap();
        let tyres = Tyres::new(defs.vehicle("car_red"));
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(defs)
            .insert_resource(MapRes { map, generation: 0 })
            .init_resource::<Driving>()
            .add_message::<Knocked>().add_message::<crate::events::Crime>()
            .add_systems(Update, drive);
        let mut car = car_at(10.5, 10.5, heading);
        car.vel = vel;
        let e = app.world_mut().spawn((car, tyres, Transform::default())).id();
        app.world_mut().resource_mut::<Driving>().0 = Some(e);
        app.update(); // the first frame has no time step
        keys.iter().for_each(|&k| app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(k));
        for _ in 0..frames {
            app.update();
        }
        let c = app.world().get::<Car>(e).unwrap();
        (c.heading, c.speed(), *app.world().get::<Tyres>(e).unwrap())
    }

    /// Part of `not_steering_on_a_road_lines_up` (one test process, within the test budget).
    fn handbrake_swings_the_car_round_and_drive_align_lets_it() {
        let top = car_at(0.0, 0.0, 0.0).handling.max_speed;
        let north = Vec2::new(0.0, -top);
        let (normal, normal_speed, grip) = skid(&[KeyCode::ArrowRight], 0.0, north, 30);
        let (turned, speed, sliding) = skid(&[KeyCode::ArrowRight, HANDBRAKE_KEY], 0.0, north, 30);
        assert!(turned > normal * 1.3, "half a second: handbrake {turned:.2} rad, normal {normal:.2}");
        assert!(speed < normal_speed, "the handbrake slows it ({speed:.2} vs {normal_speed:.2})");
        assert!(sliding.slide > 0.5 && grip.slide < 0.05, "sliding {:.2}, gripping {:.2}", sliding.slide, grip.slide);
        // no steering, 10 degrees off the road's direction: drive-align leaves a skid alone
        let off = 10f32.to_radians();
        let (held, ..) = skid(&[HANDBRAKE_KEY], off, forward(off) * top, 30);
        assert!((held - off).abs() < 1e-4, "handbrake held: {held:.3}");
        let (slid, ..) = skid(&[], off, forward(off) * top + right(off) * 1.0, 1);
        assert!((slid - off).abs() < 1e-4, "sliding sideways: {slid:.3}");
        let (free, ..) = skid(&[], off, forward(off) * top, 1);
        assert!(free < off, "gripping: aligns");
    }

    #[test]
    fn cars_drive_past_lamp_posts() {
        for lamp in ["street_light", "street_light_double"] {
            let (_, pos, impact) = run(Surface::Road, Some(lamp), false, 0.0, 180);
            assert!(pos.z < 12.5 && impact == 0.0, "{lamp}: driven past, no crash ({}, {impact})", pos.z);
        }
        // a pole as thin still stops a car
        let (_, pos, impact) = run(Surface::Road, Some("phone_pole"), false, 0.0, 180);
        assert!(pos.z > 13.0 && impact > 0.0, "phone pole: hit ({}, {impact})", pos.z);
    }

    #[test]
    fn people_and_shots_still_stop_at_lamp_posts() {
        let defs = Defs::load(crate::defs::DEFS_DIR).unwrap();
        let d = &defs.objects["street_light"];
        let mut map = Map::default();
        map.blocks.insert([0, 0, 0], Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface: Surface::Road, flow: 0 });
        map.objects.push(Object { pos: [0.5, 1.0, 0.5], angle: 0.0, sprite: d.sprite.clone(), size: [d.size; 2], lift: d.lift, radius: d.radius, trunk: d.trunk });
        let person = crate::common::floor_for(&map, Vec3::new(0.5, 1.0, 0.5), &crate::common::person_outline(), 0.4, 0.3);
        assert_eq!(person, None, "walkers go around");
        assert_eq!(map.objects_in(Vec2::ZERO, Vec2::ONE), vec![0], "still in the blocking index the shots look at");
    }
}

//! Vehicles: spawning the map's cars, and driving them (the player's car from the keyboard,
//! the others from what their AI driver presses), with collisions against the map and each
//! other. Handling, sizes and hitboxes per kind: assets/defs/vehicles.json.

use crate::AppState;
use crate::common::{Car, Driving, Health, InPlay, Pedals, Sinking, SpawnSettings, forward, right, settle};
use crate::defs::{Defs, Handling};
use crate::editor::MapRes;
use crate::events::Knocked;
use crate::map::{CarSpawn, Map, Object};
use crate::police::Police;
use crate::schedule::Stage;
use crate::sprite;
use bevy::prelude::*;

/// Held while driving: the handbrake (less grip, the back slides).
pub const HANDBRAKE_KEY: KeyCode = KeyCode::Space;

/// Of a bump between two cars, how much speed bounces back (0 = none, 1 = all).
const BOUNCE: f32 = 0.3;
/// Knocking over a trash can or hydrant keeps this share of the car's speed.
const KNOCK_SLOW: f32 = 0.85;
/// Looking for things to knock over this far around a car's footprint (cells).
const KNOCK_MARGIN: f32 = 0.3;

pub struct VehiclesPlugin;

impl Plugin for VehiclesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Play), spawn_cars).add_systems(Update, drive.in_set(Stage::Movement));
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

/// Spawns a car (AI-driven unless `parked`), for the map's cars and for scenarios that place
/// their own. The entity is there at once; its parts are added when the commands run.
pub fn spawn_car(commands: &mut Commands, c: CarSpawn) -> Entity {
    let e = commands.spawn(InPlay).id();
    commands.queue(move |world: &mut World| {
        // the kind (car, truck, motorbike...) follows from the sprite
        let def = world.resource::<Defs>().vehicle(&c.sprite).clone();
        let texture = world.resource::<AssetServer>().load(format!("textures/{}.png", c.sprite));
        let mesh = world.resource_mut::<Assets<Mesh>>().add(sprite::quad(def.size[0], def.size[1], 0.0, 1.0));
        let material = world.resource_mut::<Assets<StandardMaterial>>().add(sprite::material(texture));
        let pos = Vec3::from(c.pos);
        let mut car = world.entity_mut(e);
        car.insert((
            Mesh3d(mesh),
            MeshMaterial3d(material),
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
            Health::new(def.damage.health),
            crate::damage::VehicleDamage::new(&def),
        ));
        if !c.parked {
            car.insert(crate::traffic::CarAi::new(pos, c.angle));
        }
        if !c.parked || c.driver {
            car.insert(crate::common::Driver);
        }
        crate::car_lights::fit(world, e, &def);
    });
    e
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
fn pivot(pos: Vec2, heading: f32, turned: f32, rear: f32) -> Vec2 {
    pos - forward(heading) * rear + forward(turned) * rear
}

/// Whether two car footprints (position, heading, half size) overlap.
fn overlap(a: (Vec2, f32, Vec2), b: (Vec2, f32, Vec2)) -> bool {
    let reach = a.2.y + b.2.y;
    circles(a.0, a.1, a.2).iter().any(|ca| circles(b.0, b.1, b.2).iter().any(|cb| ca.distance(*cb) < reach))
}

#[allow(clippy::too_many_arguments)]
fn drive(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    defs: Res<Defs>,
    mut map: ResMut<MapRes>,
    driving: Res<Driving>,
    mut cars: Query<(Entity, &mut Car, &mut Transform, Option<&crate::damage::VehicleDamage>, Has<Police>, Option<&mut crate::car_lights::Lamps>), Without<Sinking>>,
    frozen: Query<(), With<crate::sim_area::Frozen>>,
    mut knocked: MessageWriter<Knocked>,
) {
    let dt = time.delta_secs();
    // where everyone was at the start of the frame, for car-to-car bumps
    let ram_speed = |d: Option<&crate::damage::VehicleDamage>| d.map_or(0.0, |d| d.def().police_ram_speed);
    let others: Vec<(Entity, Vec2, f32, Vec2, Vec2, bool, f32)> =
        cars.iter().map(|(e, c, _, d, police, _)| (e, c.pos.xz(), c.heading, c.half, c.vel, police, ram_speed(d))).collect();
    let grid = crate::grid::Grid::new(others.iter().map(|o| o.1));
    // two cars touch only with their middles less than their half lengths apart
    let longest = others.iter().map(|o| o.3.x).fold(0.0, f32::max);
    let mut pushes: Vec<(Entity, Vec2, f32)> = Vec::new();
    let passable: Vec<&str> = defs.objects.values().filter(|d| d.cars_pass).map(|d| d.sprite.as_str()).collect();
    let pass = |o: &Object| passable.contains(&o.sprite.as_str());
    for (e, mut c, mut t, d, police, lamps) in &mut cars {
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

        if throttle > 0.0 {
            speed += h.accel * throttle * dt;
        } else if throttle < 0.0 {
            speed += if speed > 0.1 { h.brake } else { h.accel * 0.6 } * throttle * dt;
        }
        if let Some(mut l) = lamps {
            use crate::car_lights::Indicate;
            let brake = throttle < 0.0 && speed > 0.1;
            // indicators: steering hard into a turn
            let indicate = if steer > 0.5 { Indicate::Right } else if steer < -0.5 { Indicate::Left } else { Indicate::Off };
            if l.brake != brake || l.indicate != indicate {
                (l.brake, l.indicate) = (brake, indicate);
            }
        }
        speed = (speed * (1.0 - h.drag * dt)).clamp(-h.reverse_speed, h.max_speed);
        let grip = if key(HANDBRAKE_KEY) > 0.0 { h.handbrake_grip } else { h.grip };
        slide *= (-grip * dt).exp();
        if throttle == 0.0 && speed.abs() < 0.05 {
            speed = 0.0;
        }
        // front wheels ease towards the steering input; full lock shrinks with speed
        c.steer += (steer - c.steer) * (h.steer_speed * dt).min(1.0);
        let wheel = c.steer * h.max_steer / (1.0 + speed.abs() * h.steer_falloff);
        // bicycle model: the rear axle follows, the car turns around it (reversing turns the other way)
        let mut heading = c.heading + speed / h.wheelbase * wheel.tan() * dt;
        // not steering on a road: ease back into the tile direction (a tap changes lane)
        if driven && steer == 0.0 && map.map.surface_at(c.pos.x, c.pos.y, c.pos.z, h.height, h.step).is_some_and(|s| s.drivable()) {
            heading = align(heading, h.align_angle, 1.0 - (-h.align * speed.abs() * dt).exp());
        }
        let centre = pivot(c.pos.xz(), c.heading, heading, h.rear_axle);
        let vel = forward(heading) * speed + right(heading) * slide;
        let next = centre + vel * dt;

        if next != c.pos.xz() || heading != c.heading {
            // trash cans and hydrants in the way: knocked over (radius 0: no longer in the way)
            // rather than stopping the car; not a crash. The map file never changes: damage.rs
            // puts the radius back after play.
            // the index lists each object by every cell its circle reaches; the margin covers
            // `touches` reaching a little past the circle at the box's corners
            let reach = Vec2::splat(c.half.length() + KNOCK_MARGIN);
            let knock: Vec<usize> = map.map.objects_in(next - reach, next + reach).into_iter()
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
            let floor = car_floor(&map.map, Vec3::new(next.x, c.pos.y, next.y), &outline, &h, &pass);
            // another car in the way (moving apart from one you already touch is fine)
            let here = (c.pos.xz(), c.heading, c.half);
            let hit = grid.near(next, c.half.x + longest).into_iter().map(|i| &others[i]).find(|o| {
                let other = (o.1, o.2, o.3);
                o.0 != e && overlap((next, heading, c.half), other) && !(overlap(here, other) && next.distance(o.1) > here.0.distance(o.1))
            });
            match (floor, hit) {
                // the turn and the move happen together, or neither does
                (Some(floor), None) => {
                    c.pos = Vec3::new(next.x, settle(c.pos.y, floor, dt), next.y);
                    c.heading = heading;
                    c.vel = if knock.is_empty() { vel } else { vel * KNOCK_SLOW };
                }
                // bump: equal masses, share the speed along the line between them
                (Some(_), Some(o)) => {
                    let n = (o.1 - here.0).normalize_or_zero();
                    let closing = (vel - o.4).dot(n);
                    c.vel = vel;
                    if closing > 0.0 {
                        let j = closing * (1.0 + BOUNCE) / 2.0;
                        c.vel -= n * j;
                        c.impact = c.impact.max(crash_impact(closing, o.5, ram_speed(d)));
                        pushes.push((o.0, n * j, crash_impact(closing, police, o.6)));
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
        *t = sprite::transform(c.pos, c.heading, 0.04);
        if map.map.water_at(c.pos.x, c.pos.y, c.pos.z, h.height, h.step) {
            commands.entity(e).insert(Sinking(0.0));
        }
    }
    for (e, push, closing) in pushes {
        if let Ok((_, mut c, ..)) = cars.get_mut(e) {
            c.vel += push;
            c.impact = c.impact.max(closing);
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

    /// The rear axle comes from the sprite (`parts.axles`) and stays put while the car turns;
    /// the turning circle at full lock is what it was with the old hand-set wheelbases.
    #[test]
    fn turning_pivots_on_the_rear_axle() {
        let defs = crate::defs::Defs::load(crate::defs::DEFS_DIR).unwrap();
        // wheelbase and max_steer before the axles came from the sprites
        let old = |name: &str| match name {
            "truck" => (0.55, 0.5),
            "motorbike" => (0.22, 0.7),
            "ambulance" => (0.4, 0.55),
            _ => (0.34, 0.6f32),
        };
        for (name, d) in &defs.vehicles {
            let h = d.handling;
            let sprite_axle = crate::defs::Parts::offset([0.0, d.parts.axles[1]], d.size).y;
            assert!((h.rear_axle + sprite_axle).abs() < 1e-5 && h.rear_axle > 0.0, "{name}: rear axle {}", h.rear_axle);
            let (pos, heading, turned) = (Vec2::new(3.0, 4.0), 0.3, 0.8);
            let next = pivot(pos, heading, turned, h.rear_axle);
            let axle = |p: Vec2, a: f32| p - forward(a) * h.rear_axle;
            assert!(axle(pos, heading).distance(axle(next, turned)) < 1e-5, "{name}: the rear axle moved");
            assert!(next.distance(pos) > 0.01, "{name}: the middle didn't swing round");
            let (wb, steer) = old(name);
            let (was, is) = (wb / steer.tan(), h.wheelbase / h.max_steer.tan());
            assert!((is / was - 1.0).abs() < 0.03, "{name}: turning circle {is} (was {was})");
        }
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
            .add_message::<Knocked>()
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
        assert!(run(Surface::Road, None, true, small, 240).0.abs() < 0.01, "10 degrees off: back in line");
        let turned = 40f32.to_radians();
        assert_eq!(run(Surface::Road, None, true, turned, 240).0, turned, "40 degrees: a real turn, kept");
        assert_eq!(run(Surface::Ground, None, true, small, 240).0, small, "off-road: free");
        assert_eq!(run(Surface::Road, None, false, small, 240).0, small, "AI cars: not aligned");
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

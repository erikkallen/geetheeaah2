//! Cars: crashing, knocking things over, carjacking.

use super::*;
use crate::common::{Car, Driver, Driving, Pedestrian, Wanted, forward, right};
use crate::damage::{KnockedOver, VehicleDamage, Wreck};
use crate::defs::Defs;
use crate::pedestrians::{Down, Panic};
use crate::police::{Officer, Police};
use crate::traffic::CarAi;

const EAST: f32 = std::f32::consts::FRAC_PI_2;

/// was `crash-damage`: rammed into a wall again and again: a bump just under `min_crash_speed`
/// (a nudge: over half a car's top speed) counts for nothing; dents from the 1st crash, a small
/// flame at the 4th or 5th, a big one at the 8th and the boom `boom_after` later.
#[test]
fn crashes_dent_then_burn_then_blow_up() {
    let mut game = Game::new(maps::plain());
    let def = game.res::<Defs>().vehicle("car_red").clone();
    // facing east, its bumper `back` short of the building's west wall (x = 24)
    let start = |back: f32| Vec3::new(24.0 - def.hitbox[1] / 2.0 - back, 1.0, 14.5);
    game.place(Vec3::new(21.5, 1.0, 10.5));
    let car = game.car("car_red", start(1.0), EAST, true);
    game.frame();
    let ram = |game: &mut Game, speed: f32, back: f32| {
        let mut c = game.get_mut::<Car>(car);
        (c.pos, c.heading, c.vel) = (start(back), EAST, Vec2::new(speed, 0.0));
    };
    let state = |game: &Game| {
        let d = game.get::<VehicleDamage>(car);
        (d.hits(), d.dented(), d.flame())
    };
    ram(&mut game, def.damage.min_crash_speed * 0.9, 0.1);
    // a crash counts only after `HIT_GAP` without touching anything
    game.seconds(1.0);
    assert_eq!(state(&game), (0, false, None), "a nudge counts");
    let hard = (def.damage.min_crash_speed * 2.0).min(def.handling.max_speed);
    assert!(hard > def.damage.min_crash_speed);
    let big = def.damage.big_flame_hits;
    assert_eq!((def.damage.small_flame_hits, big), ([4, 5], 8), "the numbers this test expects");
    for rams in 1..=big {
        ram(&mut game, hard, 0.3);
        assert!(game.until(1.0, |g| state(g).0 == rams), "ram {rams}: {:?}", state(&game));
        if rams == big {
            // the big flame shows a frame or two later
            game.until(0.2, |g| state(g).2 == Some(true));
        }
        let (_, dented, flame) = state(&game);
        let ok = match rams {
            1..=3 => dented && flame.is_none(),
            4 => dented && flame != Some(true),
            5..=7 => flame == Some(false),
            _ => flame == Some(true),
        };
        assert!(ok, "after {rams} rams: dented {dented}, flame {flame:?}");
        if rams < big {
            game.seconds(0.5);
        }
    }
    let t0 = game.res::<Time>().elapsed_secs();
    assert!(game.until(def.damage.boom_after + 1.0, |g| g.has::<Wreck>(car)), "no boom");
    let after = game.res::<Time>().elapsed_secs() - t0;
    let boom = def.damage.boom_after;
    assert!((boom - 0.3..boom + 0.8).contains(&after), "exploded {after:.1} s after the last crash (expected about {boom} s)");
}

/// was `knock-over`: a car drives through a trash can and a hydrant (both knocked over,
/// walkable where they stood) and is stopped by a bollard.
#[test]
fn cars_knock_over_cans_and_hydrants_not_bollards() {
    let mut game = Game::new(maps::plain());
    let road = |x: f32| Vec3::new(x, 1.0, 16.5);
    game.place(Vec3::new(10.5, 1.0, 18.0));
    let [can, hydrant, bollard] = [("trash_can_full", 7.5), ("hydrant", 9.5), ("bollard", 12.5)].map(|(name, x)| game.object(name, road(x)));
    let car = game.car("car_red", road(4.5), EAST, true);
    game.frame();
    game.get_mut::<Car>(car).input.throttle = 1.0;
    game.seconds(1.0);
    let stopped = game.until(8.0, |g| g.get::<Car>(car).speed().abs() < 0.05);
    assert!(stopped, "the car didn't stop");
    let x = game.get::<Car>(car).pos.x;
    let map = &game.res::<crate::editor::MapRes>().map;
    let knocked = &game.res::<KnockedOver>().0;
    let down = |i: usize| knocked.iter().any(|&(j, _)| j == i) && map.objects[i].radius == 0.0;
    let walk = |i: usize| map.ground_at(map.objects[i].pos[0], 1.0, map.objects[i].pos[2], crate::common::PERSON_HEIGHT, crate::common::PERSON_STEP).is_some();
    assert!(x > map.objects[hydrant].pos[0] + 0.5 && x < map.objects[bollard].pos[0], "the car stopped at x {x:.2}");
    assert!(down(can) && walk(can), "the can isn't down");
    assert!(down(hydrant) && walk(hydrant), "the hydrant isn't down");
    assert!(!down(bollard) && !walk(bollard), "the bollard went down");
}

/// Where the player stands to get in at `car`'s driver's door.
fn at_door(game: &mut Game, car: Entity) {
    let c = game.get::<Car>(car);
    let side = right(c.heading) * (c.half.y + 0.1);
    let pos = c.pos - Vec3::new(side.x, 0.0, side.y);
    game.place(pos);
}

fn people(game: &mut Game) -> Vec<Entity> {
    game.world().query_filtered::<Entity, (With<Pedestrian>, Without<Officer>)>().iter(game.app.world()).collect()
}

/// was `carjacking`: E at an AI car's driver's door throws the driver out and the player
/// drives off in it; the driver gets up later and runs. E at a patrol car's door: no getting
/// in, the player is wanted and the crew gets out.
#[test]
fn carjacking_and_not_a_police_car() {
    let mut game = Game::new(maps::plain());
    let car = game.car("car_red", Vec3::new(10.5, 1.0, 16.5), EAST, false);
    game.seconds(0.5);
    assert!(game.has::<Driver>(car) && game.has::<CarAi>(car), "the AI car has no driver");
    at_door(&mut game, car);
    game.tap(KeyCode::KeyE);
    let t0 = game.res::<Time>().elapsed_secs();
    assert!(game.until(1.5, |g| g.res::<Driving>().0 == Some(car)), "not in the car after 1.5 s");
    let took = game.res::<Time>().elapsed_secs() - t0;
    assert!(took > 0.3, "in after {took:.2} s: no time to pull the driver out");
    assert!(!game.has::<Driver>(car) && !game.has::<CarAi>(car), "the AI still drives");
    let thrown = people(&mut game);
    assert_eq!(thrown.len(), 1, "one driver thrown out");
    let (c, d) = (game.get::<Car>(car).pos, thrown[0]);
    assert!(game.has::<Down>(d) && game.get::<Pedestrian>(d).pos.xz().distance(c.xz()) < 1.0, "the driver isn't lying beside the car");

    let from = game.get::<Car>(car).pos;
    game.press(KeyCode::KeyW);
    game.seconds(1.0);
    game.release(KeyCode::KeyW);
    assert!(game.get::<Car>(car).pos.distance(from) > 0.5, "the car didn't drive off");
    assert!(game.until(10.0, |g| !g.has::<Down>(d) && g.has::<Panic>(d)), "the driver doesn't get up and run");

    // out, and at a patrol car's door
    game.tap(KeyCode::KeyE);
    game.frames(30);
    assert_eq!(game.res::<Driving>().0, None, "still in the car");
    let p = game.player_pos();
    let cop = game.car("police_car", p + Vec3::new(0.0, 0.0, 3.0), EAST, true);
    game.world().entity_mut(cop).insert((Police::default(), Driver));
    game.frame();
    at_door(&mut game, cop);
    game.tap(KeyCode::KeyE);
    let out = game.until(2.0, |g| !g.all::<Officer>().is_empty());
    assert!(out, "the crew didn't get out");
    assert_eq!(game.res::<Driving>().0, None, "the player got into a police car");
    assert!(game.res::<Wanted>().level >= 1, "not wanted for trying");
}

/// A car on a long road with no junction before the edge of the simulated area turns round
/// there instead of driving out and freezing (the area: x -16..32 around the player at x 5).
#[test]
fn traffic_turns_round_at_the_edge_of_the_simulated_area() {
    let mut game = Game::build(maps::strip(60), SpawnSettings::none(), |app| {
        app.add_plugins(crate::sim_area::SimAreaPlugin);
    });
    game.place(Vec3::new(5.5, 1.0, 0.5));
    let car = game.car("car_red", Vec3::new(27.5, 1.0, 2.7), EAST, false);
    let mut furthest = 0.0f32;
    // done once it faces west-ish, near the edge
    let turned = game.until(12.0, |g| {
        let c = g.get::<Car>(car);
        furthest = furthest.max(c.pos.x);
        assert!(!g.has::<crate::sim_area::Frozen>(car), "frozen at x {}", c.pos.x);
        furthest > 29.0 && forward(c.heading).x < -0.5
    });
    assert!(turned, "didn't turn round: furthest x {furthest}, heading {}", game.get::<Car>(car).heading);
    assert!(furthest < 32.0, "drove out of the area to x {furthest}");
}

/// Someone sits on every ridden motorbike (a `Rider` child), not on a parked one; jacking the
/// bike takes the AI rider off and the player rides it themselves (visible, on it); getting
/// off leaves it empty.
#[test]
fn ridden_motorbikes_have_a_rider() {
    use crate::vehicles::Rider;
    let mut game = Game::new(maps::plain());
    let ridden = game.car("motorbike", Vec3::new(10.5, 1.0, 16.5), EAST, false);
    let parked = game.car("motorbike_red", Vec3::new(10.5, 1.0, 12.5), EAST, true);
    game.frames(2);
    let rider = game.get::<Rider>(ridden).0;
    assert_eq!(game.get::<ChildOf>(rider).parent(), ridden, "the rider sits on the bike");
    assert!(!game.has::<Rider>(parked), "a rider on a parked bike");
    let colours = |g: &Game, e: Entity| {
        let material = g.get::<MeshMaterial3d<StandardMaterial>>(e).0.clone();
        let image = g.res::<Assets<StandardMaterial>>().get(&material).unwrap().base_color_texture.clone().unwrap();
        // "person_3" of textures/person_3_walk.png or _down.png
        image.path().unwrap().to_string().rsplit_once('_').unwrap().0.to_string()
    };
    let look = colours(&game, rider);
    at_door(&mut game, ridden);
    game.tap(KeyCode::KeyE);
    assert!(game.until(1.5, |g| g.res::<Driving>().0 == Some(ridden)), "not on the bike");
    game.frame();
    assert!(!game.has::<Rider>(ridden) && game.world().get_entity(rider).is_err(), "the AI rider is still on");
    let thrown = game.all::<crate::common::Pedestrian>()[0];
    assert_eq!(colours(&game, thrown), look, "the rider changed clothes on the way to the ground");
    let player = game.all::<crate::common::Player>()[0];
    assert_eq!(*game.get::<Visibility>(player), Visibility::Inherited, "the player doesn't show on the bike");
    game.tap(KeyCode::KeyE);
    game.frames(30);
    assert_eq!(game.res::<Driving>().0, None, "still on the bike");
    assert!(!game.has::<Rider>(ridden), "a rider on the bike after getting off");
}

/// On a bridge one cell wide: a truck askew, its tail all but touching the front of a car at the
/// rail. It slides off along the car, forwards, steering or backwards, and never into it.
#[test]
fn cars_touching_slide_apart() {
    use crate::vehicles::overlap;
    let mut map = maps::ground(3, 14);
    maps::paint(&mut map, 1..2, 0..14, crate::map::Surface::Road);
    maps::wall(&mut map, 0..1, 0..14);
    maps::wall(&mut map, 2..3, 0..14);
    for (lean, keys) in [(210f32, &[KeyCode::KeyW][..]), (210.0, &[KeyCode::KeyW, KeyCode::KeyA]), (210.0, &[KeyCode::KeyS]), (150.0, &[KeyCode::KeyW, KeyCode::KeyD])] {
        let mut game = Game::new(map.clone());
        let from = Vec3::new(1.5, 1.0, 7.0);
        let truck = game.car("truck_cargo", from, lean.to_radians(), true);
        let car = game.car("car_teal", Vec3::new(1.8, 1.0, 8.0), 0.0, true);
        // their footprints, `less` narrower each
        let touch = |g: &Game, less: f32| {
            let print = |e| { let c = g.get::<Car>(e); (c.pos.xz(), c.heading, c.half - less) };
            overlap(print(truck), print(car))
        };
        while !touch(&game, 0.0) {
            game.get_mut::<Car>(car).pos.z -= 0.01;
            assert!(game.get::<Car>(car).pos.z > 6.0, "{lean}: they never touch");
        }
        game.get_mut::<Car>(car).pos.z += 0.01;
        game.drive(Some(truck));
        keys.iter().for_each(|&k| game.press(k));
        let away = game.until(2.5, |g| {
            assert!(!touch(g, 0.01), "{lean} {keys:?}: into the car");
            g.get::<Car>(truck).pos.distance(from) > 0.6
        });
        assert!(away, "{lean} {keys:?}: stuck at {}", game.get::<Car>(truck).pos);
    }
}

/// A burnt-out car, its oil and its scorch mark lie there for a while, and as long as you see them.
#[test]
fn wrecks_go_after_a_while_out_of_view() {
    use crate::cleanup::Leftover;
    let mut game = Game::new(maps::strip(40));
    game.place(Vec3::new(5.5, 1.0, 3.5));
    let car = game.car("car_red", Vec3::new(10.5, 1.0, 2.5), EAST, true);
    game.frame();
    game.get_mut::<crate::common::Health>(car).hp = 0.0;
    assert!(game.until(1.0, |g| g.has::<Wreck>(car)), "no wreck");
    game.frame();
    let left = game.all::<Leftover>();
    assert_eq!(left.len(), 3, "the wreck, its oil and its scorch mark");
    game.place(Vec3::new(30.5, 1.0, 3.5));
    game.frames(3);
    assert_eq!(game.all::<Leftover>().len(), 3, "gone at once");
    game.place(Vec3::new(5.5, 1.0, 3.5));
    left.iter().for_each(|&e| game.get_mut::<Leftover>(e).0 = 0.01);
    game.frames(5);
    assert_eq!(game.all::<Leftover>().len(), 3, "gone before your eyes");
    game.place(Vec3::new(30.5, 1.0, 3.5));
    game.frames(3);
    assert!(game.all::<Leftover>().is_empty() && game.world().get_entity(car).is_err(), "still there");
}

/// A car that blows up kills whoever sits in it or stands beside it, armour or not.
#[test]
fn an_exploding_car_kills_you_armour_or_not() {
    use crate::common::{Armor, Health};
    use crate::events::Died;
    for inside in [true, false] {
        for points in [0.0, 100.0] {
            let mut game = Game::new(maps::strip(20));
            game.place(Vec3::new(5.5, 1.0, 3.2));
            let me = game.player;
            game.world().entity_mut(me).insert(Armor { points, max: 100.0 });
            let car = game.car("car_red", Vec3::new(5.5, 1.0, 2.6), EAST, true);
            if inside {
                game.drive(Some(car));
            }
            game.record::<Died>();
            game.frame();
            game.get_mut::<Health>(car).hp = 0.0;
            game.frames(5);
            assert!(game.has::<Wreck>(car), "no boom");
            assert!(game.seen::<Died>().iter().any(|d| d.entity == me), "alive: inside {inside}, armour {points}");
        }
    }
}

/// A police car chasing at night, its alarm going, has its lights on until it burns out.
#[test]
fn a_wreck_has_no_lights() {
    use crate::car_lights::{Lamp, LightsOn};
    let mut game = Game::new(maps::strip(20));
    game.place(Vec3::new(5.5, 1.0, 3.5));
    let car = game.car("police_car", Vec3::new(10.5, 1.0, 2.6), EAST, true);
    game.world().entity_mut(car).insert((Police::default(), Driver, crate::alarms::Alarm(60.0)));
    game.res_mut::<LightsOn>().0 = true;
    game.res_mut::<Wanted>().level = 1;
    let lit = |g: &mut Game| {
        let children: Vec<Entity> = g.get::<Children>(car).iter().collect();
        children.into_iter().filter(|&c| g.has::<Lamp>(c) && *g.get::<Visibility>(c) != Visibility::Hidden).count()
    };
    game.frames(2);
    assert!(lit(&mut game) > 0, "no lights to begin with");
    game.get_mut::<crate::common::Health>(car).hp = 0.0;
    game.frames(2);
    assert!(game.has::<Wreck>(car), "no boom");
    for _ in 0..40 {
        game.frame();
        assert_eq!(lit(&mut game), 0, "a wreck with lights");
    }
}

/// A car stops where it touches a fence as drawn: no gap, and never through it, also at 20 frames
/// a second or right at a fence's end.
#[test]
fn cars_stop_at_the_fence_you_see() {
    use bevy::time::TimeUpdateStrategy;
    let thick = 0.125;
    // (the fence's angle, how far beside the car's middle it is, frames a second)
    for (angle, aside, fps) in [(EAST, 0.0, 60.0), (EAST, 0.1, 20.0), (0.0, 0.07, 60.0), (0.0, 0.0, 20.0)] {
        let mut map = maps::strip(20);
        let at = Vec3::new(10.5, 1.0, 2.5);
        map.objects.push(crate::map::Object { pos: at.into(), angle, sprite: "fence".into(), size: [1.0, thick], lift: 0.0, radius: thick / 2.0, trunk: 0.0 });
        let mut game = Game::new(map);
        game.world().insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1.0 / fps)));
        let car = game.car("car_red", Vec3::new(8.5, 1.0, 2.5 - aside), EAST, true);
        let speed = game.get::<Car>(car).handling.max_speed;
        game.get_mut::<Car>(car).vel = Vec2::new(speed, 0.0);
        let front = at.x - if angle == 0.0 { 0.5 + thick / 2.0 } else { thick / 2.0 };
        let mut nearest = f32::INFINITY;
        for _ in 0..(2.0 * fps) as u32 {
            game.frame();
            let c = game.get::<Car>(car);
            nearest = nearest.min(front - c.pos.x - c.half.x);
        }
        // a step short of it at most
        assert!((-0.001..speed / fps + 0.001).contains(&nearest), "angle {angle}, {aside} aside, {fps} fps: {nearest} short of the fence");
    }
}

//! Ambulances: fetching bodies, taking several at once, bodies fading by themselves, stolen
//! ones, new ones coming in from the edge of the simulated area. Sent at once (`dispatch_after`
//! 0) and loading quickly, to keep the runs short.

use super::*;
use crate::car_lights::Lamps;
use crate::ambulance::{Ambulance, AmbulanceDefs, AmbulancePlugin, Corpse, Job, spawn_ambulance};
use crate::common::{Car, Health, right};
use crate::police::Police;
use crate::traffic::CarAi;

const EAST: f32 = std::f32::consts::FRAC_PI_2;

/// The strip (road at z = 2) with ambulances.
fn game() -> Game {
    let mut game = Game::build(maps::strip(24), SpawnSettings::none(), |app| {
        app.add_plugins(AmbulancePlugin);
    });
    let mut defs = game.res_mut::<AmbulanceDefs>();
    (defs.dispatch_after, defs.load_time) = (0.0, 0.3);
    game.place(Vec3::new(2.5, 1.0, 0.5));
    game
}

fn body(game: &mut Game, x: f32, z: f32) -> Entity {
    let e = game.pedestrian(Vec3::new(x, 1.0, z));
    game.get_mut::<Health>(e).hp = 0.0;
    e
}

/// An idle ambulance eastbound in its lane at `x`.
fn ambulance(game: &mut Game, x: f32) -> Entity {
    let e = spawn_ambulance(&mut game.world().commands(), "ambulance", Vec3::new(x + 0.5, 1.0, 2.69), EAST);
    game.world().flush();
    e
}

fn gone(game: &Game, e: Entity) -> bool {
    game.app.world().get_entity(e).is_err()
}

/// Sent for a body on the sidewalk, it drives there, stops beside it and takes it, with the
/// ones lying next to it, then drives off. Meanwhile a body far from any road, which nobody
/// comes for, fades away by itself after `fade_after`. One of the dead is an officer: their
/// police car stays empty. Stolen, the ambulance's job is over.
#[test]
fn an_ambulance_takes_the_bodies_close_together_in_one_trip() {
    let mut game = game();
    let amb = ambulance(&mut game, 6.0);
    let cop_car = game.car("police_car", Vec3::new(6.5, 1.0, 0.5), EAST, true);
    game.world().entity_mut(cop_car).insert(Police::default());
    let officer = crate::police::spawn_officer(&mut game.world().commands(), Vec3::new(10.2, 1.0, 0.6), 0.0, cop_car);
    game.world().flush();
    game.get_mut::<Health>(officer).hp = 0.0;
    let close = [body(&mut game, 10.5, 3.6), body(&mut game, 11.6, 3.8), officer];
    let off_road = body(&mut game, 21.5, 0.4);
    // one body a frame is looked at (the ones off the road get none)
    assert!(game.until(0.1, |g| matches!(g.get::<Ambulance>(amb).job, Job::Fetch(_))), "not sent: {:?}", game.get::<Ambulance>(amb).job);
    assert!(close.iter().all(|&b| game.has::<Corpse>(b)), "the dead aren't bodies");
    let defs = game.res::<AmbulanceDefs>().clone();
    // the one off the road has been lying there nearly the whole time already
    game.get_mut::<Corpse>(off_road).age = defs.fade_after - 0.2;
    game.seconds(0.1);
    assert!(!gone(&game, off_road), "gone too soon");
    assert!(game.until(0.2 + defs.fade_time, |g| gone(g, off_road)), "still there after {} s", defs.fade_after + defs.fade_time);

    let loaded = game.until(8.0, |g| matches!(g.get::<Ambulance>(amb).job, Job::Load(_)));
    assert!(loaded, "never stopped to load; at {}", game.get::<Car>(amb).pos);
    let c = game.get::<Car>(amb);
    assert!(c.vel.length() < 0.1 && c.pos.xz().distance(Vec2::new(10.5, 3.6)) < defs.reach, "stopped at {}", c.pos);
    assert!(game.get::<Lamps>(amb).brake && !game.get::<Lamps>(cop_car).brake, "brake lights: on while it waits, off on an empty car");
    assert!(game.until(defs.fade_time + 0.1, |g| close.iter().all(|&b| gone(g, b))), "the bodies are still there");
    game.frame();
    assert!(game.get::<Police>(cop_car).out && !game.has::<crate::common::Driver>(cop_car), "a new crew out of nowhere");
    assert!(game.until(defs.load_time, |g| g.get::<Ambulance>(amb).job == Job::Leave), "doesn't drive off");
    let at = game.get::<Car>(amb).pos;
    game.seconds(0.3);
    assert!(game.get::<Car>(amb).pos.distance(at) > 0.1, "loaded but not moving");

    // pulled out of it: no job, nowhere to go
    let c = game.get::<Car>(amb);
    let side = right(c.heading) * (c.half.y + 0.1);
    game.place(c.pos - Vec3::new(side.x, 0.0, side.y));
    game.tap(KeyCode::KeyE);
    assert!(!game.has::<CarAi>(amb), "nobody pulled out");
    assert_eq!(game.get::<Ambulance>(amb).job, Job::Idle, "still on the job");
}

/// No ambulance about: a new one comes in where the road enters the simulated area (x -16..32
/// round the player at x 5), out of view, facing the body, and drives off out of the area
/// with it. The player going off: it waits with the body, or hands a body still near over to
/// another one.
#[test]
fn a_new_ambulance_comes_in_from_the_edge_and_leaves_by_it() {
    let mut game = Game::build(maps::strip(60), SpawnSettings::none(), |app| {
        app.add_plugins((AmbulancePlugin, crate::sim_area::SimAreaPlugin));
    });
    game.res_mut::<AmbulanceDefs>().dispatch_after = 0.0;
    game.res_mut::<AmbulanceDefs>().load_time = 0.3;
    game.place(Vec3::new(5.5, 1.0, 0.5));
    let b = body(&mut game, 29.5, 1.4);
    assert!(game.until(0.1, |g| !g.all::<Ambulance>().is_empty()), "nobody sent");
    let amb = game.all::<Ambulance>()[0];
    let c = game.get::<Car>(amb);
    assert!(c.pos.xz().distance(Vec2::new(31.5, 2.31)) < 0.01 && (c.heading - 3.0 * EAST).abs() < 1e-3, "came in at {} facing {}", c.pos, c.heading);
    let near = game.player_pos();
    game.place(Vec3::new(56.5, 1.0, 0.5));
    game.frames(3);
    assert_eq!(game.all::<Ambulance>(), [amb], "gone with the player, or another one sent");
    game.place(near);
    game.frames(2);
    assert_eq!(game.get::<Ambulance>(amb).job, Job::Fetch(b), "doesn't go on when the player is back");
    // out of the area while the body is in it
    game.get_mut::<Car>(amb).pos.x = 34.5;
    game.frames(4);
    assert!(gone(&game, amb), "still there out of the area");
    let amb = game.all::<Ambulance>()[0];
    assert_eq!(game.get::<Ambulance>(amb).job, Job::Fetch(b), "the body wasn't handed over");
    // westbound: the body is on its right, on the north sidewalk
    assert!(game.until(6.0, |g| gone(g, b)), "the body is still there");
    // the way it faces the road ends (at x = 0): round there and out east
    assert!(game.until(0.5, |g| g.get::<Ambulance>(amb).job == Job::Leave), "doesn't drive off");
    assert_eq!(game.get::<CarAi>(amb).dest.as_ref().map(|d| d.cell), Some(IVec3::new(32, 0, 2)));
    // (not driving all the way there:) past the edge it's gone
    game.get_mut::<Car>(amb).pos.x = 32.5;
    assert!(game.until(0.1, |g| gone(g, amb)), "still there out of the area");
}

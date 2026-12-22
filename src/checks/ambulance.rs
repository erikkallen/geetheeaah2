//! Ambulances: fetching bodies, taking several at once, bodies fading by themselves, stolen ones.

use super::*;
use crate::ambulance::{Ambulance, AmbulanceDefs, AmbulancePlugin, Corpse, Job, spawn_ambulance};
use crate::common::{Car, Health, right};
use crate::traffic::CarAi;

const EAST: f32 = std::f32::consts::FRAC_PI_2;

/// The strip (road at z = 2) with ambulances, sent at once for a body.
fn game() -> Game {
    let mut game = Game::build(maps::strip(24), SpawnSettings::none(), |app| {
        app.add_plugins(AmbulancePlugin);
    });
    game.res_mut::<AmbulanceDefs>().dispatch_after = 0.0;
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
/// ones lying next to it; one that died later further down the road stays for another trip.
#[test]
fn an_ambulance_takes_the_bodies_close_together_in_one_trip() {
    let mut game = game();
    let amb = ambulance(&mut game, 2.0);
    let close = [body(&mut game, 10.5, 3.6), body(&mut game, 11.6, 3.8), body(&mut game, 10.2, 0.6)];
    // one body a frame is looked at (the one off the road gets none)
    assert!(game.until(0.1, |g| matches!(g.get::<Ambulance>(amb).job, Job::Fetch(_))), "not sent: {:?}", game.get::<Ambulance>(amb).job);
    assert!(close.iter().all(|&b| game.has::<Corpse>(b)), "the dead aren't bodies");
    let far = body(&mut game, 21.5, 3.6);
    let loaded = game.until(6.0, |g| matches!(g.get::<Ambulance>(amb).job, Job::Load(_)));
    assert!(loaded, "never stopped to load; at {}", game.get::<Car>(amb).pos);
    let c = game.get::<Car>(amb);
    assert!(c.vel.length() < 0.1 && c.pos.xz().distance(Vec2::new(10.5, 3.6)) < 1.6, "stopped at {}", c.pos);
    assert!(game.until(1.5, |g| close.iter().all(|&b| gone(g, b))), "the bodies are still there");
    assert!(!gone(&game, far), "took one 10 cells off too");
    assert!(game.until(2.0, |g| g.get::<Ambulance>(amb).job == Job::Leave), "doesn't drive off");
    let at = game.get::<Car>(amb).pos;
    game.seconds(0.5);
    assert!(game.get::<Car>(amb).pos.distance(at) > 0.3, "loaded but not moving");
}

/// A body too far from any road: nobody comes; after `fade_after` it fades away by itself.
#[test]
fn a_body_no_ambulance_reaches_fades_away() {
    let mut game = game();
    let amb = ambulance(&mut game, 2.0);
    let b = body(&mut game, 12.5, 0.4);
    game.frames(2);
    let defs = game.res::<AmbulanceDefs>().clone();
    // lying there nearly the whole time already
    game.get_mut::<Corpse>(b).age = defs.fade_after - 0.2;
    game.seconds(0.1);
    assert!(!gone(&game, b), "gone too soon");
    assert_eq!(game.get::<Ambulance>(amb).job, Job::Idle, "sent for a body off the road");
    assert!(game.until(0.2 + defs.fade_time + 0.1, |g| gone(g, b)), "still there after {} s", defs.fade_after + defs.fade_time);
}

/// Pulled out of a fetching ambulance, the driver's job is over: no more destination.
#[test]
fn a_stolen_ambulance_stops_its_job() {
    let mut game = game();
    let amb = ambulance(&mut game, 6.0);
    body(&mut game, 16.5, 3.6);
    game.frames(3);
    assert!(matches!(game.get::<Ambulance>(amb).job, Job::Fetch(_)), "not sent");
    let c = game.get::<Car>(amb);
    let side = right(c.heading) * (c.half.y + 0.1);
    let door = c.pos - Vec3::new(side.x, 0.0, side.y);
    game.place(door);
    game.tap(KeyCode::KeyE);
    assert!(!game.has::<CarAi>(amb), "nobody pulled out");
    assert_eq!(game.get::<Ambulance>(amb).job, Job::Idle, "still on the job");
}

/// No ambulance about: a new one comes in where the road enters the simulated area (x -16..32
/// round the player at x 5), out of view, facing the body, and drives off out of the area
/// with it.
#[test]
fn a_new_ambulance_comes_in_from_the_edge_and_leaves_by_it() {
    let mut game = Game::build(maps::strip(60), SpawnSettings::none(), |app| {
        app.add_plugins((AmbulancePlugin, crate::sim_area::SimAreaPlugin));
    });
    game.res_mut::<AmbulanceDefs>().dispatch_after = 0.0;
    game.place(Vec3::new(5.5, 1.0, 0.5));
    let b = body(&mut game, 27.5, 1.4);
    assert!(game.until(0.1, |g| !g.all::<Ambulance>().is_empty()), "nobody sent");
    let amb = game.all::<Ambulance>()[0];
    let c = game.get::<Car>(amb);
    assert!(c.pos.xz().distance(Vec2::new(31.5, 2.31)) < 0.01 && (c.heading - 3.0 * EAST).abs() < 1e-3, "came in at {} facing {}", c.pos, c.heading);
    // westbound: the body is on its right, on the north sidewalk
    assert!(game.until(4.0, |g| gone(g, b)), "the body is still there");
    // the way it faces the road ends (at x = 0): round there and out east
    assert!(game.until(2.5, |g| g.get::<Ambulance>(amb).job == Job::Leave), "doesn't drive off");
    assert_eq!(game.get::<CarAi>(amb).dest.as_ref().map(|d| d.cell), Some(IVec3::new(32, 0, 2)));
    // (not driving all the way there:) past the edge it's gone
    game.get_mut::<Car>(amb).pos.x = 32.5;
    assert!(game.until(0.1, |g| gone(g, amb)), "still there out of the area");
}

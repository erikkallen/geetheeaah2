//! Traffic around the player (traffic.rs `keep_traffic`, sim_area.rs) and how well it flows.

use super::*;
use crate::common::{Car, forward};
use crate::sim_area::{Frozen, SimAreaPlugin};
use crate::traffic::{CarAi, TrafficDefs};

/// `size` cells square: roads every 8 cells (x or z = 4 mod 8), sidewalk in between.
fn grid(size: i32) -> Map {
    let mut map = maps::ground(size, size);
    for a in (4..size).step_by(8) {
        maps::paint(&mut map, a..a + 1, 0..size, Surface::Road);
        maps::paint(&mut map, 0..size, a..a + 1, Surface::Road);
    }
    map
}

/// Play on `map` with traffic kept at `target` (and nothing else random).
fn traffic(map: Map, target: usize) -> Game {
    Game::build(map, SpawnSettings { traffic: true, ..SpawnSettings::none() }, |app| {
        app.add_plugins(SimAreaPlugin);
        app.world_mut().resource_mut::<TrafficDefs>().target = target;
    })
}

/// (in the area, in all) AI cars.
fn count(game: &mut Game) -> (usize, usize) {
    let all: Vec<bool> = game.world().query_filtered::<Has<Frozen>, With<CarAi>>().iter(game.app.world()).collect();
    (all.iter().filter(|&&f| !f).count(), all.len())
}

fn cars(game: &mut Game) -> Vec<(Entity, Vec3, f32)> {
    game.world().query::<(Entity, &Car)>().iter(game.app.world()).map(|(e, c)| (e, c.pos, c.heading)).collect()
}

#[test]
fn traffic_follows_the_player_across_a_big_map() {
    const TARGET: usize = 8;
    // 6 x 6 chunks
    let mut game = traffic(grid(96), TARGET);
    let unseen = game.res::<TrafficDefs>().unseen;
    let mut at = Vec3::new(8.5, 1.0, 8.5);
    game.place(at);
    // the area filled when play started, around the middle of the map
    let mut before = cars(&mut game);
    // a chunk each way at a time, like a very fast car; the first hop fills the area
    for hop in 0..6 {
        game.frames(3);
        let (here, all) = count(&mut game);
        assert!(here >= TARGET - 1, "hop {hop}: {here} in the area");
        assert!(all <= TARGET + TARGET / 2, "hop {hop}: {all} in all, the ones left behind should be reused");
        for (e, pos, heading) in cars(&mut game) {
            let was = before.iter().find(|b| b.0 == e);
            if was.is_none_or(|w| w.1.distance(pos) > 2.0) {
                let to_player = (at - pos).xz();
                assert!(to_player.length() >= unseen, "hop {hop}: a car came into view at {pos}");
                assert!(forward(heading).dot(to_player) > -0.01, "hop {hop}: a car at {pos} faces out, heading {heading}");
            }
        }
        before = cars(&mut game);
        at += Vec3::new(16.0, 0.0, 16.0);
        game.place(at);
    }
}

#[test]
fn no_traffic_when_spawn_settings_say_none() {
    let mut game = Game::build(grid(48), SpawnSettings::none(), |app| {
        app.add_plugins(SimAreaPlugin);
    });
    game.frames(5);
    assert_eq!(count(&mut game), (0, 0));
}

#[test]
fn protected_cars_are_never_recycled() {
    // the player in the corner chunk of 6 x 6; everything else far off in the opposite corner
    // nothing kept while the player is in the middle (else what fills the area there is spare too)
    let mut game = traffic(grid(96), 0);
    game.place(Vec3::new(8.5, 1.0, 8.5));
    game.res_mut::<TrafficDefs>().target = 1;
    let lane = |x: f32| Vec3::new(x, 1.0, 84.69);
    let east = std::f32::consts::FRAC_PI_2;
    let plain = game.car("car_red", lane(70.5), east, false);
    let parked = game.car("car_red", lane(72.5), east, true);
    let police = game.car("police_car", lane(74.5), east, false);
    let ambulance = game.car("ambulance", lane(76.5), east, false);
    let mission = game.car("car_yellow", lane(78.5), east, false);
    let heading = game.car("car_blue", lane(80.5), east, false);
    game.world().entity_mut(police).insert(crate::police::Police::default());
    game.world().entity_mut(ambulance).insert(crate::ambulance::Ambulance::default());
    let mut missions = crate::missions::Missions::default();
    missions.run = Some(crate::missions::Run { car: Some((mission, 0)), ..default() });
    game.app.insert_resource(missions);
    let map = game.res::<crate::editor::MapRes>().map.clone();
    let cell = IVec3::new(90, 0, 84);
    game.get_mut::<CarAi>(heading).dest = Some(crate::traffic::Destination::new(&map, cell, |_| true));
    let kept = [parked, police, ambulance, mission, heading];
    let start: Vec<Vec3> = kept.iter().map(|&e| game.get::<Car>(e).pos).collect();
    game.frames(4);
    assert!(game.get::<Car>(plain).pos.distance(lane(70.5)) > 20.0, "plain traffic is reused: at {}", game.get::<Car>(plain).pos);
    for (i, &e) in kept.iter().enumerate() {
        // (police.rs takes a patrol left out of the area away, and the mission car is always
        // simulated: gone or driving on is fine, moved away is not)
        let now = game.app.world().get::<Car>(e).map(|c| c.pos);
        assert!(now.is_none_or(|p| p.distance(start[i]) < 0.5), "car {i} of {kept:?} was moved to {now:?}");
    }
}

/// Congestion: 56 AI cars on a 4 x 4 grid of crossings for 30 s; how many ever stand still for
/// more than 3 s, and the seconds stood in such stops. A measurement more than a check (about
/// 2,000 M instructions): `cargo test congestion -- --ignored --nocapture`.
#[test]
#[ignore]
fn congestion() {
    let mut game = Game::new(grid(33));
    game.place(Vec3::new(0.5, 1.0, 0.5));
    let roads = [4, 12, 20, 28];
    let mut cars = Vec::new();
    for (i, &a) in roads.iter().enumerate() {
        for (j, &b) in [6, 10, 14, 18, 22, 26, 30].iter().enumerate() {
            // northbound or southbound on x = a, eastbound or westbound on z = a; right-hand lane
            let (n, e) = ((i + j) % 2 == 0, (i + j) % 2 == 1);
            let (heading, x) = if n { (0.0, a as f32 + 0.69) } else { (std::f32::consts::PI, a as f32 + 0.31) };
            cars.push(game.car("car_red", Vec3::new(x, 1.0, b as f32 + 0.5), heading, false));
            let (heading, z) = if e { (std::f32::consts::FRAC_PI_2, a as f32 + 0.69) } else { (-std::f32::consts::FRAC_PI_2, a as f32 + 0.31) };
            cars.push(game.car("car_blue", Vec3::new(b as f32 + 0.5, 1.0, z), heading, false));
        }
    }
    let (mut still, mut jammed, mut long_stops) = (vec![0.0f32; cars.len()], vec![false; cars.len()], 0.0);
    let mut was: Vec<Vec3> = cars.iter().map(|&e| game.get::<Car>(e).pos).collect();
    let mut travelled = 0.0;
    for _ in 0..(30.0 / DT) as usize {
        game.frame();
        for (i, &e) in cars.iter().enumerate() {
            let p = game.get::<Car>(e).pos;
            let moved = p.distance(was[i]);
            (travelled, was[i]) = (travelled + moved, p);
            still[i] = if moved < 0.05 * DT { still[i] + DT } else { 0.0 };
            if still[i] > 3.0 {
                jammed[i] = true;
                long_stops += DT;
            }
        }
    }
    let n = jammed.iter().filter(|&&j| j).count();
    println!("congestion: {n} of {} cars stood still > 3 s, {long_stops:.0} s in such stops; mean speed {:.2}", cars.len(), travelled / 30.0 / cars.len() as f32);
}

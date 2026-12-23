//! Road blocks (roadblocks.rs): when they appear, what they do to a car, and that they go.

use super::*;
use crate::common::{Car, Health, Wanted};
use crate::police::{Officer, Police};
use crate::roadblocks::{Barrier, BlockCar, RoadBlockDefs, RoadBlocks, StandBy};
use std::f32::consts::FRAC_PI_2;

fn at(game: &mut Game) -> Vec<Vec2> {
    let mut at: Vec<Vec2> = game.all::<Barrier>().into_iter().map(|e| game.get::<Barrier>(e).at).collect();
    at.sort_by(|a, b| a.y.total_cmp(&b.y));
    at
}

/// Driving east on a long road, wanted by police who see them (a police car right behind).
fn chased(level: u32) -> (Game, Entity) {
    let mut game = Game::build(maps::strip(60), SpawnSettings::none(), |app| {
        app.add_plugins(crate::roadblocks::RoadBlocksPlugin);
    });
    let car = game.car("car_red", Vec3::new(3.5, 1.0, 2.69), FRAC_PI_2, true);
    game.drive(Some(car));
    game.get_mut::<Car>(car).vel = Vec2::X;
    game.res_mut::<Wanted>().level = level;
    game.res_mut::<RoadBlocks>().wait = 0.0;
    (game, car)
}

/// Runs until a road block stands. No police cars but its own meanwhile: on this map they can only
/// come from beyond it, and then there is none.
fn appears(game: &mut Game, car: Entity) -> bool {
    game.until(1.0, |g| {
        for e in g.all::<Police>() {
            if !g.has::<BlockCar>(e) {
                g.world().despawn(e);
            }
        }
        (g.get_mut::<Car>(car).pos.x, g.get_mut::<Car>(car).vel) = (3.5, Vec2::X);
        !at(g).is_empty()
    })
}

#[test]
fn a_road_block_ahead_from_three_stars_slows_you_down() {
    let (mut game, car) = chased(2);
    assert!(!appears(&mut game, car), "at two stars");
    game.res_mut::<Wanted>().level = 3;
    assert!(appears(&mut game, car), "none at three stars");
    game.frame(); // the police see their officers are out
    let row = at(&mut game);
    let defs = game.res::<RoadBlockDefs>().clone();
    let me = game.get::<Car>(car).pos;
    assert_eq!(row.len(), 4, "one road block");
    let x = row[0].x;
    assert!(row.iter().all(|b| b.x == x) && x - me.x >= defs.unseen, "{row:?}: a row out of view ahead of {me}");
    assert!((row[0].y - 2.125).abs() < 1e-3 && (row[3].y - 2.875).abs() < 1e-3, "{row:?}: from side to side");
    let (cars, officers) = (game.all::<BlockCar>(), game.all::<StandBy>());
    assert_eq!((cars.len(), officers.len()), (1, 2));
    let block = game.get::<Car>(cars[0]).pos;
    assert!(game.get::<Police>(cars[0]).out && block.x > x && block.z < 2.5, "parked behind it, on the left: {block}");

    // up to it in the right-hand lane: over goes what's in the way, half the speed is gone
    let hp = game.get::<Health>(car).hp;
    let speed = 1.7;
    (game.get_mut::<Car>(car).pos, game.get_mut::<Car>(car).vel) = (Vec3::new(x - 0.5, 1.0, 2.69), Vec2::X * speed);
    game.record::<crate::events::Knocked>();
    assert!(game.until(1.0, |g| !g.seen::<crate::events::Knocked>().is_empty()), "drove into nothing");
    game.frame();
    let slowed = game.get::<Car>(car).speed();
    assert!(slowed < speed * 0.65 && slowed > speed * 0.35, "{speed} to {slowed}");
    let left = at(&mut game).len();
    assert!((1..4).contains(&left), "{left} barriers still stand");
    assert!((hp - game.get::<Health>(car).hp - 6.0).abs() < 0.1);
    assert!(game.all::<StandBy>().is_empty(), "the officers see you");

    // far past it: everything goes, and nothing invisible stays in the road
    game.get_mut::<Car>(car).pos.x = x + 30.0;
    game.frames(2);
    assert!(at(&mut game).is_empty() && game.all::<BlockCar>().is_empty() && game.all::<Officer>().is_empty());
    assert!(game.all::<crate::damage::Debris>().is_empty());
    let map = &game.res::<crate::editor::MapRes>().map;
    assert!(map.objects.len() == 4 && map.objects.iter().all(|o| o.radius == 0.0));
    // play ends: the map is as it was
    game.res_mut::<NextState<AppState>>().set(AppState::Title);
    game.frame();
    assert!(game.res::<crate::editor::MapRes>().map.objects.is_empty());
}

#[test]
fn traffic_waits_at_a_road_block_until_it_goes() {
    let (mut game, mine) = chased(4);
    assert!(appears(&mut game, mine));
    let x = at(&mut game)[0].x;
    assert_eq!(game.all::<BlockCar>().len(), 2, "a second police car from four stars");
    game.get_mut::<Car>(mine).vel = Vec2::ZERO;
    let car = game.car("car_blue", Vec3::new(x - 1.2, 1.0, 2.69), FRAC_PI_2, false);
    game.seconds(5.0);
    let stopped = game.get::<Car>(car).pos.x;
    let n = at(&mut game).len();
    assert!(stopped < x - 0.4 && stopped > x - 1.0 && n == 4, "stopped at {stopped}, {n} barriers at {x}");
    // out of view, and the stars gone: so is the road block
    game.get_mut::<Car>(mine).pos.x = x - 13.0;
    game.res_mut::<Wanted>().level = 0;
    game.frames(2);
    assert!(at(&mut game).is_empty() && game.all::<BlockCar>().is_empty());
    game.seconds(2.0);
    assert!(game.get::<Car>(car).pos.x > x, "drives on");
}

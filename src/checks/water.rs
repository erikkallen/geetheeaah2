//! Swimming, the shark, and cars going under. Map: land x 0..5, then water x 5..9 (shallow up to
//! x = 8), and open sea without tiles from there.

use super::{Game, maps};
use crate::common::{Driving, Health, Player, Sinking, Walk, Weapon};
use crate::events::{Died, ShotFired};
use crate::map::{Map, Surface};
use crate::player::{ENTER_KEY, RUN_KEYS};
use crate::water::{Jaws, Shark, Shore, Swimming, WaterDefs};
use crate::weapons::FIRE_KEY;
use bevy::prelude::*;

fn coast() -> Map {
    let mut map = maps::ground(5, 7);
    maps::paint(&mut map, 5..9, 0..7, Surface::Water);
    map
}

#[test]
fn swims_in_shallow_water_and_walks_out() {
    let mut map = coast();
    // a post in the water is in the way of swimming too
    map.objects.push(crate::map::Object { pos: [6.0, 1.0, 5.5], angle: 0.0, sprite: "post".into(), size: [0.2, 0.2], lift: 0.0, radius: 0.1, trunk: 0.0 });
    // and a boat, bow east
    map.objects.push(crate::map::Object { pos: [6.5, 1.0, 1.5], angle: std::f32::consts::FRAC_PI_2, sprite: "boat_sail".into(), size: [0.42, 1.0], lift: 0.0, radius: 0.0, trunk: 0.0 });
    let mut game = Game::new(map);
    let me = game.player;
    game.record::<ShotFired>();
    game.place(Vec3::new(4.8, 1.0, 3.5));
    game.world().entity_mut(me).insert(Weapon { kind: "pistol".into(), ammo: 9 });
    game.press(KeyCode::KeyD);
    assert!(game.until(1.0, |g| g.has::<Swimming>(me)), "still walking at {}", game.player_pos());
    // swims at its speed, faster with the run key; no footsteps, no shooting
    let speed = |game: &mut Game| {
        let from = game.player_pos().x;
        game.seconds(0.2);
        (game.player_pos().x - from) / 0.2
    };
    let defs = game.res::<WaterDefs>().clone();
    game.press(FIRE_KEY);
    let slow = speed(&mut game);
    game.press(RUN_KEYS[0]);
    let fast = speed(&mut game);
    assert!((slow - defs.swim).abs() < 0.02 && (fast - defs.swim_fast).abs() < 0.02, "{slow} and {fast} cells/s");
    assert!(!game.get::<Walk>(me).moving && game.seen::<ShotFired>().is_empty() && game.get::<Weapon>(me).ammo == 9);
    // in shallow water: nothing comes, and the time in the deep is forgotten
    game.release(KeyCode::KeyD);
    game.get_mut::<Swimming>(me).deep = 0.1;
    game.seconds(0.2);
    assert!(game.get::<Swimming>(me).deep == 0.0 && game.all::<Shark>().is_empty() && game.get::<Health>(me).hp == game.get::<Health>(me).max);
    // round the post, not through it
    game.place(Vec3::new(5.75, 1.0, 5.5));
    game.press(KeyCode::KeyD);
    game.seconds(0.4);
    assert!(game.player_pos().x < 5.83, "through the post at {}", game.player_pos());
    game.release(KeyCode::KeyD);
    game.place(Vec3::new(5.85, 1.0, 1.5));
    game.press(KeyCode::KeyD);
    game.seconds(0.4);
    assert!((5.8..6.0).contains(&game.player_pos().x), "not stopped by the boat, at {}", game.player_pos());
    game.press(KeyCode::KeyS);
    game.seconds(0.4);
    assert!(game.player_pos().z > 1.6, "stuck to the boat at {}", game.player_pos());
    game.release(KeyCode::KeyS);
    game.release(KeyCode::KeyD);
    // back on land: walking and shooting again
    game.place(Vec3::new(5.1, 1.0, 3.5));
    game.press(KeyCode::KeyA);
    assert!(game.until(1.0, |g| !g.has::<Swimming>(me)), "never got out, at {}", game.player_pos());
    assert!(!game.has::<Sinking>(me) && game.player_pos().x < 5.0);
    game.frames(3);
    assert!(game.get::<Walk>(me).moving && !game.seen::<ShotFired>().is_empty());
}

#[test]
fn the_shark_warns_then_eats_you_in_deep_water() {
    let mut game = Game::new(coast());
    let me = game.player;
    game.record::<Died>();
    let defs = game.res::<WaterDefs>().clone();
    // out past the last tile
    game.place(Vec3::new(7.9, 1.0, 3.5));
    game.press(KeyCode::KeyD);
    assert!(game.until(2.0, |g| !g.all::<Shark>().is_empty()), "no fin at {}", game.player_pos());
    assert!((game.player_pos().x - (5.0 + defs.shallow)).abs() < 0.05);
    game.place(Vec3::new(8.9, 1.0, 3.5));
    assert!(game.until(1.0, |g| g.player_pos().x > 9.1), "stuck at the last tile");
    game.release(KeyCode::KeyD);
    // back in time: it leaves
    game.place(Vec3::new(7.0, 1.0, 3.5));
    assert!(game.until(1.0, |g| g.all::<Shark>().is_empty()) && !game.has::<Jaws>(me));
    // staying out there: eaten
    game.place(Vec3::new(8.6, 1.0, 3.5));
    game.frame();
    game.get_mut::<Swimming>(me).deep = defs.shark_after - 0.2;
    game.seconds(0.15);
    assert!(game.get::<Swimming>(me).bite.is_none(), "bitten too soon");
    assert!(game.until(1.0, |g| g.get::<Swimming>(me).bite.is_some()), "never bitten");
    assert!(game.seen::<Died>().is_empty());
    assert!(game.until(1.0, |g| *g.get::<Visibility>(me) == Visibility::Hidden) && game.all::<Jaws>().len() == 1);
    game.get_mut::<Swimming>(me).bite = Some(1.8);
    assert!(game.until(0.5, |g| !g.seen::<Died>().is_empty()), "never died");
    game.frames(2);
    assert!(!game.has::<Swimming>(me) && game.all::<Jaws>().is_empty() && game.all::<Shark>().is_empty());
    assert_eq!(*game.get::<Visibility>(me), Visibility::Inherited);
    assert_eq!(game.get::<Health>(me).hp, game.get::<Health>(me).max);
}

#[test]
fn a_car_sinks_in_three_seconds_and_you_can_get_out() {
    let mut game = Game::new(coast());
    let me = game.player;
    game.record::<Died>();
    let sink = game.res::<WaterDefs>().sink;
    assert!((2.5..3.5).contains(&sink));
    let into_the_water = |game: &mut Game| {
        let car = game.car("car_red", Vec3::new(4.9, 1.0, 3.5), std::f32::consts::FRAC_PI_2, true);
        game.get_mut::<crate::common::Car>(car).vel = Vec2::new(1.5, 0.0);
        game.drive(Some(car));
        assert!(game.until(1.0, |g| g.has::<Sinking>(car)));
        car
    };
    let car = into_the_water(&mut game);
    // nearly gone: still time to get out, and swim
    let y = game.get::<Transform>(car).translation.y;
    game.seconds(0.2);
    assert!(game.get::<Transform>(car).translation.y < y - 0.01, "not going under");
    game.get_mut::<Sinking>(car).0 = sink - 0.2;
    game.tap(ENTER_KEY);
    assert!(game.res::<Driving>().0.is_none() && game.has::<Swimming>(me));
    game.seconds(0.2);
    assert!(game.app.world().get_entity(car).is_err(), "the car is gone");
    assert!(game.seen::<Died>().is_empty() && game.get::<Player>(me).pos.x > 5.0);
    // staying in: down with it
    let car = into_the_water(&mut game);
    game.get_mut::<Sinking>(car).0 = sink - 0.2;
    game.seconds(0.1);
    assert!(game.seen::<Died>().is_empty(), "drowned too soon");
    game.seconds(0.15);
    assert_eq!(game.seen::<Died>().len(), 1);
}

#[test]
fn deep_starts_a_few_cells_off_land() {
    let shore = Shore::new(&coast()).unwrap();
    for (x, z, off) in [(5.5, 3.5, 0.5), (8.0, 3.5, 3.0), (9.25, 3.5, 4.25), (7.0, 9.0, 8f32.sqrt()), (15.0, 3.5, 6.0), (900.0, 0.0, 6.0)] {
        let d = shore.off(Vec2::new(x, z));
        assert!((d - off).abs() < 0.02, "{d} cells off at ({x}, {z}), not {off}");
    }
    assert!(Shore::new(&maps::ground(3, 3)).is_none(), "no water, nothing to do");
}

/// Moving water lies over every water tile and the open sea, on no land; foam only along the shore.
#[test]
fn waves_cover_the_water_and_foam_the_shore() {
    let map = coast();
    let (cells, sides) = crate::water::waves_count(&map);
    let tiles: Vec<_> = map.blocks.iter().filter(|(_, b)| b.surface == crate::map::Surface::Water).map(|(k, _)| (k[0], k[2])).collect();
    let land: Vec<_> = map.blocks.keys().map(|k| (k[0], k[2])).filter(|c| !tiles.contains(c)).collect();
    assert!(!tiles.is_empty() && tiles.iter().all(|c| cells.contains(c)), "still water");
    assert!(land.iter().all(|c| !cells.contains(c)), "waves on land");
    let shore: usize = cells.iter().map(|&(x, z)| [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)].iter().filter(|c| land.contains(c)).count()).sum();
    assert_eq!(sides, shore);
}

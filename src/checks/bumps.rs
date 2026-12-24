//! Cars against people on foot (bumps.rs), and the player's car against a police car.

use super::*;
use crate::common::{Car, Dead, Driver, Fallen, Health, PERSON_RADIUS, Pedestrian, Wanted};
use crate::events::{Crime, CrimeKind};
use crate::pedestrians::Down;
use crate::police::Police;

/// The car rolls north at `speed` for `secs`, whatever it hits.
fn roll(game: &mut Game, car: Entity, speed: f32, secs: f32) {
    for _ in 0..(secs * 60.0) as u32 {
        game.get_mut::<Car>(car).vel = Vec2::new(0.0, -speed);
        game.frame();
    }
}

fn apart(game: &Game, car: Entity, at: Vec3) -> bool {
    !game.get::<Car>(car).covers(at.xz(), PERSON_RADIUS - 0.02)
}

/// Nudged: pushed along unharmed; at a middling speed: on the ground, hurt, alive, out of the
/// car's path; fast: dead. The police mind the last two.
#[test]
fn a_car_nudges_floors_or_kills_a_pedestrian() {
    let mut game = Game::new(maps::ground(8, 24));
    game.record::<Crime>();
    for (speed, crime) in [(0.3, None), (0.9, Some(CrimeKind::Assault)), (2.0, Some(CrimeKind::RunOver))] {
        let car = game.car("car_red", Vec3::new(4.5, 1.0, 20.5), 0.0, true);
        let from = Vec3::new(4.5, 1.0, 20.5 - 0.235 - 0.12);
        let ped = game.pedestrian(from);
        game.drive(Some(car));
        game.frame();
        game.get_mut::<Pedestrian>(ped).turn_in = 100.0;
        let seen = game.seen::<Crime>().len();
        roll(&mut game, car, speed, 1.0);
        let (at, h) = (game.get::<Pedestrian>(ped).pos, *game.get::<Health>(ped));
        match crime {
            None => assert!(h.hp == h.max && !game.has::<Down>(ped) && apart(&game, car, at), "nudged: {h:?} at {at}"),
            Some(CrimeKind::Assault) => assert!(h.hp < h.max && h.hp > 0.0 && game.has::<Down>(ped) && apart(&game, car, at), "floored: {h:?} at {at}"),
            _ => assert!(game.has::<Dead>(ped), "run over: {h:?}"),
        }
        assert_eq!(game.seen::<Crime>()[seen..].iter().map(|c| c.kind).collect::<Vec<_>>(), Vec::from_iter(crime), "at {speed}");
        game.drive(None);
        game.world().entity_mut(car).despawn();
        game.world().entity_mut(ped).despawn();
    }
}

/// A car rolling into the player pushes them on ahead, never over them; a harder knock has them
/// on the ground for a second, not walking; then they're up. A parked car does nothing.
#[test]
fn a_car_pushes_the_player_or_knocks_them_over() {
    let mut game = Game::new(maps::ground(8, 24));
    let p = game.player;
    let car = game.car("car_red", Vec3::new(4.5, 1.0, 20.5), 0.0, true);
    let from = Vec3::new(4.5, 1.0, 20.5 - 0.235 - 0.12);
    game.place(from);
    // walking into it all the while
    game.press(KeyCode::KeyS);
    for _ in 0..90 {
        roll(&mut game, car, 0.4, 1.0 / 60.0);
        assert!(apart(&game, car, game.player_pos()), "in the car at {}", game.player_pos());
    }
    assert!(game.player_pos().z < from.z - 0.3 && !game.has::<Fallen>(p), "pushed along: {}", game.player_pos());

    game.release(KeyCode::KeyS);
    let at = game.get::<Car>(car).pos;
    game.place(at - Vec3::Z * (0.235 + 0.12));
    game.press(KeyCode::KeyA);
    roll(&mut game, car, 1.5, 0.3);
    assert!(game.has::<Fallen>(p), "not knocked over");
    game.get_mut::<Car>(car).vel = Vec2::ZERO;
    game.seconds(0.4);
    let lying = game.player_pos();
    game.seconds(0.2);
    assert!(game.player_pos().distance(lying) < 0.05, "walks lying down");
    assert!(apart(&game, car, lying), "under the car: {lying}");
    assert!(game.until(0.5, |g| !g.has::<Fallen>(p)), "stays down");
    game.seconds(0.3);
    assert!(game.player_pos().x < lying.x - 0.1, "up and walking");
}

/// Driving into a police car: wanted, but no more than you were; touching its bumper isn't.
#[test]
fn ramming_a_police_car_is_a_crime() {
    let mut game = Game::new(maps::ground(8, 24));
    let cop = game.car("police_car", Vec3::new(4.5, 1.0, 12.5), 0.0, true);
    game.world().entity_mut(cop).insert((Police::default(), Driver));
    for (speed, before, after) in [(0.2, 0, 0), (1.5, 0, 1), (1.5, 3, 3)] {
        game.get_mut::<Car>(cop).pos = Vec3::new(4.5, 1.0, 12.5);
        let car = game.car("car_red", Vec3::new(4.5, 1.0, 12.5 + 0.5), 0.0, true);
        game.drive(Some(car));
        game.res_mut::<Wanted>().level = before;
        roll(&mut game, car, speed, 0.25);
        assert_eq!(game.res::<Wanted>().level, after, "at {speed} with {before} stars");
        game.drive(None);
        game.world().entity_mut(car).despawn();
    }
}

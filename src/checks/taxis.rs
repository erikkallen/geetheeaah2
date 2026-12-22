//! Taxi fares: duty on, a fare waves, gets in, is driven to the marker and pays.

use super::*;
use crate::common::{Car, Money, Pedestrian, Rng};
use crate::missions::{Guidance, Missions, StepKind};
use crate::taxis::{DUTY_KEY, Duty, Taxi, TaxiDefs};

fn taxi_game() -> Game {
    let mut game = Game::build(maps::strip(80), SpawnSettings::none(), |app| {
        app.init_resource::<crate::character::PlayerLook>().add_plugins((crate::missions::MissionsPlugin, crate::dialog::DialogPlugin, crate::taxis::TaxisPlugin));
    });
    game.res_mut::<Rng>().0 = 7;
    game.res_mut::<TaxiDefs>().next_fare = 0.1; // no waiting between fares
    game
}

/// Puts the car, standing still, on the road beside `at`.
fn stop_at(game: &mut Game, car: Entity, at: Vec3) {
    let mut c = game.get_mut::<Car>(car);
    (c.pos, c.vel) = (Vec3::new(at.x, 1.0, 2.5), Vec2::ZERO);
}

#[test]
fn a_whole_fare() {
    let mut game = taxi_game();
    let east = std::f32::consts::FRAC_PI_2;
    let taxi = game.car("car_yellow", Vec3::new(5.5, 1.0, 2.69), east, true);
    let other = game.car("car_red", Vec3::new(5.5, 1.0, 2.31), -east, true);
    game.frames(2);
    assert!(game.has::<Taxi>(taxi) && !game.has::<Taxi>(other));
    assert!(game.has::<Children>(taxi), "no roof sign");

    // duty only in a taxi you drive
    game.drive(Some(other));
    game.tap(DUTY_KEY);
    assert!(!game.res::<Duty>().on);
    game.drive(Some(taxi));
    game.tap(DUTY_KEY);
    game.frames(2);
    let (fare, at, _) = game.res::<Duty>().fare.expect("nobody waves");
    assert_eq!(game.res::<Guidance>().objective, "Pick up the fare");
    assert!(game.res::<Guidance>().target.is_some_and(|t| t.distance(at) < 0.01));

    // they wait where they are while you drive up and stop beside them
    game.frames(10);
    assert_eq!(game.get::<Pedestrian>(fare).pos, at);
    stop_at(&mut game, taxi, at);
    assert!(game.until(0.5, |g| g.res::<Duty>().aboard), "they don't get in");
    game.frames(1);
    assert!(game.world().get_entity(fare).is_err(), "still on the sidewalk");
    assert!(game.res::<Guidance>().objective.starts_with("Take the fare to the marker"), "{}", game.res::<Guidance>().objective);

    // to the marker: paid by distance, plus the seconds left
    let m = game.res::<Missions>().made.clone().unwrap();
    let StepKind::DropOff { at: dest, .. } = m.steps[1].kind else { panic!() };
    let dest = Vec3::from(dest);
    let left = game.res::<Missions>().run.as_ref().unwrap().time_left.unwrap();
    let money = game.res::<Money>().0;
    stop_at(&mut game, taxi, dest);
    assert!(game.until(0.5, |g| g.res::<Missions>().run.is_none()), "not delivered");
    let paid = game.res::<Money>().0 - money;
    let tip = (game.res::<TaxiDefs>().per_second * left).round() as u32;
    assert!(paid > m.steps[1].reward && paid <= m.steps[1].reward + tip, "paid {paid}, fare {} + up to {tip}", m.steps[1].reward);
    assert_eq!(game.res::<Guidance>().banner.as_ref().map(|b| b.0), Some(true));
    game.frames(2);
    let out = game.all::<Pedestrian>();
    assert_eq!(out.len(), 1);
    assert!(game.get::<Pedestrian>(out[0]).pos.distance(dest) < 1.0, "they get out at the marker");
    assert_eq!(game.res::<Missions>().done, vec![0; game.res::<Missions>().done.len()], "a fare is no story mission");

    // the next one waves; C ends duty and the fare
    assert!(game.until(0.5, |g| g.res::<Duty>().fare.is_some()), "no next fare");
    game.tap(DUTY_KEY);
    assert!(!game.res::<Duty>().on && game.res::<Missions>().run.is_none());
}

#[test]
fn getting_out_fails_the_fare_and_the_fare_gets_out_too() {
    let mut game = taxi_game();
    let taxi = game.car("car_yellow", Vec3::new(5.5, 1.0, 2.69), std::f32::consts::FRAC_PI_2, true);
    game.frames(2);
    game.drive(Some(taxi));
    game.tap(DUTY_KEY);
    game.frames(2);
    let (_, at, _) = game.res::<Duty>().fare.unwrap();
    stop_at(&mut game, taxi, at);
    assert!(game.until(0.5, |g| g.res::<Duty>().aboard));
    game.drive(None);
    game.frames(3);
    assert_eq!(game.res::<Guidance>().banner, Some((false, "You left the taxi".into())));
    assert!(!game.res::<Duty>().on && game.res::<Duty>().fare.is_none());
    assert_eq!(game.all::<Pedestrian>().len(), 1, "the fare stays in the car");
}

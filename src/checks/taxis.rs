//! Taxi fares (assets/missions/taxi.luau): duty on, a fare waves, gets in, is driven to the
//! marker and pays; then the next one.

use super::*;
use crate::common::{Car, Money, Pedestrian, Rng, Walk};
use crate::missions::{Guidance, Missions, Waiting};
use crate::taxis::{DUTY_KEY, Duty, Taxi};

pub fn mission_game(map: Map) -> Game {
    let mut game = Game::build(map, SpawnSettings::none(), |app| {
        app.init_resource::<crate::character::PlayerLook>().add_plugins((crate::missions::MissionsPlugin, crate::guards::GuardsPlugin, crate::dialog::DialogPlugin, crate::taxis::TaxisPlugin));
    });
    game.res_mut::<Rng>().0 = 7;
    game
}

/// Puts the car, standing still, on the road beside `at`.
fn stop_at(game: &mut Game, car: Entity, at: Vec3) {
    let mut c = game.get_mut::<Car>(car);
    (c.pos, c.vel) = (Vec3::new(at.x, 1.0, 2.5), Vec2::ZERO);
}

fn on(game: &Game) -> bool {
    game.res::<Missions>().run.is_some()
}

/// The person waving for the taxi, and where.
fn waving(game: &mut Game) -> Option<(Entity, Vec3)> {
    let e = game.world().query_filtered::<Entity, With<Waiting>>().iter(game.app.world()).next()?;
    Some((e, game.get::<Pedestrian>(e).pos))
}

fn aboard(game: &Game) -> u32 {
    game.res::<Missions>().run.as_ref().map_or(0, |r| r.passengers)
}

#[test]
fn a_whole_fare() {
    let mut game = mission_game(maps::strip(80));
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
    let (fare, at) = waving(&mut game).expect("nobody waves");
    assert_eq!(game.res::<Guidance>().objective, "Pick up the fare");
    assert!(game.res::<Guidance>().target.is_some_and(|t| t.distance(at) < 0.01));

    // they wait where they are while you drive up and stop beside them
    game.frames(10);
    assert_eq!(game.get::<Pedestrian>(fare).pos, at);
    // stopped beside them they walk over; driven off, they go back to the kerb
    stop_at(&mut game, taxi, at);
    game.frames(12);
    let there = |g: &Game| g.get::<Pedestrian>(fare).pos.xz().distance(at.xz());
    assert!(there(&game) > 0.1 && aboard(&game) == 0 && game.get::<Walk>(fare).moving, "they don't walk to the taxi");
    stop_at(&mut game, taxi, at + Vec3::X * 5.0);
    assert!(game.until(0.5, |g| there(g) == 0.0) && aboard(&game) == 0, "they don't go back");
    stop_at(&mut game, taxi, at);
    assert!(game.until(1.0, |g| aboard(g) == 1), "they don't get in");
    game.frames(1);
    assert!(game.world().get_entity(fare).is_err(), "still on the sidewalk");
    assert!(game.res::<Guidance>().objective.starts_with("Take the fare to the marker"), "{}", game.res::<Guidance>().objective);

    // to the marker: paid by distance, plus the seconds left
    let dest = game.res::<Guidance>().target.expect("no marker");
    let cells = (dest.x - at.x).abs().round();
    let left = game.res::<Missions>().run.as_ref().unwrap().time_left.unwrap();
    let money = game.res::<Money>().0;
    stop_at(&mut game, taxi, dest);
    assert!(game.until(0.5, |g| g.res::<Guidance>().banner.is_some()), "not delivered");
    let paid = (game.res::<Money>().0 - money) as f32;
    // taxis.json: 20 + 4 a cell, 2 a second left
    let fare_pay = 20.0 + 4.0 * cells;
    assert!(paid > fare_pay && paid <= fare_pay + 2.0 * left + 1.0, "paid {paid}, fare {fare_pay} + up to {left} s");
    assert_eq!(game.res::<Guidance>().banner.as_ref().map(|b| b.0), Some(true));
    game.frames(2);
    let out = game.all::<Pedestrian>();
    assert_eq!(out.len(), 1);
    assert!(game.get::<Pedestrian>(out[0]).pos.distance(dest) < 1.0, "they get out at the marker");
    assert_eq!(game.res::<Missions>().done, vec![0; game.res::<Missions>().done.len()], "a fare is no story mission");

    // the next one waves (taxis.json: 2 s on); C ends duty and the fare
    assert!(game.until(2.5, |g| waving(g).is_some()), "no next fare");
    game.tap(DUTY_KEY);
    assert!(!game.res::<Duty>().on && !on(&game));
    assert!(waving(&mut game).is_none(), "the fare stops waving");
}

#[test]
fn a_dead_fare_fails_the_next_waves_and_getting_out_ends_duty() {
    let mut game = mission_game(maps::strip(80));
    let taxi = game.car("car_yellow", Vec3::new(5.5, 1.0, 2.69), std::f32::consts::FRAC_PI_2, true);
    game.frames(2);
    game.drive(Some(taxi));
    game.tap(DUTY_KEY);
    game.frames(2);
    // the fare dies while waving: failed, but still on duty and the next one waves
    let (fare, _) = waving(&mut game).unwrap();
    game.world().entity_mut(fare).insert(crate::common::Dead);
    assert!(game.until(0.2, |g| g.res::<Guidance>().banner.is_some()));
    assert_eq!(game.res_mut::<Guidance>().banner.take(), Some((false, "The fare is dead".into())));
    assert!(game.until(0.2, |g| waving(g).is_some_and(|w| w.0 != fare)) && game.res::<Duty>().on, "no next fare");
    // picked up, then out of the taxi: failed, off duty, and the fare gets out too
    let (_, at) = waving(&mut game).unwrap();
    stop_at(&mut game, taxi, at);
    assert!(game.until(1.0, |g| aboard(g) == 1));
    let people = game.all::<Pedestrian>().len();
    game.drive(None);
    game.frames(3);
    assert_eq!(game.res::<Guidance>().banner, Some((false, "You left the taxi".into())));
    assert!(!game.res::<Duty>().on && !on(&game));
    assert_eq!(game.all::<Pedestrian>().len(), people + 1, "the fare gets out of the car");
}

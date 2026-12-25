//! The police: turning up, busting, shooting, witnesses, losing them.

use super::*;
use crate::common::{Car, Driver, Health, RespawnPoint, Wanted};
use crate::events::{Crime, CrimeKind, ShotFired};
use crate::police::{DeskOfficer, Officer, Police, set_unseen};
use crate::traffic::CarAi;

/// A police car with its crew in it, standing still.
fn police_car(game: &mut Game, pos: Vec3, angle: f32) -> Entity {
    let car = game.car("police_car", pos, angle, true);
    game.world().entity_mut(car).insert((Police::default(), Driver));
    car
}

fn nearest_police(game: &mut Game) -> f32 {
    let p = game.player_pos();
    let cars = game.all::<Police>();
    cars.iter().map(|&c| game.get::<Car>(c).pos.xz().distance(p.xz())).fold(f32::INFINITY, f32::min)
}

/// was `police`: wanted 2, standing on the sidewalk: police cars turn up, from the road in
/// front of the police station (the building, with a room and its door onto the road), and drive up.
/// Not wanted any more, they head back there and patrol on. An officer stands at the desk.
#[test]
fn wanted_brings_police_cars() {
    let mut map = maps::plain();
    map.blocks.remove(&[25, 1, 14]);
    map.blocks.remove(&[25, 1, 15]);
    let desk = Vec3::new(25.5, 1.0, 14.5);
    map.objects.push(crate::map::Object { pos: desk.into(), angle: 0.0, sprite: crate::police::STATION_SIGN.into(), size: [0.4, 0.4], lift: 0.0, radius: 0.0, trunk: 0.0 });
    let mut game = Game::new(map);
    // the station just out of view
    game.place(Vec3::new(14.5, 1.0, 15.5));
    game.res_mut::<Wanted>().level = 2;
    game.until(1.0, |g| !g.all::<Police>().is_empty());
    let first = game.all::<Police>().first().map(|&c| game.get::<Car>(c).pos);
    assert!(first.is_some_and(|p| p.xz().distance(Vec2::new(25.5, 16.5)) < 0.1), "the first police car at {first:?}, not at the station");
    let close = game.until(15.0, |g| nearest_police(g) < 2.0);
    let n = game.all::<Police>().len();
    assert!(close, "{n} police cars, the nearest {:.1} cells away after 15 s", nearest_police(&mut game));
    assert_eq!((game.all::<DeskOfficer>().len(), game.all::<Officer>().iter().filter(|&&o| game.has::<DeskOfficer>(o)).count()), (1, 0));

    // crews out on foot get back in first: only look at a car with its crew in it
    game.res_mut::<SpawnSettings>().police_patrols = true;
    game.res_mut::<Wanted>().level = 0;
    let heading_home = |g: &mut Game| g.all::<Police>().into_iter().find(|&c| g.app.world().get::<CarAi>(c).is_some_and(|ai| ai.dest.is_some()));
    assert!(game.until(3.0, |g| heading_home(g).is_some()), "no car heads back to the station");
    let car = heading_home(&mut game).unwrap();
    assert_eq!(game.get::<CarAi>(car).dest.as_ref().map(|d| d.cell), Some(IVec3::new(25, 0, 16)));
    // (not driving all the way there)
    (game.get_mut::<Car>(car).pos, game.get_mut::<Car>(car).vel) = (Vec3::new(25.5, 1.0, 16.69), Vec2::ZERO);
    game.frames(2);
    assert!(game.get::<CarAi>(car).dest.is_none(), "back at the station: doesn't patrol on");
}

/// was `busted`: wanted 1 with a police car stopped beside you: busted, home, not wanted.
#[test]
fn a_police_car_beside_you_busts_you() {
    let mut game = Game::new(maps::plain());
    let home = game.res::<RespawnPoint>().0;
    game.place(Vec3::new(8.5, 1.0, 15.5));
    police_car(&mut game, Vec3::new(8.5, 1.0, 16.1), std::f32::consts::FRAC_PI_2);
    game.res_mut::<Wanted>().level = 1;
    game.record::<crate::events::Busted>();
    let busted = game.until(10.0, |g| !g.seen::<crate::events::Busted>().is_empty());
    assert!(busted, "not busted in 10 s (wanted {})", game.wanted());
    assert_eq!(game.wanted(), 0);
    assert!(game.player_pos().distance(home) < 0.01, "not sent home: {}", game.player_pos());
}

/// was `police-shoot`: at wanted 4 an officer on foot shoots you.
#[test]
fn officers_shoot_from_four_stars() {
    let mut game = Game::new(maps::plain());
    game.record::<ShotFired>();
    game.place(Vec3::new(8.5, 1.0, 10.5));
    let car = police_car(&mut game, Vec3::new(3.5, 1.0, 16.5), 0.0);
    let officer = crate::police::spawn_officer(&mut game.world().commands(), Vec3::new(8.5, 1.0, 13.5), 0.0, car);
    game.world().flush();
    game.res_mut::<Wanted>().level = 4;
    let p = game.player;
    let hit = game.until(5.0, |g| g.get::<Health>(p).hp < g.get::<Health>(p).max);
    let shots = game.seen::<ShotFired>().iter().filter(|s| s.shooter == officer).count();
    assert!(hit && shots > 0, "{shots} officer shots, health {:?} after 5 s", game.get::<Health>(p));
    assert!(game.has::<Officer>(officer));
}

/// was `witness`: a crime no cop sees leaves you unwanted, also while wanted; in front of a
/// patrol car it counts. The patrol's traffic AI goes off with the first star and on again after
/// the last.
#[test]
fn only_crimes_the_police_see_count() {
    let mut game = Game::new(maps::strip(80));
    game.place(Vec3::new(12.5, 1.0, 1.5));
    let car = police_car(&mut game, Vec3::new(10.5, 1.0, 2.5), std::f32::consts::FRAC_PI_2);
    game.frame();
    assert!(game.has::<CarAi>(car), "not patrolling");
    let by = game.player;
    let far = Vec3::new(70.5, 1.0, 1.5);
    game.world().write_message(Crime { by, kind: CrimeKind::Assault, at: far });
    game.frames(5);
    assert_eq!(game.wanted(), 0, "an unseen crime made you wanted");
    let at = game.get::<Car>(car).pos + Vec3::X;
    game.world().write_message(Crime { by, kind: CrimeKind::Assault, at });
    game.frames(5);
    assert_eq!(game.wanted(), 1, "a crime in front of a patrol car didn't count");
    assert!(!game.has::<CarAi>(car), "wanted: still patrolling");
    game.world().write_message(Crime { by, kind: CrimeKind::Shooting, at: far });
    game.frames(5);
    assert_eq!(game.wanted(), 1, "an unseen crime counted while wanted");
    game.res_mut::<SpawnSettings>().police_patrols = true;
    game.res_mut::<Wanted>().level = 0;
    game.until(1.0, |g| g.has::<CarAi>(car));
    assert!(game.has::<CarAi>(car), "not wanted any more: not patrolling");
}

/// Behind a patrol car's back a punch goes unseen and a shot doesn't; in snow the car doesn't see
/// as far ahead as in dry weather.
#[test]
fn behind_their_backs_and_through_the_snow() {
    let crime = |kind, dx: f32, sight: f32| {
        let mut game = Game::new(maps::strip(40));
        game.place(Vec3::new(38.5, 1.0, 1.5));
        // facing east; parked (no traffic AI), it stays there
        police_car(&mut game, Vec3::new(15.5, 1.0, 2.5), std::f32::consts::FRAC_PI_2);
        game.world().insert_resource(crate::weather::Effects { sight, ..default() });
        let by = game.player;
        game.world().write_message(Crime { by, kind, at: Vec3::new(15.5 + dx, 1.0, 2.5) });
        game.frames(2);
        game.wanted()
    };
    assert_eq!(crime(CrimeKind::Assault, -3.0, 1.0), 0, "seen behind their back");
    assert_eq!(crime(CrimeKind::Shooting, -3.0, 1.0), 1, "a shot not heard");
    assert_eq!((crime(CrimeKind::Assault, 8.0, 1.0), crime(CrimeKind::Assault, 8.0, 0.65)), (1, 0), "in dry weather, in snow");
}

/// An unseen crime doesn't make you wanted, but the nearest patrol drives to the scene and sees
/// you standing there (round the corner of a wall on the sidewalk).
#[test]
fn an_unseen_crime_draws_the_nearest_patrol() {
    let mut map = maps::strip(40);
    maps::wall(&mut map, 22..23, 0..2);
    let mut game = Game::new(map);
    let at = Vec3::new(25.5, 1.0, 0.5);
    game.place(at);
    let car = police_car(&mut game, Vec3::new(19.5, 1.0, 2.5), std::f32::consts::FRAC_PI_2);
    game.frame();
    assert!(game.has::<crate::traffic::CarAi>(car), "not patrolling");
    assert!(!crate::police::sees_player(game.world()), "seen from the start");
    let by = game.player;
    game.world().write_message(Crime { by, kind: CrimeKind::Assault, at });
    game.frames(3);
    assert!(!game.has::<crate::traffic::CarAi>(car), "still patrolling: not on its way");
    let seen = game.until(8.0, |g| crate::police::sees_player(g.world()));
    assert!(seen, "the patrol didn't come and see you");
    assert_eq!(game.wanted(), 0, "an unseen crime made you wanted");
}

/// The "escape" map: sidewalk with a ring road (x and z 6..8 and 40..42) and a walled yard in
/// the middle (walls round x and z 20..=28) to hide in.
fn escape_map() -> Map {
    let mut map = maps::ground(48, 48);
    for (a, b) in [(6, 8), (40, 42)] {
        maps::paint(&mut map, a..b, 6..42, crate::map::Surface::Road);
        maps::paint(&mut map, 6..42, a..b, crate::map::Surface::Road);
    }
    for (x, z) in [(20..29, 20..21), (20..29, 28..29), (20..21, 20..29), (28..29, 20..29)] {
        maps::wall(&mut map, x, z);
    }
    map
}

const REPORTED_AT: Vec3 = Vec3::new(8.5, 1.0, 8.5);
const HIDEOUT: Vec3 = Vec3::new(24.5, 1.0, 24.5);

/// Wanted `level`, reported on the ring road, then hiding in the yard.
fn hidden(level: u32) -> Game {
    let mut game = Game::new(escape_map());
    game.place(REPORTED_AT);
    game.res_mut::<Wanted>().level = level;
    game.frame();
    game.place(HIDEOUT);
    game.seconds(1.0);
    game
}

/// was `escape-hide`: unseen 20 s the stars blink, 30 s one goes, while the police search.
#[test]
fn hidden_the_stars_blink_then_one_goes() {
    let mut game = hidden(2);
    assert!(!game.all::<Police>().is_empty(), "no police searching");
    set_unseen(game.world(), 19.9);
    game.seconds(0.2);
    assert!(game.res::<Wanted>().blinking, "not blinking after 20 s unseen");
    assert_eq!(game.wanted(), 2);
    set_unseen(game.world(), 29.9);
    game.seconds(0.2);
    assert_eq!(game.wanted(), 1, "no star gone after 30 s unseen");
}

/// was `escape-five`: at five stars they never give up.
#[test]
fn hidden_at_five_stars_nothing_goes() {
    let mut game = hidden(5);
    set_unseen(game.world(), 59.9);
    game.seconds(0.5);
    assert_eq!(game.wanted(), 5);
    assert!(!game.res::<Wanted>().blinking);
}

/// was `escape-drive`: a sports car outruns a police car; out of sight the last star goes.
#[test]
fn a_sports_car_gets_away() {
    let mut game = Game::new(maps::strip(240));
    let east = std::f32::consts::FRAC_PI_2;
    let at = Vec3::new(14.5, 1.0, 2.5);
    let car = game.car("car_sport", at, east, true);
    let cop = police_car(&mut game, at - Vec3::X * 8.25, east);
    game.drive(Some(car));
    game.res_mut::<Wanted>().level = 1;
    game.record::<crate::events::Busted>();
    game.press(KeyCode::KeyW);
    // 3.75 cells further off than it started (it was 7.5, from 4.5, before the cars went half
    // as fast: the same time)
    let away = game.until(20.0, |g| g.get::<Car>(car).pos.x - g.get::<Car>(cop).pos.x > 12.0);
    let gap = game.get::<Car>(car).pos.x - game.get::<Car>(cop).pos.x;
    assert!(away, "the police car is still {gap:.1} cells behind after 20 s");
    assert!(game.seen::<crate::events::Busted>().is_empty(), "busted");
    set_unseen(game.world(), 29.9);
    game.seconds(0.2);
    assert_eq!(game.wanted(), 0, "still wanted out of sight");
}

/// On a long road, the camera high over a fast car: every police car turns up beyond the edge of
/// the screen, 9 cells to the sides.
#[test]
fn police_cars_turn_up_out_of_view() {
    let mut game = Game::new(maps::strip(40));
    let at = Vec3::new(20.5, 1.0, 3.5);
    game.place(at);
    game.res_mut::<Wanted>().level = 4;
    set_unseen(game.world(), 0.0);
    let mut known = Vec::new();
    game.until(6.0, |g| {
        for car in g.all::<Police>() {
            if !known.contains(&car) {
                known.push(car);
                let x = g.get::<Car>(car).pos.x;
                assert!((x - at.x).abs() > 9.5, "a police car came into view at x {x}");
            }
        }
        known.len() >= 3
    });
    assert!(known.len() >= 3, "{} police cars", known.len());
}

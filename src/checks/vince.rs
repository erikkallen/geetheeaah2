//! Vince's chain (assets/missions/vince_*.luau): the stick-up and the bank job played through on a
//! road strip, and the ways to lose them. Also the game functions they brought: `let_out(place)`,
//! `walk_to`, `position`, `set_look`, `crashes`, `road_block`, `alarm`, `spawn_object`, `carry`.

use super::lola::{ended, marked, money, objective, read, start};
use super::*;
use crate::common::{Car, Dead, Pedestrian, Wanted};
use crate::damage::Wreck;
use crate::guards::Guard;
use crate::missions::{Guidance, Missions, Prop};
use crate::pedestrians::look;
use crate::roadblocks::RoadBlocks;

fn game() -> Game {
    let mut game = Game::build(maps::strip(60), SpawnSettings::none(), |app| {
        app.init_resource::<crate::character::PlayerLook>().add_plugins((
            crate::missions::MissionsPlugin,
            crate::guards::GuardsPlugin,
            crate::dialog::DialogPlugin,
            crate::roadblocks::RoadBlocksPlugin,
        ));
    });
    game.res_mut::<crate::common::Rng>().0 = 7;
    game
}

fn at(game: &Game, e: Entity) -> Vec3 {
    game.get::<Pedestrian>(e).pos
}

fn aboard(game: &Game) -> u32 {
    game.res::<Missions>().run.as_ref().map_or(0, |r| r.passengers)
}

/// Those with this look.
fn who(game: &mut Game, name: &str) -> Vec<Entity> {
    let all = game.all::<Pedestrian>();
    all.into_iter().filter(|&e| Some(game.get::<Pedestrian>(e).look) == look(&crate::levels::Level::default(), name) && !game.has::<Dead>(e)).collect()
}

/// The car standing in the road beside `to`.
fn stop_at(game: &mut Game, car: Entity, to: Vec3) {
    let mut c = game.get_mut::<Car>(car);
    (c.pos, c.vel) = (Vec3::new(to.x, 1.0, 2.5), Vec2::ZERO);
}

/// The car to where the arrow points.
fn drive_to_target(game: &mut Game, car: Entity) -> Vec3 {
    let to = game.res::<Guidance>().target.expect("no arrow");
    stop_at(game, car, to);
    game.frames(2);
    to
}

/// Runs until the objective starts with `text`, within `s` seconds.
fn wait_for(game: &mut Game, text: &str, s: f32) {
    // a quarter of a second a frame: nothing here needs smaller steps
    let step = |game: &mut Game, s: f32| *game.res_mut::<TimeUpdateStrategy>() = TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(s));
    step(game, 0.25);
    assert!(game.until(s * DT / 0.25, |g| objective(g).starts_with(text)), "no {text:?}: {}", objective(game));
    step(game, DT);
}

fn no_police(game: &mut Game) {
    game.res_mut::<Wanted>().level = 0;
    game.frames(2);
}

fn bump(game: &mut Game, car: Entity) {
    game.get_mut::<Car>(car).impact = 2.0;
    game.seconds(0.5);
}

/// The stick-up up to where Eddie waits at the diner.
fn to_eddie(game: &mut Game) -> (Entity, Entity) {
    start(game, "vince_1_stickup");
    game.frames(1);
    let car = marked(game)[0];
    game.drive(Some(car));
    game.frames(2);
    assert_eq!(objective(game), "Pick up Eddie at the diner");
    (car, marked(game)[0])
}

#[test]
fn the_stick_up() {
    let mut game = game();
    let (car, eddie) = to_eddie(&mut game);
    let post = at(&game, eddie);
    stop_at(&mut game, car, post);
    assert!(game.until(1.5, |g| aboard(g) == 1), "Eddie doesn't get in");
    assert!(objective(&game).starts_with("Stop in front of the video store before it closes "), "with the time: {}", objective(&game));
    let store = drive_to_target(&mut game, car);
    // out on the store's side, a mask on, and in
    let side = (store.z - 2.5).signum();
    let eddie = who(&mut game, "robber")[0];
    assert_eq!(aboard(&game), 0);
    assert!((at(&game, eddie).z - 2.5) * side > 0.1, "out on the wrong side: {}", at(&game, eddie));
    assert!(game.until(4.0, |g| (at(g, eddie).z - store.z) * side > 1.1), "he doesn't go in");
    assert_eq!(game.wanted(), 0);
    wait_for(&mut game, "Here he comes", 11.0);
    game.frames(1);
    assert_eq!((game.wanted(), game.get::<Children>(eddie).len()), (2, 1), "two stars, and he has the money");
    assert!(game.until(3.0, |g| aboard(g) == 1), "he doesn't get back in");
    bump(&mut game, car);
    bump(&mut game, car);
    no_police(&mut game);
    assert_eq!(objective(&game), "Take Eddie home");
    let before = money(&game);
    drive_to_target(&mut game, car);
    read(&mut game);
    assert_eq!(ended(&mut game, 0.2), Some((true, "$ 1,400".into())), "50 off per bump");
    assert_eq!((money(&game) - before, who(&mut game, "robber").len()), (1400, 1), "Eddie is out");

    // ...failed: out of the car, a wreck, Eddie dead
    for why in ["You left the wheel", "The car was destroyed", "Eddie is dead"] {
        let (car, eddie) = to_eddie(&mut game);
        match why {
            "You left the wheel" => game.drive(None),
            "The car was destroyed" => _ = game.world().entity_mut(car).insert(Wreck),
            _ => _ = game.world().entity_mut(eddie).insert(Dead),
        }
        assert_eq!(ended(&mut game, 0.2), Some((false, why.into())));
        game.drive(None);
    }
}

/// The bank job until the crew is on its way out of the bank: the car and the crew.
fn rob(game: &mut Game) -> (Entity, Vec<Entity>) {
    for e in game.all::<Pedestrian>().into_iter().chain(game.all::<Car>()) {
        game.world().entity_mut(e).despawn();
    }
    start(game, "vince_2_bank");
    // a sports car has two seats
    let sports = game.car("car_sport", Vec3::new(30.5, 1.0, 2.5), 0.0, true);
    game.drive(Some(sports));
    game.frames(3);
    assert!(objective(game).starts_with("Get a car with four seats"));
    game.world().entity_mut(sports).despawn();
    let car = game.car("car_red", Vec3::new(30.5, 1.0, 2.5), std::f32::consts::FRAC_PI_2, true);
    game.drive(Some(car));
    game.frames(3);
    assert_eq!(marked(game).len(), 3, "three to pick up");
    for n in 0..3 {
        assert_eq!(objective(game), format!("Pick up the crew: {n} of 3"));
        drive_to_target(game, car);
        assert!(game.until(1.5, |g| aboard(g) == n + 1), "{n}: nobody gets in");
        game.frames(1);
    }
    assert!(objective(game).starts_with("Stop in front of the bank before the vault locks "), "{}", objective(game));
    assert_eq!(game.all::<Prop>().len(), 1, "the bank's sign");
    drive_to_target(game, car);
    wait_for(game, "Stay at the wheel: the vault opens in 20 s", 2.0);
    let crew = who(game, "robber");
    assert_eq!((crew.len(), game.wanted()), (3, 0));
    wait_for(game, "The alarm!", 13.0);
    assert_eq!(game.wanted(), 3);
    (car, crew)
}

#[test]
fn the_bank_job() {
    let mut game = game();
    let (car, crew) = rob(&mut game);
    assert!(game.until(2.0, |g| g.all::<Guard>().first().is_some_and(|&g2| g.get::<Guard>(g2).alarmed())), "no guard after them");
    assert!(game.until(5.0, |g| aboard(g) == 3), "they don't get in: {} did", aboard(&game));
    let hp = game.get::<crate::common::Health>(car).hp;
    assert!(hp > 60.0, "the guard shoots the car to pieces before they're in: {hp}");
    game.frames(1);
    assert!(crew.iter().all(|&e| game.world().get_entity(e).is_err()));
    assert_eq!(objective(&game), "Lose the police: 3 bags aboard, every bump costs $100");
    assert_eq!(game.res::<RoadBlocks>().wait, 0.0, "a road block soon");
    bump(&mut game, car);
    no_police(&mut game);
    assert_eq!(objective(&game), "Take the crew to the hideout");
    let before = money(&game);
    drive_to_target(&mut game, car);
    read(&mut game);
    assert_eq!(ended(&mut game, 0.2), Some((true, "$ 5,900".into())));
    assert_eq!((money(&game) - before, who(&mut game, "robber").len()), (5900, 3));
    game.frames(2);
    assert!(game.all::<Prop>().is_empty(), "the sign goes with the mission");

    // again: one of them doesn't make it, and their bag neither
    let (car, crew) = rob(&mut game);
    game.world().entity_mut(crew[1]).insert(Dead);
    assert!(game.until(5.0, |g| objective(g).starts_with("Lose the police: 2 bags")), "{}", objective(&game));
    // the car burns out with the money in it
    game.world().entity_mut(car).insert(Wreck);
    assert_eq!(ended(&mut game, 0.2), Some((false, "The car was destroyed".into())));

    // again: nobody makes it
    game.drive(None);
    no_police(&mut game);
    let (_, crew) = rob(&mut game);
    for e in crew {
        game.world().entity_mut(e).insert(Dead);
    }
    assert_eq!(ended(&mut game, 3.0), Some((false, "The crew is dead, and the money's gone".into())));
}

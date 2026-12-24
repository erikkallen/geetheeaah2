//! Lola's chain (assets/missions/lola_*.luau), played through by script on a road strip with a
//! garage: one specific car, a chauffeur ride, deliveries on foot and by car, and the ice cream
//! truck that combines them; each also failed once. Also the game functions they brought:
//! `wait_enter`, `wait_hand_over`, `mark`, `unmark`.

use super::*;
use crate::common::{Car, Dead, Driving, Money, Pedestrian, Wanted};
use crate::damage::Wreck;
use crate::dialog::Dialog;
use crate::missions::{Guidance, Mark, Missions, Run, Wait, Waiting};

/// The strip with a garage on its far east end.
fn game() -> Game {
    let mut map = maps::strip(60);
    maps::paint(&mut map, 56..60, 3..5, Surface::Garage);
    super::taxis::mission_game(map)
}

/// Starts story mission `script` as if the phone was answered, and reads the call.
pub fn start(game: &mut Game, script: &str) {
    game.frames(2); // the last mission's people stop waiting
    let mut m = game.res_mut::<Missions>();
    let chain = m.chains.iter().position(|c| script.starts_with(&c.name));
    m.run = Some(Run::new(script, chain));
    read(game);
}

/// Waits for a dialog and reads it to the end.
pub fn read(game: &mut Game) {
    assert!(game.until(1.0, |g| g.res::<Dialog>().is_open()), "no dialog"); // Candy walks to the car first
    for _ in 0..20 {
        if !game.res::<Dialog>().is_open() {
            break;
        }
        game.tap(KeyCode::Enter);
    }
    assert!(!game.res::<Dialog>().is_open(), "the dialog doesn't close");
    game.frames(2);
}

pub fn objective(game: &Game) -> String {
    game.res::<Guidance>().objective.clone()
}

fn waits(game: &Game) -> Option<&Wait> {
    game.res::<Missions>().run.as_ref()?.wait.as_ref()
}

/// What is marked now.
pub fn marked(game: &mut Game) -> Vec<Entity> {
    game.world().query::<&Mark>().iter(game.app.world()).map(|m| m.0).collect()
}

/// The people waiting (waving) now.
fn waiting(game: &mut Game) -> Vec<Entity> {
    game.all::<Waiting>()
}

/// The car standing still on the road beside `at`.
fn stop_at(game: &mut Game, car: Entity, at: Vec3) {
    let mut c = game.get_mut::<Car>(car);
    (c.pos, c.vel) = (Vec3::new(at.x, 1.0, 2.5), Vec2::ZERO);
}

/// The banner, once the mission is over (within `s` seconds).
pub fn ended(game: &mut Game, s: f32) -> Option<(bool, String)> {
    game.until(s, |g| g.res::<Missions>().run.is_none());
    game.res_mut::<Guidance>().banner.take()
}

pub fn money(game: &Game) -> u32 {
    game.res::<Money>().0
}

fn done(game: &Game) -> usize {
    let m = game.res::<Missions>();
    m.done[m.chains.iter().position(|c| c.name == "lola").unwrap()]
}

/// The marked car of a "get in this car" mission, once it's on the street.
fn the_car(game: &mut Game) -> Entity {
    game.frames(1);
    let marked = marked(game);
    assert_eq!(marked.len(), 1, "one marked car");
    assert!(game.has::<Car>(marked[0]));
    assert_eq!(waits(game), Some(&Wait::Enter));
    marked[0]
}

#[test]
fn a_specific_car_and_a_chauffeur_ride() {
    let mut game = game();

    // 1: Rico's white convertible. Another white sports car doesn't count.
    start(&mut game, "lola_1_convertible");
    let rico = the_car(&mut game);
    let at = game.get::<Car>(rico).pos;
    assert!(game.res::<Guidance>().target.is_some_and(|t| t.distance(at) < 0.01), "the arrow at the car");
    assert_eq!(objective(&game), "Steal Rico's white convertible");
    let other = game.car("car_sport_white", Vec3::new(30.5, 1.0, 2.5), 0.0, true);
    game.drive(Some(other));
    game.frames(5);
    assert_eq!(waits(&game), Some(&Wait::Enter), "any other white sports car is just a car");
    game.drive(Some(rico));
    game.frames(2);
    assert_eq!(objective(&game), "Rico called the cops: take his car to the garage");
    assert_eq!(game.wanted(), 1, "Rico called the cops");
    assert!(marked(&mut game).is_empty(), "unmarked once in it");
    let garage = game.res::<Guidance>().target.expect("an arrow to the garage");
    assert!(garage.x > 56.0 && garage.z > 3.0, "{garage}");
    let before = money(&game);
    game.get_mut::<Car>(rico).pos = garage;
    read(&mut game);
    assert_eq!(ended(&mut game, 0.2), Some((true, "$ 1,200".into())));
    assert_eq!((done(&game), money(&game) - before), (1, 1200));

    // ...failed: the car burns before you get to it
    start(&mut game, "lola_1_convertible");
    let rico = the_car(&mut game);
    game.world().entity_mut(rico).insert(Wreck);
    assert_eq!(ended(&mut game, 0.2), Some((false, "The car was destroyed".into())));
    assert!(game.until(0.1, |g| g.all::<Mark>().is_empty()), "the mark goes with the mission");
    assert_eq!(done(&game), 1);

    // Jake's sports car, crashed twice on the way: a tenth of the pay off for each
    game.res_mut::<Wanted>().level = 0;
    game.drive(None);
    start(&mut game, "jake_2_cars");
    let car = game.car("car_sport", Vec3::new(20.5, 1.0, 2.5), 0.0, true);
    game.drive(Some(car));
    game.frames(2);
    for _ in 0..2 {
        game.get_mut::<Car>(car).impact = 2.0;
        game.seconds(0.5);
    }
    let garage = game.res::<Guidance>().target.expect("an arrow to the garage");
    let before = money(&game);
    game.get_mut::<Car>(car).pos = garage;
    assert_eq!(ended(&mut game, 0.2), Some((true, "$ 1,600".into())));
    assert_eq!(money(&game) - before, 1600);

    // 2: Lola's pink car, then Candy
    game.drive(None);
    start(&mut game, "lola_2_singer");
    let car = the_car(&mut game);
    game.drive(Some(car));
    game.frames(2);
    assert_eq!(objective(&game), "Pick up Candy");
    let candy = waiting(&mut game);
    assert_eq!((candy.len(), marked(&mut game)), (1, candy.clone()), "Candy waves, marked");
    assert_eq!(Some(game.get::<Pedestrian>(candy[0]).look), crate::pedestrians::look(&crate::levels::Level::default(), "candy"), "in her own look");
    let at = game.get::<Pedestrian>(candy[0]).pos;
    stop_at(&mut game, car, at);
    read(&mut game); // Candy gets in and talks
    assert!(game.world().get_entity(candy[0]).is_err(), "Candy is in the car");
    assert!(objective(&game).starts_with("Take Candy to the club "), "with the time: {}", objective(&game));
    let club = game.res::<Guidance>().target.expect("an arrow to the club");
    let before = money(&game);
    stop_at(&mut game, car, club);
    read(&mut game); // she gets out and says goodbye
    assert!(game.all::<Pedestrian>().len() == 1, "Candy is out");
    assert!(matches!(ended(&mut game, 0.2), Some((true, _))));
    assert!(money(&game) - before > 900, "paid with a bonus for the time left");
    assert_eq!(done(&game), 2);

    // ...failed: getting out, and Candy dying before the pick-up
    for out in [true, false] {
        start(&mut game, "lola_2_singer");
        let car = the_car(&mut game);
        game.drive(Some(car));
        game.frames(2);
        if out {
            game.drive(None);
        } else {
            let candy = waiting(&mut game)[0];
            game.world().entity_mut(candy).insert(Dead);
        }
        let why = if out { "You left Lola's car" } else { "Candy is dead" };
        assert_eq!(ended(&mut game, 0.2), Some((false, why.into())));
    }
    assert_eq!(done(&game), 2);
}

#[test]
fn deliveries_and_the_ice_cream_truck() {
    let mut game = game();
    game.res_mut::<Missions>().done[..2].copy_from_slice(&[3, 2]);

    // 3: four packages, on foot and by car
    start(&mut game, "lola_3_packages");
    let people = waiting(&mut game);
    assert_eq!(people.len(), 4);
    let mut marks = marked(&mut game);
    marks.sort();
    let mut sorted = people.clone();
    sorted.sort();
    assert_eq!(marks, sorted, "all four marked");
    assert!(objective(&game).starts_with("Deliver the packages: 0 of 4 "), "{}", objective(&game));
    assert!(matches!(waits(&game), Some(Wait::HandOver { .. })));
    let before = money(&game);
    for (n, &p) in people.iter().enumerate() {
        let at = game.get::<Pedestrian>(p).pos;
        if n == 1 {
            // by car: driving past doesn't count, stopping beside them does
            let car = game.car("car_red", Vec3::new(at.x, 1.0, 2.5), std::f32::consts::FRAC_PI_2, true);
            game.drive(Some(car));
            game.get_mut::<Car>(car).vel = Vec2::new(2.0, 0.0);
            game.frames(1);
            game.get_mut::<Car>(car).pos.x = at.x;
            game.frames(1);
            assert!(game.has::<Waiting>(p), "handed over at speed");
            stop_at(&mut game, car, at);
            game.frames(2);
            game.drive(None);
        } else {
            game.place(at + Vec3::new(0.0, 0.0, if at.z < 2.5 { -0.5 } else { 0.5 }));
            game.frames(2);
        }
        assert!(!game.has::<Waiting>(p) && !marked(&mut game).contains(&p), "{n}: still waiting");
        assert_eq!(game.wanted(), (n == 3) as u32, "a star for the one by the police station");
        if n < 3 {
            assert!(objective(&game).starts_with(&format!("Deliver the packages: {} of 4 ", n + 1)), "{}", objective(&game));
        }
    }
    read(&mut game);
    assert!(matches!(ended(&mut game, 0.2), Some((true, _))));
    assert!(money(&game) - before > 4 * 250, "250 a package and the time left");
    assert_eq!(done(&game), 3);

    game.res_mut::<Wanted>().level = 0;

    // ...failed: one of them dies
    start(&mut game, "lola_3_packages");
    let p = waiting(&mut game)[2];
    game.world().entity_mut(p).insert(Dead);
    assert_eq!(ended(&mut game, 0.2), Some((false, "One of Lola's regulars is dead".into())));
    assert_eq!(done(&game), 3);

    // 4: that one blue truck, three customers from it, then the garage
    start(&mut game, "lola_4_icecream");
    let truck = the_car(&mut game);
    let other = game.car("truck_blue", Vec3::new(30.5, 1.0, 2.5), 0.0, true);
    game.drive(Some(other));
    game.frames(5);
    assert_eq!(waits(&game), Some(&Wait::Enter), "not Sal's truck");
    game.drive(Some(truck));
    game.frames(2);
    let customers = waiting(&mut game);
    assert_eq!(customers.len(), 3);
    let before = money(&game);
    for (n, &c) in customers.iter().enumerate() {
        assert!(objective(&game).starts_with(&format!("Sell from the truck: {n} of 3 ")), "{}", objective(&game));
        let at = game.get::<Pedestrian>(c).pos;
        stop_at(&mut game, truck, at);
        game.frames(2);
    }
    read(&mut game); // Sal, on the radio
    assert_eq!((game.wanted(), objective(&game).as_str()), (2, "Lose the police, or get the truck painted at a garage"));
    game.res_mut::<Wanted>().level = 0;
    game.frames(2);
    assert_eq!(objective(&game), "Take the truck to the garage");
    let garage = game.res::<Guidance>().target.expect("an arrow to the garage");
    game.get_mut::<Car>(truck).pos = garage;
    read(&mut game);
    assert_eq!(ended(&mut game, 0.2), Some((true, "Lola's on your side".into())));
    assert_eq!((done(&game), money(&game) - before), (4, 3 * 250 + 3500));
    assert!(game.res::<Missions>().unlocked.contains("garage:lola"));
    assert_eq!(game.res::<Driving>().0, None, "the garage keeps the truck");

    // ...failed: out of time between customers
    start(&mut game, "lola_4_icecream");
    let truck = the_car(&mut game);
    game.drive(Some(truck));
    game.frames(2);
    game.res_mut::<Missions>().run.as_mut().unwrap().time_left = Some(0.01);
    assert_eq!(ended(&mut game, 0.2), Some((false, "Out of time".into())));
}

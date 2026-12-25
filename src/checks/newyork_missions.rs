//! New York's story (assets/missions/newyork/*.luau): every mission of Moe, Odette and Quill played
//! through on a map with only the streets they use, at the places they have on the real one, and the
//! ways to lose them; and those places on the real map (assets/newyork.ron). Also the game functions
//! they brought: `rings_after`, `drive_to`, `remove`.

use super::lola::{ended, marked, money, objective};
use super::map_data::{DEFS, callers_have_phones, people_can_wait_at};
use super::newyork_map::{NEW_YORK, walk};
use super::*;
use crate::common::{Car, Dead, Driver, Health, PERSON_HEIGHT, PERSON_STEP, Pedestrian, Wanted, person_outline};
use crate::damage::Wreck;
use crate::dialog::Dialog;
use crate::guards::Guard;
use crate::kerbs::road_cell;
use crate::levels::Level;
use crate::missions::{Guidance, Missions, Prop, Run, road_near};
use crate::traffic::CarAi;
use crate::weapons::WeaponBar;
use bevy::platform::collections::{HashMap, HashSet};
use std::collections::{BTreeMap, VecDeque};

fn level() -> Level {
    Level {
        name: "newyork".into(),
        missions: "assets/missions/newyork".into(),
        phones: "newyork_missions.json".into(),
        people: (1..=10).map(|i| format!("ny_person_{i}")).collect(),
        ..default()
    }
}

/// The places in a script's `local name = ...`, as in `vec(x, y, z)`.
fn places(script: &str, name: &str) -> Vec<Vec3> {
    let text = std::fs::read_to_string(format!("{}/{script}.luau", level().missions)).unwrap();
    let from = text.split(&format!("\nlocal {name} = ")).nth(1).unwrap_or_else(|| panic!("no {name} in {script}"));
    let own = from.split("\nlocal ").next().unwrap().split("\n\n").next().unwrap();
    let place = |at: &str| {
        let n: Vec<f32> = at.split(')').next().unwrap().split(',').map(|v| v.trim().parse().unwrap()).collect();
        Vec3::new(n[0], n[1], n[2])
    };
    let found: Vec<Vec3> = own.split("vec(").skip(1).map(place).collect();
    assert!(!found.is_empty(), "no place in {name} of {script}");
    found
}

fn place(script: &str, name: &str) -> Vec3 {
    places(script, name)[0]
}

// ---- played through ----

/// Streets (x0, z0, x1, z1: cells, the last ones too) with two cells of sidewalk either side, and
/// open ground at `lots`.
pub(super) fn streets(roads: &[[i32; 4]], lots: &[[i32; 4]]) -> Map {
    let mut map = Map::default();
    for &[x0, z0, x1, z1] in roads {
        maps::paint(&mut map, x0 - 2..x1 + 3, z0 - 2..z1 + 3, Surface::Ground);
    }
    for &[x0, z0, x1, z1] in lots {
        maps::paint(&mut map, x0..x1 + 1, z0..z1 + 1, Surface::Ground);
    }
    for &[x0, z0, x1, z1] in roads {
        maps::paint(&mut map, x0..x1 + 1, z0..z1 + 1, Surface::Road);
    }
    map
}

/// Seconds a frame: nothing here needs smaller steps, and frames are what a test costs.
const STEP: f32 = 0.05;

fn game(map: Map) -> Game {
    let mut game = Game::build(map, SpawnSettings::none(), |app| {
        app.insert_resource(level()).init_resource::<crate::character::PlayerLook>().add_plugins((
            crate::missions::MissionsPlugin,
            crate::guards::GuardsPlugin,
            crate::dialog::DialogPlugin,
            crate::roadblocks::RoadBlocksPlugin,
        ));
    });
    step(&mut game, STEP);
    game
}

fn step(game: &mut Game, s: f32) {
    *game.res_mut::<TimeUpdateStrategy>() = TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(s));
}

/// `Game::until`, in seconds of `step` each.
fn within(game: &mut Game, s: f32, step: f32, done: impl FnMut(&mut Game) -> bool) -> bool {
    self::step(game, step);
    let there = game.until(s * DT / step, done);
    self::step(game, STEP);
    there
}

/// Runs until the objective starts with `text`, within `s` seconds.
fn wait_for(game: &mut Game, text: &str, s: f32) {
    assert!(within(game, s, 0.25, |g| objective(g).starts_with(text)), "no {text:?}: {}", objective(game));
}

/// Waits for a dialog and closes it unread (lola.rs reads some line by line).
fn read(game: &mut Game) {
    assert!(within(game, 1.5, STEP, |g| g.res::<Dialog>().is_open()), "no dialog");
    game.res_mut::<Dialog>().close();
    game.frames(2);
}

fn aboard(game: &Game) -> u32 {
    game.res::<Missions>().run.as_ref().map_or(0, |r| r.passengers)
}

fn no_police(game: &mut Game) {
    game.res_mut::<Wanted>().level = 0;
    game.frames(2);
}

fn bump(game: &mut Game, car: Entity) {
    game.get_mut::<Car>(car).impact = 2.0;
    game.seconds(0.2); // 12 frames
}

/// Moe first; Odette and Quill after his first; the last one after all of theirs.
fn who_rings_when(m: &mut Missions) {
    let ringing = |m: &Missions| m.waiting().into_iter().map(|(c, n)| m.chains[c].missions[n].clone()).collect::<Vec<_>>();
    assert_eq!(m.chains.iter().map(|c| (c.name.as_str(), c.missions.len())).collect::<Vec<_>>(), [("moe", 4), ("odette", 3), ("quill", 3)]);
    for (done, rings) in [
        ([0, 0, 0], vec!["moe_1_fare"]),
        ([1, 0, 0], vec!["moe_2_number_one", "odette_1_limo", "quill_1_tail"]),
        ([3, 3, 2], vec!["quill_3_ledger"]),
        ([3, 3, 3], vec!["moe_4_last_stop"]),
        ([4, 3, 3], vec![]),
        ([0, 0, 0], vec!["moe_1_fare"]),
    ] {
        m.done = done.into();
        assert_eq!(ringing(m), rings, "with {done:?} passed");
    }
}

/// Answers the phone called `phone` for `script`, on foot, with nobody and nothing else about.
fn call(game: &mut Game, script: &str, phone: &str) {
    game.drive(None);
    for e in game.all::<Pedestrian>().into_iter().chain(game.all::<Car>()) {
        game.world().entity_mut(e).despawn();
    }
    game.res_mut::<Wanted>().level = 0;
    let me = game.player;
    game.get_mut::<Health>(me).hp = 100.0;
    let at = crate::missions::Phones::spots(&level())[phone];
    game.place(Vec3::new(at[0], 1.0, at[1]));
    game.frames(2); // the last mission's people stop waiting
    let mut m = game.res_mut::<Missions>();
    let chain = m.chains.iter().position(|c| script.starts_with(&c.name));
    m.run = Some(Run::new(script, chain));
    read(game);
    game.frames(1);
}

/// The car standing in the road beside `to`.
fn stop_at(game: &mut Game, car: Entity, to: Vec3) {
    let at = road_near(&game.res::<crate::editor::MapRes>().map, to, 4).expect("no road");
    let mut c = game.get_mut::<Car>(car);
    (c.pos, c.vel) = (at, Vec2::ZERO);
}

fn drive_to_target(game: &mut Game, car: Entity) {
    let to = game.res::<Guidance>().target.expect("no arrow");
    stop_at(game, car, to);
    game.frames(2);
}

/// In the marked car.
fn get_in(game: &mut Game) -> Entity {
    let car = marked(game).into_iter().find(|&e| game.has::<Car>(e)).expect("no marked car");
    game.drive(Some(car));
    game.frames(2);
    car
}

fn kill(game: &mut Game, who: Entity) {
    game.world().entity_mut(who).insert(Dead);
}

/// The living ones with a gun, all of them shot; how many.
fn kill_guards(game: &mut Game) -> usize {
    let guards: Vec<Entity> = game.all::<Guard>().into_iter().filter(|&e| !game.has::<Dead>(e)).collect();
    guards.iter().for_each(|&e| kill(game, e));
    game.frames(2);
    guards.len()
}

fn guns(game: &Game) -> Vec<(String, u32)> {
    game.get::<WeaponBar>(game.player).guns.iter().map(|g| (g.kind.clone(), g.ammo)).collect()
}

/// The mission is passed: its line, and what it paid since `before`.
fn passed(game: &mut Game, before: u32) -> (String, u32) {
    let (ok, line) = ended(game, 0.2).expect("no banner");
    assert!(ok, "failed: {line}");
    (line, money(game) - before)
}

fn failed(game: &mut Game) -> String {
    let (ok, line) = ended(game, 0.3).expect("not over");
    assert!(!ok, "passed: {line}");
    line
}

#[test]
fn moe_and_his_cabs() {
    // the ferry, Trinity to the hospital, the West Side; the projects and the garage; the terminal to the
    // Brooklyn waterfront; the club and the square
    let mut map = streets(
        &[[0, 77, 15, 77], [4, 51, 28, 51], [28, 17, 28, 50], [-20, -9, -10, -9], [-10, 10, 0, 10], [10, 45, 76, 45], [76, 46, 76, 67], [70, 67, 90, 67], [-2, 31, 5, 31], [5, 38, 14, 38]],
        &[[-31, -38, -23, -28], [15, 6, 19, 10], [6, 25, 14, 36]],
    );
    maps::paint(&mut map, 17..18, 7..9, Surface::Garage);
    let mut game = game(map);
    who_rings_when(&mut game.res_mut::<Missions>());

    // 1: the doctor
    let doctor = |game: &mut Game| {
        call(game, "moe_1_fare", "ferry");
        let cab = get_in(game);
        assert_eq!(objective(game), "Pick up the doctor at Trinity church");
        cab
    };
    let cab = doctor(&mut game);
    drive_to_target(&mut game, cab);
    read(&mut game);
    assert!(objective(&game).starts_with("Drive Dr. Abbott to the midtown hospital "), "with the time: {}", objective(&game));
    assert_eq!(game.wanted(), 0);
    drive_to_target(&mut game, cab);
    read(&mut game);
    assert_eq!((game.wanted(), objective(&game).as_str()), (1, "Lose the police"));
    no_police(&mut game);
    assert!(!game.has::<WeaponBar>(game.player) || guns(&game).is_empty(), "no gun yet");
    let before = money(&game);
    drive_to_target(&mut game, cab);
    read(&mut game);
    assert_eq!(passed(&mut game, before), ("$ 1,000 and a pistol".into(), 1000));
    assert_eq!(guns(&game), [("pistol".into(), 36)]);
    // ...failed: out of the cab, out of time, a dead fare
    for why in ["You left Moe's cab", "Out of time", "The fare is dead"] {
        let cab = doctor(&mut game);
        match why {
            "You left Moe's cab" => game.drive(None),
            "Out of time" => {
                drive_to_target(&mut game, cab);
                read(&mut game);
                game.res_mut::<Missions>().run.as_mut().unwrap().time_left = Some(0.01);
            }
            _ => {
                let abbott = marked(&mut game)[0];
                kill(&mut game, abbott);
            }
        }
        assert_eq!(failed(&mut game), why);
    }

    // 2: Number One, with three of the gang round it who shoot once you're in it
    call(&mut game, "moe_2_number_one", "park gate");
    let gang = game.all::<Guard>();
    assert_eq!(gang.len(), 3);
    assert!(gang.iter().all(|&g| !game.get::<Guard>(g).alarmed()));
    let cab = get_in(&mut game);
    assert!(gang.iter().all(|&g| game.get::<Guard>(g).alarmed()), "they let you drive off");
    stop_at(&mut game, cab, place("moe_1_fare", "WEST_SIDE"));
    bump(&mut game, cab);
    bump(&mut game, cab);
    let before = money(&game);
    game.get_mut::<Car>(cab).pos = place("moe_2_number_one", "GARAGE");
    read(&mut game);
    assert_eq!(passed(&mut game, before).1, 2000, "a hundred off per dent");
    call(&mut game, "moe_2_number_one", "park gate");
    let cab = marked(&mut game)[0];
    game.world().entity_mut(cab).insert(Wreck);
    assert_eq!(failed(&mut game), "The car was destroyed");

    // 3: the oil
    call(&mut game, "moe_3_heat", "terminal");
    let van = get_in(&mut game);
    assert!(objective(&game).starts_with("Bring the oil to the Brooklyn waterfront "), "{}", objective(&game));
    let left = game.res::<Missions>().run.as_ref().unwrap().time_left.unwrap();
    bump(&mut game, van);
    assert!(left - game.res::<Missions>().run.as_ref().unwrap().time_left.unwrap() > 3.0, "a bump costs time");
    drive_to_target(&mut game, van);
    read(&mut game);
    assert_eq!(objective(&game), "Get rid of the men at the door: 3 left");
    game.drive(None); // out of the van, that's fine now
    let one = game.all::<Guard>()[0];
    kill(&mut game, one);
    game.frames(3);
    assert_eq!(objective(&game), "Get rid of the men at the door: 2 left");
    assert_eq!(kill_guards(&mut game), 2);
    game.frames(1);
    assert_eq!((objective(&game).as_str(), marked(&mut game)), ("Get back in the van", vec![van]));
    game.drive(Some(van));
    game.frames(2);
    let before = money(&game);
    drive_to_target(&mut game, van);
    read(&mut game);
    assert_eq!(passed(&mut game, before), ("The heat is on".into(), 2800));
    call(&mut game, "moe_3_heat", "terminal");
    get_in(&mut game);
    game.drive(None);
    assert_eq!(failed(&mut game), "You left the oil in the street");

    // 4: all three of them
    let to_the_square = |game: &mut Game| {
        call(game, "moe_4_last_stop", "ferry");
        let cab = get_in(game);
        for n in 0..2 {
            assert_eq!(objective(game), format!("Pick up Quill and Odette: {n} of 2"));
            drive_to_target(game, cab);
            assert!(within(game, 1.5, STEP, |g| aboard(g) == n + 1), "{n}: nobody gets in");
            game.frames(1);
        }
        read(game);
        assert_eq!(objective(game), "Park behind the cinema on the neon square");
        drive_to_target(game, cab);
        read(game);
        game.frames(1);
        cab
    };
    let cab = to_the_square(&mut game);
    assert_eq!((game.all::<Guard>().len(), marked(&mut game).len()), (6, 2), "Krantz, Brandt and four guards");
    game.drive(None);
    game.frames(2);
    assert_eq!((objective(&game).as_str(), &game.res::<Guidance>().banner), ("Kill Krantz and Captain Brandt", &None));
    let two = marked(&mut game);
    kill(&mut game, two[0]);
    game.frames(3);
    assert_eq!(objective(&game), "Kill Krantz and Captain Brandt", "one of the two is not enough");
    kill_guards(&mut game);
    game.frames(1);
    assert_eq!(objective(&game), "Get back to Number One");
    game.drive(Some(cab));
    assert!(within(&mut game, 4.0, STEP, |g| aboard(g) == 2), "they don't get back in");
    game.frames(1);
    assert_eq!((game.wanted(), objective(&game).as_str()), (4, "Lose the police"));
    no_police(&mut game);
    assert_eq!(objective(&game), "Last stop: the ferry pier");
    let before = money(&game);
    drive_to_target(&mut game, cab);
    read(&mut game);
    assert_eq!(passed(&mut game, before), ("New York owes you one".into(), 12000));
    // ...failed: one of the two waiting behind the cinema dies
    let cab = to_the_square(&mut game);
    kill_guards(&mut game);
    game.frames(1);
    let friend = game.all::<crate::missions::Waiting>()[0];
    kill(&mut game, friend);
    game.drive(Some(cab));
    assert_eq!(failed(&mut game), "One of your friends is dead");
}

#[test]
fn odette_and_her_club() {
    let mut map = streets(
        &[[4, 24, 14, 24], [80, 58, 92, 58], [70, 44, 80, 44], [8, 64, 20, 64], [-2, 31, 5, 31], [-45, 30, -45, 40]],
        &[[12, 65, 17, 68], [0, 32, 5, 36], [25, 59, 29, 64], [-50, 26, -47, 40]],
    );
    maps::paint(&mut map, 27..28, 61..63, Surface::Garage);
    // the freighter's deck
    for x in -54..-50 {
        for z in 27..40 {
            map.blocks.insert([x, 0, z], maps::block(Surface::Ground));
            map.blocks.insert([x, 1, z], maps::block(Surface::Ground));
        }
    }
    let mut game = game(map);

    // 1: the limousine
    call(&mut game, "odette_1_limo", "neon square");
    let chauffeur = game.all::<Guard>()[0];
    let limo = get_in(&mut game);
    assert!(game.get::<Guard>(chauffeur).alarmed(), "the chauffeur looks on");
    assert_eq!(objective(&game), "Get away from the church");
    let slip = place("odette_1_limo", "SLIP");
    stop_at(&mut game, limo, slip - Vec3::X * 5.0);
    read(&mut game);
    assert_eq!(objective(&game), "Let Krantz's partner out by the water");
    drive_to_target(&mut game, limo);
    read(&mut game);
    assert_eq!(game.wanted(), 2);
    assert!(objective(&game).starts_with("Take the limousine to the downtown garage"), "{}", objective(&game));
    bump(&mut game, limo);
    let before = money(&game);
    game.get_mut::<Car>(limo).pos = place("odette_1_limo", "GARAGE");
    read(&mut game);
    assert_eq!(passed(&mut game, before).1, 2250);
    call(&mut game, "odette_1_limo", "neon square");
    get_in(&mut game);
    game.drive(None);
    assert_eq!(failed(&mut game), "You left the limousine");

    // 2: the bank. Out of the vault the drill stops; the alarm goes with 4 s left
    call(&mut game, "odette_2_bank", "neon square");
    assert!(guns(&game).contains(&("shotgun".into(), 20)));
    assert_eq!(kill_guards(&mut game), 2);
    let (vault, front) = (place("odette_2_bank", "VAULT"), place("odette_2_bank", "FRONT"));
    game.res_mut::<Wanted>().level = 0;
    game.place(vault);
    wait_for(&mut game, "Stay at the vault: 6 s", 9.0);
    assert_eq!(game.wanted(), 0);
    game.place(front);
    game.frames(2);
    assert_eq!(objective(&game), "Go back to the vault");
    game.place(vault);
    wait_for(&mut game, "Stay at the vault: 3 s", 4.0);
    assert_eq!(game.wanted(), 3);
    wait_for(&mut game, "You have the deeds", 4.0);
    no_police(&mut game);
    assert_eq!(objective(&game), "Bring the deeds to the club at the neon square");
    let before = money(&game);
    game.place(place("odette_2_bank", "CLUB"));
    read(&mut game);
    assert_eq!(passed(&mut game, before), ("The club is Odette's".into(), 5500));

    // 3: the freighter
    call(&mut game, "odette_3_freighter", "neon square");
    let crew = game.all::<Guard>();
    let on_deck = crew.iter().filter(|&&e| game.get::<Pedestrian>(e).pos.y > 1.9).count();
    assert_eq!((crew.len(), on_deck), (6, 5));
    let captain = marked(&mut game)[0];
    kill(&mut game, captain);
    game.frames(3);
    assert_eq!((game.wanted(), objective(&game).as_str()), (3, "The harbour police: get off the ship and lose them"));
    let before = money(&game);
    game.res_mut::<Wanted>().level = 0;
    read(&mut game);
    assert_eq!(passed(&mut game, before), ("Grenades at the gun shops".into(), 5000));
    assert!(game.res::<Missions>().unlocked.contains("gunshop:grenade"));
    // ...failed as any mission: dead
    call(&mut game, "odette_3_freighter", "neon square");
    let me = game.player;
    game.world().write_message(crate::events::Died { entity: me, source: None, at: Vec3::ZERO });
    assert_eq!(failed(&mut game), "WASTED");
}

#[test]
fn quill_and_the_captain() {
    // the East Side to the docks, midtown; the way past the three parts of the ledger; the park, Brooklyn
    let mut map = streets(
        &[[-45, 10, 45, 10], [-45, 11, -45, 45], [-22, 11, -22, 36], [30, 11, 30, 24], [26, 24, 34, 24], [26, 3, 34, 3], [5, -4, 10, -4], [80, 58, 90, 58], [-22, -9, -14, -9]],
        &[[-44, 29, -36, 45]],
    );
    // the station's platform, and what the parts of the ledger lie on
    for (x, z, top) in [(35..38, 5..9, 3), (-16..-13, 33..36, 3), (-38..-35, 41..42, 4)] {
        for (x, z) in x.flat_map(|x| z.clone().map(move |z| (x, z))) {
            for level in 0..top {
                map.blocks.insert([x, level, z], maps::block(Surface::Ground));
            }
        }
    }
    let mut game = game(map);

    // 1: following Rourke
    let follow = |game: &mut Game| {
        call(game, "quill_1_tail", "East Side");
        let sedan = marked(game)[0];
        assert_eq!(objective(game), "Get a car");
        let car = game.car("ny_van", Vec3::new(38.5, 1.0, 10.5), 0.0, true);
        game.drive(Some(car));
        game.frames(3);
        assert_eq!(objective(game), "Drive up to Rourke's brown sedan");
        assert!(!game.has::<CarAi>(sedan), "he waits for you");
        game.get_mut::<Car>(car).pos.x = 32.0;
        game.frames(3);
        assert_eq!(objective(game), "Follow Rourke, and keep your distance");
        (sedan, car)
    };
    let (sedan, car) = follow(&mut game);
    let from = game.get::<Car>(sedan).pos;
    game.frames(20);
    assert!(game.has::<Driver>(sedan) && game.get::<Car>(sedan).pos.x < from.x - 0.2, "he doesn't drive off");
    // the last bit of the way
    let docks = place("quill_1_tail", "DOCKS");
    {
        let mut c = game.get_mut::<Car>(sedan);
        (c.pos, c.heading, c.vel) = (Vec3::new(-44.69, 1.0, 30.0), std::f32::consts::PI, Vec2::ZERO);
    }
    game.get_mut::<Car>(car).pos = Vec3::new(-44.5, 1.0, 26.0);
    assert!(within(&mut game, 8.0, STEP, |g| objective(g) == "See who takes the envelope"), "he doesn't get there: {} at {}", objective(&game), game.get::<Car>(sedan).pos);
    let before = money(&game);
    assert!(game.get::<Car>(sedan).pos.distance(docks) < 1.5);
    within(&mut game, 5.5, 0.25, |g| g.res::<Dialog>().is_open());
    read(&mut game);
    assert_eq!(passed(&mut game, before).1, 1600);
    game.frames(2);
    assert!(game.get::<CarAi>(sedan).dest.is_none(), "he drives on as traffic");
    // ...failed: too close, too far, his car wrecked
    for why in ["Rourke saw you", "You lost Rourke", "Rourke never got there"] {
        let (sedan, car) = follow(&mut game);
        match why {
            "Rourke never got there" => _ = game.world().entity_mut(sedan).insert(Wreck),
            why => {
                let gap = if why == "Rourke saw you" { 1.0 } else { 13.0 };
                assert!(
                    within(&mut game, 9.0, 0.25, |g| {
                        let at = g.get::<Car>(sedan).pos + Vec3::X * gap;
                        g.get_mut::<Car>(car).pos = at;
                        g.res::<Missions>().run.is_none()
                    }),
                    "{why}: {}",
                    objective(&game)
                );
            }
        }
        assert_eq!(failed(&mut game), why);
    }

    // 2: Abbott on the platform, five men in three waves
    let up = |game: &mut Game| {
        call(game, "quill_2_witness", "West Side");
        game.frames(2);
        let abbott = marked(game)[0];
        game.place(place("quill_2_witness", "PLATFORM"));
        read(game);
        game.frames(1);
        abbott
    };
    let abbott = up(&mut game);
    for (n, men) in [1, 2, 2].into_iter().enumerate() {
        wait_for(&mut game, &format!("Keep them away from Abbott: wave {} of 3", n + 1), 3.0);
        game.frames(2);
        let them: Vec<Entity> = marked(&mut game).into_iter().filter(|&e| e != abbott).collect();
        assert_eq!(them.len(), men, "wave {n}");
        them.into_iter().for_each(|e| kill(&mut game, e));
        game.frames(2);
    }
    wait_for(&mut game, "Get a car with four doors", 3.0);
    let bike = game.car("ny_motorbike", Vec3::new(40.5, 1.0, 10.5), 0.0, true);
    game.drive(Some(bike));
    game.frames(3);
    assert_eq!(objective(&game), "Get a car with four doors", "not on a motorbike");
    let cab = game.car("ny_cab", Vec3::new(42.5, 1.0, 10.5), 0.0, true);
    game.drive(Some(cab));
    game.frames(3);
    stop_at(&mut game, cab, place("quill_2_witness", "KERB"));
    assert!(within(&mut game, 8.0, 0.25, |g| aboard(g) == 1), "Abbott doesn't come down");
    read(&mut game);
    assert_eq!((game.wanted(), objective(&game).as_str()), (2, "Lose Captain Brandt's men"));
    no_police(&mut game);
    let before = money(&game);
    drive_to_target(&mut game, cab);
    read(&mut game);
    assert_eq!(passed(&mut game, before).1, 3200);
    // ...failed: nobody stops the first one
    up(&mut game);
    let mut secs = 0.0;
    assert!(within(&mut game, 15.0, 0.2, |g| {
        secs += 0.2;
        g.res::<Missions>().run.is_none()
    }));
    assert_eq!(failed(&mut game), "They got to Abbott");
    assert!((7.0..14.0).contains(&secs), "he takes {secs:.0} s: time to aim");

    // 3: the ledger, in any order
    call(&mut game, "quill_3_ledger", "midtown");
    game.frames(2);
    assert_eq!((game.all::<Prop>().len(), game.all::<Guard>().len()), (3, 3));
    for (n, at) in places("quill_3_ledger", "PARTS").into_iter().rev().enumerate() {
        assert!(objective(&game).starts_with(&format!("Find the parts of the ledger: {n} of 3 ")), "{}", objective(&game));
        game.place(at);
        game.frames(2);
        assert_eq!(game.all::<Prop>().len(), 2 - n, "taken along");
    }
    read(&mut game);
    assert_eq!((game.wanted(), objective(&game).as_str()), (3, "Lose the police"));
    no_police(&mut game);
    let before = money(&game);
    game.place(place("quill_3_ledger", "PARK") + Vec3::X * 0.5);
    game.frames(3);
    read(&mut game);
    assert_eq!(passed(&mut game, before).1, 4000);
    call(&mut game, "quill_3_ledger", "midtown");
    game.res_mut::<Missions>().run.as_mut().unwrap().time_left = Some(0.01);
    assert_eq!(failed(&mut game), "Out of time");
}

// ---- on the real map ----

/// Everything the scripts count on in New York: run by `new_york_is_all_there`, as loading the map costs
/// most of what a test may.
pub fn places_are_there(map: &Map, on_foot: &std::collections::HashSet<IVec2>) {
    callers_have_phones(map, &level());

    // where people wait beside a road and cars stop for them
    for (script, name) in [
        ("moe_1_fare", "TRINITY"), ("moe_1_fare", "HOSPITAL"), ("moe_1_fare", "WEST_SIDE"),
        ("moe_3_heat", "CORNER"), ("moe_3_heat", "DOOR"),
        ("moe_4_last_stop", "QUILL"), ("moe_4_last_stop", "ODETTE"), ("moe_4_last_stop", "SQUARE"), ("moe_4_last_stop", "PIER"),
        ("odette_1_limo", "SLIP"), ("quill_1_tail", "DOCKS"), ("quill_2_witness", "KERB"), ("quill_2_witness", "CHURCH"), ("quill_3_ledger", "PARK"),
    ] {
        let at = place(script, name);
        people_can_wait_at(map, &[(script, at)]);
        // a car anywhere on that bit of road is near enough
        assert!(road_near(map, at, 1).unwrap().distance(at) < 0.75, "{script}: {name} isn't at the kerb");
        assert!(on_foot.contains(&at.xz().floor().as_ivec2()), "{script}: no way to {name} on foot");
    }
    // where the armed ones stand: there or a step aside
    for (script, name) in [
        ("moe_2_number_one", "GANG"), ("moe_3_heat", "MEN"), ("moe_4_last_stop", "KRANTZ"), ("moe_4_last_stop", "BRANDT"), ("moe_4_last_stop", "GUARDS"),
        ("odette_1_limo", "CHAUFFEUR"), ("odette_2_bank", "GUARDS"), ("odette_3_freighter", "CAPTAIN"), ("odette_3_freighter", "CREW"),
        ("quill_1_tail", "CAPTAIN"), ("quill_1_tail", "YARD"), ("quill_3_ledger", "MEN"),
    ] {
        for at in places(script, name) {
            let spot = crate::guards::free_spot(map, at);
            let stands = person_outline().iter().all(|d| map.ground_at(spot.x + d.x, spot.y, spot.z + d.y, PERSON_HEIGHT, PERSON_STEP) == Some(at.y));
            assert!(stands && spot.distance(at) < 0.3, "{script}: nobody can stand at {name}, {at}");
        }
    }
    ways_on_foot(map);
    cars_have_room(map);
    distances_and_timers(map);

    // the side jobs: an ambulance can stop at every hospital, near enough to unload
    let radius = crate::defs::settings::<BTreeMap<String, serde_json::Value>>(crate::defs::DEFS_DIR, "ambulance.json", "ambulance_job").unwrap()["hospital_radius"].as_f64().unwrap();
    for o in map.objects.iter().filter(|o| o.sprite == "shop_hospital") {
        assert!(radius >= 1.0 && road_near(map, o.pos.into(), 4).is_some(), "no road at the hospital at {:?}", o.pos);
    }
}

/// Into the bank and the club, up to Abbott, to the parts of the ledger and to the captain.
fn ways_on_foot(map: &Map) {
    let way = |points: &[Vec3], ends: f32| {
        let y = walk(map, &points.iter().map(|p| p.xz()).collect::<Vec<_>>());
        assert!((y - ends).abs() < 0.01, "{points:?} ends at {y}");
    };
    let at = |x: f32, z: f32| Vec3::new(x, 1.0, z);
    way(&[place("odette_2_bank", "FRONT"), place("odette_2_bank", "VAULT")], 1.0);
    let club = place("odette_2_bank", "CLUB");
    way(&[place("moe_4_last_stop", "ODETTE"), club], 1.0);
    let witness = |name| place("quill_2_witness", name);
    let stairs = [witness("KERB"), witness("FOOT"), witness("TOP"), at(35.5, 6.3)];
    way(&[&stairs[..], &[witness("ABBOTT")]].concat(), 3.0);
    way(&[&stairs[..], &[witness("PLATFORM")]].concat(), 3.0);
    for wave in places("quill_2_witness", "WAVES") {
        way(&[wave, witness("FOOT")], 1.0);
    }
    let parts = places("quill_3_ledger", "PARTS");
    way(&[witness("KERB"), witness("FOOT"), at(36.5, 5.5), at(37.5, 5.5), parts[0]], 3.0);
    way(&[at(-20.9, 34.5), parts[1]], 3.0);
    way(&[at(-43.9, 41.5), parts[2]], 4.0);
    way(&[at(-48.5, 36.0), at(-51.5, 36.0), at(-51.5, 28.7), place("odette_3_freighter", "CAPTAIN")], 2.0);
}

/// Number One gets off the lawn, the limousine and Rourke's sedan stand on a street, nose the right way.
fn cars_have_room(map: &Map) {
    let fits = |sprite: &str, pos: Vec3, along: Vec2| {
        let def = DEFS.vehicle(sprite);
        let half = Vec2::from(def.hitbox) / 2.0;
        (-4..=4).all(|i| {
            [-1.0, 0.0, 1.0].into_iter().all(|side| {
                let p = pos.xz() + along * half.y * (i as f32 / 4.0) + along.perp() * half.x * side;
                map.ground_at(p.x, pos.y, p.y, def.handling.height, def.handling.step) == Some(1.0)
            })
        })
    };
    let court = place("moe_2_number_one", "COURT");
    for i in 0..=25 {
        let p = court + Vec3::Z * 0.1 * i as f32;
        assert!(fits("ny_cab", p, Vec2::Y), "Number One is stuck at {p}");
    }
    assert!(map.is_road(road_cell(court + Vec3::Z * 2.5)), "no street in front of the projects");
    for (sprite, at) in [("ny_limo", place("odette_1_limo", "CHURCH")), ("ny_sedan_brown", place("quill_1_tail", "CAR"))] {
        assert!(fits(sprite, at, Vec2::X) && map.exits(road_cell(at)).len() == 2, "{sprite} at {at}");
        assert!(crate::parking::bay_at(map, at.xz()).is_none(), "{sprite} in a bay");
    }
}

/// The road cells of a map, for many ways over them: the game's own search (kerbs.rs) looks up every block
/// again each time.
struct Roads(HashSet<IVec2>);

impl Roads {
    /// How many cells from the street at `from` to those at each of `to`.
    fn cells(&self, from: Vec3, to: &[Vec3]) -> Vec<u32> {
        let near = |p: Vec3| {
            let c = p.xz().floor().as_ivec2();
            let around = (-4..=4).flat_map(|x| (-4..=4).map(move |z| c + IVec2::new(x, z))).filter(|c| self.0.contains(c));
            around.min_by_key(|c| ((c.as_vec2() + 0.5).distance(p.xz()) * 1000.0) as i32).unwrap_or_else(|| panic!("no street at {p}"))
        };
        let start = near(from);
        let (mut far, mut todo) = (HashMap::from([(start, 0)]), VecDeque::from([start]));
        while let Some(c) = todo.pop_front() {
            for d in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y] {
                if self.0.contains(&(c + d)) && !far.contains_key(&(c + d)) {
                    far.insert(c + d, far[&c] + 1);
                    todo.push_back(c + d);
                }
            }
        }
        to.iter().map(|&p| far[&near(p)]).collect()
    }
}

/// From each phone it's a drive to where the work is; the garages take cars; the timers suit the way
/// there: a decent driver in the slowest car meant for it makes it with time to spare, without dawdling.
fn distances_and_timers(map: &Map) {
    assert!(map.blocks.values().all(|b| b.flow == 0), "one-way streets: use kerbs::road_distances here");
    let roads = Roads(map.blocks.iter().filter(|(k, b)| k[1] == 0 && b.surface.drivable()).map(|(k, _)| IVec2::new(k[0], k[2])).collect());
    let spots = crate::missions::Phones::spots(&level());
    let phone = |name: &str| Vec3::new(spots[name][0], 1.0, spots[name][1]);
    let court = place("moe_2_number_one", "COURT") + Vec3::Z * 2.0;
    // the streets are two-way: from one end of several drives
    let drives = [
        ("the midtown hospital", place("moe_1_fare", "HOSPITAL"), vec![place("moe_1_fare", "TRINITY"), place("moe_1_fare", "WEST_SIDE")], 50),
        ("the projects", court, vec![phone("park gate"), place("moe_2_number_one", "GARAGE")], 50),
        ("the neon square", phone("neon square"), vec![place("odette_1_limo", "CHURCH"), place("odette_2_bank", "FRONT"), Vec3::new(-44.5, 1.0, 36.0)], 50),
        ("the partner's slip", place("odette_1_limo", "SLIP"), vec![place("odette_1_limo", "CHURCH"), place("odette_1_limo", "GARAGE")], 20),
        ("Rourke", place("quill_1_tail", "CAR"), vec![place("quill_1_tail", "DOCKS")], 70),
        ("Abbott", place("quill_2_witness", "KERB"), vec![phone("West Side"), place("quill_2_witness", "CHURCH")], 50),
        ("the pier", place("moe_4_last_stop", "PIER"), vec![place("moe_4_last_stop", "SQUARE")], 40),
    ];
    for (what, from, to, least) in drives {
        let cells = roads.cells(from, &to);
        println!("{what}: {cells:?} cells");
        assert!(cells.iter().all(|c| (least..130).contains(c)), "{what}: {cells:?} cells");
    }
    for (script, name) in [("moe_2_number_one", "GARAGE"), ("odette_1_limo", "GARAGE")] {
        let at = place(script, name);
        assert_eq!(map.surface_at(at.x, at.y, at.z, PERSON_HEIGHT, PERSON_STEP), Some(Surface::Garage), "{script}: no garage at {at}");
    }

    let timers: BTreeMap<String, BTreeMap<String, f32>> = crate::defs::settings(crate::defs::DEFS_DIR, "mission_timers.json", "mission_timers").unwrap();
    let weather: serde_json::Value = serde_json::from_str(&std::fs::read_to_string("assets/defs/weather.json").unwrap()).unwrap();
    let snow_grip = weather["weather"]["snow"]["grip"].as_f64().unwrap() as f32;
    // seconds out of the car: up to each part of the ledger and back (18 cells, 18 and 16; running, out of
    // breath now and then), and to find a car first
    let climbs = (18.0 + 18.0 + 16.0) / 0.75 + 12.0;
    for (script, from, stops, kind, extra) in [
        ("moe_1_fare", place("moe_1_fare", "TRINITY"), places("moe_1_fare", "HOSPITAL"), "ny_cab", 0.0),
        ("moe_3_heat", phone("terminal"), places("moe_3_heat", "CORNER"), "ny_van", 0.0),
        // in the order they lie on the way, as `road_cells` takes them: the nearest first
        ("quill_3_ledger", phone("midtown"), places("quill_3_ledger", "STREET"), "ny_wagon", climbs),
    ] {
        let from = std::iter::once(from).chain(stops.iter().copied());
        let cells = from.zip(&stops).map(|(a, &b)| roads.cells(a, &[b])[0]).sum::<u32>() as f32;
        let stand = 3.0 * stops.len() as f32 + extra;
        let drive = cells / (0.7 * DEFS.vehicles[kind].handling.max_speed);
        // in snow corners and braking go with the root of the grip; the whole drive that much slower is the most it can cost
        let (need, snow) = (drive + stand, drive / snow_grip.sqrt() + stand);
        let given = timers[script]["base"] + timers[script]["per_cell"] * cells;
        println!("{script}: {cells} cells, {} stops: {need:.0} s in a {kind}, {snow:.0} s in snow, given {given:.0} s", stops.len());
        assert!(given / snow > 1.15 && given / need < 1.6, "{script}: {given:.0} s for {need:.0} s, {snow:.0} s in snow");
    }
}

/// `cargo test the_story_in_new_york -- --nocapture`: the same as in `new_york_is_all_there`, on its own.
#[test]
#[ignore]
fn the_story_in_new_york() {
    let map = &*NEW_YORK;
    places_are_there(map, &super::map_data::on_foot_from(map, Vec3::new(24.5, 1.0, 24.5)));
}

/// The real map with its traffic, too much for every run: `cargo test in_the_real_streets -- --ignored --nocapture`.
/// Rourke gets to the docks through it, a few lengths ahead of you; and the side jobs work there: fares
/// and patients within reach of their time in a New York cab and ambulance.
#[test]
#[ignore]
fn in_the_real_streets() {
    let mut game = Game::build(NEW_YORK.clone(), SpawnSettings { police_patrols: false, ..default() }, |app| {
        app.insert_resource(level()).insert_resource(crate::shops::ShopDefs::load(crate::shops::SHOPS_FILE).unwrap()).init_resource::<crate::character::PlayerLook>().add_plugins((
            crate::missions::MissionsPlugin,
            crate::guards::GuardsPlugin,
            crate::dialog::DialogPlugin,
            crate::taxis::TaxisPlugin,
            crate::ambulance::AmbulancePlugin,
            crate::sim_area::SimAreaPlugin,
            crate::newyork::NewYorkPlugin,
        ));
    });
    for seed in 1..=6 {
        call(&mut game, "quill_1_tail", "East Side");
        game.res_mut::<crate::common::Rng>().0 = seed * 7919;
        let grip = if seed % 2 == 0 { 0.75 } else { 1.0 }; // half of them in snow
        game.world().insert_resource(crate::weather::Effects { grip, ..default() });
        let sedan = marked(&mut game)[0];
        let van = game.car("ny_van", Vec3::new(31.5, 1.0, 10.3), -std::f32::consts::FRAC_PI_2, true);
        game.drive(Some(van));
        step(&mut game, DT);
        // where he was: the van goes the same way, four cells behind
        let (mut trail, mut frames) = (Vec::<Vec3>::new(), 0);
        while !objective(&game).starts_with("See who") && frames < 60 * 240 {
            game.frame();
            frames += 1;
            assert!(game.res::<Missions>().run.is_some(), "{:?} after {} s", game.res::<Guidance>().banner, frames / 60);
            let at = game.get::<Car>(sedan).pos;
            if trail.last().is_none_or(|l| l.distance(at) > 0.1) {
                trail.push(at);
            }
            if trail.len() > 40 {
                let mut c = game.get_mut::<Car>(van);
                (c.pos, c.vel) = (trail[trail.len() - 40], Vec2::ZERO);
            }
        }
        println!("seed {seed}, grip {grip}: Rourke is at the docks after {} s, {} cars about", frames / 60, game.all::<CarAi>().len());
        assert!(frames < 60 * 240, "stuck at {}", game.get::<Car>(sedan).pos);
        game.res_mut::<Missions>().run = None;
    }
    let speed = |kind: &str| 0.7 * DEFS.vehicles[kind].handling.max_speed;
    for (kind, script) in [("ny_cab", "taxi"), ("ny_ambulance", "ambulance")] {
        for phone in ["ferry", "Harlem", "docks", "Brooklyn waterfront", "under the el"] {
            call(&mut game, "moe_1_fare", phone);
            game.res_mut::<Missions>().run = None;
            let at = road_near(&NEW_YORK, game.player_pos(), 4).unwrap();
            let car = game.car(kind, at, 0.0, true);
            game.drive(Some(car));
            game.frames(2);
            game.tap(crate::taxis::DUTY_KEY);
            assert_eq!(game.res::<Missions>().side_job(), Some(script), "{kind} at {phone}");
            for _ in 0..2 {
                // to whoever waits, then to the marker
                assert!(within(&mut game, 5.0, STEP, |g| objective(g).starts_with("Pick up")), "{phone}: {}", objective(&game));
                game.frames(2);
                while objective(&game).starts_with("Pick up") {
                    let was = objective(&game);
                    drive_to_target(&mut game, car);
                    assert!(within(&mut game, 2.0, STEP, |g| objective(g).split("  ").next() != was.split("  ").next()), "{phone}: nobody gets in: {was}");
                    game.frames(1);
                }
                let (from, to) = (game.get::<Car>(car).pos, game.res::<Guidance>().target.expect("no marker"));
                let (cells, left) = (crate::kerbs::route_cells(&NEW_YORK, from, &[to]), game.res::<Missions>().run.as_ref().unwrap().time_left.unwrap());
                println!("{script} from {phone}: {cells} cells in {left:.0} s");
                assert!(cells as f32 / speed(kind) + 3.0 < left, "{script} at {phone}: {cells} cells in {left:.0} s");
                let before = money(&game);
                drive_to_target(&mut game, car);
                assert!(money(&game) > before, "{script} at {phone}: not paid");
            }
        }
    }
}

/// Traffic lights don't jam the streets: how fast traffic gets about in midtown with and without
/// them, and how long the longest wait is. By hand:
/// `cargo test lights_dont_jam -- --ignored --nocapture`.
#[test]
#[ignore = "takes a while"]
fn lights_dont_jam() {
    let run = |lights: bool| {
        let mut game = Game::build(NEW_YORK.clone(), SpawnSettings { police_patrols: false, ..default() }, |app| {
            app.insert_resource(level()).add_plugins((crate::sim_area::SimAreaPlugin, crate::newyork::NewYorkPlugin));
        });
        if !lights {
            game.world().insert_resource(crate::newyork::Signals::default());
        }
        game.place(Vec3::new(13.0, 1.0, 22.5));
        let (mut sum, mut n, mut still, mut longest) = (0.0, 0, HashMap::<Entity, f32>::new(), 0.0f32);
        for frame in 0..60 * 150 {
            game.frame();
            if frame < 60 * 20 {
                continue;
            }
            for e in game.all::<CarAi>() {
                if game.has::<crate::sim_area::Frozen>(e) {
                    still.remove(&e);
                    continue;
                }
                let v = game.get::<Car>(e).vel.length();
                (sum, n) = (sum + v, n + 1);
                let s = still.entry(e).or_default();
                *s = if v < 0.1 { *s + DT } else { 0.0 };
                longest = longest.max(*s);
            }
        }
        (sum / n as f32, n / (60 * 130), longest)
    };
    let (with, without) = std::thread::scope(|s| {
        let a = s.spawn(|| run(true));
        (a.join().unwrap(), run(false))
    });
    println!("(mean speed, cars, longest wait in s) with lights {with:?}, without {without:?}");
    assert!(with.0 > without.0 * 0.5 && with.2 < 60.0);
}

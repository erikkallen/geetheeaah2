//! Street races and rampages (street_jobs.rs, races.rs): started at their sign, won, lost and given
//! up; and their places on both maps.

use super::*;
use crate::common::{Car, Money, Wanted, Weapon};
use crate::events::Damage;
use crate::missions::{Guidance, Missions};
use crate::races::Rival;
use crate::street_jobs::{GIVE_UP_KEY, Race, Rampage, RivalDef, START_KEY, Spots, StreetJobs};
use crate::traffic::CarAi;
use crate::weapons::WeaponBar;
use std::collections::HashSet;

fn street_game(map: Map, spots: Spots) -> Game {
    let mut game = Game::build(map, SpawnSettings::none(), |app| {
        app.init_resource::<crate::character::PlayerLook>().add_plugins((
            crate::missions::MissionsPlugin,
            crate::guards::GuardsPlugin,
            crate::dialog::DialogPlugin,
            crate::races::RacesPlugin,
            crate::street_jobs::StreetJobsPlugin,
        ));
    });
    game.res_mut::<StreetJobs>().levels = [("city".to_string(), spots)].into();
    game
}

fn objective(game: &Game) -> String {
    game.res::<Guidance>().objective.clone()
}

fn banner(game: &mut Game) -> Option<(bool, String)> {
    game.res_mut::<Guidance>().banner.take()
}

fn on(game: &Game) -> bool {
    game.res::<Missions>().run.is_some()
}

/// Round a block: x 1..=17, z 1..=9.
fn block() -> (Map, Race) {
    let mut map = maps::ground(19, 11);
    maps::paint(&mut map, 1..18, 1..2, Surface::Road);
    maps::paint(&mut map, 1..18, 9..10, Surface::Road);
    maps::paint(&mut map, 1..2, 1..10, Surface::Road);
    maps::paint(&mut map, 17..18, 1..10, Surface::Road);
    let race = Race {
        name: "Round the block".into(),
        at: [7.5, 1.5],
        heading: 90.0,
        rivals: ["car_teal", "car_white"].map(|s| RivalDef { sprite: s.into(), pace: 1.9 }).into(),
        prizes: vec![100, 40],
        course: vec![[17.5, 1.5], [17.5, 9.5], [9.5, 9.5]],
    };
    (map, race)
}

#[test]
fn a_race() {
    let (map, race) = block();
    let course: Vec<Vec3> = race.course.iter().map(|&[x, z]| Vec3::new(x, 1.0, z)).collect();
    let mut game = street_game(map, Spots { races: vec![race], ..default() });
    let at = Vec3::new(7.5, 1.0, 1.5);
    // not on foot, not wanted, and never without the key
    game.place(at);
    game.tap(START_KEY);
    assert!(!on(&game) && objective(&game).contains("in a car"), "{}", objective(&game));
    let car = game.car("car_red", at, 0.0, true);
    let parked = game.car("car_red", at - Vec3::X, 0.0, true);
    game.drive(Some(car));
    game.res_mut::<Wanted>().level = 1;
    game.tap(START_KEY);
    assert!(!on(&game) && objective(&game).contains("police"), "{}", objective(&game));
    *game.res_mut::<Wanted>() = default();
    game.frames(5);
    assert!(!on(&game) && objective(&game).contains("Round the block, $ 100"), "{}", objective(&game));

    // lined up, the grid cleared, and nobody moves before the count is over
    let start = |game: &mut Game| {
        game.get_mut::<Car>(car).pos = at;
        game.frames(1);
        game.tap(START_KEY);
        game.frames(1);
        assert_eq!(game.res::<Missions>().side_job(), Some("race"));
        assert_eq!(game.all::<Rival>().len(), 0, "they wait for the start");
    };
    start(&mut game);
    assert!(game.world().get_entity(parked).is_err(), "still in the way");
    game.get_mut::<Car>(car).vel = Vec2::X;
    game.frames(60);
    assert!(game.get::<Car>(car).pos.distance(at) < 0.3 && game.all::<CarAi>().is_empty());
    assert!(game.until(2.5, |g| g.all::<Rival>().len() == 2), "no start");

    // first past every place: the first prize; the rivals drive on as ordinary traffic
    for (i, &p) in course.iter().enumerate() {
        game.frames(1);
        assert!(objective(&game).contains(&format!("Checkpoint {} of 3", i + 1)), "{}", objective(&game));
        assert!(game.res::<Guidance>().target.is_some_and(|t| t.xz().distance(p.xz()) < 0.5));
        game.get_mut::<Car>(car).pos = p;
        game.frames(2);
    }
    assert_eq!((banner(&mut game), game.res::<Money>().0), (Some((true, "1st place, $100".into())), 100));
    game.frames(2);
    assert!(game.all::<Rival>().is_empty() && game.all::<CarAi>().iter().all(|&e| game.get::<CarAi>(e).pace.is_none()));
    for e in game.all::<CarAi>() {
        game.world().despawn(e);
    }

    // giving up ends it at once; getting out loses it
    start(&mut game);
    game.tap(GIVE_UP_KEY);
    assert!(!on(&game) && banner(&mut game).is_none());
    for (e, _) in game.world().query::<(Entity, &Car)>().iter(game.app.world()).map(|(e, c)| (e, c.pos)).filter(|c| c.0 != car).collect::<Vec<_>>() {
        game.world().despawn(e);
    }
    start(&mut game);
    game.drive(None);
    game.frames(2);
    assert_eq!(banner(&mut game), Some((false, "You left your car".into())));
}

/// The rivals drive the whole course by themselves, round someone who doesn't move; both in: over.
#[test]
fn rivals_finish_a_race() {
    let (map, mut race) = block();
    race.course = vec![[14.5, 1.5], [17.5, 1.5], [17.5, 4.5]];
    let mut game = street_game(map, Spots { races: vec![race], ..default() });
    let at = Vec3::new(7.5, 1.0, 1.5);
    let car = game.car("car_red", at, 0.0, true);
    game.drive(Some(car));
    game.frames(1);
    game.tap(START_KEY);
    game.frames(2);
    game.res_mut::<Missions>().run.as_mut().unwrap().hold = None;
    assert!(game.until(30.0, |g| !on(g)), "still racing: {}", objective(&game));
    assert_eq!(banner(&mut game), Some((false, "The others are all in: no prize left".into())));
}

#[test]
fn a_rampage() {
    let rampage = |target: &str| Rampage { goal: "Go".into(), at: [5.5, 1.5], gun: "smg".into(), ammo: 90, target: target.into(), count: 3, seconds: 20.0, prize: 500 };
    let mut game = street_game(maps::strip(20), Spots { rampages: vec![rampage("anyone")], ..default() });
    let (at, me) = (Vec3::new(5.5, 1.0, 1.5), game.player);
    let mut bar = WeaponBar::default();
    bar.add("pistol", 7);
    bar.add("shotgun", 4);
    game.world().entity_mut(me).insert(bar);
    let guns = |g: &Game| g.app.world().get::<WeaponBar>(me).map_or(vec![], |b| b.guns.iter().map(|w| (w.kind.clone(), w.ammo)).collect::<Vec<_>>());
    let start = |game: &mut Game| {
        game.place(at);
        game.frames(2);
        game.tap(START_KEY);
        game.frames(2);
        assert_eq!(game.res::<Missions>().side_job(), Some("rampage"), "{}", objective(game));
        assert_eq!(guns(game), [("smg".to_string(), 90)]);
        assert_eq!(game.get::<Weapon>(me).kind, "smg");
    };
    let own = [("pistol".to_string(), 7), ("shotgun".to_string(), 4)];
    let hurt = |game: &mut Game, target: Entity| {
        game.world().write_message(Damage { target, amount: 1e4, source: Some(me) });
    };

    // two at once are two; then the third: paid, and the own guns are back
    start(&mut game);
    let people: Vec<Entity> = (0..3).map(|i| game.pedestrian(Vec3::new(9.5 + i as f32, 1.0, 1.5))).collect();
    game.frames(1);
    hurt(&mut game, people[0]);
    hurt(&mut game, people[1]);
    game.frames(3);
    assert!(objective(&game).starts_with("Go: 2"), "{}", objective(&game));
    hurt(&mut game, people[2]);
    game.frames(3);
    assert!(banner(&mut game).is_some_and(|b| b.0) && game.res::<Money>().0 == 500);
    assert_eq!(guns(&game), own);
    assert_eq!(game.get::<Weapon>(me).kind, "pistol");

    // out of time, given up, or killed: back too
    *game.res_mut::<Wanted>() = default();
    start(&mut game);
    game.res_mut::<Missions>().run.as_mut().unwrap().time_left = Some(0.01);
    game.frames(4);
    assert!(banner(&mut game).is_some_and(|b| !b.0) && guns(&game) == own);
    start(&mut game);
    game.tap(GIVE_UP_KEY);
    game.frames(2);
    assert!(banner(&mut game).is_none() && guns(&game) == own);
    start(&mut game);
    hurt(&mut game, me);
    assert!(game.until(1.0, |g| !on(g)));
    game.frames(3);
    assert_eq!(guns(&game), own);

    // cars: only wrecks count
    game.res_mut::<StreetJobs>().levels.get_mut("city").unwrap().rampages[0] = rampage("car");
    assert!(game.until(10.0, |g| g.get::<crate::common::Health>(me).hp > 0.0));
    *game.res_mut::<Wanted>() = default();
    start(&mut game);
    let cars: Vec<Entity> = (0..2).map(|i| game.car("car_red", Vec3::new(12.5 + 4.0 * i as f32, 1.0, 2.5), 0.0, true)).collect();
    game.frames(2);
    assert!(game.res::<Guidance>().target.is_some_and(|t| t.x > 12.0 && t.x < 13.0), "no arrow to a car");
    hurt(&mut game, cars[1]);
    game.world().entity_mut(cars[1]).insert(crate::damage::HurtBy(me));
    assert!(game.until(6.0, |g| objective(g).starts_with("Go: 1")), "{}", objective(&game));
}

/// Every spot of a level is where it can be used: signs reached on foot and apart from each other,
/// grids on a straight open road, courses along roads (straight from place to place, race.luau
/// counts on it), and what they name exists.
pub fn spots_are_in_order(map: &Map, level: &str, roads: &HashSet<IVec3>, on_foot: &HashSet<IVec2>) {
    let jobs = StreetJobs::load().unwrap();
    let spots = &jobs.levels[level];
    assert!(spots.races.len() >= 3 && spots.rampages.len() >= 3);
    let signs = jobs.signs(level);
    for (i, a) in signs.iter().enumerate() {
        assert!(signs[..i].iter().all(|b| a.2.distance(b.2) > 4.0), "{level}: two signs at {}", a.2);
    }
    let cell = |[x, z]: [f32; 2]| IVec3::new(x.floor() as i32, 0, z.floor() as i32);
    let covered = |c: IVec3| (1..4).any(|y| map.blocks.contains_key(&[c.x, y, c.z]));
    for r in &spots.races {
        let h = r.heading.to_radians();
        let ahead = IVec3::new(h.sin().round() as i32, 0, -h.cos().round() as i32);
        for i in -3..=1 {
            let c = cell(r.at) + ahead * i;
            assert!(roads.contains(&c) && !covered(c) && !crate::traffic::is_junction(map, c), "{}: no room to line up at {c}", r.name);
        }
        assert!(r.rivals.len() >= 2 && r.prizes.is_sorted_by(|a, b| a > b) && r.prizes.len() <= r.rivals.len());
        for rival in &r.rivals {
            let def = map_data::DEFS.vehicles.values().find(|v| v.sprites.contains(&rival.sprite)).unwrap_or_else(|| panic!("no {}", rival.sprite));
            assert!(rival.pace <= def.handling.max_speed, "{} can't go {}", rival.sprite, rival.pace);
        }
        let mut from = cell(r.at);
        assert_eq!((cell(r.course[0]) - from).signum(), ahead, "{}: starts the wrong way", r.name);
        for &p in &r.course {
            let (to, d) = (cell(p), cell(p) - from);
            assert!((d.x == 0) != (d.z == 0), "{}: {from} to {to} isn't straight", r.name);
            let step = d.signum();
            assert!((1..=(d.x + d.z).abs()).all(|i| roads.contains(&(from + step * i))), "{}: no road from {from} to {to}", r.name);
            from = to;
        }
    }
    for r in &spots.rampages {
        let c = cell(r.at);
        assert!(on_foot.contains(&c.xz()) && !covered(c) && map.blocks[&[c.x, 0, c.z]].surface != Surface::Road, "{}: {c}", r.goal);
        assert!(map_data::DEFS.weapons.contains_key(&r.gun) && r.ammo > 0 && r.count > 0 && r.seconds > 0.0);
        assert!(crate::missions::Victim::parse(&r.target).is_some(), "{}", r.target);
    }
}

/// Every race on its real map with the traffic, against someone who drives its course at a steady
/// speed; prints who comes in when. `cargo test races_in_the_real_streets -- --ignored --nocapture`.
#[test]
#[ignore]
fn races_in_the_real_streets() {
    let levels = crate::levels::Levels::load(&map_data::DEFS);
    for (name, spots) in StreetJobs::load().unwrap().levels {
        let level = levels.get(&name).clone();
        let map = Map::load(&level.map).unwrap();
        for (r, mine) in spots.races.iter().flat_map(|r| [(r, 0.01), (r, 1.3), (r, 1.8)]) {
            let mut game = Game::build(map.clone(), SpawnSettings { police_patrols: false, ..default() }, |app| {
                app.insert_resource(level.clone()).init_resource::<crate::character::PlayerLook>().add_plugins((
                    crate::missions::MissionsPlugin,
                    crate::guards::GuardsPlugin,
                    crate::dialog::DialogPlugin,
                    crate::sim_area::SimAreaPlugin,
                    crate::newyork::NewYorkPlugin,
                    crate::races::RacesPlugin,
                    crate::street_jobs::StreetJobsPlugin,
                ));
            });
            let at = |[x, z]: [f32; 2]| Vec3::new(x, 1.0, z);
            let car = game.car("car_sport", at(r.at), 0.0, true);
            game.drive(Some(car));
            game.seconds(3.0); // the traffic comes
            game.tap(START_KEY);
            assert!(on(&game), "{}: {}", r.name, objective(&game));
            game.seconds(3.2);
            let rivals = game.all::<Rival>();
            assert_eq!(rivals.len(), 3);
            let (mut to, mut frames, mut done, mut jumps) = (0, 0, vec![None; 3], 0);
            let mut was: Vec<Vec3> = rivals.iter().map(|&e| game.get::<Car>(e).pos).collect();
            while on(&game) {
                game.frame();
                frames += 1;
                let mut c = game.get_mut::<Car>(car);
                let d = at(r.course[to]) - c.pos;
                if d.length() < 0.2 {
                    to = (to + 1).min(r.course.len() - 1);
                }
                c.pos += d.normalize_or_zero() * mine * DT;
                (c.vel, c.heading) = (Vec2::ZERO, d.x.atan2(-d.z));
                game.get_mut::<crate::common::Health>(car).hp = 100.0;
                for (i, &e) in rivals.iter().enumerate() {
                    if game.world().get_entity(e).is_err() || !game.has::<CarAi>(e) {
                        continue;
                    }
                    let p = game.get::<Car>(e).pos;
                    jumps += (p.distance(was[i]) > 0.5) as u32;
                    was[i] = p;
                    if done[i].is_none() && game.get::<CarAi>(e).to_go(p) == Some(0) {
                        done[i] = Some(frames / 60);
                    }
                }
            }
            let cells: f32 = r.course.iter().fold((0.0, at(r.at)), |(n, from), &p| (n + from.distance(at(p)), at(p))).0;
            println!("{:<16} {cells:>4} cells, you at {mine:.1}: {:?} after {} s; rivals in at {done:?} s, {jumps} jumps", r.name, banner(&mut game), frames / 60);
        }
    }
}
